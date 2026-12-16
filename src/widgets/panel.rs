//! The Widgets tab: three tiles side by side.

use std::f32::consts::TAU;

use windows::Foundation::Numerics::Vector2;

use super::sky::{self, Sky};
use super::timer::{self, State, Timer, left_text, now_ms};
use super::weather::{self, DAYS, DayAhead, Report, Trouble, degrees, degrees_unit};
use crate::config::{Rgba, TempUnit, Theme};
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::settings::edit::{save_key, toml_string};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const GAP: f32 = 8.0;
/// The tab's width: weather on the left, a large timer on the right.
const WEATHER_SHARE: f32 = 0.55;
/// Never narrower than this, so its wheels and ring still fit.
const TIMER_MIN_W: f32 = 150.0;
/// Room above the quick minutes for the timer's name and the Pomodoro button.
const TIMER_HEAD: f32 = 30.0;
/// The quick minute buttons and the Apple-style wheels, in steps (seconds).
const MINUTES: [u32; 4] = [5, 15, 25, 60];
const WHEEL_STEP_PX: f32 = 12.0;
const WHEEL_ROWS: u32 = 60;
/// Time constant of a wheel's roll, and its frame time while moving.
const WHEEL_TAU_MS: f32 = 70.0;
const WHEEL_FRAME_MS: u32 = 16;
/// The pause and stop buttons under the ring, and their distance from its middle.
const TIMER_BUTTON: f32 = 32.0;
const BUTTON_SPREAD: f32 = 19.0;
const PAD: f32 = 14.0;
const RADIUS: f32 = 16.0;
const TILE_ALPHA: u8 = 0x12;
const BUTTON_ALPHA: u8 = 0x1C;
const TICK_MS: u32 = 1000;
const FRESH_MS: u64 = 30 * 60_000;
/// After a failure, opening the tab again tries once more.
const RETRY_MS: u64 = 20_000;
/// The countdown ring at most; a narrow tile gets a smaller one.
const RING: f32 = 104.0;
const RING_W: f32 = 6.0;

const GLYPH_EDIT: char = '\u{E70F}';
const GLYPH_PAUSE: char = '\u{E769}';
const GLYPH_PLAY: char = '\u{E768}';
const GLYPH_STOP: char = '\u{E711}';
const GLYPH_DONE: char = '\u{E73E}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PomodoroPhase {
    Focus,
    Break,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetAction {
    /// Type (another) place for the weather.
    EditPlace,
    SwitchUnit,
    Start(u32),
    StartSelected,
    StartPomodoro,
    PauseOrGoOn,
    Stop,
}

#[derive(Default)]
pub struct WidgetsPanel {
    /// The place from the settings, as typed.
    place: String,
    units: TempUnit,
    field: Field,
    editing: bool,
    report: Option<Report>,
    trouble: Option<Trouble>,
    /// When the weather was last asked for, and whether an answer is due.
    asked: Option<u64>,
    waiting: bool,
    timer: Timer,
    /// Some while the timer is a Pomodoro: focus and break alternate.
    pomodoro: Option<PomodoroPhase>,
    popups: Vec<PopupKind>,
    /// The two wheels for a custom timer: minutes and seconds, 0..59.
    minute_pick: u32,
    second_pick: u32,
    /// Where each wheel is drawn between values, rolling towards its target.
    minute_anim: f32,
    minute_target: f32,
    second_anim: f32,
    second_target: f32,
    wheel_frame_ms: u64,
    wheel_areas: [RectF; 2],
    wheel_hover: Option<usize>,
    wheel_drag: Option<(usize, f32)>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn style(size: f32, weight: u16, color: Rgba) -> TextStyle {
    TextStyle { size, weight, color, ..TextStyle::default() }
}

fn button(p: &mut Painter, r: RectF, a: WidgetAction, hits: &mut Vec<HitRegion>) {
    let c = faint(p.theme.text, BUTTON_ALPHA);
    p.round_rect(r, r.h.min(r.w) / 2.0, c);
    hits.push(HitRegion { rect: r, action: Action::Widget(a), drag: false });
}

/// Points round a circle from the top, clockwise, for `part` (0..=1) of it.
fn arc(cx: f32, cy: f32, r: f32, part: f32) -> Vec<Vector2> {
    const STEPS: f32 = 96.0;
    let n = (STEPS * part.clamp(0.0, 1.0)).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let (sin, cos) = (TAU * part.clamp(0.0, 1.0) * i as f32 / n as f32).sin_cos();
            Vector2 { x: cx + r * sin, y: cy - r * cos }
        })
        .collect()
}

