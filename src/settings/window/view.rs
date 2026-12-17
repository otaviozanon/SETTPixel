//! Drawing the Settings window: sidebar, pages, cards and controls.

use super::*;

/// Where the Support link sits: at the sidebar's foot, when that is
/// clear of the pages above it; otherwise only the About card has it.
pub(super) fn support_spot(h: f32, pages: usize) -> Option<RectF> {
    let y = h - SUPPORT_FOOT - NAV_H;
    let below_pages = NAV_TOP + pages as f32 * NAV_STEP;
    (y >= below_pages).then_some(RectF { x: NAV_X, y, w: SIDEBAR_W - 2.0 * NAV_X, h: NAV_H })
}

/// A sidebar line, as Windows' navigation draws it: lit under the pointer;
/// when chosen, on a lighter layer with a short accent bar at its start.
pub(super) fn nav_item(p: &mut Painter, r: RectF, look: Look, on: bool, colour: Rgba, glyph: char, name: &str) {
    let fill = match (on, look) {
        (true, Look::Pressed) | (false, Look::Hover) => 0x0A,
        (true, _) => 0x0F,
        (false, Look::Pressed) => 0x06,
        (false, Look::Idle) => 0x00,
    };
    if fill > 0 {
        p.round_rect(r, R_CONTROL, faint(fill));
    }
    if on {
        let bar = RectF { x: r.x, y: r.y + (r.h - NAV_BAR_H) / 2.0, w: NAV_BAR_W, h: NAV_BAR_H };
        p.round_rect(bar, NAV_BAR_W / 2.0, p.theme.accent);
    }
    p.icon(glyph, RectF { x: r.x + 14.0, w: NAV_ICON, ..r }, NAV_ICON, colour);
    let st = TextStyle { size: 14.0, color: WHITE, ..TextStyle::default() };
    p.text(name, RectF { x: r.x + 44.0, w: r.w - 50.0, ..r }, &st);
}

/// A tiny island as the logo, the app's name over "Settings", and its notch.
pub(super) fn draw_brand(p: &mut Painter) {
    let accent = p.theme.accent;
    p.round_rect(RectF { x: 20.0, y: 32.0, w: 26.0, h: 10.0 }, 5.0, Rgba(0, 0, 0, 0xFF));
    p.circle(41.0, 37.0, 2.0, accent);
    let title = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
    p.text("SETTPixel", RectF { x: 56.0, y: 22.0, w: 160.0, h: 20.0 }, &title);
    let sub = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
    p.text(tr("Settings"), RectF { x: 56.0, y: 41.0, w: 160.0, h: 16.0 }, &sub);
}

/// The page's title, large as Windows' Settings has it, with its one line under it.
/// The title shrinks a little when `title_w` is narrower than it is; the
/// subtitle can use the full width under the search box.
pub(super) fn draw_head(p: &mut Painter, title: &str, subtitle: &str, x: f32, w: f32, title_w: f32) {
    let mut title_st = TextStyle { size: 28.0, weight: 600, color: WHITE, ..TextStyle::default() };
    while title_st.size > 20.0 && p.text_width(title, &title_st) > title_w {
        title_st.size -= 1.0;
    }
    p.text(title, RectF { x, y: TITLE_Y, w: title_w, h: 38.0 }, &title_st);
    let sub = TextStyle { size: 13.0, color: faint(0xA8), ..TextStyle::default() };
    p.text(subtitle, RectF { x, y: SUBTITLE_Y, w, h: 20.0 }, &sub);
}

/// The thin scrollbar thumb for content `total` tall in `view_h`, at the
/// right edge of `area`; None when everything fits.
pub(super) fn scrollbar_thumb(area: RectF, view_h: f32, total: f32, scroll: f32) -> Option<RectF> {
    if total <= view_h + 0.5 || view_h <= 12.0 {
        return None;
    }
    let track_y = TOP + 6.0;
    let track_h = (view_h - 12.0).max(1.0);
    let thumb_h = (track_h * view_h / total).clamp(24.0, track_h);
    let max_scroll = total - view_h;
    let y = track_y + (scroll.clamp(0.0, max_scroll) / max_scroll) * (track_h - thumb_h);
    Some(RectF { x: area.x + area.w - 10.0, y, w: 4.0, h: thumb_h })
}

