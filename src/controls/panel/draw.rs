//! Drawing the Quick Controls cards, tiles and detail pages.

use super::*;
use super::detail::*;

/// An on/off switch like Windows' (accent pill with a dark knob when on).
pub(super) fn draw_switch(p: &mut Painter, r: RectF, on: bool) {
    let theme = p.theme.clone();
    let knob_r = r.h / 2.0 - 4.0;
    if on {
        p.round_rect(r, r.h / 2.0, theme.accent);
        p.circle(r.x + r.w - r.h / 2.0, r.y + r.h / 2.0, knob_r, ON_ICON);
    } else {
        p.round_rect(r, r.h / 2.0, fade(theme.text, 0x30));
        p.circle(r.x + r.h / 2.0, r.y + r.h / 2.0, knob_r, theme.text);
    }
}

pub(super) fn draw_row(p: &mut Painter, r: RectF, row: &DetailRow, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let bg = if row.selected { fade(theme.text, 0x18) } else { fade(theme.text, 0x0C) };
    p.round_rect(r, 10.0, bg);
    if row.selected {
        p.round_rect(RectF { x: r.x + 2.0, y: r.y + 8.0, w: 3.0, h: r.h - 16.0 }, 1.5, theme.accent);
    }
    p.icon(row.glyph, RectF { x: r.x + 8.0, w: 30.0, ..r }, 14.0, theme.text);
    let right_w = match row.control {
        RowControl::None => 0.0,
        RowControl::Switch(_) => 52.0,
        RowControl::Button(label) => button_w(p, label, r) + 8.0,
    };
    let text_x = r.x + 44.0;
    let text_w = r.w - 44.0 - right_w - 8.0;
    let title = TextStyle { size: 12.5, weight: if row.selected { 700 } else { 600 }, color: theme.text, ..TextStyle::default() };
    match &row.sub {
        Some(sub) => {
            p.text(&row.title, RectF { x: text_x, y: r.y + 4.0, w: text_w, h: 18.0 }, &title);
            let st = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
            p.text(sub, RectF { x: text_x, y: r.y + 21.0, w: text_w, h: 16.0 }, &st);
        }
        None => p.text(&row.title, RectF { x: text_x, w: text_w, ..r }, &title),
    }
    if row.selected && row.control == RowControl::None {
        p.icon(GLYPH_CHECK, RectF { x: r.x + r.w - 30.0, w: 24.0, ..r }, 11.0, theme.accent);
    }
    let Some(action) = &row.action else { return };
    let hit = match row.control {
        RowControl::None => r,
        RowControl::Switch(on) => {
            let sw = RectF { x: r.x + r.w - 50.0, y: r.y + r.h / 2.0 - 10.0, w: 40.0, h: 20.0 };
            draw_switch(p, sw, on);
            r
        }
        RowControl::Button(label) => {
            let w = button_w(p, label, r);
            let b = RectF { x: r.x + r.w - w - 8.0, y: r.y + r.h / 2.0 - 13.0, w, h: 26.0 };
            p.round_rect(b, 8.0, fade(theme.text, 0x1C));
            let bt = button_style(theme.text);
            p.text(label, b, &bt);
            b
        }
    };
    hits.push(HitRegion { rect: hit, action: Action::Ctl(action.clone()), drag: false });
}

pub(super) fn card(p: &mut Painter, r: RectF) {
    let c = p.theme.text;
    p.round_rect(r, CARD_RADIUS, fade(c, 0x12));
}

/// "Volume ............ 40%" beside a card's round icon.
pub(super) fn button_style(c: Rgba) -> TextStyle {
    TextStyle { size: 11.5, weight: 600, color: c, align: Align::Center, ..TextStyle::default() }
}

/// A row's button: wide enough for its word, at least 88.
pub(super) fn button_w(p: &Painter, label: &str, r: RectF) -> f32 {
    (p.text_width(label, &button_style(p.theme.text)).ceil() + 24.0).clamp(88.0, (r.w * 0.4).max(88.0))
}

