//! Drawing the island's closed states, tabs, hover and scrollbar.

use super::*;

pub(super) const HOVER_ALPHA: u8 = 0x1C;
pub(super) const BAR_WAKE_MS: u64 = 500;
/// How much of what is left of a wheel turn each frame takes.
pub(super) const SCROLL_EASE: f32 = 0.3;
/// Below this much of a notch (of 120) left, the rest goes at once.
pub(super) const SCROLL_REST: f32 = 6.0;
/// The idle island's text (DIP), and the gap between time and day.
pub(super) const IDLE_TEXT: f32 = 12.5;
pub(super) const IDLE_GAP: f32 = 8.0;
/// Room kept at each end of the closed clock.
pub(super) const IDLE_PAD: f32 = 8.0;
/// The clock gets this much smaller at most before the day is left out.
pub(super) const IDLE_MIN_SCALE: f32 = 0.82;
/// Live activity on the closed island: art at the left, bars at the right (DIP).
pub(super) const LIVE_ART: f32 = 22.0;
pub(super) const LIVE_BARS_W: f32 = 19.5;
pub(super) const LIVE_BARS_H: f32 = 14.0;
pub(super) const LIVE_PAD: f32 = 7.0;

/// Whether an event that changed the panels needs the island redrawn. The slim
/// line only shows the music colour, so it redraws just when that changes.
pub(super) fn needs_redraw(size: SizeClass, changed: bool, before: Option<crate::config::Rgba>, after: Option<crate::config::Rgba>) -> bool {
    changed && (size != SizeClass::Slim || before != after)
}

/// What fills the closed island between the cover and the bars while
/// something plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiveMiddle {
    Title,
    Clock,
    Empty,
}

/// The wider island shows the song; the narrow one the time, if chosen (#57).
pub(super) fn live_middle(size: SizeClass, clock: bool) -> LiveMiddle {
    match (size, clock) {
        (SizeClass::Music, _) => LiveMiddle::Title,
        (_, true) => LiveMiddle::Clock,
        (_, false) => LiveMiddle::Empty,
    }
}

/// Between the cover and the moving bars: where the song's title goes.
pub(super) fn live_title_area(full: RectF) -> RectF {
    const GAP: f32 = 9.0;
    let x = full.x + LIVE_PAD + LIVE_ART + GAP;
    let end = full.x + full.w - LIVE_PAD - 4.0 - LIVE_BARS_W - GAP;
    RectF { x, w: (end - x).max(0.0), ..full }
}

/// The song's title over its artist, each cut short with "…".
pub(super) fn draw_live_title(p: &mut Painter, area: RectF, l: &crate::panels::Live, theme: &crate::config::Theme) {
    let mid = area.y + area.h / 2.0;
    let title = TextStyle { size: 12.0, weight: 600, color: theme.text, ..TextStyle::default() };
    if l.artist.is_empty() {
        p.text(&l.title, RectF { y: mid - 8.0, h: 16.0, ..area }, &title);
        return;
    }
    p.text(&l.title, RectF { y: mid - 15.0, h: 15.0, ..area }, &title);
    let artist = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
    p.text(&l.artist, RectF { y: mid, h: 14.0, ..area }, &artist);
}

/// The unread count on the closed island (#73): small, in the accent colour.
pub(super) const STRIP_BADGE_H: f32 = 13.0;
pub(super) const STRIP_BADGE_TEXT: f32 = 8.5;
/// Dark text on the accent, as on the island's accent buttons.
pub(super) const STRIP_BADGE_INK: crate::config::Rgba = crate::config::Rgba(0x10, 0x10, 0x12, 0xFF);

/// A badge whose text is `text_w` wide, from `x`, centred on the line at `mid`.
pub(super) fn strip_badge_rect(x: f32, mid: f32, text_w: f32) -> RectF {
    let w = (text_w + 6.0).max(STRIP_BADGE_H);
    RectF { x, y: mid - STRIP_BADGE_H / 2.0, w, h: STRIP_BADGE_H }
}

pub(super) fn strip_badge_style() -> TextStyle {
    TextStyle { size: STRIP_BADGE_TEXT, weight: 700, color: STRIP_BADGE_INK, align: Align::Center, ..TextStyle::default() }
}