/// A row's card: its rect, a little in from the next row on each side it has one.
pub(super) fn row_card(r: RectF, first: bool, last: bool) -> RectF {
    let top = if first { 0.0 } else { ROW_GAP / 2.0 };
    let bottom = if last { 0.0 } else { ROW_GAP / 2.0 };
    RectF { y: r.y + top, h: r.h - top - bottom, ..r }
}

pub(super) fn languages_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + LANG_GAP) / (LANG_W + LANG_GAP)).max(1.0) as usize
}

/// The language row's height in a card this wide.
pub(super) fn language_height(w: f32) -> f32 {
    LANG_TOP + languages().len().div_ceil(languages_in_row(w)) as f32 * LANG_STEP - LANG_GAP + 20.0
}

/// How many fit side by side in a row this wide.
pub(super) fn themes_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + SWATCH_GAP) / (SWATCH_W + SWATCH_GAP)).max(1.0) as usize
}

pub(super) fn row_height(r: &Row, w: f32, cfg: &Config) -> f32 {
    match r.control {
        Control::Themes => 66.0 + cfg.themes.len().div_ceil(themes_in_row(w)) as f32 * SWATCH_STEP,
        Control::AiAssistants => apps::assistants_height(cfg, w),
        Control::AiAdd => apps::add_height(cfg, w),
        Control::Player => apps::player_height(cfg, w),
        Control::Skipped => 100.0,
        Control::DataFolder => 214.0,
        Control::Updates => 112.0,
        Control::Calendars => calendars::height(feeds::feeds().len()),
        Control::Language => language_height(w),
        Control::Heading => 34.0,
        _ if r.desc.is_empty() => ROW_H,
        _ => ROW_DESC_H,
    }
}

/// The words of a choice's options, in the current language.
pub(super) fn labels(options: &[(&'static str, &'static str)]) -> Vec<&'static str> {
    options.iter().map(|(_, l)| tr(l)).collect()
}

/// With Windows' transparency off there is no acrylic: paint a deep
/// background with soft colour glows so the frosted cards still read as glass.
pub fn aurora(p: &mut Painter, w: f32, h: f32) {
    p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, Rgba(0x0E, 0x0E, 0x14, 0xFF));
    let a = p.theme.accent;
    for (cx, cy, r, c) in [
        (w * 0.85, h * 0.10, h * 0.70, Rgba(a.0, a.1, a.2, 0x40)),
        (w * 0.30, h * 1.00, h * 0.80, Rgba(0x8A, 0x3F, 0xFC, 0x55)),
        (w * 0.02, h * 0.15, h * 0.45, Rgba(0xFF, 0x3D, 0x9A, 0x38)),
    ] {
        p.glow(cx, cy, r, c);
    }
}

pub(super) fn draw_data(p: &mut Painter, ptr: &Pointer, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
    let mono = TextStyle { size: 12.0, color: faint(0xD8), mono: true, ..TextStyle::default() };
    let dir = config::data_dir();
    p.text(&dir.to_string_lossy(), RectF { x: r.x + INSET, y: r.y + 58.0, w: r.w - 2.0 * INSET, h: 18.0 }, &mono);
    draw_buttons(p, ptr, r.x + INSET, r.y + 86.0, [(tr("Open data folder"), Hit::OpenData), (tr("Open config file"), Hit::OpenConfig)], hits);
    draw_buttons(p, ptr, r.x + INSET, r.y + 124.0, [(tr("Export settings"), Hit::ExportConfig), (tr("Import settings"), Hit::ImportConfig)], hits);
    draw_buttons(p, ptr, r.x + INSET, r.y + 162.0, [(tr("Reset to defaults"), Hit::ResetConfig)], hits);
}

pub(super) fn draw_buttons<const N: usize>(p: &mut Painter, ptr: &Pointer, mut x: f32, y: f32, all: [(&str, Hit); N], hits: &mut Vec<(RectF, Hit)>) {
    for (label, hit) in all {
        let b = widgets::button(p, ptr, x, y, label);
        hits.push((b, hit));
        x += b.w + 10.0;
    }
}