/// The weather and timer side by side across `area`.
fn columns(area: RectF) -> (RectF, RectF) {
    let room = area.w - GAP;
    let timer_w = (room * (1.0 - WEATHER_SHARE)).max(TIMER_MIN_W);
    let weather = RectF { w: room - timer_w, ..area };
    let timer = RectF { x: weather.x + weather.w + GAP, w: timer_w, ..area };
    (weather, timer)
}

/// Where the timer's idle pieces go: quick minute buttons (when there is
/// room), the minute and second wheels, and Start.
struct TimerIdle {
    quick: Vec<RectF>,
    wheels: [RectF; 2],
    start: RectF,
}

fn timer_idle_layout(inner: RectF) -> TimerIdle {
    let gap = 4.0;
    let with_quick = inner.h >= 150.0;
    let head = if with_quick { TIMER_HEAD } else { 20.0 };
    let mut y = inner.y + head;
    let mut quick = Vec::new();
    if with_quick {
        let w = (inner.w - 3.0 * gap) / 4.0;
        quick = (0..4).map(|i| RectF { x: inner.x + i as f32 * (w + gap), y, w, h: 22.0 }).collect();
        y += 22.0 + gap;
    }
    let start_h = 26.0;
    let start_y = inner.y + inner.h - start_h;
    let wheels_h = (start_y - gap - y).max(36.0);
    let wheel_w = (inner.w - 8.0) / 2.0;
    let wheels = [RectF { x: inner.x, y, w: wheel_w, h: wheels_h }, RectF { x: inner.x + wheel_w + 8.0, y, w: wheel_w, h: wheels_h }];
    let start = RectF { x: inner.x + (inner.w - 68.0) / 2.0, y: start_y, w: 68.0, h: start_h };
    TimerIdle { quick, wheels, start }
}

/// A wheel's value after moving `steps` rows (wrapping round 0..59).
fn wheel_after(value: u32, steps: i32) -> u32 {
    (value as i32 + steps).rem_euclid(WHEEL_ROWS as i32) as u32
}

/// The Pomodoro focus and break lengths in minutes, kept sane.
fn pomodoro_minutes(ctx: &Ctx) -> (u32, u32) {
    let w = &ctx.cfg.widgets;
    (w.pomodoro_focus.clamp(1, 240), w.pomodoro_break.clamp(1, 120))
}

/// The next Pomodoro phase after `now`, and its length in seconds:
/// focus leads to a break, a break back to focus.
fn pomodoro_next(now: PomodoroPhase, focus_min: u32, break_min: u32) -> (PomodoroPhase, u32) {
    match now {
        PomodoroPhase::Focus => (PomodoroPhase::Break, break_min.saturating_mul(60)),
        PomodoroPhase::Break => (PomodoroPhase::Focus, focus_min.saturating_mul(60)),
    }
}

/// One time-based step of a wheel rolling towards `target`.
fn ease_wheel(anim: f32, target: f32, dt_ms: f32) -> f32 {
    if (target - anim).abs() < 0.01 {
        return target;
    }
    let k = 1.0 - (-dt_ms.max(0.0) / WHEEL_TAU_MS).exp();
    let next = anim + (target - anim) * k;
    if (target - next).abs() < 0.01 { target } else { next }
}

/// A wheel row's size, weight and fade by its distance from the centre row.
fn wheel_row_style(distance: f32) -> (f32, u16, u8) {
    let d = distance.min(2.5);
    if d <= 1.0 {
        let t = d;
        let size = 17.0 + (12.5 - 17.0) * t;
        let weight = if t < 0.35 { 600 } else { 500 };
        let alpha = 0xFF as f32 + (0x99 as f32 - 0xFF as f32) * t;
        (size, weight, alpha.round() as u8)
    } else {
        let t = (d - 1.0) / 1.5;
        let size = 12.5 + (11.0 - 12.5) * t;
        let alpha = 0x99 as f32 * (1.0 - t);
        (size, 400, alpha.round() as u8)
    }
}

/// The countdown ring: as big as it may be, with room below for its buttons.
fn ring_size(inner: RectF) -> f32 {
    RING.min(inner.w).min(inner.h - TIMER_BUTTON - GAP).max(0.0)
}

/// Whether to ask for the weather again on opening the tab.
fn stale(asked: Option<u64>, failed: bool, now: u64) -> bool {
    let keep = if failed { RETRY_MS } else { FRESH_MS };
    asked.is_none_or(|t| now.saturating_sub(t) >= keep)
}

impl WidgetsPanel {
    pub fn new() -> Self {
        Self { minute_pick: 5, minute_anim: 5.0, minute_target: 5.0, ..Self::default() }
    }

    /// Follows the settings; another place makes the old report worthless.
    fn follow(&mut self, ctx: &Ctx) {
        let w = &ctx.cfg.widgets;
        self.units = w.units;
        if self.place != w.place.trim() {
            self.place = w.place.trim().to_string();
            self.report = None;
            self.trouble = None;
            self.asked = None;
        }
    }

