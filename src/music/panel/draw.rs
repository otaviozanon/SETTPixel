//! Drawing the music panel: titles, controls, seek bar, art and volume row.

use super::*;

pub(super) fn v(x: f32, y: f32) -> windows::Foundation::Numerics::Vector2 {
    windows::Foundation::Numerics::Vector2 { x, y }
}

/// A filled polygon with softly rounded corners.
pub(super) fn soft(p: &mut Painter, pts: &[windows::Foundation::Numerics::Vector2], c: Rgba) {
    p.fill_polygon(pts, c);
    let mut ring = pts.to_vec();
    ring.push(pts[0]);
    p.stroke(&ring, 2.5, c);
}

pub(super) fn play_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    soft(p, &[v(cx - s * 0.36, cy - s * 0.5), v(cx + s * 0.5, cy), v(cx - s * 0.36, cy + s * 0.5)], c);
}

pub(super) fn pause_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    let w = s * 0.3;
    for x in [cx - s * 0.12 - w, cx + s * 0.12] {
        p.round_rect(RectF { x, y: cy - s * 0.5, w, h: s }, 2.5, c);
    }
}

/// Two triangles pointing right (`dir` = 1) or left (`dir` = -1).
pub(super) fn skip_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, dir: f32, c: Rgba) {
    let w = s * 0.5;
    let h = s * 0.62;
    for i in [0.0, 1.0] {
        let x0 = cx + dir * (i * w - w);
        soft(p, &[v(x0, cy - h / 2.0), v(x0 + dir * w, cy), v(x0, cy + h / 2.0)], c);
    }
}

/// Dark on a light colour, white on a dark one: what reads on `c`.
pub(super) fn ink_on(c: Rgba) -> Rgba {
    let lum = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if lum >= 140.0 { ON_ACCENT } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

/// A small rounded label; returns how wide it is.
pub(super) fn chip(p: &mut Painter, x: f32, y: f32, label: &str, fg: Rgba, bg: Rgba) -> f32 {
    let st = TextStyle { size: 10.5, weight: 600, color: fg, align: Align::Center, ..TextStyle::default() };
    let w = p.text_width(label, &st).ceil() + 2.0 * CHIP_PAD;
    let r = RectF { x, y, w, h: CHIP_H };
    p.round_rect(r, CHIP_H / 2.0, bg);
    p.text(label, r, &st);
    w
}

/// Title, artist (in the accent colour), then the app it plays in and,
/// while paused, a "Paused" label.
pub(super) fn draw_titles(p: &mut Painter, r: RectF, s: &MediaSnapshot, accent: Rgba, playing: bool) {
    let theme = p.theme.clone();
    let mid = r.y + r.h / 2.0;
    let title = TextStyle { size: 18.0, weight: 700, color: theme.text, ..TextStyle::default() };
    let name = if s.title.is_empty() { tr("Unknown title") } else { s.title.as_str() };
    p.text(name, RectF { y: mid - 32.0, h: 26.0, ..r }, &title);
    let artist = TextStyle { size: 13.5, weight: 600, color: accent, ..TextStyle::default() };
    let app = app_name(&s.app_id);
    // Browsers often send no artist: where it plays goes in its place, once.
    let (second, app_chip) = if s.artist.is_empty() { (app.as_str(), None) } else { (s.artist.as_str(), Some(app.as_str())) };
    p.text(second, RectF { y: mid - 5.0, h: 20.0, ..r }, &artist);
    let Rgba(red, green, blue, _) = theme.text;
    let faint = Rgba(red, green, blue, 0x16);
    let mut x = r.x;
    if let Some(app) = app_chip.filter(|a| !a.is_empty()) {
        x += chip(p, x, mid + 19.0, app, theme.subtext, faint) + 6.0;
    }
    if !playing {
        let Rgba(ar, ag, ab, _) = accent;
        chip(p, x, mid + 19.0, tr("Paused"), accent, Rgba(ar, ag, ab, 0x26));
    }
}

/// Previous, play/pause (a filled circle in the accent) and next, at the
/// right of `r`.
pub(super) fn draw_controls(
    p: &mut Painter,
    r: RectF,
    playing: bool,
    accent: Rgba,
    glow: Option<(MusicAction, f32)>,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    let c = theme.text;
    let cy = r.y + CONTROLS_CY;
    let right = r.x + r.w;
    let (prev, play, next) = (right - PREV_FROM_RIGHT, right - PLAY_FROM_RIGHT, right - NEXT_FROM_RIGHT);
    if let Some((a, k)) = glow {
        let x = match a {
            MusicAction::Prev => Some(prev),
            MusicAction::PlayPause => Some(play),
            MusicAction::Next => Some(next),
            MusicAction::Seek(_) => None,
        };
        if let Some(x) = x {
            let alpha = (k * 64.0) as u8;
            let grow = BUTTON_R * (0.9 + 0.35 * (1.0 - k));
            p.circle(x, cy, grow, Rgba(theme.text.0, theme.text.1, theme.text.2, alpha));
        }
    }
    skip_glyph(p, prev, cy, 18.0, -1.0, c);
    p.circle(play, cy, PLAY_R, accent);
    let ink = ink_on(accent);
    if playing {
        pause_glyph(p, play, cy, 18.0, ink);
    } else {
        play_glyph(p, play + 2.0, cy, 18.0, ink);
    }
    skip_glyph(p, next, cy, 18.0, 1.0, c);
    for (x, a) in [(prev, MusicAction::Prev), (play, MusicAction::PlayPause), (next, MusicAction::Next)] {
        let rect = RectF { x: x - BUTTON_R, y: cy - BUTTON_R, w: 2.0 * BUTTON_R, h: 2.0 * BUTTON_R };
        if a != MusicAction::PlayPause {
            p.light_as(rect, BUTTON_R);
        }
        hits.push(HitRegion { rect, action: Action::Music(a), drag: false });
    }
}

/// The seek line: a wave for the played part (flat while paused), a pill
/// thumb, and a plain track for the rest. `r.y` is the line's centre.
pub(super) fn draw_seek(p: &mut Painter, r: RectF, frac: f32, phase: Option<f32>, accent: Rgba) {
    let theme = p.theme.clone();
    let (x0, x1, y) = (r.x + 1.5, r.x + r.w - 1.5, r.y);
    let thumb = x0 + (x1 - x0) * frac.clamp(0.0, 1.0);
    if thumb - 6.0 > x0 {
        let (amp, ph) = phase.map_or((0.0, 0.0), |ph| (WAVE_AMP, ph));
        let pts = crate::ui::curves::wave_points(x0, thumb - 6.0, y, amp, WAVE_LEN, ph, 10.0);
        // Paused, the played part rests a little dimmer.
        let c = if phase.is_some() { accent } else { Rgba(accent.0, accent.1, accent.2, 0xA0) };
        p.stroke(&pts, 3.0, c);
    }
    if thumb + 6.0 < x1 {
        p.stroke(&[v(thumb + 6.0, y), v(x1, y)], 3.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x2E));
    }
    p.round_rect(RectF { x: thumb - 2.0, y: y - 8.0, w: 4.0, h: 16.0 }, 2.0, theme.text);
}

