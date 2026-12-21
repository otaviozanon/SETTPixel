//! Saves the running/paused timer, Pomodoro phase and last custom wheel picks
//! to `data/timer.json`, so closing and reopening the app picks them up.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::*;

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    #[serde(default)]
    seconds: u32,
    #[serde(default)]
    state: String,
    #[serde(default)]
    left_ms: u64,
    #[serde(default)]
    deadline_ms: u64,
    #[serde(default)]
    pomodoro: Option<String>,
    #[serde(default)]
    minute_pick: Option<u32>,
    #[serde(default)]
    second_pick: Option<u32>,
}

/// What came back from `timer.json`: a timer (unless it was idle) and the
/// last custom wheel picks.
pub(super) struct Restored {
    pub timer: Option<Timer>,
    pub pomodoro: Option<PomodoroPhase>,
    pub minute_pick: Option<u32>,
    pub second_pick: Option<u32>,
    /// A running timer whose deadline passed while the app was closed.
    pub expired: bool,
}

/// The default wheels offered on a fresh install: 5 minutes, 0 seconds.
const DEFAULT_MINUTE: u32 = 5;
const DEFAULT_SECOND: u32 = 0;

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

/// JSON for a non-idle timer or changed wheel picks; None when there is
/// nothing worth saving.
fn encode(timer: &Timer, pomodoro: Option<PomodoroPhase>, minute_pick: u32, second_pick: u32, now_ms: u64, unix_ms: u64) -> Option<String> {
    let (state, left_ms, deadline_ms) = match timer.state {
        State::Idle => ("idle", 0, 0),
        State::Running { end } => {
            let left = end.saturating_sub(now_ms);
            ("running", 0, unix_ms.saturating_add(left))
        }
        State::Paused { left } => ("paused", left, 0),
        State::Done => ("done", 0, 0),
    };
    let minute_pick = minute_pick % WHEEL_ROWS;
    let second_pick = second_pick % WHEEL_ROWS;
    if state == "idle" && minute_pick == DEFAULT_MINUTE && second_pick == DEFAULT_SECOND {
        return None;
    }
    serde_json::to_string(&Saved {
        seconds: timer.seconds,
        state: state.into(),
        left_ms,
        deadline_ms,
        pomodoro: pomodoro.map(|p| phase_name(p).to_string()),
        minute_pick: Some(minute_pick),
        second_pick: Some(second_pick),
    })
    .ok()
}

/// Timer and wheel picks from saved JSON, adjusted for time that passed.
fn decode(text: &str, now_ms: u64, unix_ms: u64) -> Option<Restored> {
    let saved: Saved = serde_json::from_str(text).ok()?;
    let (timer, expired) = match saved.state.as_str() {
        "idle" => (None, false),
        "running" => {
            let left = saved.deadline_ms.saturating_sub(unix_ms);
            let expired = left == 0;
            let state = if expired { State::Done } else { State::Running { end: now_ms.saturating_add(left) } };
            (Some(Timer { state, seconds: saved.seconds.max(1), run: 0 }), expired)
        }
        "paused" if saved.left_ms > 0 => (Some(Timer { state: State::Paused { left: saved.left_ms }, seconds: saved.seconds.max(1), run: 0 }), false),
        "paused" | "done" => (Some(Timer { state: State::Done, seconds: saved.seconds.max(1), run: 0 }), false),
        _ => return None,
    };
    let pomodoro = saved.pomodoro.as_deref().and_then(phase_of).filter(|_| timer.is_some());
    Some(Restored {
        timer,
        pomodoro,
        minute_pick: saved.minute_pick.filter(|m| *m < WHEEL_ROWS),
        second_pick: saved.second_pick.filter(|s| *s < WHEEL_ROWS),
        expired,
    })
}

