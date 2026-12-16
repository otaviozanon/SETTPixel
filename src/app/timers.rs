//! Win32 timer ids and their dispatch: one module owns every `WM_TIMER`
//! the island runs on.

use windows::Win32::Foundation::LRESULT;
use windows::Win32::UI::WindowsAndMessaging::KillTimer;

use super::App;
use crate::events::AppEvent;

pub(super) const TIMER_COLLAPSE: usize = 1;
pub(super) const TIMER_POLL: usize = 2;
pub(super) const TIMER_POPUP: usize = 3;
/// Twice a second while the open panel shows something that moves (seek bar, lyrics).
pub(super) const TIMER_TICK: usize = 4;
/// Waits after a clipboard change before reading it, so the copying app
/// can finish writing (reading at once makes its write fail).
pub(super) const TIMER_CLIP: usize = 5;
pub(super) const CLIP_SETTLE_MS: u32 = 150;
/// The idle island's clock moves on.
pub(super) const TIMER_IDLE: usize = 6;
/// Now and then, with "Change every day" on: is there a new wallpaper?
pub(super) const TIMER_DAILY: usize = 7;
/// The island closes before a screenshot asked for in it.
pub(super) const TIMER_SHOT: usize = 9;
pub(super) const SHOT_WAIT_MS: u32 = 450;
/// Windows have settled after another one came to the front.
pub(super) const TIMER_SETTLE: usize = 11;
pub(super) const SETTLE_MS: u32 = 400;
/// A browser can finish going fullscreen late: look again a few times after
/// each window event, then rest.
pub(super) const TIMER_RECHECK: usize = 12;
pub(super) const RECHECK_MS: u32 = 500;
pub(super) const RECHECK_LOOKS: u32 = 6;
/// Asks again for keys another program had.
pub(super) const TIMER_KEYS: usize = 10;
/// A second look at the work area: Windows can finish moving it a little later.
pub(super) const TIMER_AREA: usize = 13;
/// Windows has changed its colours: a look at the accent once they have settled.
pub(super) const TIMER_ACCENT: usize = 15;
pub(super) const ACCENT_WAIT_MS: u32 = 300;
/// A turn of the wheel is spread over frames, a frame every this long (ms).
/// The timer runs only while a turn is still being given out.
pub(super) const TIMER_SCROLL: usize = 14;
pub(super) const SCROLL_FRAME_MS: u32 = 16;
pub(super) const AREA_AGAIN_MS: u32 = 400;
pub(super) const DAILY_MS: u32 = 30 * 60_000;
/// The idle island while a timer runs.
pub(super) const COUNTDOWN_MS: u32 = 1000;
/// Cursor poll while the island is visible: hover dwell and monitor follow.
pub(super) const POLL_MS: u32 = 100;
/// Faster cursor poll while the closed icon's eyes follow the pointer.
pub(super) const EYE_POLL_MS: u32 = 33;

impl App {
    /// Handles one Win32 timer by id. `None` lets Windows do its own work
    /// for timers the island doesn't know.
    pub(super) fn on_timer(&mut self, id: usize) -> Option<LRESULT> {
        match id {
            TIMER_ACCENT => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd()), TIMER_ACCENT);
                }
                self.follow_windows_accent();
                Some(LRESULT(0))
            }
            TIMER_SCROLL => {
                self.scroll_step();
                Some(LRESULT(0))
            }
            TIMER_AREA => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd()), TIMER_AREA);
                }
                self.follow_work_area();
                None
            }
            TIMER_IDLE => {
                // The next minute (redrawing sets the timer again).
                self.redraw();
                Some(LRESULT(0))
            }
            TIMER_RECHECK => {
                self.recheck_looks = self.recheck_looks.saturating_sub(1);
                if self.recheck_looks == 0 {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd()), TIMER_RECHECK);
                    }
                }
                self.on_foreground();
                Some(LRESULT(0))
            }
            TIMER_SETTLE => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd()), TIMER_SETTLE);
                }
                self.on_foreground();
                Some(LRESULT(0))
            }
            TIMER_DAILY => {
                self.route_to_panels(&AppEvent::DailyWallpaper);
                Some(LRESULT(0))
            }
            TIMER_CLIP => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd()), TIMER_CLIP);
                }
                self.route_to_panels(&AppEvent::ClipboardChanged);
                Some(LRESULT(0))
            }
            TIMER_KEYS => {
                self.update_hotkeys();
                Some(LRESULT(0))
            }
            TIMER_SHOT => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd()), TIMER_SHOT);
                }
                self.take_shot(self.shot_whole);
                Some(LRESULT(0))
            }
            TIMER_COLLAPSE => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd()), TIMER_COLLAPSE);
                }
                self.collapse_pending = false;
                if self.tab_drag.is_none() && self.bar_drag.is_none() && !self.cursor_inside() && !self.panels[self.active].holds_open() {
                    self.collapse();
                }
                Some(LRESULT(0))
            }
            TIMER_POLL => {
                self.on_poll();
                Some(LRESULT(0))
            }
            TIMER_POPUP => {
                self.show_current_popup();
                Some(LRESULT(0))
            }
            TIMER_TICK => {
                if self.size == crate::layout::SizeClass::Expanded {
                    self.redraw();
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_ids_are_unique() {
        let ids = [
            TIMER_COLLAPSE,
            TIMER_POLL,
            TIMER_POPUP,
            TIMER_TICK,
            TIMER_CLIP,
            TIMER_IDLE,
            TIMER_DAILY,
            TIMER_SHOT,
            TIMER_SETTLE,
            TIMER_RECHECK,
            TIMER_KEYS,
            TIMER_AREA,
            TIMER_ACCENT,
            TIMER_SCROLL,
        ];
        let unique: std::collections::BTreeSet<usize> = ids.into_iter().collect();
        assert_eq!(unique.len(), ids.len());
    }
}