impl MusicPanel {
    /// The volume row under the play buttons: a mute button and a bar.
    pub(super) fn draw_volume(&self, p: &mut Painter, r: RectF, accent: Rgba, hits: &mut Vec<HitRegion>) {
        let Some((level, muted)) = self.volume else { return };
        let theme = p.theme.clone();
        let y = r.y + r.h - 10.0;
        let icon = RectF { x: r.x + 4.0, y: y - 10.0, w: 20.0, h: 20.0 };
        p.icon(crate::controls::panel::volume_glyph(level, muted), icon, 12.0, theme.subtext);
        hits.push(HitRegion { rect: icon, action: Action::ToggleMute, drag: false });
        let x = icon.x + icon.w + 8.0;
        let bar = RectF { x, y: y - 6.0, w: r.x + r.w - 10.0 - x, h: 12.0 };
        p.slider(bar, level, if muted { theme.subtext } else { accent });
        // A taller grab area than the bar; x and width must match the bar.
        hits.push(HitRegion { rect: RectF { y: bar.y - 5.0, h: bar.h + 10.0, ..bar }, action: Action::VolumeBar, drag: true });
    }

    /// Album art (or a placeholder): glowing in the accent while playing,
    /// darker while paused, with a badge of bars on its corner that move
    /// with the music (`phase`).
    pub(super) fn draw_art(&self, p: &mut Painter, art: RectF, accent: Rgba, phase: Option<f32>) {
        let theme = p.theme.clone();
        if phase.is_some() {
            p.glow(art.x + art.w / 2.0, art.y + art.h / 2.0, art.w * 0.9, Rgba(accent.0, accent.1, accent.2, GLOW_ALPHA));
        }
        match &self.art {
            Some(bmp) => p.image(bmp, art, ART_RADIUS),
            _ => {
                p.round_rect(art, ART_RADIUS, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14));
                p.icon(GLYPH_MUSIC, art, 28.0, theme.subtext);
            }
        }
        if phase.is_none() {
            p.round_rect(art, ART_RADIUS, Rgba(0, 0, 0, PAUSED_SHADE));
        }
        let ring = RectF { x: art.x + art.w - 22.0, y: art.y + art.h - 22.0, w: 30.0, h: 30.0 };
        p.round_rect(ring, 10.0, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, 0xFF));
        let badge = ring.inset(3.0);
        p.round_rect(badge, 8.0, accent);
        let ink = ink_on(accent);
        let (bar_w, gap, tall) = (2.6, 2.4, badge.h * 0.56);
        let x0 = badge.x + (badge.w - 3.0 * bar_w - 2.0 * gap) / 2.0;
        let bottom = badge.y + (badge.h + tall) / 2.0;
        for (i, h) in eq_bars(phase).into_iter().enumerate() {
            let x = x0 + i as f32 * (bar_w + gap);
            p.round_rect(RectF { x, y: bottom - tall * h, w: bar_w, h: tall * h }, bar_w / 2.0, ink);
        }
    }
}