/// Where the brightness card's screen chip goes: at the right of its
/// heading, level with the icon.
pub(super) fn screen_chip(card: RectF, icon: RectF) -> RectF {
    RectF { x: card.x + card.w - CARD_PAD - SCREEN_CHIP_W, y: icon.y + (icon.h - SCREEN_CHIP_H) / 2.0, w: SCREEN_CHIP_W, h: SCREEN_CHIP_H }
}

/// "Built-in screen", "Screen 1", "Screen 2"...
pub(super) fn screen_name(s: crate::controls::display::Screen) -> String {
    use crate::controls::display::Screen;
    match s {
        Screen::BuiltIn => tr("Built-in screen").into(),
        Screen::External(i) => trf("Screen {}", &[&(i + 1)]),
    }
}

/// The volume card as tall as what is on it, brightness under it with the
/// rest (#36: its slider ran into its bottom edge).
/// Where a page's six tiles go in `r`: three across, two down, centred top
/// to bottom, each a button with its label under it.
pub(super) fn tile_cells(r: RectF) -> Vec<RectF> {
    let gw = r.w - DOTS_W;
    let w = (gw - 2.0 * GAP) / 3.0;
    let btn = ((r.h - TILE_ROW_GAP) / 2.0 - LABEL_H).min(TILE_BTN_MAX_H);
    let h = btn + LABEL_H;
    let top = r.y + (r.h - 2.0 * h - TILE_ROW_GAP) / 2.0;
    (0..TILES_PER_PAGE)
        .map(|i| RectF { x: r.x + (i % 3) as f32 * (w + GAP), y: top + (i / 3) as f32 * (h + TILE_ROW_GAP), w, h })
        .collect()
}

pub(super) fn left_cards(left: RectF) -> (RectF, RectF) {
    let vol_h = VOLUME_CARD_H.min((left.h * 0.6).floor());
    (RectF { h: vol_h, ..left }, RectF { y: left.y + vol_h + GAP, h: left.h - vol_h - GAP, ..left })
}

pub(super) fn heading(p: &mut Painter, card: RectF, icon: RectF, label: &str, value: Option<&str>) {
    let theme = p.theme.clone();
    let row = RectF { x: icon.x + icon.w + 8.0, w: card.x + card.w - icon.x - icon.w - 22.0, ..icon };
    let t = TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() };
    p.text(label, row, &t);
    if let Some(v) = value {
        let s = TextStyle { size: 12.0, color: theme.subtext, align: Align::Right, mono: true, ..TextStyle::default() };
        p.text(v, row, &s);
    }
}

pub(super) fn draw_slider(p: &mut Painter, bar: RectF, value: f32, live: bool, which: Slider, enabled: bool, hits: &mut Vec<HitRegion>) {
    let c = if live { p.theme.accent } else { p.theme.subtext };
    p.slider(bar, value, c);
    if enabled {
        // A taller grab area than the bar; x and width must match the bar.
        let grab = RectF { y: bar.y - 6.0, h: bar.h + 12.0, ..bar };
        hits.push(HitRegion { rect: grab, action: Action::Ctl(CtlAction::Slider(which)), drag: true });
    }
}