    fn ask(&mut self, ctx: &Ctx) {
        if self.place.is_empty() || !stale(self.asked, self.trouble.is_some(), now_ms()) {
            return;
        }
        self.asked = Some(now_ms());
        self.waiting = true;
        weather::fetch(self.place.clone(), ctx.tx.clone());
    }

    fn stop_editing(&mut self) {
        self.editing = false;
        self.field.release();
    }

    fn start_timer_seconds(&mut self, seconds: u32, ctx: &Ctx) {
        self.stop_editing();
        self.timer = self.timer.start_seconds(seconds.max(1), now_ms());
        timer::wait(self.timer, ctx.tx.clone());
    }

    /// The wheel under a point of the island, if any.
    fn wheel_at(&self, x: f32, y: f32) -> Option<usize> {
        self.wheel_areas.iter().position(|r| r.w > 0.0 && r.contains(x, y))
    }

    fn turn_wheel(&mut self, which: usize, steps: i32) {
        if steps == 0 {
            return;
        }
        if which == 0 {
            self.minute_pick = wheel_after(self.minute_pick, steps);
            self.minute_target += steps as f32;
        } else {
            self.second_pick = wheel_after(self.second_pick, steps);
            self.second_target += steps as f32;
        }
    }

    fn wheel_moving(&self) -> bool {
        (self.minute_anim - self.minute_target).abs() > 0.005 || (self.second_anim - self.second_target).abs() > 0.005
    }

