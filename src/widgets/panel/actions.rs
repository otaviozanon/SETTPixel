//! Widgets state, panel hooks and user actions.

use super::*;
use super::store;

impl WidgetsPanel {
    /// Follows the settings; another place makes the old report worthless.
    pub(super) fn follow(&mut self, ctx: &Ctx) {
        let w = &ctx.cfg.widgets;
        self.units = w.units;
        if self.place != w.place.trim() {
            self.place = w.place.trim().to_string();
            self.report = None;
            self.trouble = None;
            self.asked = None;
        }
    }

    pub(super) fn ask(&mut self, ctx: &Ctx) {
        if self.place.is_empty() || !stale(self.asked, self.trouble.is_some(), now_ms()) {
            return;
        }
        self.asked = Some(now_ms());
        self.waiting = true;
        weather::fetch(self.place.clone(), ctx.tx.clone());
    }

    pub(super) fn stop_editing(&mut self) {
        self.editing = false;
        self.field.release();
    }

    pub(super) fn start_timer_seconds(&mut self, seconds: u32, ctx: &Ctx) {
        self.stop_editing();
        self.timer = self.timer.start_seconds(seconds.max(1), now_ms());
        timer::wait(self.timer, ctx.tx.clone());
        self.save_timer();
    }

    /// The wheel under a point of the island, if any.
    pub(super) fn wheel_at(&self, x: f32, y: f32) -> Option<usize> {
        self.wheel_areas.iter().position(|r| r.w > 0.0 && r.contains(x, y))
    }

    pub(super) fn turn_wheel(&mut self, which: usize, steps: i32) {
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
        self.save_timer();
    }

    fn save_timer(&self) {
        if self.persist {
            store::save(&self.timer, self.pomodoro, self.minute_pick, self.second_pick);
        }
    }

    pub(super) fn wheel_moving(&self) -> bool {
        (self.minute_anim - self.minute_target).abs() > 0.005 || (self.second_anim - self.second_target).abs() > 0.005
    }

    pub(super) fn save_place(&mut self, place: String, ctx: &Ctx) {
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
                self.save_timer();
            }
            WidgetAction::Stop => {
                self.timer = self.timer.stop();
                self.pomodoro = None;
                self.save_timer();
            }
            WidgetAction::AddMinute => {
                self.pomodoro = None;
                self.start_timer_seconds(60, ctx);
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
                self.save_timer();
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

    fn countdown(&self) -> Option<crate::panels::Countdown> {
        let left = self.timer.left(now_ms())?;
        Some(crate::panels::Countdown { text: left_text(left), paused: matches!(self.timer.state, State::Paused { .. }) })
    }
}