pub(super) fn save_to(path: &Path, timer: &Timer, pomodoro: Option<PomodoroPhase>, minute_pick: u32, second_pick: u32, now_ms: u64, unix_ms: u64) -> std::io::Result<()> {
    match encode(timer, pomodoro, minute_pick, second_pick, now_ms, unix_ms) {
        Some(text) => crate::kept::write(path, text.into_bytes()),
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

pub(super) fn load_from(path: &Path, now_ms: u64, unix_ms: u64) -> Option<Restored> {
    let bytes = crate::kept::read(path).ok()?;
    decode(&String::from_utf8_lossy(&bytes), now_ms, unix_ms)
}

/// Saves the current timer and wheel picks; errors are logged and never stop the panel.
pub(super) fn save(timer: &Timer, pomodoro: Option<PomodoroPhase>, minute_pick: u32, second_pick: u32) {
    if let Err(e) = save_to(&path(), timer, pomodoro, minute_pick, second_pick, now_ms(), unix_ms()) {
        log::debug(&format!("timer save: {e}"));
    }
}

pub(super) fn load(now_ms: u64, unix_ms: u64) -> Option<Restored> {
    load_from(&path(), now_ms, unix_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_timer_keeps_its_deadline_and_pomodoro() {
        let t = Timer::default().start_seconds(90, 1_000);
        let text = encode(&t, Some(PomodoroPhase::Break), 5, 0, 1_000, 50_000).expect("saved");
        // Four seconds of wall time passed while the app was closed.
        let back = decode(&text, 5_000, 54_000).expect("read");
        let timer = back.timer.expect("timer");
        assert_eq!(timer.seconds, 90);
        assert_eq!(timer.state, State::Running { end: 5_000 + 86_000 });
        assert_eq!(timer.left(5_000), Some(86_000));
        assert!(!back.expired);
        assert_eq!(back.pomodoro, Some(PomodoroPhase::Break));
    }

    #[test]
    fn a_timer_that_ran_out_while_closed_comes_back_done() {
        let t = Timer::default().start_seconds(30, 1_000);
        let text = encode(&t, None, 5, 0, 1_000, 50_000).unwrap();
        let back = decode(&text, 0, 80_000).unwrap();
        assert_eq!(back.timer.unwrap().state, State::Done);
        assert!(back.expired);
        assert_eq!(back.pomodoro, None);
    }

    #[test]
    fn paused_and_done_timers_round_trip_and_idle_defaults_are_removed() {
        let paused = Timer { state: State::Paused { left: 42_000 }, seconds: 60, run: 3 };
        let text = encode(&paused, Some(PomodoroPhase::Focus), 5, 0, 1_000, 50_000).unwrap();
        let back = decode(&text, 0, 90_000).unwrap();
        assert_eq!(back.timer.unwrap().state, State::Paused { left: 42_000 });
        assert!(!back.expired);
        assert_eq!(back.pomodoro, Some(PomodoroPhase::Focus));
        assert!(encode(&Timer::default(), None, 5, 0, 0, 0).is_none());
        assert!(decode("not json", 0, 0).is_none());

        let dir = std::env::temp_dir().join(format!("settpixel-timer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("timer.json");
        save_to(&file, &paused, Some(PomodoroPhase::Focus), 5, 0, 1_000, 50_000).unwrap();
        assert_eq!(load_from(&file, 0, 90_000).unwrap().timer.unwrap().state, State::Paused { left: 42_000 });
        save_to(&file, &Timer::default(), None, 5, 0, 0, 0).unwrap();
        assert!(!file.exists(), "idle with default wheels removes the saved timer");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_wheel_picks_are_kept_even_when_idle() {
        let text = encode(&Timer::default(), None, 15, 30, 0, 0).expect("saved");
        let back = decode(&text, 0, 0).unwrap();
        assert!(back.timer.is_none());
        assert_eq!((back.minute_pick, back.second_pick), (Some(15), Some(30)));
        assert!(encode(&Timer::default(), None, 65, 60, 0, 0).is_none(), "wraps back to defaults");
    }
}