/// How wide an indicator is drawn: `glyph_w` for a glyph, else its badge.
pub(super) fn indicator_width(p: &mut Painter, ind: &crate::panels::StripIndicator, glyph_w: f32) -> f32 {
    match &ind.badge {
        Some(n) => strip_badge_rect(0.0, 0.0, p.text_width(n, &strip_badge_style()).ceil()).w,
        None => glyph_w,
    }
}

/// An indicator in `slot`: its glyph at `size`, or its count as a badge.
pub(super) fn draw_indicator(p: &mut Painter, ind: &crate::panels::StripIndicator, slot: RectF, size: f32, accent: crate::config::Rgba) {
    match &ind.badge {
        Some(n) => {
            let st = strip_badge_style();
            let r = strip_badge_rect(slot.x, slot.y + slot.h / 2.0, p.text_width(n, &st).ceil());
            p.round_rect(r, STRIP_BADGE_H / 2.0, accent);
            p.text(n, r, &st);
        }
        None => p.icon(ind.glyph, slot, size, ind.color),
    }
}

/// The two yellow rectangular eyes of our icon inside `r`, side by side,
/// shifted towards `gaze` (each part in -1..=1) within the tile.
pub(super) fn app_icon_eyes(r: RectF, gaze: (f32, f32)) -> [RectF; 2] {
    let eye_w = r.w * 0.20;
    let eye_h = r.h * 0.42;
    let gap = r.w * 0.13;
    let cx = r.x + r.w / 2.0 + gaze.0.clamp(-1.0, 1.0) * r.w * 0.10;
    let cy = r.y + r.h * 0.52 + gaze.1.clamp(-1.0, 1.0) * r.h * 0.10;
    let x0 = cx - gap / 2.0 - eye_w;
    let y0 = cy - eye_h / 2.0;
    [RectF { x: x0, y: y0, w: eye_w, h: eye_h }, RectF { x: x0 + eye_w + gap, y: y0, w: eye_w, h: eye_h }]
}

/// Our icon, small: grey tile with the two yellow rectangular eyes.
pub(super) fn draw_app_icon(p: &mut Painter, r: RectF, gaze: (f32, f32)) {
    let radius = r.w * 0.24;
    p.round_rect(r, radius, Rgba(0x5A, 0x5F, 0x68, 0xFF));
    p.round_rect_stroke(r, radius, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x24));
    for eye in app_icon_eyes(r, gaze) {
        p.round_rect(eye, eye.w * 0.34, Rgba(0xFF, 0xD1, 0x3B, 0xFF));
    }
}

