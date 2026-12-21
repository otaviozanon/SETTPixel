//! Presence, pointer polling, eyes and the foreground window watch.

use super::*;
use super::view::{ease_gaze, gaze_to};

/// Beyond this far from the icon's middle (DIP), the eyes look that way fully.
pub(super) const EYE_REACH_DIP: f32 = 90.0;

impl App {
    pub(super) fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.collapse();
        }
        self.apply_visibility();
        self.refresh_rest();
    }

    /// Shows/hides the window for pause and fullscreen, and runs the poll only
    /// while the island is visible.
    pub(super) fn apply_visibility(&mut self) {
        let show = !self.paused && self.presence != Presence::Hidden;
        self.update_volume_keys();
        let _ = self.visual.set_visible(show);
        unsafe {
            let _ = ShowWindow(self.hwnd(), if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        let follow = self.cfg.current.general.follow == FollowMode::Follow;
        self.set_polling(polls(show, self.paused, self.presence, follow, self.monitor_count));
        for p in self.panels.iter_mut() {
            p.on_visibility(show);
        }
    }

    pub(super) fn set_polling(&mut self, on: bool) {
        if on == self.polling {
            return;
        }
        self.polling = on;
        self.poll_ms = self.eye_poll_ms();
        unsafe {
            if on {
                SetTimer(Some(self.hwnd()), TIMER_POLL, self.poll_ms, None);
            } else {
                let _ = KillTimer(Some(self.hwnd()), TIMER_POLL);
            }
        }
    }

    /// Whether the closed island is our idle icon, whose eyes follow the pointer.
    pub(super) fn tracks_eyes(&self) -> bool {
        self.presence == Presence::Normal
            && self.size == SizeClass::Idle
            && self.cfg.current.island.idle == crate::config::Idle::Icon
            && !self.is_live()
    }

    pub(super) fn eye_poll_ms(&self) -> u32 {
        if self.tracks_eyes() { EYE_POLL_MS } else { POLL_MS }
    }

    /// Turns the icon's eyes towards the pointer, one eased step at a time,
    /// and redraws only while they are still moving there.
    pub(super) fn update_eyes(&mut self, pt: (i32, i32)) {
        if !self.tracks_eyes() {
            self.gaze = (0.0, 0.0);
            return;
        }
        let center = (
            (self.target_rect.left + self.target_rect.right) as f32 / 2.0,
            (self.target_rect.top + self.target_rect.bottom) as f32 / 2.0,
        );
        let want = gaze_to(pt, center, EYE_REACH_DIP * self.monitor.scale);
        let next = ease_gaze(self.gaze, want);
        if (next.0 - self.gaze.0).abs() > 0.002 || (next.1 - self.gaze.1).abs() > 0.002 {
            self.gaze = next;
            self.redraw();
        }
    }

    pub(super) fn refresh_monitor(&mut self) {
        self.monitor_count = monitors::enumerate().len();
        if let Some(m) = choose_monitor(&self.cfg.current) {
            self.monitor = m;
        }
        if let Err(e) = self.resize_content().and_then(|_| self.place(self.size, false)) {
            log::debug(&format!("place failed: {e}"));
        }
        self.redraw();
        self.update_bars();
    }

    /// Dragged files go to the tabs there are.
    pub(super) fn tell_tabs(&self) {
        let has = |id| self.panels.iter().any(|p| p.id() == id);
        crate::shelf::drop::set_tabs(has(PanelId::Shelf), has(PanelId::Tools));
    }

    /// Foreground hooks run only when something depends on them.
    pub(super) fn update_foreground_watch(&self) {
        let i = &self.cfg.current.island;
        if i.hide_in_fullscreen || i.dodge != Dodge::Off {
            foreground::start(self.hwnd());
        } else {
            foreground::stop();
        }
    }

    pub(super) fn compute_presence(&self) -> Presence {
        let cfg = &self.cfg.current.island;
        let screen = self.monitor.rect;
        let (fullscreen, maximized) = foreground::screen_state(&foreground::app_windows(screen), screen);
        presence(fullscreen, maximized, cfg)
    }

    pub(super) fn on_foreground(&mut self) {
        let new = self.compute_presence();
        if new == self.presence {
            return;
        }
        let was_hidden = self.presence == Presence::Hidden;
        self.presence = new;
        if new == Presence::Hidden {
            self.collapse();
        } else if self.size != SizeClass::Expanded {
            let _ = self.visual.fade_content(0.0, FADE_OUT_MS, 0);
            // Coming back from hidden: jump, don't animate from a stale shape.
            if let Err(e) = self.place(self.rest_size(), !was_hidden) {
                log::debug(&format!("presence place failed: {e}"));
            }
            if was_hidden {
                self.redraw();
                let _ = self.visual.set_content_opacity(1.0);
            }
        }
        let _ = self.visual.set_bars(None);
        self.apply_visibility();
    }

    /// Cursor poll: hover dwell opens the island; follows the cursor across
    /// monitors while closed; collapses if the cursor left without a leave event.
    pub(super) fn on_poll(&mut self) {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return;
        }
        let want_ms = self.eye_poll_ms();
        if self.polling && want_ms != self.poll_ms {
            self.poll_ms = want_ms;
            unsafe {
                SetTimer(Some(self.hwnd()), TIMER_POLL, want_ms, None);
            }
        }
        if self.presence != Presence::Hidden {
            self.update_eyes((pt.x, pt.y));
        }
        if self.presence == Presence::Hidden {
            // Hidden for a fullscreen app: only follow the cursor to a screen without one.
            self.follow_cursor();
            return;
        }
        if self.dragging.is_some() || self.bar_drag.is_some() || self.tab_drag.is_some() || self.pressed_in || self.picker.is_some() {
            return;
        }
        let inside = self.hot_zone().contains(pt.x, pt.y);
        let now = unsafe { GetTickCount64() };
        let delay = self.cfg.current.island.hover_delay_ms;
        if self.size == SizeClass::Expanded {
            self.dwell.update(inside, now, delay);
            if inside {
                self.held_until = None;
            }
            if !inside && !self.collapse_pending && !held_open(self.held_until, now) && !self.panels[self.active].holds_open() {
                self.schedule_collapse();
            }
            return;
        }
        if self.dwell.update(inside, now, delay) {
            self.pick_first_tab();
            self.expand();
            return;
        }
        if !self.waiting.is_empty() {
            self.show_waiting();
        }
        if !inside {
            self.follow_cursor();
        }
    }

    /// Moves the island to the cursor's monitor when it follows the cursor.
    pub(super) fn follow_cursor(&mut self) {
        let follow = self.cfg.current.general.follow == FollowMode::Follow;
        if follow && self.monitor_count > 1 {
            if let Some(m) = monitors::cursor_monitor() {
                if m.id != self.monitor.id {
                    self.refresh_monitor();
                    self.on_foreground();
                }
            }
        }
    }

    pub(super) fn schedule_collapse(&mut self) {
        self.collapse_pending = true;
        let delay = self.cfg.current.island.collapse_delay_ms;
        unsafe {
            SetTimer(Some(self.hwnd()), TIMER_COLLAPSE, delay, None);
        }
    }

    pub(super) fn track_leave(&mut self) {
        if self.tracking_leave {
            return;
        }
        let mut tme = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd(),
            dwHoverTime: 0,
        };
        self.tracking_leave = unsafe { TrackMouseEvent(&mut tme).is_ok() };
    }
}