/// A Windows-style tile: a rounded button (split for Wi-Fi and Bluetooth)
/// with its label underneath.
pub(super) fn draw_tile(p: &mut Painter, cell: RectF, t: &TileSpec, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let btn = RectF { h: cell.h - LABEL_H, ..cell };
    let (bg, fg) = match t.state {
        TileState::On => (theme.accent, ON_ICON),
        TileState::Off => (fade(theme.text, 0x16), theme.text),
        TileState::Missing => (fade(theme.text, 0x08), fade(theme.subtext, 0x70)),
    };
    p.round_rect(btn, TILE_RADIUS, bg);
    let live = t.state != TileState::Missing;
    match t.kind {
        TileKind::Split => {
            let split_x = btn.x + (btn.w * 0.58).round();
            let left = RectF { w: split_x - btn.x, ..btn };
            let right = RectF { x: split_x, w: btn.x + btn.w - split_x, ..btn };
            p.icon(t.glyph, left, 14.0, fg);
            p.round_rect(RectF { x: split_x, y: btn.y + 8.0, w: 1.0, h: btn.h - 16.0 }, 0.5, fade(fg, 0x40));
            p.icon(GLYPH_CHEVRON, right, 11.0, fg);
            if live {
                hits.push(HitRegion { rect: left, action: Action::Ctl(CtlAction::Toggle(t.id)), drag: false });
                hits.push(HitRegion { rect: right, action: Action::Ctl(CtlAction::More(t.id)), drag: false });
            }
        }
        TileKind::Open(chevron) => {
            if chevron {
                p.icon(t.glyph, RectF { x: btn.x - 9.0, ..btn }, 14.0, fg);
                p.icon(GLYPH_CHEVRON, RectF { x: btn.x + 13.0, ..btn }, 10.0, fg);
            } else {
                p.icon(t.glyph, btn, 14.0, fg);
            }
            hits.push(HitRegion { rect: btn, action: Action::Ctl(CtlAction::More(t.id)), drag: false });
        }
        TileKind::Switch => {
            p.icon(t.glyph, btn, 14.0, fg);
            if live {
                hits.push(HitRegion { rect: btn, action: Action::Ctl(CtlAction::Toggle(t.id)), drag: false });
            }
        }
    }
    let label = TextStyle {
        size: 11.5,
        color: if live { theme.text } else { fade(theme.subtext, 0x90) },
        align: Align::Center,
        ..TextStyle::default()
    };
    p.text(&t.label, RectF { y: btn.y + btn.h + 2.0, h: LABEL_H - 2.0, ..cell }, &label);
}

