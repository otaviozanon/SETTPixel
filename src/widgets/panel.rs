//! The Widgets tab: three tiles side by side.

mod actions;
mod draw;
mod store;

use std::f32::consts::TAU;

use windows::Foundation::Numerics::Vector2;

use super::sky::{self, Sky};
use super::timer::{self, State, Timer, left_text, now_ms};
use super::weather::{self, DAYS, DayAhead, Report, Trouble, degrees, degrees_unit};
use crate::config::{Rgba, TempUnit, Theme};
use crate::events::{AppEvent, EventSender};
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
    AddMinute,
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
    /// True only for the panel the app started with `resume` (not unit tests).
    persist: bool,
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

    /// Starts the panel with the timer, Pomodoro phase and custom wheel picks
    /// saved by a past run.
    pub fn resume(tx: EventSender, widgets: &crate::config::WidgetsCfg) -> Self {
        let mut panel = Self::new();
        panel.persist = true;
        let mut expired = false;
        if let Some(saved) = store::load(now_ms(), store::unix_ms()) {
            expired = saved.expired;
            if let Some(timer) = saved.timer {
                if matches!(timer.state, State::Running { .. }) {
                    timer::wait(timer, tx);
                }
                if expired {
                    panel.popups.push(PopupKind::Timer { seconds: timer.seconds });
                    crate::sound::play_timer(widgets.timer_volume, &widgets.timer_sound);
                }
                panel.timer = timer;
                panel.pomodoro = saved.pomodoro;
            }
            if let Some(m) = saved.minute_pick {
                panel.minute_pick = m;
                panel.minute_anim = m as f32;
                panel.minute_target = m as f32;
            }
            if let Some(s) = saved.second_pick {
                panel.second_pick = s;
                panel.second_anim = s as f32;
                panel.second_target = s as f32;
            }
        }
        if expired {
            store::save(&panel.timer, panel.pomodoro, panel.minute_pick, panel.second_pick);
        }
        panel
    }
}

#[cfg(test)]
mod tests;
