//! Drawing the Widgets tab: weather and timer tiles.

use super::*;

impl WidgetsPanel {
    pub(super) fn draw_weather(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, RADIUS, faint(theme.text, TILE_ALPHA));
        let inner = r.inset(PAD);
        match &self.report {
            Some(w) if !self.editing => self.draw_report(p, inner, w, &theme, hits),
            _ => self.draw_ask(p, inner, &theme, hits),
        }
    }

    pub(super) fn draw_report(&self, p: &mut Painter, r: RectF, w: &Report, theme: &Theme, hits: &mut Vec<HitRegion>) {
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
    pub(super) fn draw_ask(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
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

    pub(super) fn draw_timer(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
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
            let add = RectF { x: cx - 49.0, y: y + 2.0, w: 58.0, h: 28.0 };
            button(p, add, WidgetAction::AddMinute, hits);
            let st = TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
            p.text(tr("+1 min"), add, &st);
            let check = b(cx + 33.0);
            button(p, check, WidgetAction::Stop, hits);
            p.icon(GLYPH_DONE, check, 13.0, theme.text);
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
    pub(super) fn draw_minutes(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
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
}
