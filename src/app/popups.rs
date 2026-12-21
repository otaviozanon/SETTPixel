//! Showing, queueing and closing popups: the queue and its waiting list
//! live on `App`; this module owns how they reach the screen.

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::timers::TIMER_POPUP;
use super::{App, FADE_IN_DELAY_MS, FADE_IN_MS, FADE_OUT_MS};
use crate::layout::SizeClass;
use crate::log;
use crate::popups::{self as popup, PopupKind};
use crate::presence::Presence;
use crate::window::overlay;

/// Windows' volume popup can come a little after ours.
const OSD_AWAY_MS: u64 = 2500;

impl App {
    /// Queues popups panels asked for outside an event (startup, new panel).
    pub(super) fn take_panel_popups(&mut self) {
        let popups: Vec<PopupKind> = self.panels.iter_mut().flat_map(|p| p.take_popups()).collect();
        for k in popups {
            self.push_popup(k);
        }
    }

    /// Queues a popup and shows it unless the island is open, hidden or paused.
    pub(super) fn push_popup(&mut self, k: PopupKind) {
        if self.paused || self.presence == Presence::Hidden || self.size == SizeClass::Expanded {
            if k.can_wait() {
                self.waiting.push(k);
            }
            return;
        }
        let dur = self.cfg.current.popups.duration_ms as u64;
        if k.doubles_windows() {
            popup::osd::keep_away(dur.max(OSD_AWAY_MS));
        }
        self.popups.push(k, Self::now_ms(), dur);
        self.show_current_popup();
    }

    /// The island can be seen again, closed: what has waited for that.
    pub(super) fn show_waiting(&mut self) {
        for k in std::mem::take(&mut self.waiting) {
            self.push_popup(k);
        }
    }

    /// Reminders behind the one showing come once the island is closed again.
    pub(super) fn hold_popups_for_open(&mut self) {
        self.waiting.extend(self.popups.clear());
        unsafe {
            let _ = KillTimer(Some(self.hwnd()), TIMER_POPUP);
        }
    }

    /// Shows the current popup (growing into popup size if needed) or, when
    /// none is left, returns to the closed island (or opens it if hovered).
    pub(super) fn show_current_popup(&mut self) {
        let now = Self::now_ms();
        let current = self.popups.current(now);
        let showing = current.map(PopupKind::size);
        if self.size != SizeClass::Expanded {
            overlay::set_click_through(self.hwnd(), true);
        }
        let Some(size) = showing else {
            unsafe {
                let _ = KillTimer(Some(self.hwnd()), TIMER_POPUP);
            }
            if self.size.is_popup() {
                if self.cursor_inside() {
                    self.expand();
                } else {
                    self.close_popup();
                }
            }
            return;
        };
        if self.size != size {
            let _ = self.visual.set_content_opacity(0.0);
            let _ = self.visual.set_bars(None);
            // A shrink (from the music's wider island) would show the popup at
            // its old place, on the left, until the shape settled.
            self.visual.snap_content_next_shape();
            if let Err(e) = self.place(size, true) {
                log::debug(&format!("popup place failed: {e}"));
                return;
            }
            self.redraw();
            let _ = self.visual.fade_content(1.0, FADE_IN_MS, FADE_IN_DELAY_MS);
        } else {
            self.redraw();
        }
        if let Some(deadline) = self.popups.deadline() {
            let wait = deadline.saturating_sub(now).max(1) as u32;
            unsafe {
                SetTimer(Some(self.hwnd()), TIMER_POPUP, wait, None);
            }
        }
    }

    /// Back to the closed island from a popup.
    pub(super) fn close_popup(&mut self) {
        let _ = self.visual.fade_content(0.0, FADE_OUT_MS, 0);
        if let Err(e) = self.place(self.rest_size(), true) {
            log::debug(&format!("popup close failed: {e}"));
        }
    }
}