    fn draw_weather(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, RADIUS, faint(theme.text, TILE_ALPHA));
        let inner = r.inset(PAD);
        match &self.report {
            Some(w) if !self.editing => self.draw_report(p, inner, w, &theme, hits),
            _ => self.draw_ask(p, inner, &theme, hits),
        }
    }

    fn draw_report(&self, p: &mut Painter, r: RectF, w: &Report, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let head = RectF { h: 18.0, w: r.w - 22.0, ..r };
        p.text(&w.place, head, &style(12.5, 600, theme.text));
        let edit = RectF { x: r.x + r.w - 20.0, y: r.y - 2.0, w: 22.0, h: 22.0 };
        p.icon(GLYPH_EDIT, edit, 11.0, theme.subtext);
        hits.push(HitRegion { rect: edit, action: Action::Widget(WidgetAction::EditPlace), drag: false });

        let f = weather::fahrenheit(self.units, &w.country);
        let temp = RectF { y: r.y + 19.0, w: r.w - 62.0, h: 50.0, ..r };
        p.text(&degrees_unit(w.now, f), temp, &style(38.0, 600, theme.text));
        hits.push(HitRegion { rect: temp, action: Action::Widget(WidgetAction::SwitchUnit), drag: false });
        sky::draw(p, RectF { x: r.x + r.w - 58.0, y: r.y + 18.0, w: 58.0, h: 58.0 }, w.sky, w.is_day);
        let words = trf("{}, feels like {}", &[&tr(w.words), &degrees(w.feels, f)]);
        p.text(&words, RectF { y: r.y + 70.0, h: 16.0, ..r }, &style(11.5, 400, theme.text));
        let span = |d: &DayAhead| format!("{} – {}", degrees(d.low, f), degrees(d.high, f));
        if let Some(today) = w.days.first() {
            p.text(&trf("Today {} to {}", &[&degrees(today.low, f), &degrees(today.high, f)]), RectF { y: r.y + 86.0, h: 16.0, ..r }, &style(11.5, 400, theme.subtext));
        }

        let cw = r.w / DAYS as f32;
        let small = TextStyle { align: Align::Center, ..style(11.0, 600, theme.subtext) };
        for (i, d) in w.days.iter().skip(1).take(DAYS).enumerate() {
            let c = RectF { x: r.x + i as f32 * cw, y: r.y + 109.0, w: cw, h: r.h - 109.0 };
            p.text(&d.day.text("ddd"), RectF { h: 16.0, ..c }, &small);
            sky::draw(p, RectF { y: c.y + 18.0, h: 26.0, ..c }, d.sky, true);
            p.text(&span(d), RectF { y: c.y + 47.0, h: 16.0, ..c }, &TextStyle { color: theme.text, ..small });
        }
    }

    /// No weather yet: ask for a place, or say what is going on.
    fn draw_ask(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
        sky::draw(p, RectF { y: r.y + 4.0, h: 56.0, ..r }, Sky::Partly, true);
        let mid = |size, weight, color| TextStyle { align: Align::Center, ..style(size, weight, color) };
        p.text(tr("Weather"), RectF { y: r.y + 66.0, h: 20.0, ..r }, &mid(14.0, 600, theme.text));
        let loading = self.waiting && !self.editing;
        let note = match self.trouble {
            _ if loading => tr("Looking outside…"),
            _ if self.editing => tr("Press Enter to save"),
            Some(Trouble::NoSuchPlace) => tr("No place by that name"),
            Some(Trouble::Offline) => tr("The weather service didn't answer"),
            None => tr("Type your town to see it here"),
        };
        p.text(note, RectF { y: r.y + 86.0, h: 18.0, ..r }, &mid(11.5, 400, theme.subtext));
        if loading {
            return;
        }
        let f = RectF { y: r.y + 120.0, h: 30.0, ..r };
        p.round_rect(f, f.h / 2.0, faint(theme.text, if self.field.active() { 0x2C } else { BUTTON_ALPHA }));
        let hint = if self.place.is_empty() { tr("Town or city") } else { self.place.as_str() };
        self.field.draw(p, RectF { x: f.x + 14.0, w: f.w - 28.0, ..f }, hint, 12.5);
        hits.push(HitRegion { rect: f, action: Action::Widget(WidgetAction::EditPlace), drag: false });
    }

    fn draw_timer(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        if self.timer.state == State::Idle {
            self.draw_minutes(p, r, hits);
            return;
        }
        self.wheel_areas = [RectF::default(); 2];
        self.wheel_hover = None;
        let theme = p.theme.clone();
        p.round_rect(r, RADIUS, faint(theme.text, TILE_ALPHA));
        let inner = r.inset(PAD);
        let mid = |size, weight, color| TextStyle { align: Align::Center, ..style(size, weight, color) };
        let now = now_ms();
        let done = self.timer.state == State::Done;
        let ring = ring_size(inner);
        let (cx, cy) = (inner.x + inner.w / 2.0, inner.y + ring / 2.0 + 2.0);
        let radius = (ring - RING_W) / 2.0;
        p.stroke(&arc(cx, cy, radius, 1.0), RING_W, faint(theme.accent, if done { 0xFF } else { 0x30 }));
        if !done && self.timer.fraction(now) > 0.0 {
            p.stroke(&arc(cx, cy, radius, self.timer.fraction(now)), RING_W, theme.accent);
        }
        let face = RectF { x: cx - ring / 2.0, y: cy - 16.0, w: ring, h: 32.0 };
        // A smaller ring takes smaller numbers.
        let k = ring / RING;
        if done {
            // "Acabou" fits; a longer word would shrink to stay inside the ring.
            let word = tr("Time's up");
            let base = 14.0 * k.max(0.85);
            let tw = p.text_width(word, &mid(base, 600, theme.text));
            let size = if tw > ring - 12.0 { (base * (ring - 12.0) / tw).max(9.0) } else { base };
            p.text(word, face, &mid(size, 600, theme.text));
        } else {
            let left = self.timer.left(now).unwrap_or(0);
            let size = if left > 3_600_000 { 16.0 } else { 20.0 } * k.max(0.75);
            p.text(&left_text(left), face, &TextStyle { mono: true, ..mid(size, 600, theme.text) });
            if let Some(phase) = self.pomodoro {
                let (word, color) = match phase {
                    PomodoroPhase::Focus => ("Focus", theme.accent),
                    PomodoroPhase::Break => ("Break", theme.text),
                };
                let st = mid((10.5 * k.max(0.8)).min(10.5), 600, color);
                p.text(tr(word), RectF { x: cx - ring / 2.0, y: cy + 17.0, w: ring, h: 14.0 }, &st);
            }
        }
        let y = inner.y + inner.h - TIMER_BUTTON;
        let b = |x: f32| RectF { x: x - TIMER_BUTTON / 2.0, y, w: TIMER_BUTTON, h: TIMER_BUTTON };
        if done {
            button(p, b(cx), WidgetAction::Stop, hits);
            p.icon(GLYPH_DONE, b(cx), 13.0, theme.text);
        } else {
            let running = matches!(self.timer.state, State::Running { .. });
            button(p, b(cx - BUTTON_SPREAD), WidgetAction::PauseOrGoOn, hits);
            p.icon(if running { GLYPH_PAUSE } else { GLYPH_PLAY }, b(cx - BUTTON_SPREAD), 13.0, theme.text);
            button(p, b(cx + BUTTON_SPREAD), WidgetAction::Stop, hits);
            p.icon(GLYPH_STOP, b(cx + BUTTON_SPREAD), 12.0, theme.text);
        }
    }

    /// No timer running: quick minutes, then Apple-style minute and second
    /// wheels that roll under the pointer, and Start.
    fn draw_minutes(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, RADIUS, faint(theme.text, TILE_ALPHA));
        let inner = r.inset(PAD);
        let mid = |size, weight, color| TextStyle { align: Align::Center, ..style(size, weight, color) };
        let layout = timer_idle_layout(inner);
        // Pomodoro: one click starts a 25 / 5 cycle (lengths from Settings).
        let pomo = tr("Pomodoro");
        let pst = style(10.5, 600, theme.accent);
        let pw = p.text_width(pomo, &pst).ceil() + 20.0;
        let pbtn = RectF { x: inner.x + inner.w - pw, y: inner.y, w: pw, h: 20.0 };
        p.round_rect(pbtn, 10.0, faint(theme.accent, 0x26));
        p.text(pomo, pbtn, &TextStyle { align: Align::Center, ..pst });
        hits.push(HitRegion { rect: pbtn, action: Action::Widget(WidgetAction::StartPomodoro), drag: false });
        p.text(tr("Timer"), RectF { x: inner.x, y: inner.y, w: (pbtn.x - inner.x - 4.0).max(0.0), h: 18.0 }, &style(13.0, 600, theme.text));
        for (m, b) in MINUTES.iter().zip(layout.quick.iter()) {
            p.round_rect(*b, b.h / 2.0, faint(theme.text, BUTTON_ALPHA));
            p.text(&format!("{m} {}", tr("min")), *b, &mid(11.0, 600, theme.text));
            hits.push(HitRegion { rect: *b, action: Action::Widget(WidgetAction::Start(*m)), drag: false });
        }
        self.wheel_areas = layout.wheels;
        // Roll the wheels towards their picked values, in real elapsed time.
        let now = now_ms();
        let dt = if self.wheel_frame_ms == 0 { WHEEL_FRAME_MS as f32 } else { now.saturating_sub(self.wheel_frame_ms).clamp(1, 50) as f32 };
        self.wheel_frame_ms = now;
        self.minute_anim = ease_wheel(self.minute_anim, self.minute_target, dt);
        self.second_anim = ease_wheel(self.second_anim, self.second_target, dt);
        let body0 = RectF { y: layout.wheels[0].y + 12.0, h: layout.wheels[0].h - 12.0, ..layout.wheels[0] };
        let band = RectF {
            x: layout.wheels[0].x,
            y: body0.y + body0.h / 2.0 - 13.0,
            w: layout.wheels[1].x + layout.wheels[1].w - layout.wheels[0].x,
            h: 26.0,
        };
        p.round_rect(band, 13.0, faint(theme.text, 0x18));
        let values = [self.minute_anim, self.second_anim];
        let labels = [tr("min"), tr("sec")];
        let lab = TextStyle { size: 9.5, weight: 600, color: faint(theme.subtext, 0xCC), align: Align::Center, ..TextStyle::default() };
        for k in 0..2 {
            let wheel = layout.wheels[k];
            p.text(labels[k], RectF { x: wheel.x, y: wheel.y, w: wheel.w, h: 12.0 }, &lab);
            let body = RectF { y: wheel.y + 12.0, h: wheel.h - 12.0, ..wheel };
            let cy = body.y + body.h / 2.0;
            let step = ((body.h - 26.0) / 4.0).clamp(14.0, 22.0);
            let base = values[k].floor() as i32;
            p.push_clip(body);
            for off in -3..=3 {
                let value = base + off;
                let at = value as f32 - values[k];
                let d = at.abs();
                if d >= 2.5 {
                    continue;
                }
                let (size, weight, alpha) = wheel_row_style(d);
                let row_h = size + 5.0;
                let y = cy + at * step - row_h / 2.0;
                let st = TextStyle { size, weight, color: faint(theme.text, alpha), align: Align::Center, mono: true, ..TextStyle::default() };
                p.text(&format!("{:02}", value.rem_euclid(WHEEL_ROWS as i32)), RectF { x: body.x, y, w: body.w, h: row_h }, &st);
            }
            p.pop_clip();
        }
        let total = self.minute_pick * 60 + self.second_pick;
        let (fill, ink) = if total > 0 {
            (theme.accent, Rgba(0x10, 0x10, 0x12, 0xFF))
        } else {
            (faint(theme.text, 0x22), faint(theme.subtext, 0xCC))
        };
        p.round_rect(layout.start, layout.start.h / 2.0, fill);
        let st = TextStyle { size: 11.5, weight: 600, color: ink, align: Align::Center, ..TextStyle::default() };
        p.text(tr("Start"), layout.start, &st);
        if total > 0 {
            hits.push(HitRegion { rect: layout.start, action: Action::Widget(WidgetAction::StartSelected), drag: false });
        }
    }

    fn save_place(&mut self, place: String, ctx: &Ctx) {
        match save_key("widgets", "place", &toml_string(&place)) {
            Ok(_) => {
                self.place = place;
                self.report = None;
                self.trouble = None;
                self.asked = None;
                self.ask(ctx);
            }
            Err(e) => log::debug(&e),
        }
    }
}