impl ControlsPanel {
    pub(super) fn draw_volume(&self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        card(p, r);
        let (level, muted) = st.volume.unwrap_or((0.0, false));
        let has = st.volume.is_some();
        let btn = RectF { x: r.x + CARD_PAD, y: r.y + CARD_PAD, w: CARD_ICON, h: CARD_ICON };
        let (bg, fg) = if muted { (fade(DANGER, 0x38), DANGER) } else { (fade(theme.text, 0x18), theme.text) };
        p.round_rect(btn, CARD_ICON / 2.0, bg);
        p.icon(volume_glyph(level, muted), btn, CARD_GLYPH, fg);
        if has {
            hits.push(HitRegion { rect: btn, action: Action::Ctl(CtlAction::SpeakerMute), drag: false });
        }
        heading(p, r, btn, tr("Volume"), has.then(|| percent(level)).as_deref());
        let bar = RectF { x: r.x + 14.0, y: btn.y + btn.h + ROW_GAP, w: r.w - 28.0, h: BAR_H };
        draw_slider(p, bar, level, has && !muted, Slider::Volume, has, hits);
        let chip = RectF { x: r.x + CARD_PAD, y: bar.y + bar.h + ROW_GAP, w: r.w - 2.0 * CARD_PAD - APPS_BTN - 6.0, h: CHIP_H };
        if chip.y + chip.h > r.y + r.h {
            return;
        }
        let apps = RectF { x: chip.x + chip.w + 6.0, w: APPS_BTN, ..chip };
        p.round_rect(apps, 12.0, fade(theme.text, 0x10));
        p.icon(GLYPH_APPS, apps, 11.0, theme.subtext);
        hits.push(HitRegion { rect: apps, action: Action::Ctl(CtlAction::ShowApps), drag: false });
        let name = st.outputs.iter().find(|o| o.default).map_or(tr("No output device"), |o| o.name.as_str());
        p.round_rect(chip, 12.0, fade(theme.text, 0x10));
        p.icon(GLYPH_SPEAKERS, RectF { w: 26.0, ..chip }, 11.0, theme.subtext);
        let t = TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() };
        p.text(name, RectF { x: chip.x + 26.0, w: chip.w - 50.0, ..chip }, &t);
        if st.outputs.len() > 1 {
            p.icon(GLYPH_CHEVRON, RectF { x: chip.x + chip.w - 24.0, w: 20.0, ..chip }, 9.0, theme.subtext);
            hits.push(HitRegion { rect: chip, action: Action::Ctl(CtlAction::ShowOutputs), drag: false });
        }
    }

    pub(super) fn draw_brightness(&self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        card(p, r);
        let has = st.brightness.is_some();
        let level = st.brightness.unwrap_or(0.0);
        // Halfway down the card, never above its padding.
        let top = r.y + ((r.h - BRIGHTNESS_BODY_H) / 2.0).max(CARD_PAD).floor();
        let ico = RectF { x: r.x + CARD_PAD, y: top, w: CARD_ICON, h: CARD_ICON };
        p.round_rect(ico, CARD_ICON / 2.0, fade(theme.text, 0x18));
        p.icon(GLYPH_SUN, ico, CARD_GLYPH, if has { theme.text } else { theme.subtext });
        // With more than one screen, a chip in the percentage's place names
        // the one the slider changes; a click goes on to the next (#36).
        match st.screen.filter(|_| st.screens > 1) {
            Some(screen) => {
                heading(p, r, ico, tr("Brightness"), None);
                let chip = screen_chip(r, ico);
                p.round_rect(chip, SCREEN_CHIP_H / 2.0, fade(theme.text, 0x10));
                let t = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
                p.text(&screen_name(screen), RectF { x: chip.x + 9.0, w: chip.w - 30.0, ..chip }, &t);
                p.icon(GLYPH_SWITCH, RectF { x: chip.x + chip.w - 22.0, w: 16.0, ..chip }, 10.0, theme.subtext);
                hits.push(HitRegion { rect: chip, action: Action::Ctl(CtlAction::SwitchScreen), drag: false });
            }
            None => heading(p, r, ico, tr("Brightness"), has.then(|| percent(level)).as_deref()),
        }
        let bar = RectF { x: r.x + 14.0, y: ico.y + ico.h + ROW_GAP, w: r.w - 28.0, h: BAR_H };
        if has {
            draw_slider(p, bar, level, true, Slider::Brightness, true, hits);
        } else {
            let t = TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() };
            p.text(tr("Not adjustable on this screen"), bar, &t);
        }
    }

    pub(super) fn draw_outputs(&self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        card(p, r);
        let head = RectF { x: r.x + 8.0, y: r.y + 6.0, w: r.w - 16.0, h: 26.0 };
        p.icon(GLYPH_BACK, RectF { w: 24.0, ..head }, 11.0, theme.text);
        let t = TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(tr("Sound output"), RectF { x: head.x + 28.0, w: head.w - 28.0, ..head }, &t);
        hits.push(HitRegion { rect: head, action: Action::Ctl(CtlAction::ShowOutputs), drag: false });
        let mut y = head.y + head.h + 4.0;
        for (i, o) in st.outputs.iter().enumerate() {
            if y + ROW_H > r.y + r.h - 4.0 {
                break;
            }
            let row = RectF { x: r.x + 6.0, y, w: r.w - 12.0, h: ROW_H };
            if o.default {
                p.round_rect(row, 10.0, fade(theme.accent, 0x30));
            }
            let s = TextStyle { size: 12.0, weight: if o.default { 600 } else { 400 }, color: theme.text, ..TextStyle::default() };
            p.text(&o.name, RectF { x: row.x + 10.0, w: row.w - 40.0, ..row }, &s);
            if o.default {
                p.icon(GLYPH_CHECK, RectF { x: row.x + row.w - 28.0, w: 24.0, ..row }, 11.0, theme.accent);
            }
            hits.push(HitRegion { rect: row, action: Action::Ctl(CtlAction::PickOutput(i)), drag: false });
            y += ROW_H + 2.0;
        }
    }

    /// Each app playing sound, with its own level (in place of the cards).
    pub(super) fn draw_apps(&mut self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        card(p, r);
        let head = RectF { x: r.x + 8.0, y: r.y + 6.0, w: r.w - 16.0, h: 26.0 };
        p.icon(GLYPH_BACK, RectF { w: 24.0, ..head }, 11.0, theme.text);
        let t = TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(tr("Volume per app"), RectF { x: head.x + 28.0, w: head.w - 28.0, ..head }, &t);
        hits.push(HitRegion { rect: head, action: Action::Ctl(CtlAction::ShowApps), drag: false });
        let body = RectF { x: r.x + 14.0, y: head.y + head.h + 4.0, w: r.w - 28.0, h: r.h - head.h - 14.0 };
        self.apps_list = body;
        if st.apps.is_empty() {
            self.apps_scroll = 0.0;
            let t = TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() };
            return p.text(tr("No app is playing sound"), RectF { h: ROW_H, ..body }, &t);
        }
        let total = st.apps.len() as f32 * APP_ROW_H;
        self.apps_scroll = self.apps_scroll.clamp(0.0, (total - body.h).max(0.0));
        crate::ui::scroll::report(body, self.apps_scroll, total, false);
        // Leave room at the right for the scrollbar and the slider knob.
        let w = body.w - 18.0;
        let name = TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() };
        let pct = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, mono: true, ..TextStyle::default() };
        let first_hit = hits.len();
        p.push_clip(body);
        let mut y = body.y - self.apps_scroll;
        for (i, a) in st.apps.iter().enumerate() {
            if y + APP_ROW_H > body.y && y < body.y + body.h {
                p.text(&a.name, RectF { x: body.x, y, w: w - 38.0, h: 16.0 }, &name);
                p.text(&percent(a.level), RectF { x: body.x + w - 38.0, y, w: 38.0, h: 16.0 }, &pct);
                let bar = RectF { x: body.x, y: y + 17.0, w, h: 16.0 };
                draw_slider(p, bar, a.level, !a.muted, Slider::App(i), true, hits);
            }
            y += APP_ROW_H;
        }
        p.pop_clip();
        // Rows scrolled out of view must not take clicks.
        let tail: Vec<HitRegion> = hits.split_off(first_hit);
        hits.extend(tail.into_iter().filter(|h| h.rect.y + h.rect.h > body.y && h.rect.y < body.y + body.h));
    }

    pub(super) fn draw_footer(&self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let mut x = r.x + 4.0;
        if let Some((pct, charging)) = st.battery {
            p.icon(battery_glyph(pct, charging), RectF { x, w: 22.0, ..r }, 13.0, battery_color(charging, &theme));
            let t = TextStyle { size: 12.0, weight: 600, color: theme.text, mono: true, ..TextStyle::default() };
            p.text(&format!("{pct}%"), RectF { x: x + 26.0, w: 44.0, ..r }, &t);
            x += 74.0;
        }
        if let Some(e) = &st.error {
            let t = TextStyle { size: 11.0, color: DANGER, ..TextStyle::default() };
            p.text(tr(e), RectF { x, w: r.x + r.w - x - 30.0, ..r }, &t);
        }
        let gear = RectF { x: r.x + r.w - 26.0, w: 26.0, ..r };
        p.icon(GLYPH_GEAR, gear, 13.0, theme.subtext);
        hits.push(HitRegion { rect: gear, action: Action::Ctl(CtlAction::Settings), drag: false });
    }

    pub(super) fn draw_detail(&mut self, p: &mut Painter, area: RectF, kind: DetailKind, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let head = RectF { h: HEAD_H, ..area };
        let back = RectF { w: 30.0, ..head };
        p.round_rect(back, 10.0, fade(theme.text, 0x10));
        p.icon(GLYPH_BACK, back, 11.0, theme.text);
        hits.push(HitRegion { rect: back, action: Action::Ctl(CtlAction::Back), drag: false });
        let t = TextStyle { size: 13.5, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(detail_title(kind), RectF { x: head.x + 40.0, w: 200.0, ..head }, &t);
        let radio = match kind {
            DetailKind::Wifi => Some((TileId::Wifi, st.wifi)),
            DetailKind::Bluetooth => Some((TileId::Bluetooth, st.bluetooth)),
            _ => None,
        };
        if let Some((id, Some(on))) = radio {
            let sw = RectF { x: head.x + head.w - 44.0, y: head.y + 5.0, w: 40.0, h: 20.0 };
            draw_switch(p, sw, on);
            hits.push(HitRegion { rect: sw, action: Action::Ctl(CtlAction::Toggle(id)), drag: false });
        }

        let foot = RectF { y: area.y + area.h - FOOT_H, h: FOOT_H, ..area };
        let (link, _) = detail_link(kind);
        let lt = TextStyle { size: 12.0, color: theme.text, ..TextStyle::default() };
        let lr = RectF { x: foot.x + 4.0, w: (p.text_width(link, &lt).ceil() + 4.0).min(foot.w * 0.6), ..foot };
        p.text(link, lr, &lt);
        hits.push(HitRegion { rect: lr, action: Action::Ctl(CtlAction::MoreSettings), drag: false });
        if let Some(e) = &st.error {
            let et = TextStyle { size: 11.0, color: DANGER, align: Align::Right, ..TextStyle::default() };
            let x = lr.x + lr.w + 12.0;
            p.text(tr(e), RectF { x, w: foot.x + foot.w - 36.0 - x, ..foot }, &et);
        }
        if matches!(kind, DetailKind::Wifi | DetailKind::Bluetooth | DetailKind::Cast) {
            let rr = RectF { x: foot.x + foot.w - 26.0, w: 26.0, ..foot };
            p.icon(GLYPH_REFRESH, rr, 12.0, theme.subtext);
            hits.push(HitRegion { rect: rr, action: Action::Ctl(CtlAction::Rescan), drag: false });
        }

        let list = RectF { y: head.y + head.h + 8.0, h: foot.y - head.y - head.h - 14.0, ..area };
        let rows = detail_rows(kind, st, self.pending.as_deref());
        if rows.is_empty() {
            let et = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ellipsis: false, ..TextStyle::default() };
            let Some((label, _)) = detail_help(kind, st) else { return p.text(detail_empty(kind, st), list, &et) };
            let words = RectF { x: list.x + 24.0, w: list.w - 48.0, h: list.h - HELP_H - 8.0, ..list };
            p.text(detail_empty(kind, st), words, &et);
            let help = TextStyle { size: 12.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
            let w = (p.text_width(label, &help).ceil() + 32.0).clamp(HELP_W, list.w);
            let b = RectF { x: list.x + (list.w - w) / 2.0, y: words.y + words.h, w, h: HELP_H };
            p.round_rect(b, HELP_H / 2.0, fade(theme.text, 0x18));
            p.text(label, b, &help);
            hits.push(HitRegion { rect: b, action: Action::Ctl(CtlAction::Help), drag: false });
            return;
        }
        let total = rows.len() as f32 * (DETAIL_ROW_H + 4.0);
        self.detail_scroll = self.detail_scroll.clamp(0.0, (total - list.h).max(0.0));
        let first_hit = hits.len();
        p.push_clip(list);
        let mut y = list.y - self.detail_scroll;
        for r in &rows {
            let rr = RectF { x: list.x, y, w: list.w, h: DETAIL_ROW_H };
            if rr.y + rr.h >= list.y && rr.y <= list.y + list.h {
                draw_row(p, rr, r, hits);
            }
            y += DETAIL_ROW_H + 4.0;
        }
        p.pop_clip();
        // Rows scrolled out of view must not take clicks.
        let tail: Vec<HitRegion> = hits.split_off(first_hit);
        hits.extend(tail.into_iter().filter(|h| h.rect.y + h.rect.h > list.y && h.rect.y < list.y + list.h));
    }

    pub(super) fn draw_tiles(&self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let all = present_first(tiles(st));
        let n_pages = pages(all.len());
        let page = self.page.min(n_pages - 1);
        let cells = tile_cells(r);
        for (t, cell) in all.iter().skip(page * TILES_PER_PAGE).take(TILES_PER_PAGE).zip(cells) {
            draw_tile(p, cell, t, hits);
        }
        if n_pages > 1 {
            let theme = p.theme.clone();
            let cx = r.x + r.w - DOTS_W / 2.0 + 2.0;
            let top = r.y + r.h / 2.0 - (n_pages as f32 * 14.0) / 2.0;
            for i in 0..n_pages {
                let cy = top + i as f32 * 14.0 + 7.0;
                let c = if i == page { theme.text } else { fade(theme.subtext, 0x66) };
                p.circle(cx, cy, if i == page { 3.5 } else { 3.0 }, c);
                let hit = RectF { x: cx - 7.0, y: cy - 7.0, w: 14.0, h: 14.0 };
                hits.push(HitRegion { rect: hit, action: Action::Ctl(CtlAction::Page(i)), drag: false });
            }
        }
    }
}
