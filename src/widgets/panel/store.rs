//! Saves the running/paused timer and Pomodoro phase to `data/timer.json`
//! so closing and reopening the app picks it up again.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::*;

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    seconds: u32,
    state: String,
    #[serde(default)]
    left_ms: u64,
    #[serde(default)]
    deadline_ms: u64,
    #[serde(default)]
    pomodoro: Option<String>,
}

/// Milliseconds since 1970, for deadlines that survive a reboot.
pub(super) fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub(super) fn path() -> PathBuf {
    crate::config::data_dir().join("timer.json")
}

fn phase_name(phase: PomodoroPhase) -> &'static str {
    match phase {
        PomodoroPhase::Focus => "focus",
        PomodoroPhase::Break => "break",
    }
}

fn phase_of(name: &str) -> Option<PomodoroPhase> {
    match name {
        "focus" => Some(PomodoroPhase::Focus),
        "break" => Some(PomodoroPhase::Break),
        _ => None,
    }
}

/// The JSON text for a non-idle timer, or None when there is nothing to save.
fn encode(timer: &Timer, pomodoro: Option<PomodoroPhase>, now_ms: u64, unix_ms: u64) -> Option<String> {
    let (state, left_ms, deadline_ms) = match timer.state {
        State::Idle => return None,
        State::Running { end } => {
            let left = end.saturating_sub(now_ms);
            ("running", 0, unix_ms.saturating_add(left))
        }
        State::Paused { left } => ("paused", left, 0),
        State::Done => ("done", 0, 0),
    };
    serde_json::to_string(&Saved {
        seconds: timer.seconds,
        state: state.into(),
        left_ms,
        deadline_ms,
        pomodoro: pomodoro.map(|p| phase_name(p).to_string()),
    })
    .ok()
}

/// The timer and phase from saved JSON, adjusted for the time that passed.
fn decode(text: &str, now_ms: u64, unix_ms: u64) -> Option<(Timer, Option<PomodoroPhase>)> {
    let saved: Saved = serde_json::from_str(text).ok()?;
    let seconds = saved.seconds.max(1);
    let state = match saved.state.as_str() {
        "running" => {
            let left = saved.deadline_ms.saturating_sub(unix_ms);
            if left == 0 {
                State::Done
            } else {
                State::Running { end: now_ms.saturating_add(left) }
            }
        }
        "paused" if saved.left_ms > 0 => State::Paused { left: saved.left_ms },
        "paused" => State::Done,
        "done" => State::Done,
        _ => return None,
    };
    let pomodoro = saved.pomodoro.as_deref().and_then(phase_of);
    Some((Timer { state, seconds, run: 0 }, pomodoro))
}

pub(super) fn save_to(path: &Path, timer: &Timer, pomodoro: Option<PomodoroPhase>, now_ms: u64, unix_ms: u64) -> std::io::Result<()> {
    match encode(timer, pomodoro, now_ms, unix_ms) {
        Some(text) => crate::kept::write(path, text.into_bytes()),
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

pub(super) fn load_from(path: &Path, now_ms: u64, unix_ms: u64) -> Option<(Timer, Option<PomodoroPhase>)> {
    let bytes = crate::kept::read(path).ok()?;
    decode(&String::from_utf8_lossy(&bytes), now_ms, unix_ms)
}

/// Saves the current timer; errors are logged and never stop the panel.
pub(super) fn save(timer: &Timer, pomodoro: Option<PomodoroPhase>) {
    if let Err(e) = save_to(&path(), timer, pomodoro, now_ms(), unix_ms()) {
        log::debug(&format!("timer save: {e}"));
    }
}

pub(super) fn load(now_ms: u64, unix_ms: u64) -> Option<(Timer, Option<PomodoroPhase>)> {
    load_from(&path(), now_ms, unix_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_timer_keeps_its_deadline_and_pomodoro() {
        let t = Timer::default().start_seconds(90, 1_000);
        let text = encode(&t, Some(PomodoroPhase::Break), 1_000, 50_000).expect("saved");
        // Four seconds of wall time passed while the app was closed.
        let (back, phase) = decode(&text, 5_000, 54_000).expect("read");
        assert_eq!(back.seconds, 90);
        assert_eq!(back.state, State::Running { end: 5_000 + 86_000 });
        assert_eq!(back.left(5_000), Some(86_000));
        assert_eq!(phase, Some(PomodoroPhase::Break));
    }

    #[test]
    fn a_timer_that_ran_out_while_closed_comes_back_done() {
        let t = Timer::default().start_seconds(30, 1_000);
        let text = encode(&t, None, 1_000, 50_000).unwrap();
        let (back, phase) = decode(&text, 0, 80_000).unwrap();
        assert_eq!(back.state, State::Done);
        assert_eq!(phase, None);
    }

    #[test]
    fn paused_and_done_timers_round_trip_and_idle_is_removed() {
        let paused = Timer { state: State::Paused { left: 42_000 }, seconds: 60, run: 3 };
        let text = encode(&paused, Some(PomodoroPhase::Focus), 1_000, 50_000).unwrap();
        let (back, phase) = decode(&text, 0, 90_000).unwrap();
        assert_eq!(back.state, State::Paused { left: 42_000 });
        assert_eq!(phase, Some(PomodoroPhase::Focus));
        assert!(encode(&Timer::default(), None, 0, 0).is_none());
        assert!(decode("not json", 0, 0).is_none());

        let dir = std::env::temp_dir().join(format!("settpixel-timer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("timer.json");
        save_to(&file, &paused, Some(PomodoroPhase::Focus), 1_000, 50_000).unwrap();
        assert_eq!(load_from(&file, 0, 90_000).unwrap().0.state, State::Paused { left: 42_000 });
        save_to(&file, &Timer::default(), None, 0, 0).unwrap();
        assert!(!file.exists(), "idle removes the saved timer");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
