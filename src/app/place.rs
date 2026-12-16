//! Where the island's window sits, how big it is and when it comes to the front.

use super::*;

/// Room between a bar along the top and the island below it (DIP): more
/// than a dock grows under the pointer.
pub(super) const BAR_CLEAR_DIP: f32 = 6.0;
/// How far below such a bar the closed island catches the pointer (DIP).
pub(super) const BAR_CATCH_DIP: f32 = 30.0;

/// Corner radius (px), whether the top is flush with the screen edge, and
/// shoulder width (px) for a state.
pub(super) fn shape_of(island: &crate::config::IslandCfg, size: SizeClass, scale: f32) -> (f32, bool, f32) {
    let hang = island.shape == crate::config::Shape::Hanging || size == SizeClass::Slim;
    (corner_radius(island, size, scale), hang, crate::layout::shoulder_dip(island, size) * scale)
}

/// Whether the island brings its window in front of other topmost windows
/// at `size`: open or with a popup, a top bar shown since (a dock sliding
/// out, Windows' taskbar) would cover it, but never over a game (#37).
pub(super) fn comes_to_front(size: SizeClass, game_holds_screen: bool) -> bool {
    !game_holds_screen && (size == SizeClass::Expanded || size.is_popup())
}

impl App {
    /// Whether something (music) is going on.
    pub(super) fn is_live(&self) -> bool {
        self.panels.iter().any(|p| p.live().is_some())
    }

    /// The size the island takes while closed.
    pub(super) fn rest_size(&self) -> SizeClass {
        let island = &self.cfg.current.island;
        rest_size(self.presence, self.is_live(), island.idle, island.music_line, island.music_title)
    }

    /// Whether music started or ended while closed, for another size, or to
    /// be seen or not at the same one.
    pub(super) fn rest_changed(&self) -> bool {
        let closed = self.size != SizeClass::Expanded && !self.size.is_popup();
        let rest = self.rest_size();
        let seen = !unseen(rest, self.is_live(), self.cfg.current.island.idle);
        closed && !self.paused && self.presence != Presence::Hidden && (self.size != rest || self.visual.is_seen() != seen)
    }

    /// The closed island takes its new size.
    pub(super) fn refresh_rest(&mut self) {
        if !self.rest_changed() {
            return;
        }
        let _ = self.visual.fade_content(0.0, FADE_OUT_MS, 0);
        let _ = self.visual.set_bars(None);
        if let Err(e) = self.place(self.rest_size(), true) {
            log::debug(&format!("rest size failed: {e}"));
        }
    }

    /// The content surface is always expanded-size; the island clip reveals part of it.
    pub(super) fn resize_content(&mut self) -> Result<()> {
        let (w, h) = island_size_dip(&self.cfg.current.island, SizeClass::Expanded);
        let s = self.monitor.scale;
        self.visual.resize_content(&self.dev, (w * s).ceil(), (h * s).ceil())
    }

    /// Moves/resizes the island to `size` on the current monitor.
    ///
    /// The window stays where it is (`frame_rect`, room for every size) and
    /// the island springs to its new size and place inside it. The window
    /// moves only for another monitor or island settings.
    pub fn place(&mut self, size: SizeClass, animate: bool) -> Result<()> {
        let island = &self.cfg.current.island;
        let scale = self.monitor.scale;
        let area = self.island_area();
        let target = island_rect(area, scale, island, size);
        let (radius, hang, shoulder) = shape_of(island, size, scale);
        let seen = !unseen(size, self.is_live(), island.idle);
        let tsize = Vector2 { x: target.width() as f32, y: target.height() as f32 };
        let frame = frame_rect(area, scale, island);
        let moved = self.window_rect != frame;
        if moved {
            self.move_window(frame)?;
        } else if comes_to_front(size, crate::monitors::game_holds_screen()) {
            self.come_to_front();
        }
        let offset = Vector2 { x: (target.left - frame.left) as f32, y: (target.top - frame.top) as f32 };
        self.visual.set_shape(tsize, offset, radius, hang, shoulder, animate && !moved)?;
        self.visual.set_seen(seen, animate && !moved)?;
        self.size = size;
        self.target_rect = target;
        self.area = area;
        self.keep_room();
        self.update_volume_keys();
        Ok(())
    }

    /// The screen less any bar along its top (#18).
    pub(super) fn island_area(&self) -> RectI {
        let screen = self.monitor.rect;
        let clear = (BAR_CLEAR_DIP * self.monitor.scale).round() as i32;
        crate::layout::island_space(screen, crate::monitors::work_area(screen), clear, self.cfg.current.island.reserve)
    }

    /// Has Windows keep the strip above the closed island free, or stop (#28).
    pub(super) fn keep_room(&mut self) {
        let island = &self.cfg.current.island;
        let want = island.reserve.then(|| crate::layout::reserved_strip(self.monitor.rect, self.monitor.scale, island));
        self.reserved = crate::appbar::apply(self.hwnd(), self.reserved, want);
        if want.is_some() && self.reserved.is_none() {
            log::debug("island: Windows wouldn't keep room for it");
        }
    }

    /// A bar came, went or moved: the island goes below it, or back up.
    pub(super) fn follow_work_area(&mut self) {
        let frame = frame_rect(self.island_area(), self.monitor.scale, &self.cfg.current.island);
        if frame != self.window_rect
            && let Err(e) = self.place(self.size, false)
        {
            log::debug(&format!("place after work area change failed: {e}"));
        }
    }

    /// In front of other topmost windows, where it is.
    pub(super) fn come_to_front(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd(), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub(super) fn move_window(&mut self, r: RectI) -> Result<()> {
        unsafe {
            SetWindowPos(self.hwnd(), Some(HWND_TOPMOST), r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE)?;
        }
        self.window_rect = r;
        Ok(())
    }

    /// A shape animation finished: fade the closed island's content back in.
    pub(super) fn finish_shrink(&mut self) {
        if let Err(e) = self.visual.settle_content() {
            log::debug(&format!("content settle failed: {e}"));
        }
        if self.size != SizeClass::Expanded {
            self.redraw();
            let _ = self.visual.fade_content(1.0, FADE_IN_MS, 0);
        }
        self.update_bars();
    }

    /// Where the island's top-left is in the window (pixels): the window has
    /// room for every size.
    pub(super) fn island_origin(&self) -> (i32, i32) {
        (self.target_rect.left - self.window_rect.left, self.target_rect.top - self.window_rect.top)
    }

    /// The area that counts as "on the island" right now.
    pub(super) fn hot_zone(&self) -> RectI {
        if self.size == SizeClass::Expanded {
            hover_zone(self.target_rect, self.area.top)
        } else {
            let px = |d: f32| (d * self.monitor.scale).round() as i32;
            catch_zone(self.target_rect, self.area.top, self.monitor.rect.top, px(BAR_CLEAR_DIP), px(BAR_CATCH_DIP))
        }
    }

    pub(super) fn cursor_inside(&self) -> bool {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt).is_ok() && self.hot_zone().contains(pt.x, pt.y) }
    }
}
