//! The Quick Controls tab, laid out like Windows' quick settings: volume
//! (with the output device) and brightness on the left, two pages of
//! tiles on the right, battery and a settings button underneath. The work
//! runs on a service thread that exists only while the tab is open.

mod actions;
mod detail;
mod draw;

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::access::AccessItem;
use super::bluetooth;
use super::project::{self, ProjectMode};
use super::service::{ControlAction, ControlsState, DetailKind, Service};
use super::system::KEYS_CAST;
use crate::i18n::{tr, trf};
use crate::config::{Rgba, Theme};
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slider {
    Volume,
    Brightness,
    /// The level of the app in that row of the apps list.
    App(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileId {
    Wifi,
    Bluetooth,
    Airplane,
    Accessibility,
    EnergySaver,
    LiveCaptions,
    NightLight,
    Hotspot,
    Nearby,
    Cast,
    Project,
    Mic,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CtlAction {
    /// A slider's region; dragging it reports `Slide`.
    Slider(Slider),
    /// Dragged to a fraction; `true` when released.
    Slide(Slider, f32, bool),
    SpeakerMute,
    /// The brightness card's screen chip: the next screen.
    SwitchScreen,
    ShowOutputs,
    PickOutput(usize),
    /// Opens or closes the list of apps with their own levels.
    ShowApps,
    /// The tile's switch.
    Toggle(TileId),
    /// The tile's › part, or a tile that opens something.
    More(TileId),
    Page(usize),
    Settings,
    /// Back from an in-island page to the tiles.
    Back,
    Rescan,
    /// The page's "More … settings" link.
    MoreSettings,
    /// The button under an empty page's text (see `detail_help`).
    Help,
    WifiRow(usize),
    BtRow(usize),
    AccessRow(AccessItem),
    ProjectRow(ProjectMode),
    CastRow,
}

/// What sits at the right end of a page row.
#[derive(Clone, Debug, PartialEq)]
pub enum RowControl {
    None,
    Switch(bool),
    Button(&'static str),
}

/// One row of an in-island page (a network, a device, a switch).
#[derive(Clone, Debug, PartialEq)]
pub struct DetailRow {
    pub glyph: char,
    pub title: String,
    pub sub: Option<String>,
    /// Highlighted like Windows' connected or current row.
    pub selected: bool,
    pub control: RowControl,
    pub action: Option<CtlAction>,
}

/// How a tile looks: on (accent), off, or not on this PC (greyed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileState {
    On,
    Off,
    Missing,
}

/// What clicking a tile does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileKind {
    /// The whole tile switches.
    Switch,
    /// Left part switches, › opens more (Wi-Fi, Bluetooth).
    Split,
    /// Opens something; `true` draws a ›.
    Open(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileSpec {
    pub id: TileId,
    pub glyph: char,
    pub label: String,
    pub state: TileState,
    pub kind: TileKind,
}

pub const TILES_PER_PAGE: usize = 6;
/// Slider updates go out at most this often while dragging (~30 Hz).
const SEND_EVERY_MS: u64 = 33;
const GAP: f32 = 8.0;
/// The round button or icon at the top of the volume and brightness cards.
const CARD_ICON: f32 = 26.0;
const CARD_GLYPH: f32 = 12.0;
const CARD_PAD: f32 = 8.0;
/// Between the rows inside those cards.
const ROW_GAP: f32 = 5.0;
const BAR_H: f32 = 16.0;
const CHIP_H: f32 = 24.0;
/// The volume card's contents: icon and heading, slider, then the output.
const VOLUME_CARD_H: f32 = CARD_PAD + CARD_ICON + ROW_GAP + BAR_H + ROW_GAP + CHIP_H + CARD_PAD;
/// The brightness card's: icon and heading over its slider.
const BRIGHTNESS_BODY_H: f32 = CARD_ICON + ROW_GAP + BAR_H;
const CARD_RADIUS: f32 = 14.0;
const TILE_RADIUS: f32 = 10.0;
const LABEL_H: f32 = 20.0;
/// A quick tile's button is never taller than this, so a big island keeps
/// short, wide buttons like Windows' quick settings (#57).
const TILE_BTN_MAX_H: f32 = 48.0;
/// Between the two rows of tiles (the label sits under each button).
const TILE_ROW_GAP: f32 = 6.0;
const FOOT_H: f32 = 22.0;
/// The button under an empty page's text.
const HELP_W: f32 = 120.0;
const HELP_H: f32 = 28.0;
const DOTS_W: f32 = 14.0;
const ROW_H: f32 = 28.0;
/// An app's row in the apps list: its name over its slider.
const APP_ROW_H: f32 = 38.0;
/// The button beside the output chip that opens the apps list.
const APPS_BTN: f32 = 28.0;
const DETAIL_ROW_H: f32 = 42.0;
const HEAD_H: f32 = 30.0;
const WHEEL_STEP: f32 = 42.0;
const DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const ON_ICON: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);
const GLYPH_MUTE: char = '\u{E74F}';
const GLYPH_VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
const GLYPH_SUN: char = '\u{E706}';
const GLYPH_SWITCH: char = '\u{E8AB}';
/// The brightness card's screen chip.
const SCREEN_CHIP_W: f32 = 96.0;
const SCREEN_CHIP_H: f32 = 22.0;
const GLYPH_SPEAKERS: char = '\u{E7F5}';
const GLYPH_CHEVRON: char = '\u{E76C}';
const GLYPH_BACK: char = '\u{E72B}';
const GLYPH_APPS: char = '\u{E71D}';
const GLYPH_CHECK: char = '\u{E73E}';
const GLYPH_GEAR: char = '\u{E713}';
const GLYPH_REFRESH: char = '\u{E72C}';
const GLYPH_BATTERY_FULL: char = '\u{E83F}';
const GLYPH_BATTERY_0: u32 = 0xE850;
const GLYPH_CHARGING_0: u32 = 0xE85A;
const GLYPH_CHARGING_9: char = '\u{E83E}';
const GLYPH_CHARGING_FULL: char = '\u{EA93}';
/// A charging battery is green, as on a phone; darker on a light theme,
/// where the bright one would be faint.
const CHARGING: Rgba = Rgba(0x34, 0xC7, 0x59, 0xFF);
const CHARGING_ON_LIGHT: Rgba = Rgba(0x24, 0x8A, 0x3D, 0xFF);

/// Whether a slider value goes out now: always on release, otherwise at
/// most every `SEND_EVERY_MS`.
pub fn should_send(last: Option<u64>, now: u64, done: bool) -> bool {
    done || last.is_none_or(|t| now.saturating_sub(t) >= SEND_EVERY_MS)
}

/// A fresh state from the service, keeping the value under the pointer so a
/// slider being dragged doesn't jump back.
pub fn merged(mut incoming: ControlsState, dragging: Option<(Slider, f32)>) -> ControlsState {
    match dragging {
        Some((Slider::Volume, v)) => incoming.volume = incoming.volume.map(|(_, m)| (v, m)),
        Some((Slider::Brightness, v)) => incoming.brightness = incoming.brightness.map(|_| v),
        Some((Slider::App(i), v)) => {
            if let Some(a) = incoming.apps.get_mut(i) {
                a.level = v;
            }
        }
        None => {}
    }
    incoming
}

fn switch(v: Option<bool>) -> TileState {
    match v {
        Some(true) => TileState::On,
        Some(false) => TileState::Off,
        None => TileState::Missing,
    }
}

/// The tiles in Windows' order (Microphone last), as the state shows them.
pub fn tiles(st: &ControlsState) -> Vec<TileSpec> {
    let t = |id, glyph, label: &str, state, kind| TileSpec { id, glyph, label: label.to_string(), state, kind };
    let wifi_label = st.wifi_name.as_deref().filter(|_| st.wifi == Some(true)).unwrap_or(tr("Wi-Fi"));
    let mic = match st.mic_muted {
        Some(m) => switch(Some(!m)),
        None => TileState::Missing,
    };
    vec![
        t(TileId::Wifi, '\u{E701}', wifi_label, switch(st.wifi), TileKind::Split),
        t(TileId::Bluetooth, '\u{E702}', &bluetooth::tile_label(st.bluetooth, st.bt_connected.as_ref(), tr("Bluetooth")), switch(st.bluetooth), TileKind::Split),
        t(TileId::Airplane, '\u{E709}', tr("Airplane mode"), switch(st.airplane), TileKind::Switch),
        t(TileId::Accessibility, '\u{E776}', tr("Accessibility"), TileState::Off, TileKind::Open(true)),
        t(TileId::EnergySaver, '\u{EC0A}', tr("Energy saver"), switch(st.energy_saver), TileKind::Switch),
        t(TileId::LiveCaptions, '\u{ED1E}', tr("Live captions"), switch(Some(st.live_captions)), TileKind::Switch),
        t(TileId::NightLight, '\u{E708}', tr("Night light"), switch(st.night_light), TileKind::Switch),
        t(TileId::Hotspot, '\u{E704}', tr("Mobile hotspot"), switch(st.hotspot), TileKind::Switch),
        t(TileId::Nearby, '\u{E72D}', tr("Nearby sharing"), switch(st.nearby), TileKind::Switch),
        t(TileId::Cast, '\u{EC15}', tr("Cast"), TileState::Off, TileKind::Open(true)),
        t(TileId::Project, '\u{EBC6}', tr("Project"), TileState::Off, TileKind::Open(true)),
        t(TileId::Mic, if st.mic_muted == Some(true) { '\u{EC54}' } else { '\u{E720}' }, tr("Microphone"), mic, TileKind::Switch),
    ]
}

/// What this PC doesn't have goes to the end; the rest keeps its order.
fn present_first(mut all: Vec<TileSpec>) -> Vec<TileSpec> {
    all.sort_by_key(|t| t.state == TileState::Missing);
    all
}

/// The service call for flipping a tile, and the new value to show.
fn flip(st: &mut ControlsState, id: TileId) -> Option<ControlAction> {
    fn toggle(v: &mut Option<bool>) -> Option<bool> {
        let on = !(*v)?;
        *v = Some(on);
        Some(on)
    }
    Some(match id {
        TileId::Wifi => ControlAction::Wifi(toggle(&mut st.wifi)?),
        TileId::Bluetooth => ControlAction::Bluetooth(toggle(&mut st.bluetooth)?),
        TileId::Airplane => ControlAction::Airplane(toggle(&mut st.airplane)?),
        TileId::NightLight => ControlAction::NightLight(toggle(&mut st.night_light)?),
        TileId::Hotspot => ControlAction::Hotspot(toggle(&mut st.hotspot)?),
        TileId::Nearby => ControlAction::Nearby(toggle(&mut st.nearby)?),
        TileId::EnergySaver => ControlAction::EnergySaver(toggle(&mut st.energy_saver)?),
        TileId::Mic => ControlAction::MicMute(toggle(&mut st.mic_muted)?),
        TileId::LiveCaptions => {
            st.live_captions = !st.live_captions;
            ControlAction::LiveCaptions(st.live_captions)
        }
        TileId::Accessibility | TileId::Cast | TileId::Project => return None,
    })
}

fn percent(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as i32)
}

pub(crate) fn volume_glyph(level: f32, muted: bool) -> char {
    if muted || level <= 0.0 {
        return GLYPH_MUTE;
    }
    GLYPH_VOLUME[((level * 3.0).ceil() as usize).min(3)]
}

pub(crate) fn battery_glyph(pct: u8, charging: bool) -> char {
    let tenth = ((f32::from(pct) / 10.0).round() as u32).min(10);
    let pick = |base: u32| char::from_u32(base + tenth).unwrap_or(GLYPH_BATTERY_FULL);
    match (charging, tenth) {
        (false, 10) => GLYPH_BATTERY_FULL,
        (false, _) => pick(GLYPH_BATTERY_0),
        (true, 10) => GLYPH_CHARGING_FULL,
        (true, 9) => GLYPH_CHARGING_9,
        (true, _) => pick(GLYPH_CHARGING_0),
    }
}

/// The battery icon's colour: green while it charges, else the text's.
pub(crate) fn battery_color(charging: bool, theme: &Theme) -> Rgba {
    let Rgba(r, g, b, _) = theme.text;
    // Dark text means a light theme.
    let on_light = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b) < 128.0;
    match (charging, on_light) {
        (false, _) => theme.text,
        (true, false) => CHARGING,
        (true, true) => CHARGING_ON_LIGHT,
    }
}

fn tick_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn fade(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn pages(n: usize) -> usize {
    n.div_ceil(TILES_PER_PAGE).max(1)
}

pub struct ControlsPanel {
    service: Option<Service>,
    state: Option<ControlsState>,
    dragging: Option<(Slider, f32)>,
    last_send: Option<u64>,
    outputs_open: bool,
    apps_open: bool,
    /// How far the apps list is scrolled, its visible area, and whether the
    /// pointer is over it.
    apps_scroll: f32,
    apps_list: RectF,
    over_apps: bool,
    page: usize,
    detail: Option<DetailKind>,
    detail_scroll: f32,
    /// A network or device being connected (cleared by the next state).
    pending: Option<String>,
}


impl ControlsPanel {
    pub fn new() -> Self {
        ControlsPanel {
            service: None,
            state: None,
            dragging: None,
            last_send: None,
            outputs_open: false,
            apps_open: false,
            apps_scroll: 0.0,
            apps_list: RectF::default(),
            over_apps: false,
            page: 0,
            detail: None,
            detail_scroll: 0.0,
            pending: None,
        }
    }
}

#[cfg(test)]
mod tests;