impl Panel for WidgetsPanel {
    fn id(&self) -> PanelId {
        PanelId::Widgets
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.follow(ctx);
        self.ask(ctx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.stop_editing();
        self.wheel_drag = None;
        self.wheel_hover = None;
        self.wheel_areas = [RectF::default(); 2];
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let (weather, timer) = columns(area);
        self.wheel_areas = [RectF::default(); 2];
        self.draw_weather(p, weather, hits);
        self.draw_timer(p, timer, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Widget(a) = a else { return false };
        match a {
            WidgetAction::EditPlace => {
                if !self.editing {
                    self.editing = true;
                    self.field.text.clear();
                }
                self.field.focus(ctx.hwnd);
            }
            WidgetAction::SwitchUnit => {
                let country = self.report.as_ref().map_or("", |r| r.country.as_str());
                let to = if weather::fahrenheit(self.units, country) { TempUnit::Celsius } else { TempUnit::Fahrenheit };
                match save_key("widgets", "units", &toml_string(to.name())) {
                    Ok(_) => self.units = to,
                    Err(e) => log::debug(&e),
                }
            }
            WidgetAction::Start(m) => {
                self.pomodoro = None;
                self.start_timer_seconds(m * 60, ctx);
            }
            WidgetAction::StartSelected => {
                let seconds = self.minute_pick * 60 + self.second_pick;
                if seconds > 0 {
                    self.pomodoro = None;
                    self.start_timer_seconds(seconds, ctx);
                }
            }
            WidgetAction::StartPomodoro => {
                let (focus, _) = pomodoro_minutes(ctx);
                self.pomodoro = Some(PomodoroPhase::Focus);
                self.start_timer_seconds(focus * 60, ctx);
            }
            WidgetAction::PauseOrGoOn => {
                self.timer = self.timer.pause_or_go_on(now_ms());
                timer::wait(self.timer, ctx.tx.clone());
            }
            WidgetAction::Stop => {
                self.timer = self.timer.stop();
                self.pomodoro = None;
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Weather { place, answer } if *place == self.place => {
                self.waiting = false;
                match answer {
                    Ok(r) => {
                        self.report = Some(r.clone());
                        self.trouble = None;
                    }
                    Err(t) => self.trouble = Some(*t),
                }
                true
            }
            AppEvent::TimerEnded(run) => {
                let Some(t) = self.timer.ended(*run) else { return false };
                if let Some(phase) = self.pomodoro {
                    let (focus, rest) = pomodoro_minutes(ctx);
                    let (next, seconds) = pomodoro_next(phase, focus, rest);
                    let (title, detail) = match phase {
                        PomodoroPhase::Focus => (tr("Focus finished"), trf("Break for {} min", &[&rest])),
                        PomodoroPhase::Break => (tr("Break finished"), trf("Back to focus for {} min", &[&focus])),
                    };
                    self.popups.push(PopupKind::Note { glyph: '\u{E916}', title: title.to_string(), detail });
                    self.pomodoro = Some(next);
                    self.timer = t.start_seconds(seconds, now_ms());
                    timer::wait(self.timer, ctx.tx.clone());
                } else {
                    self.timer = t;
                    self.popups.push(PopupKind::Timer { seconds: t.seconds });
                }
                crate::sound::play_timer(ctx.cfg.widgets.timer_volume, &ctx.cfg.widgets.timer_sound);
                true
            }
            _ => false,
        }
    }

    fn tick_ms(&self) -> Option<u32> {
        Some(if self.wheel_moving() { WHEEL_FRAME_MS } else { TICK_MS })
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if !self.field.active() {
            return false;
        }
        match c {
            '\r' => {
                let text = self.field.text.trim().to_string();
                self.stop_editing();
                if !text.is_empty() {
                    self.save_place(text, ctx);
                }
            }
            '\u{1b}' => self.stop_editing(),
            c => self.field.type_char(c),
        }
        true
    }

    fn holds_open(&self) -> bool {
        self.field.has_keyboard()
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.wheel_hover = self.wheel_at(x, y);
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        let Some(which) = self.wheel_hover else { return false };
        let steps = if delta > 0 { 1 } else if delta < 0 { -1 } else { 0 };
        if steps != 0 {
            self.turn_wheel(which, steps);
        }
        true
    }

    fn on_press(&mut self, x: f32, y: f32, _ctx: &mut Ctx) -> bool {
        let Some(which) = self.wheel_at(x, y) else { return false };
        self.wheel_drag = Some((which, y));
        self.wheel_hover = Some(which);
        true
    }

    fn on_press_move(&mut self, _x: f32, y: f32) {
        let Some((which, last)) = self.wheel_drag else { return };
        let dy = last - y;
        let steps = (dy / WHEEL_STEP_PX).trunc() as i32;
        if steps != 0 {
            self.turn_wheel(which, steps);
            self.wheel_drag = Some((which, last - steps as f32 * WHEEL_STEP_PX));
        }
    }

    fn on_press_end(&mut self, _let_go: bool, _ctx: &mut Ctx) -> bool {
        self.wheel_drag.take().is_some()
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    fn countdown(&self) -> Option<String> {
        matches!(self.timer.state, State::Running { .. }).then(|| left_text(self.timer.left(now_ms()).unwrap_or(0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_widgets_share_the_tab_weather_and_a_large_timer() {
        let area = RectF { x: 10.0, y: 0.0, w: 528.0, h: 200.0 };
        let (w, t) = super::columns(area);
        let share = |r: RectF| r.w / (area.w - super::GAP);
        assert!((share(w) - 0.55).abs() < 0.01, "weather {}", share(w));
        assert!((share(t) - 0.45).abs() < 0.01, "timer {}", share(t));
        assert!((w.x - area.x).abs() < 0.01 && (t.x - (w.x + w.w + super::GAP)).abs() < 0.01);
        assert!((t.x + t.w - (area.x + area.w)).abs() < 0.01, "fills the tab");
    }

    #[test]
    fn the_timer_keeps_room_for_its_wheels_on_a_narrow_island() {
        let (_, t) = super::columns(RectF { x: 0.0, y: 0.0, w: 420.0, h: 200.0 });
        assert!(t.w >= super::TIMER_MIN_W);
    }

    #[test]
    fn the_quick_buttons_sit_above_the_wheels_and_start_below_them() {
        let inner = RectF { x: 10.0, y: 20.0, w: 200.0, h: 170.0 };
        let l = timer_idle_layout(inner);
        assert_eq!(l.quick.len(), 4);
        assert!(l.quick.iter().all(|q| q.y >= inner.y + super::TIMER_HEAD && q.y + q.h <= l.wheels[0].y));
        assert!(l.wheels.iter().all(|w| w.y + w.h <= l.start.y));
        assert!(l.wheels[0].x + l.wheels[0].w <= l.wheels[1].x);
        // On a short island the quick row makes way for the wheels.
        let short = timer_idle_layout(RectF { x: 0.0, y: 0.0, w: 200.0, h: 110.0 });
        assert!(short.quick.is_empty());
        assert!(short.wheels.iter().all(|w| w.h >= 36.0 && w.y + w.h <= short.start.y));
    }

    #[test]
    fn a_wheel_wraps_round_zero_and_fifty_nine() {
        assert_eq!(wheel_after(59, 1), 0);
        assert_eq!(wheel_after(0, -1), 59);
        assert_eq!(wheel_after(5, 10), 15);
        assert_eq!(wheel_after(2, -4), 58);
    }

    #[test]
    fn scrolling_or_dragging_a_wheel_turns_the_picked_value() {
        let mut w = WidgetsPanel::new();
        w.wheel_areas = [RectF { x: 0.0, y: 0.0, w: 50.0, h: 60.0 }, RectF { x: 60.0, y: 0.0, w: 50.0, h: 60.0 }];
        w.on_hover(25.0, 30.0);
        assert!(w.on_wheel(120));
        assert_eq!(w.minute_pick, 6);
        assert!(w.on_wheel(-120));
        assert_eq!(w.minute_pick, 5);
        w.wheel_hover = Some(1);
        assert!(w.on_wheel(120));
        assert_eq!(w.second_pick, 1);
        // Dragging the second wheel up by one step adds a second.
        w.wheel_drag = Some((1, 100.0));
        w.on_press_move(0.0, 100.0 - super::WHEEL_STEP_PX);
        assert_eq!(w.second_pick, 2);
    }

    #[test]
    fn pomodoro_alternates_focus_and_break() {
        assert_eq!(pomodoro_next(PomodoroPhase::Focus, 25, 5), (PomodoroPhase::Break, 300));
        assert_eq!(pomodoro_next(PomodoroPhase::Break, 25, 5), (PomodoroPhase::Focus, 1500));
        assert_eq!(pomodoro_next(PomodoroPhase::Focus, 50, 10), (PomodoroPhase::Break, 600));
    }

    #[test]
    fn a_wheel_rolls_smoothly_towards_its_picked_value() {
        let mut w = WidgetsPanel::new();
        assert!(!w.wheel_moving());
        assert_eq!(w.tick_ms(), Some(TICK_MS));
        w.turn_wheel(0, 1);
        assert_eq!(w.minute_pick, 6);
        assert!(w.wheel_moving(), "the drawing lags behind the pick while it rolls");
        assert_eq!(w.tick_ms(), Some(WHEEL_FRAME_MS));
        let a = ease_wheel(5.0, 6.0, WHEEL_FRAME_MS as f32);
        assert!(a > 5.0 && a < 6.0, "{a}");
        assert_eq!(ease_wheel(5.99, 6.0, 16.0), 6.0, "snaps at the end");
        w.minute_anim = w.minute_target;
        assert!(!w.wheel_moving());
        assert_eq!(w.tick_ms(), Some(TICK_MS));
        // Rows shrink and fade away from the centre.
        let (s0, _, a0) = wheel_row_style(0.0);
        let (s1, _, a1) = wheel_row_style(1.0);
        let (s2, _, a2) = wheel_row_style(2.0);
        let (_, _, a_edge) = wheel_row_style(2.5);
        assert!(s0 > s1 && s1 > s2 && a0 > a1 && a1 > a2 && a2 > a_edge && a_edge == 0);
    }

    #[test]
    fn the_idle_timer_offers_quick_starts_wheels_and_start() {
        let mut w = WidgetsPanel::new();
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("widgets-timer-wheels", 300, 200, |p| {
            w.draw_minutes(p, RectF { x: 0.0, y: 0.0, w: 300.0, h: 200.0 }, &mut hits);
        });
        let starts: Vec<u32> = hits.iter().filter_map(|h| if let Action::Widget(WidgetAction::Start(m)) = h.action { Some(m) } else { None }).collect();
        assert_eq!(starts, super::MINUTES);
        assert!(hits.iter().any(|h| h.action == Action::Widget(WidgetAction::StartSelected)));
        assert!(hits.iter().any(|h| h.action == Action::Widget(WidgetAction::StartPomodoro)), "Pomodoro is one click away");
        assert!(w.wheel_areas.iter().all(|r| r.w > 0.0 && r.h > 0.0));
        // 0:00 has nothing to start.
        w.minute_pick = 0;
        w.second_pick = 0;
        hits.clear();
        crate::ui::painter::shot::take("widgets-timer-zero", 300, 200, |p| {
            w.draw_minutes(p, RectF { x: 0.0, y: 0.0, w: 300.0, h: 200.0 }, &mut hits);
        });
        assert!(!hits.iter().any(|h| h.action == Action::Widget(WidgetAction::StartSelected)));
    }

    #[test]
    fn the_running_timer_ring_fits_its_narrower_tile() {
        let inner = RectF { x: 0.0, y: 0.0, w: 120.0, h: 170.0 };
        let ring = super::ring_size(inner);
        assert!(ring <= inner.w && ring <= super::RING);
        assert!(ring + super::TIMER_BUTTON + super::GAP <= inner.h, "room for its buttons");
    }

    #[test]
    fn weather_is_asked_again_after_half_an_hour_or_sooner_after_a_failure() {
        assert!(stale(None, false, 0));
        assert!(!stale(Some(0), false, FRESH_MS - 1));
        assert!(stale(Some(0), false, FRESH_MS));
        assert!(!stale(Some(0), true, RETRY_MS - 1));
        assert!(stale(Some(0), true, RETRY_MS));
    }

    #[test]
    fn the_ring_starts_at_the_top_and_ends_where_its_part_ends() {
        let near = |p: Vector2, x: f32, y: f32| (p.x - x).abs() < 0.01 && (p.y - y).abs() < 0.01;
        let quarter = arc(0.0, 0.0, 10.0, 0.25);
        assert!(near(quarter[0], 0.0, -10.0) && near(*quarter.last().unwrap(), 10.0, 0.0));
        assert!(near(*arc(0.0, 0.0, 10.0, 1.0).last().unwrap(), 0.0, -10.0));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_widgets() {
        use super::super::sky::Sky;
        use super::super::weather::DayAhead;
        let day = |n: u8, sky, high, low| DayAhead { day: crate::calendar::dates::Day { year: 2026, month: 12, day: n }, sky, high, low };
        let days = vec![day(7, Sky::Partly, 9.0, 3.0), day(8, Sky::Clear, 11.0, 2.0), day(9, Sky::Rain, 8.0, 5.0), day(10, Sky::Cloudy, 7.0, 4.0), day(11, Sky::Snow, 1.0, -3.0)];
        let report = Report { place: "Lisbon".into(), country: "PT".into(), now: 8.0, feels: 6.0, sky: Sky::Partly, words: "Partly cloudy", is_day: true, days };
        let mut w = WidgetsPanel { report: Some(report), place: "Lisbon".into(), ..WidgetsPanel::new() };
        crate::ui::painter::shot::tab(PanelId::Widgets, |p, area, hits| w.draw(p, area, hits));
    }
}
