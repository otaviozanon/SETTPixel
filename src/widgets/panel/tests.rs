//! Tests for the Widgets panel.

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
fn the_closed_island_countdown_marks_a_paused_timer() {
    let mut w = WidgetsPanel::new();
    assert_eq!(w.countdown(), None);
    w.timer = Timer { state: State::Running { end: now_ms() + 90_000 }, seconds: 300, run: 1 };
    let running = w.countdown().expect("running");
    assert!(!running.paused);
    w.timer = Timer { state: State::Paused { left: 90_000 }, seconds: 300, run: 1 };
    assert_eq!(w.countdown(), Some(crate::panels::Countdown { text: "1:30".into(), paused: true }));
    w.timer = Timer { state: State::Done, seconds: 300, run: 1 };
    assert_eq!(w.countdown(), None);
}

#[test]
fn the_finished_timer_offers_one_more_minute_and_dismiss() {
    let mut w = WidgetsPanel::new();
    w.timer = Timer { state: State::Done, seconds: 300, run: 1 };
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("widgets-timer-done", 300, 200, |p| {
        w.draw_timer(p, RectF { x: 0.0, y: 0.0, w: 300.0, h: 200.0 }, &mut hits);
    });
    assert!(hits.iter().any(|h| h.action == Action::Widget(WidgetAction::AddMinute)));
    assert!(hits.iter().any(|h| h.action == Action::Widget(WidgetAction::Stop)));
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
