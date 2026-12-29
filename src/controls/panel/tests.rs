//! Tests for Quick Controls.

use super::*;
use super::detail::*;
use super::draw::*;

#[test]
fn quick_tiles_stay_compact_however_tall_the_island_is() {
    // #57: short, wide buttons like Windows' quick settings, centred.
    let tall = super::RectF { x: 300.0, y: 40.0, w: 330.0, h: 260.0 };
    let cells = super::draw::tile_cells(tall);
    assert_eq!(cells.len(), super::TILES_PER_PAGE);
    for c in &cells {
        assert!(c.h - super::LABEL_H <= super::TILE_BTN_MAX_H, "button {} tall", c.h - super::LABEL_H);
        assert!(c.x >= tall.x && c.x + c.w <= tall.x + tall.w - super::DOTS_W + 0.01);
        assert!(c.y >= tall.y && c.y + c.h <= tall.y + tall.h + 0.01);
    }
    let (top, bottom) = (cells[0].y - tall.y, tall.y + tall.h - (cells[5].y + cells[5].h));
    assert!((top - bottom).abs() < 1.0, "centred: {top} above, {bottom} below");
}

#[test]
fn quick_tiles_shrink_to_fit_a_short_island() {
    let short = super::RectF { x: 0.0, y: 0.0, w: 300.0, h: 120.0 };
    let cells = super::draw::tile_cells(short);
    assert!(cells.iter().all(|c| c.y >= 0.0 && c.y + c.h <= 120.0 + 0.01));
    assert!(cells[0].h - super::LABEL_H > 20.0, "still a button");
}


#[test]
fn a_bluetooth_list_windows_never_gives_offers_its_troubleshooter() {
    let asked = ControlsState { list_ready: false, ..state() };
    assert_eq!(detail_empty(DetailKind::Bluetooth, &asked), "Looking…");
    assert_eq!(detail_help(DetailKind::Bluetooth, &asked), None);
    let slow = ControlsState { list_slow: true, ..asked.clone() };
    assert!(detail_empty(DetailKind::Bluetooth, &slow).starts_with("Windows hasn't found"));
    assert_eq!(detail_help(DetailKind::Bluetooth, &slow), Some(("Troubleshoot", "ms-settings:troubleshoot")));
    // Wi-Fi waits for the location question instead.
    assert_eq!(detail_help(DetailKind::Wifi, &slow), None);
    // A late list replaces it.
    let late = ControlsState { list_ready: true, ..slow };
    assert_eq!(detail_help(DetailKind::Bluetooth, &late), None);
}

fn state() -> ControlsState {
    ControlsState {
        volume: Some((0.2, false)),
        mic_muted: Some(false),
        brightness: Some(0.5),
        wifi: Some(true),
        wifi_name: Some("Home".into()),
        bluetooth: Some(false),
        ..ControlsState::default()
    }
}

#[test]
fn slider_values_go_out_at_most_every_33ms_but_always_on_release() {
    assert!(should_send(None, 1000, false));
    assert!(!should_send(Some(1000), 1020, false));
    assert!(should_send(Some(1000), 1033, false));
    assert!(should_send(Some(1000), 1001, true));
}

#[test]
fn incoming_state_keeps_the_value_being_dragged() {
    let got = merged(state(), Some((Slider::Volume, 0.8)));
    assert_eq!(got.volume, Some((0.8, false)));
    assert_eq!(got.brightness, Some(0.5));
    let got = merged(state(), Some((Slider::Brightness, 0.1)));
    assert_eq!(got.brightness, Some(0.1));
    assert_eq!(merged(state(), None), state());
}

#[test]
fn volume_icon_follows_level_and_mute() {
    assert_eq!(volume_glyph(0.5, true), GLYPH_MUTE);
    assert_eq!(volume_glyph(0.0, false), GLYPH_MUTE);
    assert_eq!(volume_glyph(0.1, false), GLYPH_VOLUME[1]);
    assert_eq!(volume_glyph(1.0, false), GLYPH_VOLUME[3]);
}

#[test]
fn tiles_follow_windows_order_on_two_pages_without_power_mode() {
    let t = tiles(&state());
    let ids: Vec<TileId> = t.iter().map(|t| t.id).collect();
    assert_eq!(
        ids,
        [
            TileId::Wifi,
            TileId::Bluetooth,
            TileId::Airplane,
            TileId::Accessibility,
            TileId::EnergySaver,
            TileId::LiveCaptions,
            TileId::NightLight,
            TileId::Hotspot,
            TileId::Nearby,
            TileId::Cast,
            TileId::Project,
            TileId::Mic,
        ]
    );
    assert_eq!(pages(t.len()), 2);
}

#[test]
fn wifi_tile_shows_the_network_name_only_while_on() {
    assert_eq!(tiles(&state())[0].label, "Home");
    let off = ControlsState { wifi: Some(false), ..state() };
    assert_eq!(tiles(&off)[0].label, "Wi-Fi");
    assert_eq!(tiles(&off)[0].state, TileState::Off);
}