/// Where the eyes look when the pointer is at `cursor`: a direction from
/// the icon's middle, full strength at `reach` physical px away.
pub(super) fn gaze_to(cursor: (i32, i32), center: (f32, f32), reach: f32) -> (f32, f32) {
    let (dx, dy) = (cursor.0 as f32 - center.0, cursor.1 as f32 - center.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.01 || reach <= 0.0 {
        return (0.0, 0.0);
    }
    let k = (len / reach).min(1.0) / len;
    (dx * k, dy * k)
}

/// One eased step of the eyes towards `want`; settles on it when close.
pub(super) fn ease_gaze(now: (f32, f32), want: (f32, f32)) -> (f32, f32) {
    let next = (now.0 + (want.0 - now.0) * 0.35, now.1 + (want.1 - now.1) * 0.35);
    if (next.0 - want.0).abs() < 0.01 && (next.1 - want.1).abs() < 0.01 { want } else { next }
}

/// The closed island with nothing going on: what `mode` asks for.
pub(super) fn draw_idle(p: &mut Painter, area: RectF, theme: &crate::config::Theme, dot: Option<crate::panels::StripIndicator>, countdown: Option<crate::panels::Countdown>, mode: crate::config::Idle, gaze: (f32, f32)) {
    match mode {
        crate::config::Idle::Icon => draw_idle_icon(p, area, theme, dot, countdown, gaze),
        crate::config::Idle::Clock => draw_idle_clock(p, area, theme, dot, countdown),
        _ => {}
    }
}

/// Just our icon: centred, with the timer's countdown or a dot beside it
/// when there is one.
pub(super) fn draw_idle_icon(p: &mut Painter, area: RectF, theme: &crate::config::Theme, dot: Option<crate::panels::StripIndicator>, countdown: Option<crate::panels::Countdown>, gaze: (f32, f32)) {
    let side = (area.h - 10.0).clamp(14.0, 20.0);
    if let Some(cd) = countdown {
        let st = TextStyle { size: IDLE_TEXT, weight: 600, color: if cd.paused { theme.subtext } else { theme.accent }, ..TextStyle::default() };
        let w = p.text_width(&cd.text, &st).ceil() + 1.0;
        let total = side + 6.0 + w;
        let x = area.x + (area.w - total) / 2.0;
        draw_app_icon(p, RectF { x, y: area.y + (area.h - side) / 2.0, w: side, h: side }, gaze);
        p.text(&cd.text, RectF { x: x + side + 6.0, y: area.y, w, h: area.h }, &st);
        return;
    }
    let mark = match &dot {
        Some(d) => indicator_width(p, d, 12.0) + 4.0,
        None => 0.0,
    };
    let total = side + mark;
    let x = area.x + (area.w - total) / 2.0;
    let icon = RectF { x, y: area.y + (area.h - side) / 2.0, w: side, h: side };
    draw_app_icon(p, icon, gaze);
    if let Some(d) = dot {
        let w = indicator_width(p, &d, 12.0) + 2.0;
        draw_indicator(p, &d, RectF { x: icon.x + side + 4.0, y: area.y, w, h: area.h }, 9.0, theme.accent);
    }
}

/// The clock with the time, the day (or what is left of a running timer),
/// and a dot for unread notifications.
pub(super) fn draw_idle_clock(p: &mut Painter, area: RectF, theme: &crate::config::Theme, dot: Option<crate::panels::StripIndicator>, countdown: Option<crate::panels::Countdown>) {
    let time = clock::clock_text().0;
    let paused = countdown.as_ref().is_some_and(|c| c.paused);
    let soft_color = if countdown.is_some() && !paused { theme.accent } else { theme.subtext };
    let day = countdown.map_or_else(clock::day_text, |c| c.text);
    let bold = TextStyle { size: IDLE_TEXT, weight: 600, color: theme.text, ..TextStyle::default() };
    let soft = TextStyle { size: IDLE_TEXT, color: soft_color, ..TextStyle::default() };
    let mark = match &dot {
        Some(d) => indicator_width(p, d, 12.0) + 2.0,
        None => 0.0,
    };
    let width = |p: &mut Painter, s: &str, st: &TextStyle| p.text_width(s, st).ceil() + 1.0;
    let (tw, dw) = (width(p, &time, &bold), width(p, &day, &soft));
    // Longer words in some languages: smaller, then without the day (#47).
    let (k, show_day) = idle_fit(area.w, tw, dw, mark);
    let (bold, soft) = (TextStyle { size: IDLE_TEXT * k, ..bold }, TextStyle { size: IDLE_TEXT * k, ..soft });
    let tw = width(p, &time, &bold);
    let (gap, dw) = if show_day { (IDLE_GAP * k, width(p, &day, &soft)) } else { (0.0, 0.0) };
    let x = area.x + ((area.w - tw - gap - dw - mark) / 2.0).max(IDLE_PAD);
    p.text(&time, RectF { x, y: area.y, w: tw, h: area.h }, &bold);
    if show_day {
        p.text(&day, RectF { x: x + tw + gap, y: area.y, w: dw, h: area.h }, &soft);
    }
    if let Some(d) = dot {
        draw_indicator(p, &d, RectF { x: x + tw + gap + dw + 2.0, y: area.y, w: mark - 2.0, h: area.h }, 9.0, theme.accent);
    }
}

/// How the closed clock fits in `w`: the text's scale, and whether the day
/// still shows. `tw` and `dw` are the time's and day's widths at full size.
pub(super) fn idle_fit(w: f32, tw: f32, dw: f32, mark: f32) -> (f32, bool) {
    let room = w - 2.0 * IDLE_PAD;
    let all = tw + IDLE_GAP + dw + mark;
    if all <= room {
        return (1.0, true);
    }
    let k = room / all;
    if k >= IDLE_MIN_SCALE {
        return (k, true);
    }
    ((room / (tw + mark)).min(1.0), false)
}

/// The music's colour the island takes (`[music] tint`): closed only, so
/// the open island's text stays easy to read whatever the colour.
/// Whether the island is solid: asked for, and closed (open, it stays glass).
pub(super) fn solid_closed(on: bool, size: SizeClass) -> bool {
    on && size != SizeClass::Expanded
}

/// `theme` with its tint as one solid colour.
pub(super) fn solid_of(theme: crate::config::Theme) -> crate::config::Theme {
    let crate::config::Rgba(r, g, b, _) = theme.tint;
    crate::config::Theme { backdrop: crate::config::Backdrop::Solid, tint: crate::config::Rgba(r, g, b, 0xFF), ..theme }
}

/// The thin line's glow: the music's colour, only when the island is asked
/// to take it (Settings, Music); otherwise it keeps its own colour (#7).
pub(super) fn slim_glow(music: Option<crate::config::Rgba>, on: bool) -> Option<crate::config::Rgba> {
    music.filter(|_| on).map(|c| crate::config::Rgba(c.0, c.1, c.2, 0xCC))
}

pub(super) fn music_colour(live: Option<crate::config::Rgba>, on: bool, size: SizeClass) -> Option<crate::config::Rgba> {
    live.filter(|_| on && size != SizeClass::Expanded)
}

impl App {
    /// Redraws the content surface for the current state.
    pub(super) fn redraw(&mut self) {
        let theme = self.cfg.current.active_theme().clone();
        let gaze = self.gaze;
        let (cw, ch) = island_size_dip(&self.cfg.current.island, self.size);
        // Draw inside the body: a hanging notch's shoulders take the outer columns.
        let sh = crate::layout::shoulder_dip(&self.cfg.current.island, self.size);
        let full = RectF { x: sh, y: 0.0, w: cw - 2.0 * sh, h: ch };
        let size = self.size;
        let active = self.active;
        let marker = self.tab_slide.frame(Self::now_ms());
        let order: Vec<PanelId> = self.panels.iter().map(|p| p.id()).collect();
        let popup_kind = self.popups.current(Self::now_ms()).cloned();
        let live = self.panels.iter().find_map(|p| p.live());
        let glow = slim_glow(live.as_ref().map(|l| l.color), self.cfg.current.music.tint);
        // Without a picture there is no colour of its own to take.
        self.follow_music_colour(live.as_ref().filter(|l| l.art.is_some()).map(|l| l.color));
        let clock_on = self.cfg.current.music.clock;
        let panels = &mut self.panels;
        let mut hits = Vec::new();
        let mut shapes = Vec::new();
        let res = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, self.monitor.scale, |p| {
            match size {
                SizeClass::Expanded => {
                    p.keep_shapes();
                    let area = draw_tabs(p, full, &order, order[active], marker, &mut hits);
                    if matches!(update::status(), Status::Ready(_)) {
                        draw_update(p, full, order.len(), &mut hits);
                    }
                    draw_gear(p, full, &mut hits);
                    panels[active].draw(p, area, &mut hits);
                    shapes = p.take_shapes();
                }
                SizeClass::Slim => {
                    // No room for art here: the line may glow in the music's colour.
                    if let Some(c) = glow {
                        p.round_rect(full, full.h / 2.0, c);
                    }
                }
                SizeClass::Idle => {
                    let dot = panels.iter().find_map(|p| p.strip_indicator());
                    draw_idle(p, full, &theme, dot, panels.iter().find_map(|p| p.countdown()), self.cfg.current.island.idle, gaze);
                }
                SizeClass::Level | SizeClass::Popup if popup_kind.is_some() => {
                    if let Some(k) = &popup_kind {
                        popup::draw(p, full, k);
                    }
                }
                SizeClass::Collapsed | SizeClass::Playing | SizeClass::Music if live.is_some() => {
                    if let Some(l) = &live {
                        let r = RectF { x: full.x + LIVE_PAD, y: (full.h - LIVE_ART) / 2.0, w: LIVE_ART, h: LIVE_ART };
                        match &l.art {
                            Some(bmp) => p.image(bmp, r, 7.0),
                            None => p.icon('\u{E8D6}', r, 13.0, l.color),
                        }
                        match live_middle(size, clock_on) {
                            LiveMiddle::Title => draw_live_title(p, live_title_area(full), l, &theme),
                            LiveMiddle::Clock => {
                                let dot = panels.iter().find_map(|p| p.strip_indicator());
                                draw_idle(p, live_title_area(full), &theme, dot, panels.iter().find_map(|p| p.countdown()), crate::config::Idle::Clock, (0.0, 0.0));
                            }
                            LiveMiddle::Empty => {}
                        }
                    }
                }
                // A popup on its way out has nothing left to show.
                SizeClass::Level | SizeClass::Popup => {}
                SizeClass::Collapsed | SizeClass::Playing | SizeClass::Music => {
                    let indicators: Vec<_> = panels.iter().filter_map(|p| p.strip_indicator()).collect();
                    let widths: Vec<f32> = indicators.iter().map(|i| indicator_width(p, i, 16.0).max(16.0)).collect();
                    let mut x = full.x + full.w - 14.0 - widths.iter().sum::<f32>();
                    for (ind, w) in indicators.iter().zip(widths) {
                        draw_indicator(p, ind, RectF { x, y: 0.0, w, h: full.h }, 11.0, theme.accent);
                        x += w;
                    }
                }
            }
        });
        if let Err(e) = res {
            log::debug(&format!("redraw failed: {e}"));
        }
        let seen = crate::ui::scroll::take();
        self.hits = hits;
        self.hover.set_shapes(shapes);
        // What is under a pointer that stands still may have changed.
        self.apply_hover();
        self.sync_scrollbar(seen, false);
        self.update_tick();
    }

    /// Moves the scrollbar to the tab's thumb. It shows when the tab has been
    /// scrolled (by anything), or the pointer is over the part that scrolls.
    pub(super) fn sync_scrollbar(&mut self, now: Option<crate::ui::scroll::ScrollInfo>, hovered: bool) {
        let before = self.scroll;
        self.scroll = now;
        let thumb = now.and_then(|i| i.thumb());
        let moved = before.zip(now).is_some_and(|(a, b)| a.offset != b.offset || a.view != b.view);
        let near = now.zip(self.hover.pointer()).is_some_and(|(i, (x, y))| i.over(x, y));
        let wake = thumb.is_some() && (moved || hovered || near || self.bar_drag.is_some());
        if thumb == self.bar_shown && !wake {
            return;
        }
        if wake {
            self.bar_woke = Self::now_ms();
        }
        self.bar_shown = thumb;
        let s = self.monitor.scale;
        let px = thumb.map(|t| RectF { x: t.x * s, y: t.y * s, w: t.w * s, h: t.h * s });
        let text = self.cfg.current.active_theme().text;
        let col = crate::config::Rgba(text.0, text.1, text.2, 0x8C);
        if let Err(e) = self.visual.set_scrollbar(px, crate::ui::scroll::THICK / 2.0 * s, col, wake, crate::ui::hover::animations_on()) {
            log::debug(&format!("scrollbar failed: {e}"));
        }
    }

    /// Gives the tab a turn of the wheel a bit at a time, easing out.
    pub(super) fn scroll_step(&mut self) {
        let part = if self.wheel_pending.abs() < SCROLL_REST { self.wheel_pending } else { self.wheel_pending * SCROLL_EASE };
        self.wheel_pending -= part;
        let total = part + self.wheel_carry;
        let n = total.trunc();
        self.wheel_carry = total - n;
        if self.wheel_pending == 0.0 {
            self.wheel_carry = 0.0;
            unsafe {
                let _ = KillTimer(Some(self.hwnd()), TIMER_SCROLL);
            }
        }
        if n != 0.0 && self.size == SizeClass::Expanded && self.panels[self.active].on_wheel(n as i32) {
            self.redraw();
        }
    }

    /// A press on the scrollbar's thumb starts dragging it.
    pub(super) fn grab_bar(&mut self, lparam: LPARAM) -> bool {
        let (x, y) = self.dip_from_lparam(lparam);
        let Some(info) = self.scroll.filter(|i| i.grabs(x, y)) else { return false };
        self.bar_drag = Some(info.along(x, y) - info.thumb_start());
        self.press = None;
        self.touch = None;
        unsafe {
            SetCapture(self.hwnd());
        }
        true
    }

    /// The thumb follows the pointer, and so does the tab.
    pub(super) fn drag_bar(&mut self, x: f32, y: f32) {
        let (Some(info), Some(into)) = (self.scroll, self.bar_drag) else { return };
        self.panels[self.active].set_scroll(info.offset_for(info.along(x, y) - into));
        self.redraw();
    }

    /// Lights what the pointer is over (or puts the light out), from the hit
    /// regions of the last drawing.
    pub(super) fn apply_hover(&mut self) {
        if self.size != SizeClass::Expanded {
            self.hover.set_pointer(None);
        }
        let (cw, ch) = island_size_dip(&self.cfg.current.island, self.size);
        self.hover.set_area(RectF { x: 0.0, y: 0.0, w: cw, h: ch });
        if !self.hover.sync(&self.hits) {
            return;
        }
        let s = self.monitor.scale;
        let text = self.cfg.current.active_theme().text;
        let lit = self.hover.lit().map(|(r, radius)| (RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s }, radius * s));
        let (r, radius) = lit.unzip();
        if let Err(e) = self.visual.set_hover(r, radius.unwrap_or(0.0), crate::config::Rgba(text.0, text.1, text.2, HOVER_ALPHA), crate::ui::hover::animations_on()) {
            log::debug(&format!("hover failed: {e}"));
        }
    }

    /// Whether the closed island shows the time, which then moves on each
    /// minute: when idle, or beside the music (#57).
    pub(super) fn shows_clock(&self) -> bool {
        let live = self.panels.iter().any(|p| p.live().is_some());
        self.size == SizeClass::Idle
            || (matches!(self.size, SizeClass::Collapsed | SizeClass::Playing | SizeClass::Music) && live && live_middle(self.size, self.cfg.current.music.clock) == LiveMiddle::Clock)
    }

    /// Use the panel rate again as soon as the tab marker settles.
    pub(super) fn update_tick(&self) {
        let want = if self.size == SizeClass::Expanded {
            let panel = self.panels[self.active].tick_ms();
            if self.tab_slide.running() { Some(panel.unwrap_or(16).min(16)) } else { panel }
        } else {
            None
        };
        unsafe {
            if let Some(ms) = want {
                SetTimer(Some(self.hwnd()), TIMER_TICK, ms, None);
            } else {
                let _ = KillTimer(Some(self.hwnd()), TIMER_TICK);
            }
            if self.shows_clock() {
                let counting = self.panels.iter().any(|p| p.countdown().is_some_and(|c| !c.paused));
                SetTimer(Some(self.hwnd()), TIMER_IDLE, if counting { COUNTDOWN_MS } else { clock::delay_now() }, None);
            } else {
                let _ = KillTimer(Some(self.hwnd()), TIMER_IDLE);
            }
        }
    }

    /// Equaliser bars on the closed pill while something plays.
    pub(super) fn update_bars(&mut self) {
        let live = self.panels.iter().find_map(|p| p.live());
        let show = matches!(self.size, SizeClass::Collapsed | SizeClass::Playing | SizeClass::Music) && !self.paused && self.presence != Presence::Hidden;
        let place = match (show, live) {
            (true, Some(l)) => {
                let (x, y, h, s) = bars_spot(&self.cfg.current.island, self.size, self.monitor.scale);
                Some((x, y, h, s, l.color))
            }
            _ => None,
        };
        if let Err(e) = self.visual.set_bars(place) {
            log::debug(&format!("bars failed: {e}"));
        }
    }
}

/// Where the equaliser bars sit in the closed island: x, y, height, scale.
pub(super) fn bars_spot(island: &crate::config::IslandCfg, size: SizeClass, scale: f32) -> (f32, f32, f32, f32) {
    let (w, h) = island_size_dip(island, size);
    let sh = crate::layout::shoulder_dip(island, size);
    ((w - sh - LIVE_PAD - 4.0 - LIVE_BARS_W) * scale, (h - LIVE_BARS_H) / 2.0 * scale, LIVE_BARS_H * scale, scale)
}