/// Where things stand (if there is anything to say), and what the button is for.
pub(super) fn update_words(s: &Status) -> (Option<String>, &'static str, Hit) {
    let check = |words: &str| ((!words.is_empty()).then(|| words.to_string()), tr("Check for updates"), Hit::CheckUpdate);
    match s {
        Status::Unknown => check(""),
        Status::Looking => check(tr("Looking…")),
        Status::Latest => check(tr("This is the newest")),
        Status::Trouble => check(tr("GitHub couldn't be asked")),
        Status::Ready(o) => (Some(trf("{} is ready", &[&o.version])), tr("Install and restart"), Hit::InstallUpdate),
    }
}

pub(super) fn draw_updates(p: &mut Painter, ptr: &Pointer, r: RectF, status: &Status, hits: &mut Vec<(RectF, Hit)>) {
    let (words, label, hit) = update_words(status);
    let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    let version = trf("Version {}", &[&env!("CARGO_PKG_VERSION")]);
    let line = match words {
        Some(w) => format!("{version} · {w}"),
        None => version,
    };
    p.text(&line, RectF { x: r.x + INSET, y: r.y + 40.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    draw_buttons(p, ptr, r.x + INSET, r.y + 68.0, [(label, hit), (tr("Project page"), Hit::Project), (tr("Support SETTPixel"), Hit::Support)], hits);
}

/// What a theme card says: the built-in ones in the current language,
/// one of the user's own as it is named.
pub(super) fn theme_name(name: &str) -> String {
    let builtin = match name {
        config::WALLPAPER_THEME => k!("Wallpaper"),
        "glass" => k!("Glass"),
        "mono" => k!("Mono"),
        "black" => k!("Black"),
        "graphite" => k!("Graphite"),
        "light" => k!("Light"),
        "ocean" => k!("Ocean"),
        "forest" => k!("Forest"),
        "sunset" => k!("Sunset"),
        "rose" => k!("Rose"),
        "violet" => k!("Violet"),
        _ => return capitalise(name),
    };
    tr(builtin).to_string()
}

pub(super) fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Where each row starts below the top of the page's content, and how tall
/// it all is: the rows of a card touch, and cards stand `CARD_GAP` apart.
pub(super) fn stack(heights: &[f32], cards: &[Range<usize>]) -> (Vec<f32>, f32) {
    let mut ys = vec![0.0; heights.len()];
    let mut y = 0.0;
    for (k, card) in cards.iter().enumerate() {
        if k > 0 {
            y += CARD_GAP;
        }
        for i in card.clone() {
            ys[i] = y;
            y += heights[i];
        }
    }
    (ys, y)
}

impl View {
    /// The whole window; `backdrop` when Windows paints no glass behind it.
    pub(super) fn draw(&self, p: &mut Painter, backdrop: bool, hits: &mut Vec<(RectF, Hit)>) {
        let (w, h) = self.size;
        if backdrop {
            p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, SOLID);
        }
        self.draw_sidebar(p, h, hits);
        self.draw_page(p, RectF { x: SIDEBAR_W, y: 0.0, w: w - SIDEBAR_W, h }, hits);
    }

    pub(super) fn draw_sidebar(&self, p: &mut Painter, h: f32, hits: &mut Vec<(RectF, Hit)>) {
        draw_brand(p);
        for (i, page) in self.pages.iter().enumerate() {
            let r = RectF { x: NAV_X, y: NAV_TOP + i as f32 * NAV_STEP, w: SIDEBAR_W - 2.0 * NAV_X, h: NAV_H };
            self.draw_nav(p, r, page, !self.searching() && i == self.page);
            hits.push((r, Hit::Nav(i)));
        }
        if let Some(r) = support_spot(h, self.pages.len()) {
            self.draw_support(p, r);
            hits.push((r, Hit::Support));
        }
    }

    /// The sidebar's Support link: a heart and its words, lit on hover.
    pub(super) fn draw_support(&self, p: &mut Painter, r: RectF) {
        nav_item(p, r, self.ptr.look(r), false, SUPPORT_PINK, '\u{EB52}', tr("Support SETTPixel"));
    }

    /// One page in the sidebar: its icon in its colour and its name, on a
    /// lighter layer with the accent's bar beside it when chosen.
    pub(super) fn draw_nav(&self, p: &mut Painter, r: RectF, page: &Page, on: bool) {
        nav_item(p, r, self.ptr.look(r), on, page.colour, page.glyph, tr(page.title));
    }

    pub(super) fn row_height(&self, r: &Row) -> f32 {
        row_height(r, self.content_w(), &self.cfg)
    }

    /// How wide the page's cards are.
    pub(super) fn content_w(&self) -> f32 {
        (self.size.0 - SIDEBAR_W - 2.0 * PAD).min(CONTENT_MAX_W)
    }

    /// The preview's height and the gap under it, on the page that has one
    /// (the one with the themes).
    pub(super) fn preview_room(page: &Page) -> f32 {
        if page.rows.iter().any(|r| matches!(r.control, Control::Themes)) { PREVIEW_H + CARD_GAP } else { 0.0 }
    }

    /// Whether the search box is filtering the settings.
    pub(super) fn searching(&self) -> bool {
        !self.search.text.trim().is_empty()
    }

    /// Rebuilds the search results after the query or config/language changed.
    /// The page keeps its scroll; callers reset it when the query changes.
    pub(super) fn sync_search(&mut self) {
        self.search_rows = crate::settings::search::results(&self.pages, &self.search.text);
    }

    /// The rows shown now: the page's own, or the search results.
    fn rows(&self) -> &[Row] {
        if self.searching() { &self.search_rows } else { &self.pages[self.page].rows }
    }

    /// How tall each row of the page is.
    pub(super) fn row_heights(&self) -> Vec<f32> {
        self.rows().iter().map(|r| self.row_height(r)).collect()
    }

    /// Keeps the page's scroll within its content.
    pub(super) fn clamp_scroll(&mut self) {
        let heights = self.row_heights();
        let (_, rows) = stack(&heights, &cards(self.rows()));
        let preview = if self.searching() { 0.0 } else { Self::preview_room(&self.pages[self.page]) };
        let total = preview + rows;
        let view_h = self.size.1 - TOP;
        self.scroll = self.scroll.clamp(0.0, (total - view_h + BOTTOM_ROOM).max(0.0));
    }

    pub(super) fn draw_page(&self, p: &mut Painter, area: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let page = &self.pages[self.page];
        let searching = self.searching();
        let (x, w) = (area.x + PAD, self.content_w());
        const SEARCH_W: f32 = 210.0;
        const SEARCH_H: f32 = 32.0;
        let head_w = (w - SEARCH_W - 16.0).max(100.0);
        let (title, subtitle) = if searching {
            let count = self.search_rows.iter().filter(|r| !matches!(r.control, Control::Heading)).count();
            let query = self.search.text.trim();
            let sub = if count == 0 {
                tr("Settings matching what you typed").to_string()
            } else if count == 1 {
                trf("1 result for \"{}\"", &[&query])
            } else {
                trf("{} results for \"{}\"", &[&count, &query])
            };
            (tr("Search").to_string(), sub)
        } else {
            (tr(page.title).to_string(), tr(page.subtitle).to_string())
        };
        draw_head(p, &title, &subtitle, x, w, head_w);

        // The search box at the top right of every page.
        let box_r = RectF { x: x + w - SEARCH_W, y: TITLE_Y, w: SEARCH_W, h: SEARCH_H };
        let box_look = self.ptr.look(box_r);
        p.round_rect(box_r, SEARCH_H / 2.0, faint(if box_look == Look::Idle { 0x12 } else { 0x1E }));
        p.round_rect_stroke(box_r, SEARCH_H / 2.0, 1.0, faint(0x16));
        p.icon('\u{E721}', RectF { x: box_r.x + 8.0, y: box_r.y, w: 22.0, h: box_r.h }, 12.0, p.theme.subtext);
        let room = if self.search.text.is_empty() { 10.0 } else { 30.0 };
        self.search.draw(
            p,
            RectF { x: box_r.x + 32.0, y: box_r.y, w: box_r.w - 32.0 - room, h: box_r.h },
            tr("Search settings"),
            12.5,
        );
        hits.push((box_r, Hit::Search));
        if !self.search.text.is_empty() {
            let clear = RectF { x: box_r.x + box_r.w - 27.0, y: box_r.y + 6.0, w: 20.0, h: 20.0 };
            let look = self.ptr.look(clear);
            p.icon('\u{E711}', clear, 9.0, if look == Look::Idle { faint(0x88) } else { lit(0xD8, look) });
            hits.push((clear, Hit::ClearSearch));
        }

        if searching && self.search_rows.is_empty() {
            let st = TextStyle { size: 13.0, color: faint(0xA8), align: Align::Center, ..TextStyle::default() };
            p.text(tr("No settings found"), RectF { x: area.x, y: TOP + 40.0, w: area.w, h: 24.0 }, &st);
            return;
        }

        let view = RectF { x: area.x, y: TOP, w: area.w, h: area.h - TOP };
        if self.scroll > 0.4 {
            // A fine line where the cards slide under the title.
            widgets::hairline(p, area.x, TOP - 1.0, area.w);
        }
        p.push_clip(view);
        let mut y = TOP - self.scroll;
        let preview = if searching { 0.0 } else { Self::preview_room(page) };
        if preview > 0.0 {
            self.draw_preview(p, RectF { x, y, w, h: PREVIEW_H });
            y += preview;
        }
        let rows = self.rows();
        let heights = self.row_heights();
        let groups = cards(rows);
        let (ys, content_h) = stack(&heights, &groups);
        let shows = |r: RectF| r.y + r.h > view.y && r.y < view.y + view.h;
        for g in groups {
            let last = g.end - 1;
            for i in g.clone() {
                let r = RectF { x, y: y + ys[i], w, h: heights[i] };
                if !shows(r) {
                    continue;
                }
                // Each setting on a card of its own, a little apart.
                let c = row_card(r, i == g.start, i == last);
                widgets::card(p, c);
                if rows[i].control.flips() {
                    widgets::card_lit(p, c, self.ptr.look(r));
                }
                self.draw_row(p, r, i, &rows[i], hits);
            }
        }
        p.pop_clip();
        if let Some(thumb) = scrollbar_thumb(area, view.h, preview + content_h, self.scroll) {
            let track = RectF { x: thumb.x, y: TOP + 6.0, w: thumb.w, h: view.h - 12.0 };
            p.round_rect(track, thumb.w / 2.0, faint(0x12));
            p.round_rect(thumb, thumb.w / 2.0, faint(0x8C));
        }
        hits.retain(|(r, h)| matches!(h, Hit::Nav(_) | Hit::Search | Hit::ClearSearch) || shows(*r));
    }

    /// The island as it will look: closed and open, in the current theme.
    pub(super) fn draw_preview(&self, p: &mut Painter, r: RectF) {
        widgets::card(p, r);
        let theme = self.cfg.active_theme();
        let isl = &self.cfg.island;
        let fill = Rgba(theme.tint.0, theme.tint.1, theme.tint.2, theme.tint.3.max(0xC0));
        let cw = isl.collapsed_w.min(r.w / 2.0 - 40.0);
        let closed = RectF { x: r.x + r.w * 0.25 - cw / 2.0, y: r.y + r.h / 2.0 - isl.collapsed_h / 2.0, w: cw, h: isl.collapsed_h };
        p.round_rect(closed, isl.radius_collapsed.min(closed.h / 2.0), fill);
        p.circle(closed.x + closed.w - 18.0, closed.y + closed.h / 2.0, 3.5, theme.accent);
        let k = (r.h - 24.0) / isl.expanded_h;
        let open = RectF { w: isl.expanded_w * k, h: isl.expanded_h * k, x: r.x + r.w * 0.72 - isl.expanded_w * k / 2.0, y: r.y + 12.0 };
        p.round_rect(open, isl.radius_expanded * k, fill);
        let st = TextStyle { size: 11.0, align: Align::Center, ..TextStyle::default() };
        p.text(&format!("{} · {} · {}", tr("Music"), tr("Tasks"), tr("Clipboard")), RectF { y: open.y + 8.0, h: 16.0, ..open }, &TextStyle { color: theme.text, ..st });
        p.progress(RectF { x: open.x + 16.0, y: open.y + open.h - 22.0, w: open.w - 32.0, h: 4.0 }, 0.4, theme.accent);
    }

    /// How wide a row's control is, so its words stop short of it.
    pub(super) fn control_w(&self, p: &Painter, row: &Row) -> f32 {
        match &row.control {
            Control::Toggle { .. } | Control::Panel(_) => {
                let st = TextStyle { size: 14.0, ..TextStyle::default() };
                let words = p.text_width(tr("On"), &st).max(p.text_width(tr("Off"), &st)).ceil();
                widgets::SWITCH_W + widgets::SWITCH_WORDS_GAP + words
            }
            Control::Choice { options, .. } => widgets::segments_width(p, &labels(options)),
            Control::Slider { .. } => SLIDER_W + VALUE_W,
            Control::TestSound => 76.0,
            _ => 0.0,
        }
    }

    /// How far on the switch for `table`.`key` is drawn, from 0 to 1: `on`,
    /// unless it was just flipped there and is still sliding.
    pub(super) fn slid(&self, table: &str, key: &str, on: bool) -> f32 {
        let settled = if on { 1.0 } else { 0.0 };
        match self.flip {
            Some((t, k, to, at)) if t == table && k == key && to == on => {
                let s = widgets::slide(at.elapsed().as_millis() as u64);
                if on { s } else { 1.0 - s }
            }
            _ => settled,
        }
    }

    /// Text with the query's words picked out in orange while searching.
    fn marked_text(&self, p: &mut Painter, text: &str, r: RectF, st: &TextStyle) {
        let query = self.searching().then(|| self.search.text.trim());
        let spans = query.map_or_else(Vec::new, |q| crate::settings::search::match_ranges(text, q));
        if spans.is_empty() {
            p.text(text, r, st);
            return;
        }
        const MARK: Rgba = Rgba(0xF5, 0x82, 0x2A, 0xFF);
        let marked = TextStyle { color: MARK, ..*st };
        p.push_clip(r);
        p.text(text, r, st);
        for (a, b) in spans {
            let prefix = p.text_width(&text[..a], st);
            if prefix >= r.w {
                break;
            }
            let part = &text[a..b];
            let w = p.text_width(part, st) + 1.0;
            p.text(part, RectF { x: r.x + prefix, y: r.y, w: w.min(r.w - prefix), h: r.h }, &marked);
        }
        p.pop_clip();
    }

    pub(super) fn draw_row(&self, p: &mut Painter, r: RectF, i: usize, row: &Row, hits: &mut Vec<(RectF, Hit)>) {
        if matches!(row.control, Control::Heading) {
            const SECTION: Rgba = Rgba(0xF5, 0x82, 0x2A, 0xFF);
            let st = TextStyle { size: 11.5, weight: 700, color: SECTION, ..TextStyle::default() };
            self.marked_text(p, tr(row.label), RectF { x: r.x + INSET, y: r.y + 8.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
            return;
        }
        // A switch's whole card is pressed to flip it, so the whole card lights up.
        let look = if row.control.flips() { self.ptr.look(r) } else { Look::Idle };
        self.draw_label(p, r, row);
        let cy = r.y + r.h / 2.0;
        let right = r.x + r.w - INSET;
        match &row.control {
            Control::Toggle { table, key, get } => {
                let on = get(&self.cfg);
                widgets::switch_at(p, right, cy, self.slid(table, key, on), look);
                widgets::switch_words(p, right, cy, tr(if on { "On" } else { "Off" }));
                hits.push((r, Hit::Toggle(table, key, !on)));
            }
            Control::Panel(name) => {
                let on = self.cfg.panels.iter().any(|p| p == name);
                // The row's click first; the grip goes above it so dragging a
                // shown tab never flips its switch.
                hits.push((r, Hit::Panel(name, !on)));
                if on {
                    let dragged = self.panel_drag.is_some_and(|(n, _)| n == *name);
                    let handle = RectF { x: r.x + INSET - 2.0, y: cy - 12.0, w: 22.0, h: 24.0 };
                    let look = if dragged { Look::Pressed } else { self.ptr.look(handle) };
                    p.icon('\u{E700}', handle, 12.0, if dragged || look != Look::Idle { lit(0xD8, look) } else { faint(0x88) });
                    hits.push((handle, Hit::MovePanel(name)));
                }
                widgets::switch_at(p, right, cy, self.slid("panels", name, on), look);
                widgets::switch_words(p, right, cy, tr(if on { "On" } else { "Off" }));
            }
            Control::Choice { table, key, options, get } => {
                let names = labels(options);
                let cur = get(&self.cfg);
                let chosen = options.iter().position(|(v, _)| *v == cur);
                let x = right - widgets::segments_width(p, &names);
                let segs = widgets::segments(p, &self.ptr, x, cy, &names, chosen);
                hits.extend(segs.into_iter().zip(options.iter()).map(|(s, (v, _))| (s, Hit::Choice(table, key, v))));
            }
            Control::Slider { .. } => self.draw_slider(p, right, cy, i, row, hits),
            Control::Themes => self.draw_themes(p, r, hits),
            Control::Skipped => {
                let hint = tr("None. Use the button on a clipboard item to skip its app.");
                self.draw_chips(p, r, &self.cfg.clipboard.skip_apps, hint, Hit::Unskip, hits);
            }
            Control::TestSound => {
                let label = tr("Play");
                let st = TextStyle { size: 13.0, color: WHITE, ..TextStyle::default() };
                let w = p.text_width(label, &st).ceil() + 32.0;
                let b = widgets::button(p, &self.ptr, right - w, cy - 15.0, label);
                hits.push((b, Hit::TestSound));
            }
            Control::Heading => {}
            Control::DataFolder => draw_data(p, &self.ptr, r, hits),
            Control::Updates => draw_updates(p, &self.ptr, r, &crate::update::status(), hits),
            Control::Language => self.draw_languages(p, r, hits),
            Control::Calendars => {
                let mut cal = Vec::new();
                calendars::draw(p, &self.ptr, r, self.provider, &mut cal);
                hits.extend(cal.into_iter().map(|(r, h)| (r, Hit::Cal(h))));
            }
            Control::AiAssistants | Control::AiAdd | Control::Player => {
                let mut got = Vec::new();
                match row.control {
                    Control::AiAssistants => apps::draw_assistants(p, &self.ptr, r, &self.cfg, &mut got),
                    Control::AiAdd => apps::draw_add(p, &self.ptr, r, &self.cfg, self.apps_said.map(tr), &mut got),
                    _ => apps::draw_player(p, &self.ptr, r, &self.cfg, &mut got),
                }
                hits.extend(got.into_iter().map(|(r, h)| (r, Hit::Apps(h))));
            }
        }
    }

    /// The row's name, and what it does under it; a block's sit at its top.
    pub(super) fn draw_label(&self, p: &mut Painter, r: RectF, row: &Row) {
        let room = self.control_w(p, row);
        // Panel rows leave a column at the left for the drag grip.
        let grip = if matches!(row.control, Control::Panel(_)) { PANEL_HANDLE_W } else { 0.0 };
        let w = r.w - 2.0 * INSET - grip - if room > 0.0 { room + 16.0 } else { 0.0 };
        let has_desc = !row.desc.is_empty();
        let top = if row.control.is_block() || has_desc { r.y + 12.0 } else { r.y + (r.h - 20.0) / 2.0 };
        let label = TextStyle { size: 14.0, color: WHITE, ..TextStyle::default() };
        let left = r.x + INSET + grip;
        self.marked_text(p, tr(row.label), RectF { x: left, y: top, w, h: 20.0 }, &label);
        if has_desc {
            let d = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
            self.marked_text(p, tr(row.desc), RectF { x: left, y: top + 21.0, w, h: 18.0 }, &d);
        }
    }

    pub(super) fn draw_slider(&self, p: &mut Painter, right: f32, cy: f32, i: usize, row: &Row, hits: &mut Vec<(RectF, Hit)>) {
        let Control::Slider { min, max, step, unit, get, .. } = &row.control else { return };
        let dragged = matches!(self.drag, Some((di, _, _)) if di == i);
        let v = match self.drag {
            Some((di, _, dv)) if di == i => dv,
            _ => get(&self.cfg),
        };
        let track = RectF { x: right - SLIDER_W, y: cy - 10.0, w: SLIDER_W, h: 20.0 };
        let hit = RectF { x: track.x - 10.0, y: cy - 14.0, w: track.w + 20.0, h: 28.0 };
        let look = if dragged { Look::Pressed } else { self.ptr.look(hit) };
        widgets::slider(p, track, (v - min) / (max - min), look);
        let st = TextStyle { size: 12.0, color: faint(0xC8), align: Align::Right, mono: true, ..TextStyle::default() };
        p.text(&format!("{}{unit}", slider_toml(v, *step)), RectF { x: track.x - VALUE_W, y: cy - 9.0, w: VALUE_W - 16.0, h: 18.0 }, &st);
        hits.push((hit, Hit::Slider(i, track)));
    }

    pub(super) fn draw_themes(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let in_row = themes_in_row(r.w);
        for (i, name) in self.cfg.theme_names().into_iter().enumerate() {
            let Some(t) = self.cfg.themes.get(name) else { continue };
            let x = r.x + INSET + (i % in_row) as f32 * (SWATCH_W + SWATCH_GAP);
            let card = RectF { x, y: r.y + 60.0 + (i / in_row) as f32 * SWATCH_STEP, w: SWATCH_W, h: 62.0 };
            let look = self.ptr.look(card);
            let ring = RectF { x: card.x - 3.5, y: card.y - 3.5, w: card.w + 7.0, h: card.h + 7.0 };
            if *name == self.cfg.theme {
                p.round_rect_stroke(ring, R_CARD + 2.0, 2.0, p.theme.accent);
            } else if look != Look::Idle {
                p.round_rect_stroke(ring, R_CARD + 2.0, 1.5, lit(0x40, look));
            }
            let fill = Rgba(t.tint.0, t.tint.1, t.tint.2, t.tint.3.max(0xD0));
            p.round_rect(card, R_CARD - 1.0, fill);
            p.sheen(card, R_CARD - 1.0, WHITE, 0x14);
            p.round_rect_stroke(card, R_CARD - 1.0, 1.0, faint(0x18));
            p.round_rect(RectF { x: card.x + 14.0, y: card.y + 14.0, w: 44.0, h: 10.0 }, 5.0, Rgba(t.text.0, t.text.1, t.text.2, 0xE0));
            p.circle(card.x + card.w - 18.0, card.y + 19.0, 5.0, t.accent);
            let st = TextStyle { size: 12.0, weight: 600, color: t.text, ..TextStyle::default() };
            p.text(&theme_name(name), RectF { x: card.x + 14.0, y: card.y + 34.0, w: card.w - 20.0, h: 18.0 }, &st);
            if look == Look::Pressed {
                p.round_rect(card, R_CARD - 1.0, Rgba(0, 0, 0, 0x30));
            }
            hits.push((card, Hit::Theme(name.to_string())));
        }
    }

    /// Every language as a chip; "Same as Windows" says which one that is.
    pub(super) fn draw_languages(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let in_row = languages_in_row(r.w);
        // The chips share the card's width.
        let w = (r.w - 2.0 * INSET - (in_row - 1) as f32 * LANG_GAP) / in_row as f32;
        let chosen = chosen_language(&self.cfg.general.language);
        for (i, (code, name)) in languages().into_iter().enumerate() {
            let x = r.x + INSET + (i % in_row) as f32 * (w + LANG_GAP);
            let chip = RectF { x, y: r.y + LANG_TOP + (i / in_row) as f32 * LANG_STEP, w, h: LANG_H };
            let system = code == crate::i18n::SYSTEM;
            let sub = system.then(|| crate::i18n::windows_lang().native_name());
            widgets::chip(p, &self.ptr, chip, if system { tr(name) } else { name }, sub, code == chosen);
            hits.push((chip, Hit::Language(code)));
        }
    }

    /// A list of apps as chips, each with × to take it off; `hint` when empty.
    pub(super) fn draw_chips(&self, p: &mut Painter, r: RectF, list: &[String], hint: &str, off: fn(String) -> Hit, hits: &mut Vec<(RectF, Hit)>) {
        let y = r.y + 58.0;
        if list.is_empty() {
            let st = TextStyle { size: 12.0, color: faint(0x80), ..TextStyle::default() };
            p.text(hint, RectF { x: r.x + INSET, y, w: r.w - 2.0 * INSET, h: 20.0 }, &st);
            return;
        }
        let st = TextStyle { size: 12.0, color: WHITE, ..TextStyle::default() };
        let mut x = r.x + INSET;
        for app in list {
            let w = p.text_width(app, &st).ceil() + 40.0;
            let chip = RectF { x, y, w, h: 28.0 };
            p.round_rect(chip, R_CONTROL, faint(0x14));
            p.round_rect_stroke(chip, R_CONTROL, 1.0, faint(0x14));
            p.text(app, RectF { x: chip.x + 12.0, w: chip.w - 34.0, ..chip }, &st);
            let x_btn = RectF { x: chip.x + chip.w - 26.0, w: 24.0, ..chip };
            widgets::cross(p, &self.ptr, x_btn, 9.0);
            hits.push((x_btn, off(app.clone())));
            x += w + 8.0;
        }
    }

    pub(super) fn slider_of(&self, i: usize) -> Option<(&'static str, &'static str, f32, f32, f32)> {
        match self.rows().get(i)?.control {
            Control::Slider { table, key, min, max, step, .. } => Some((table, key, min, max, step)),
            _ => None,
        }
    }
}