#[test]
fn missing_hardware_is_greyed_and_a_flip_does_nothing() {
    let mut st = state();
    assert_eq!(tiles(&st)[7].state, TileState::Missing);
    assert_eq!(flip(&mut st, TileId::Hotspot), None);
    assert_eq!(flip(&mut st, TileId::Bluetooth), Some(ControlAction::Bluetooth(true)));
    assert_eq!(st.bluetooth, Some(true));
    assert_eq!(flip(&mut st, TileId::Mic), Some(ControlAction::MicMute(true)));
}

#[test]
fn wifi_page_puts_the_connected_network_first_with_disconnect() {
    use super::super::wifi::WifiNet;
    let st = ControlsState {
        networks: vec![
            WifiNet { ssid: "Home".into(), bars: 4, secure: true, connected: true },
            WifiNet { ssid: "Cafe".into(), bars: 2, secure: false, connected: false },
        ],
        ..state()
    };
    let rows = detail_rows(DetailKind::Wifi, &st, Some("Cafe"));
    assert_eq!(rows[0].control, RowControl::Button("Disconnect"));
    assert_eq!(rows[0].sub.as_deref(), Some("Connected, secured"));
    assert!(rows[0].selected);
    assert_eq!(rows[1].control, RowControl::Button("Connect"));
    assert_eq!(rows[1].sub.as_deref(), Some("Working on it…"));
    assert_eq!(rows[1].action, Some(CtlAction::WifiRow(1)));
}

#[test]
fn a_connected_bluetooth_device_shows_its_battery_beside_connected() {
    use super::super::bluetooth::BtDevice;
    let dev = |name: &str, connected| BtDevice { address: name.into(), name: name.into(), connected, audio: true };
    let st = ControlsState { bt_devices: vec![dev("Buds", true), dev("Speaker", false)], bt_connected: Some(("Buds".into(), Some(80))), ..state() };
    let rows = detail_rows(DetailKind::Bluetooth, &st, None);
    assert_eq!(rows[0].sub.as_deref(), Some("Connected \u{00B7} 80%"));
    assert_eq!(rows[1].sub.as_deref(), Some("Paired"));
    // Not known yet: just connected.
    let unknown = ControlsState { bt_connected: Some(("Buds".into(), None)), ..st };
    assert_eq!(detail_rows(DetailKind::Bluetooth, &unknown, None)[0].sub.as_deref(), Some("Connected"));
}

#[test]
fn project_page_lists_four_modes_and_marks_the_current_one() {
    let st = ControlsState { project: Some(ProjectMode::Extend), ..state() };
    let rows = detail_rows(DetailKind::Project, &st, None);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows.iter().filter(|r| r.selected).map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Extend"]);
}

#[test]
fn accessibility_page_has_switches_and_skips_missing_items() {
    let mut st = state();
    st.access.magnifier = Some(true);
    st.access.sticky_keys = Some(false);
    let rows = detail_rows(DetailKind::Accessibility, &st, None);
    let got: Vec<(&str, RowControl)> = rows.iter().map(|r| (r.title.as_str(), r.control.clone())).collect();
    assert_eq!(got, [("Magnifier", RowControl::Switch(true)), ("Sticky keys", RowControl::Switch(false))]);
}

#[test]
fn the_more_arrow_opens_a_page_for_wifi_bluetooth_accessibility_cast_and_project() {
    for id in [TileId::Wifi, TileId::Bluetooth, TileId::Accessibility, TileId::Cast, TileId::Project] {
        assert!(detail_kind_of(id).is_some(), "{id:?}");
    }
    assert_eq!(detail_kind_of(TileId::EnergySaver), None);
}

#[test]
fn energy_saver_is_a_switch_that_flips_in_place_not_a_settings_link() {
    let mut st = ControlsState { energy_saver: Some(false), ..state() };
    assert_eq!(tiles(&st)[4].kind, TileKind::Switch);
    assert_eq!(flip(&mut st, TileId::EnergySaver), Some(ControlAction::EnergySaver(true)));
    assert_eq!(st.energy_saver, Some(true));
}

#[test]
fn battery_icon_tracks_level_and_charging() {
    assert_eq!(battery_glyph(100, false), GLYPH_BATTERY_FULL);
    assert_eq!(battery_glyph(83, true), char::from_u32(GLYPH_CHARGING_0 + 8).unwrap());
    assert_eq!(battery_glyph(4, false), char::from_u32(GLYPH_BATTERY_0).unwrap());
}

#[test]
fn a_charging_battery_is_green_on_every_theme() {
    let cfg = crate::config::Config::default();
    for (name, theme) in &cfg.themes {
        assert_eq!(battery_color(false, theme), theme.text, "{name}");
        let want = if name == "light" { CHARGING_ON_LIGHT } else { CHARGING };
        assert_eq!(battery_color(true, theme), want, "{name}");
    }
}

#[test]
#[ignore = "a picture for the README"]
fn picture_controls() {
    let mut c = ControlsPanel::new();
    c.state = Some(ControlsState {
        volume: Some((0.62, false)),
        brightness: Some(0.8),
        bluetooth: Some(true),
        airplane: Some(false),
        energy_saver: Some(false),
        night_light: Some(true),
        hotspot: Some(false),
        nearby: Some(false),
        battery: Some((84, false)),
        outputs: vec![crate::controls::audio::Output { id: String::new(), name: "Speakers".into(), default: true }],
        ..state()
    });
    crate::ui::painter::shot::tab(PanelId::Controls, |p, area, hits| c.draw(p, area, hits));
}

/// A desktop PC on a cable: no radios, battery, microphone or brightness.
#[test]
fn a_pc_without_any_of_it_shows_grey_tiles_that_do_nothing() {
    let mut c = ControlsPanel::new();
    c.state = Some(ControlsState { volume: Some((0.4, false)), ..ControlsState::default() });
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("controls-bare", 528, 202, |p| c.draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 }, &mut hits));
    let has = |a: CtlAction| hits.iter().any(|h| matches!(&h.action, Action::Ctl(b) if *b == a));
    for id in [TileId::Wifi, TileId::Bluetooth, TileId::Airplane, TileId::EnergySaver] {
        assert!(!has(CtlAction::Toggle(id)) && !has(CtlAction::More(id)), "{id:?}");
    }
    assert!(has(CtlAction::Toggle(TileId::LiveCaptions)));
    // What there is fills the first places.
    let order = present_first(tiles(c.state.as_ref().unwrap()));
    let ids: Vec<TileId> = order.iter().take(5).map(|t| t.id).collect();
    assert_eq!(ids, [TileId::Accessibility, TileId::LiveCaptions, TileId::Cast, TileId::Project, TileId::Wifi]);
}

#[test]
fn the_brightness_slider_has_room_below_it_in_its_card() {
    // The open island's usual left column (the default 260 tall island).
    let left = RectF { x: 0.0, y: 0.0, w: 220.0, h: 166.0 };
    let (v, b) = left_cards(left);
    assert_eq!(v.h, VOLUME_CARD_H, "no empty space under the output");
    assert_eq!(b.y + b.h, left.y + left.h);
    // The slider's knob stands out of its bar: it keeps clear of the edge.
    assert!(b.h - BRIGHTNESS_BODY_H >= 2.0 * CARD_PAD, "{}", b.h);
}

#[test]
fn the_screen_chip_shows_only_with_two_screens_and_switches_them() {
    use crate::controls::display::Screen;
    let mut c = ControlsPanel::new();
    let mut hits = Vec::new();
    let area = RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 };
    let switch = |hits: &Vec<HitRegion>| hits.iter().any(|h| matches!(&h.action, Action::Ctl(CtlAction::SwitchScreen)));
    c.state = Some(ControlsState { brightness: Some(0.5), screen: Some(Screen::BuiltIn), screens: 1, ..state() });
    crate::ui::painter::shot::take("controls-one-screen", 528, 202, |p| c.draw(p, area, &mut hits));
    assert!(!switch(&hits));
    hits.clear();
    c.state = Some(ControlsState { brightness: Some(0.5), screen: Some(Screen::External(0)), screens: 2, ..state() });
    crate::ui::painter::shot::take("controls-two-screens", 528, 202, |p| c.draw(p, area, &mut hits));
    assert!(switch(&hits));
    assert_eq!(screen_name(Screen::External(1)), "Screen 2");
}

#[test]
fn the_apps_list_scrolls_only_when_the_pointer_is_over_it() {
    let mut c = ControlsPanel::new();
    c.apps_open = true;
    c.apps_list = RectF { x: 10.0, y: 20.0, w: 100.0, h: 80.0 };
    c.on_hover(50.0, 50.0);
    assert!(c.on_wheel(-120));
    assert_eq!(c.apps_scroll, WHEEL_STEP);
    c.set_scroll(12.0);
    assert_eq!(c.apps_scroll, 12.0);
    // Outside the list the wheel stays with the tiles.
    c.on_hover(300.0, 50.0);
    assert!(!c.on_wheel(-120));
    assert_eq!(c.apps_scroll, 12.0);
    // A closed list ignores the scrollbar.
    c.apps_open = false;
    c.set_scroll(50.0);
    assert_eq!(c.apps_scroll, 12.0);
}

#[test]
fn an_app_slider_being_dragged_keeps_its_place() {
    let app = |level| crate::controls::audio::AppVolume { key: "k".into(), name: "App".into(), level, muted: false };
    let incoming = ControlsState { apps: vec![app(0.1)], ..state() };
    assert_eq!(merged(incoming, Some((Slider::App(0), 0.7))).apps[0].level, 0.7);
}
