//! App: owns config, devices, the island visual, panels and the tray; reacts
//! to window messages and `AppEvent`s on the UI thread.
//!
//! The closed island (collapsed pill or slim line) is click-through: a 100 ms
//! poll watches the cursor and opens the island after it rests there for
//! `hover_delay_ms`. The open island takes mouse input normally.

mod events;
mod input;
mod messages;
mod panels;
mod place;
mod popups;
mod presence;
mod runtime;
mod timers;
mod view;

use std::sync::mpsc::Receiver;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::Ime::{GCS_COMPSTR, GCS_RESULTSTR, IME_COMPOSITION_STRING, ISC_SHOWUICOMPOSITIONWINDOW, ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_BACK};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, HWND_TOPMOST, KillTimer, PostMessageW, RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE,
    SPI_SETDESKWALLPAPER, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetTimer, SetWindowPos, ShowWindow, WM_CAPTURECHANGED, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_SETTINGCHANGE, WM_LBUTTONDOWN,
    WM_LBUTTONUP,
    DefWindowProcW, WM_CHAR, WM_CLIPBOARDUPDATE, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_SETCONTEXT, WM_IME_STARTCOMPOSITION, WM_CLOSE, WM_HOTKEY, WM_KEYDOWN, WM_MOUSEMOVE, WM_SYSCHAR, WM_SYSKEYUP, WM_MOUSEWHEEL, WM_MOUSEHWHEEL, WM_RBUTTONUP, WM_TIMER,
};
use windows::core::{Result, w};

use crate::i18n::{tr, trf};
use crate::config::{self, Config, ConfigHolder, Dodge, FollowMode, Rgba};
use crate::events::{
    AppEvent, EventSender, WM_APP_ANIM_DONE, WM_APP_EVENT, WM_APP_FOREGROUND, WM_APP_PICKER, WM_APP_QUIT, WM_APP_SHOW, WM_APP_TRAY,
};
use crate::layout::{RectF, RectI, SizeClass, corner_radius, frame_rect, island_rect, island_size_dip};
use crate::log;
use crate::monitors::{self, MonitorInfo};

use crate::music::panel::MusicPanel;
use crate::panels::{Ctx, Panel, PanelId, panel_order};
use crate::popups::sources::{self, AudioWatch, BluetoothWatch, WifiWatch};
use crate::popups::volume_keys::{self, VolumeKeys};
use crate::popups::{self as popup, PopupKind, PopupQueue};
use crate::presence::{HoverDwell, Presence, catch_zone, hover_zone, presence, rest_size, unseen};
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::search::panel::SearchAction;
use crate::clock;
use crate::tools::{self, News, capture, picker::{self, Picked, Picker}};
use crate::ui::hit::{Action, HitRegion, drag_action, drag_out, hit_test};
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};
use crate::ui::tabs::{TAB_ROW_HEIGHT, TabSlide, TabWheel, draw_gear, draw_tabs, draw_update, step_tab};
use crate::ui::touch::{self, Lift, TouchDrag};
use crate::update::{self, Finished, Status};
use crate::window::tray::{Tray, TrayCommand};
use crate::window::hotkeys::{Hotkeys, JOBS, Job, Refused};
use crate::window::{foreground, overlay};
use self::timers::*;

const GLYPH_UPDATE: char = '\u{E896}';
/// Pointer travel (DIP) with the button down that turns a click into a drag.
const DRAG_START_DIP: f32 = 6.0;
const WM_INPUT: u32 = 0x00FF;
const WM_POWERBROADCAST: u32 = 0x0218;
/// From Win32_UI_Controls; defined here to avoid pulling in that whole feature.
const WM_MOUSELEAVE: u32 = 0x02A3;
/// One wheel notch: a finger's swipe turns the tabs by this much.
const WHEEL_NOTCH: i32 = 120;
/// Content fades: out fast when closing, in once the shape has mostly grown.
const FADE_OUT_MS: i64 = 90;
const FADE_IN_MS: i64 = 160;
const FADE_IN_DELAY_MS: i64 = 90;

pub struct App {
    pub cfg: ConfigHolder,
    config_text: String,
    tx: EventSender,
    rx: Receiver<AppEvent>,
    dev: RenderDevice,
    visual: IslandVisual,
    /// The music's colour the island is tinted with, while it plays.
    tinted: Option<crate::config::Rgba>,
    /// Whether the island is solid now (see `solid_closed`).
    solid_now: bool,
    text: TextCache,
    monitor: MonitorInfo,
    monitor_count: usize,
    size: SizeClass,
    presence: Presence,
    dwell: HoverDwell,
    /// Where the window currently is (physical px).
    window_rect: RectI,
    /// Where the island is heading (physical px).
    target_rect: RectI,
    /// Where the island may sit: the screen less any bar along its top.
    area: RectI,
    /// The strip Windows keeps free for the island, when it does (#28).
    reserved: Option<RectI>,
    paused: bool,
    polling: bool,
    poll_ms: u32,
    /// Where the idle icon's eyes look: x and y in -1..=1, eased towards
    /// the pointer.
    gaze: (f32, f32),
    tracking_leave: bool,
    collapse_pending: bool,
    panels: Vec<Box<dyn Panel>>,
    active: usize,
    hits: Vec<HitRegion>,
    /// What the pointer is over in the open island, lit by the compositor.
    hover: crate::ui::hover::Hover,
    /// Wheel turns not yet given to the tab, and what was left of the last
    /// whole step: a turn is spread over some frames.
    wheel_pending: f32,
    wheel_carry: f32,
    /// How the open tab scrolls, from its last drawing, and where its bar is.
    scroll: Option<crate::ui::scroll::ScrollInfo>,
    /// The bar being dragged: how far into the thumb it was taken.
    bar_drag: Option<f32>,
    bar_shown: Option<RectF>,
    /// When the bar last woke (ms): moving over the tab wakes it at most this often.
    bar_woke: u64,
    /// The seek bar being dragged (DIP rect), while the button is down.
    /// A slider or seek bar being dragged: its rect and its action.
    dragging: Option<(RectF, Action)>,
    /// Looks left before the re-check timer stops.
    recheck_looks: u32,
    /// A tab pressed in the top row: which, where, and whether it has moved.
    tab_drag: Option<(PanelId, f32, bool)>,
    /// Something that can be dragged out is pressed (DIP point): moving
    /// 6 DIP does this.
    press: Option<(f32, f32, Action)>,
    /// The wheel over the tabs (or sideways) going from tab to tab.
    tab_wheel: TabWheel,
    tab_slide: TabSlide,
    /// A finger on the open island, from touch-down to lift.
    touch: Option<TouchDrag>,
    /// The active panel follows the pointer until the button is up.
    pressed_in: bool,
    /// The first half of a character that comes in two.
    half_char: Option<u16>,
    /// What a keyboard that composes (Vietnamese Telex, Chinese, Japanese) is
    /// still putting together, as typed into the field so far.
    ime_typed: String,
    popups: PopupQueue,
    /// Popups that wait until the island can show them.
    waiting: Vec<PopupKind>,
    audio: Option<AudioWatch>,
    bluetooth: Option<BluetoothWatch>,
    /// Wi-Fi networks joined and left, while their popup is on (#74).
    wifi: Option<WifiWatch>,
    /// Holds the volume keys so only the notch shows the volume popup.
    volume_keys: Option<VolumeKeys>,
    /// Opened from the dock: stays open until this tick (ms) or until the
    /// pointer arrives, as it starts far from the island.
    held_until: Option<u64>,
    brightness: Option<windows::Win32::System::Power::HPOWERNOTIFY>,
    /// The first brightness broadcast after registering is the current value.
    brightness_primed: bool,
    caps_registered: bool,
    hotkeys: Hotkeys,
    refused: Refused,
    picker: Option<Picker>,
    /// The screenshot waiting for the island to close is of the whole screen.
    shot_whole: bool,
    /// The wallpaper section a new picture comes from every day.
    daily_from: Option<crate::wallpaper::sources::Section>,
    /// The calendar was opened for want of music, not picked.
    stood_in: bool,
    tray: Tray,
    /// Explorer's "TaskbarCreated" message: its tray icon was lost.
    explorer_restarted: u32,
    /// Single-instance mutex; released early on Restart.
    mutex: HANDLE,
}

fn make_panel(id: PanelId, tx: &EventSender, widgets: &crate::config::WidgetsCfg) -> Box<dyn Panel> {
    match id {
        PanelId::Music => Box::new(MusicPanel::new(tx.clone())),
        PanelId::Ai => Box::new(crate::ai::panel::AiPanel::default()),
        PanelId::Calendar => Box::new(crate::calendar::panel::CalendarPanel::new(tx)),
        PanelId::Todo => Box::new(crate::todo::panel::TodoPanel::new()),
        PanelId::Notes => Box::new(crate::notes::panel::NotesPanel::new()),
        PanelId::Shelf => Box::new(crate::shelf::panel::ShelfPanel::new()),
        PanelId::Widgets => Box::new(crate::widgets::panel::WidgetsPanel::resume(tx.clone(), widgets)),
        PanelId::Wallpapers => Box::new(crate::wallpaper::panel::WallPanel::new()),
        PanelId::Search => Box::new(crate::search::panel::SearchPanel::new()),
        PanelId::Tools => Box::new(tools::panel::ToolsPanel::new()),
        PanelId::Clipboard => Box::new(crate::clipboard::panel::ClipPanel::new()),
        PanelId::Controls => Box::new(crate::controls::panel::ControlsPanel::new()),
    }
}

fn panel_ids(cfg: &Config) -> Vec<PanelId> {
    let order: Vec<PanelId> = panel_order(&cfg.panels);
    if order.is_empty() { vec![PanelId::Music] } else { order }
}

fn tray_visible(cfg: &Config) -> bool {
    cfg.general.show_tray_icon
}

/// Builds panels in config order, reusing existing ones (they keep their
/// state and background services).
fn arrange_panels(ids: &[PanelId], mut old: Vec<Box<dyn Panel>>, tx: &EventSender, widgets: &crate::config::WidgetsCfg) -> Vec<Box<dyn Panel>> {
    ids.iter()
        .map(|id| match old.iter().position(|p| p.id() == *id) {
            Some(i) => old.swap_remove(i),
            None => make_panel(*id, tx, widgets),
        })
        .collect()
}

fn read_config_text() -> String {
    std::fs::read_to_string(config::config_path()).unwrap_or_default()
}

impl App {
    pub fn new(cfg: Config, tx: EventSender, rx: Receiver<AppEvent>, mutex: HANDLE) -> Result<Self> {
        let hwnd = tx.hwnd();
        let dev = RenderDevice::new()?;
        let mut visual = IslandVisual::new(&dev, hwnd)?;
        visual.content_from_island();
        visual.set_theme(cfg.active_theme())?;
        let monitor = choose_monitor(&cfg).unwrap_or(MonitorInfo {
            id: String::new(),
            rect: RectI { left: 0, top: 0, right: 1920, bottom: 1080 },
            scale: 1.0,
            primary: true,
        });
        let tray = Tray::add(hwnd, tray_visible(&cfg));
        let explorer_restarted = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        crate::calendar::feeds::set_notes(cfg.calendar.notes);
        crate::music::session::set_player(&cfg.music.player);
        let panels = arrange_panels(&panel_ids(&cfg), Vec::new(), &tx, &cfg.widgets);
        config::watch::spawn(config::data_dir(), tx.clone());
        let mut app = App {
            cfg: ConfigHolder { current: cfg },
            config_text: read_config_text(),
            tx,
            rx,
            dev,
            visual,
            tinted: None,
            solid_now: false,
            text: TextCache::default(),
            monitor,
            monitor_count: monitors::enumerate().len(),
            size: SizeClass::Collapsed,
            presence: Presence::Normal,
            dwell: HoverDwell::default(),
            window_rect: RectI::default(),
            target_rect: RectI::default(),
            area: RectI::default(),
            reserved: None,
            paused: false,
            polling: false,
            poll_ms: POLL_MS,
            gaze: (0.0, 0.0),
            tracking_leave: false,
            collapse_pending: false,
            panels,
            active: 0,
            hits: Vec::new(),
            hover: Default::default(),
            wheel_pending: 0.0,
            wheel_carry: 0.0,
            scroll: None,
            bar_drag: None,
            bar_shown: None,
            bar_woke: 0,
            dragging: None,
            recheck_looks: 0,
            tab_drag: None,
            press: None,
            tab_wheel: TabWheel::default(),
            tab_slide: TabSlide::default(),
            touch: None,
            pressed_in: false,
            half_char: None,
            ime_typed: String::new(),
            popups: PopupQueue::default(),
            waiting: Vec::new(),
            audio: None,
            bluetooth: None,
            wifi: None,
            volume_keys: None,
            held_until: None,
            brightness: None,
            brightness_primed: false,
            caps_registered: false,
            hotkeys: Hotkeys::default(),
            refused: Refused::default(),
            picker: None,
            shot_whole: false,
            daily_from: None,
            stood_in: false,
            tray,
            explorer_restarted,
            mutex,
        };
        app.resize_content()?;
        overlay::set_click_through(hwnd, true);
        app.update_foreground_watch();
        app.presence = app.compute_presence();
        app.place(app.rest_size(), false)?;
        app.redraw();
        app.apply_visibility();
        app.update_sources();
        popup::osd::watch();
        app.tell_tabs();
        crate::shelf::drop::accept(hwnd, app.tx.clone());
        if let Err(e) = crate::clipboard::watch::listen(hwnd) {
            log::debug(&format!("clipboard listener failed: {e}"));
        }
        app.apply_autostart();
        app.look_at_wallpaper(false);
        app.take_panel_popups();
        match update::finish() {
            Some(Finished::New) => app.note(GLYPH_UPDATE, tr("Updated"), &trf("This is SETTPixel {}", &[&env!("CARGO_PKG_VERSION")])),
            Some(Finished::Not) => app.push_popup(PopupKind::Error(tr("The update couldn't be put in place. Nothing has changed.").into())),
            None => {}
        }
        Ok(app)
    }

    pub(super) fn now_ms() -> u64 {
        unsafe { GetTickCount64() }
    }

    pub(super) fn hwnd(&self) -> HWND {
        self.tx.hwnd()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        crate::appbar::remove(self.hwnd());
        tools::convert::end();
        foreground::stop();
        popup::osd::stop();
        if let Some(h) = self.brightness.take() {
            sources::unregister_brightness(h);
        }
        if !self.mutex.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.mutex);
            }
        }
    }
}

fn choose_monitor(cfg: &Config) -> Option<MonitorInfo> {
    let list = monitors::enumerate();
    let cursor = monitors::cursor_monitor().map(|m| m.id);
    monitors::pick_monitor(cfg.general.follow, cfg.general.fixed_monitor.as_deref(), cursor.as_deref(), &list).cloned()
}

/// Loads config at startup; on error returns defaults plus the error.
pub fn load_startup_config() -> (Config, Option<config::ConfigError>) {
    match config::parse(&read_config_text()) {
        Ok(c) => (c, None),
        Err(e) => (Config::default(), Some(e)),
    }
}

/// How long the notch, opened from the dock, waits for the pointer.
const DOCK_HOLD_MS: u64 = 5_000;

/// Whether the cursor poll runs: while the island shows, and while a
/// fullscreen app hides it on one screen, so it can follow the cursor to another.
fn polls(shown: bool, paused: bool, presence: Presence, follow: bool, monitors: usize) -> bool {
    shown || (!paused && presence == Presence::Hidden && follow && monitors > 1)
}

/// Whether an island opened from the dock is still waiting for the pointer.
fn held_open(until: Option<u64>, now: u64) -> bool {
    until.is_some_and(|t| now < t)
}

/// The tab to open with `active` last used, and whether the calendar stands
/// in for Music: it does while nothing plays, until music is back.
fn first_tab(active: usize, music: Option<usize>, calendar: Option<usize>, playing: bool, stood_in: bool) -> (usize, bool) {
    match (music, calendar) {
        (Some(m), Some(c)) if active == m && !playing => (c, true),
        (Some(m), Some(c)) if active == c && playing && stood_in => (m, false),
        _ => (active, stood_in),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::messages::{ime_steps, joined};
    use super::place::comes_to_front;
    use super::view::*;

    #[test]
    fn a_fullscreen_hidden_island_still_follows_the_cursor() {
        // Shown: always polls; paused: never; hidden on one of two screens: polls to follow.
        assert!(polls(true, false, Presence::Normal, false, 1));
        assert!(polls(false, false, Presence::Hidden, true, 2));
        assert!(!polls(false, true, Presence::Hidden, true, 2));
        assert!(!polls(false, true, Presence::Normal, true, 2));
        assert!(!polls(false, false, Presence::Hidden, false, 2));
        assert!(!polls(false, false, Presence::Hidden, true, 1));
    }

    #[test]
    fn a_composition_is_retyped_only_where_it_changed() {
        // Telex: "vie" then "viee" shows "viê", then "vieet" gives "viêt".
        assert_eq!(ime_steps("", "vie"), (0, "vie".into()));
        assert_eq!(ime_steps("vie", "viê"), (1, "ê".into()));
        assert_eq!(ime_steps("viê", "viêt"), (0, "t".into()));
        assert_eq!(ime_steps("viêt", "việt"), (2, "ệt".into()));
        assert_eq!(ime_steps("việt", ""), (4, String::new()));
        assert_eq!(ime_steps("abc", "abc"), (0, String::new()));
    }

    #[test]
    fn the_unread_badge_is_a_small_pill_centred_on_its_line() {
        // #73: smaller than the old 11 pt dot's line, round for one digit.
        let one = strip_badge_rect(10.0, 17.0, 5.0);
        assert_eq!((one.w, one.h), (STRIP_BADGE_H, STRIP_BADGE_H));
        assert!((one.y + one.h / 2.0 - 17.0).abs() < 0.01);
        let two = strip_badge_rect(10.0, 17.0, 11.0);
        assert!(two.w > two.h, "\"9+\" is a pill");
        assert_eq!(two.x, 10.0);
    }

    #[test]
    fn the_island_comes_to_the_front_when_it_opens_or_shows_a_popup() {
        // A top dock that slid out (or Windows' taskbar) may be in front of
        // it by now; Store review: it opened behind a taskbar on top.
        assert!(comes_to_front(SizeClass::Expanded, false));
        assert!(comes_to_front(SizeClass::Popup, false));
        assert!(comes_to_front(SizeClass::Level, false));
        assert!(!comes_to_front(SizeClass::Collapsed, false), "closed, it stays put");
        assert!(!comes_to_front(SizeClass::Idle, false));
        assert!(!comes_to_front(SizeClass::Expanded, true), "never over a game holding the screen (#37)");
    }

    #[test]
    fn the_middle_of_the_music_island_shows_the_title_the_clock_or_nothing() {
        // #57: with the title off, the clock may fill the empty middle.
        assert_eq!(live_middle(SizeClass::Music, true), LiveMiddle::Title);
        assert_eq!(live_middle(SizeClass::Music, false), LiveMiddle::Title);
        assert_eq!(live_middle(SizeClass::Collapsed, true), LiveMiddle::Clock);
        assert_eq!(live_middle(SizeClass::Collapsed, false), LiveMiddle::Empty);
    }

    #[test]
    fn the_clock_fits_between_the_cover_and_the_bars_of_the_closed_island() {
        let full = RectF { x: 0.0, y: 0.0, w: crate::config::IslandCfg::default().collapsed_w, h: 34.0 };
        let mid = live_title_area(full);
        let (k, _) = idle_fit(mid.w, 40.0, 30.0, 0.0);
        assert!(k >= IDLE_MIN_SCALE, "the time stays readable");
    }

    #[test]
    fn our_icon_eyes_sit_inside_the_tile_side_by_side() {
        let r = RectF { x: 10.0, y: 5.0, w: 20.0, h: 20.0 };
        let [a, b] = app_icon_eyes(r, (0.0, 0.0));
        for eye in [a, b] {
            assert!(eye.x >= r.x && eye.y >= r.y && eye.x + eye.w <= r.x + r.w && eye.y + eye.h <= r.y + r.h);
            assert!(eye.w < eye.h, "the eyes are upright rectangles");
        }
        assert!(b.x > a.x + a.w, "there is a gap between them");
        assert!(((a.x + b.x + b.w) / 2.0 - (r.x + r.w / 2.0)).abs() < 0.01, "centred");
        // They follow the gaze and still stay inside the tile at the extremes.
        let [right, _] = app_icon_eyes(r, (1.0, 0.0));
        assert!(right.x > a.x);
        for g in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            for eye in app_icon_eyes(r, g) {
                assert!(eye.x >= r.x && eye.y >= r.y && eye.x + eye.w <= r.x + r.w && eye.y + eye.h <= r.y + r.h);
            }
        }
    }

    #[test]
    fn eyes_look_towards_the_pointer_and_ease_there() {
        assert_eq!(gaze_to((100, 50), (100.0, 50.0), 90.0), (0.0, 0.0));
        assert_eq!(gaze_to((190, 50), (100.0, 50.0), 90.0), (1.0, 0.0));
        let far = gaze_to((1000, 50), (100.0, 50.0), 90.0);
        assert!((far.0 - 1.0).abs() < 0.001 && far.1.abs() < 0.001, "capped at full strength");
        let (x, y) = gaze_to((100, 140), (100.0, 50.0), 180.0);
        assert!((x * x + y * y - 0.25).abs() < 0.01 && y > 0.0, "half way down");
        let step = ease_gaze((0.0, 0.0), (1.0, 0.0));
        assert!(step.0 > 0.0 && step.0 < 1.0);
        assert_eq!(ease_gaze((0.99, 0.0), (1.0, 0.0)), (1.0, 0.0), "settles");
    }

    #[test]
    fn the_equaliser_bars_follow_the_playing_size() {
        let small = crate::config::IslandCfg { music_w: 140.0, music_h: 26.0, ..crate::config::IslandCfg::default() };
        let (x, y, h, _) = bars_spot(&small, SizeClass::Playing, 1.0);
        let (w, hgt) = crate::layout::island_size_dip(&small, SizeClass::Playing);
        assert!(x >= 0.0 && x + LIVE_BARS_W <= w, "inside the width: {x} + {LIVE_BARS_W} > {w}");
        assert!(y >= 0.0 && y + h <= hgt, "inside the height: {y} + {h} > {hgt}");
        let wide = crate::config::IslandCfg { music_w: 260.0, ..small.clone() };
        let (wx, wy, _, _) = bars_spot(&wide, SizeClass::Playing, 1.0);
        let tall = crate::config::IslandCfg { music_h: 44.0, ..small };
        let (_, ty, _, _) = bars_spot(&tall, SizeClass::Playing, 1.0);
        assert!(wx > x, "wider island moves the bars right");
        assert!(ty > y, "taller island centres the bars lower");
    }

    #[test]
    fn the_song_title_goes_between_the_cover_and_the_bars() {
        let full = RectF { x: 12.0, y: 0.0, w: 326.0, h: 34.0 };
        let t = live_title_area(full);
        assert!(t.x >= full.x + LIVE_PAD + LIVE_ART, "after the cover");
        assert!(t.x + t.w <= full.x + full.w - LIVE_PAD - LIVE_BARS_W, "before the bars");
        assert!(t.w > 200.0, "room for a title");
    }

    #[test]
    fn a_long_clock_shrinks_to_fit_then_lets_the_day_go() {
        // Fits: as it is.
        assert_eq!(idle_fit(150.0, 50.0, 40.0, 14.0), (1.0, true));
        // A little too long (Spanish "06:43 p. m." and "sab. 12 dic.", #47): smaller.
        let (k, day) = idle_fit(150.0, 70.0, 62.0, 14.0);
        assert!(day && k < 1.0 && k >= IDLE_MIN_SCALE);
        assert!((70.0 + IDLE_GAP + 62.0 + 14.0) * k <= 150.0 - 2.0 * IDLE_PAD + 0.01);
        // Far too long: the day goes, the time and dot stay whole.
        assert_eq!(idle_fit(150.0, 70.0, 140.0, 14.0), (1.0, false));
    }
    use crate::config::Rgba;

    #[test]
    fn the_tray_icon_can_be_hidden_with_or_without_the_dock() {
        let mut cfg = Config::default();
        cfg.general.show_tray_icon = false;
        // A right-click on the island has its menu (#22).
        assert!(!tray_visible(&cfg));
        cfg.general.show_tray_icon = true;
        assert!(tray_visible(&cfg));
    }

    #[test]
    fn the_thin_line_takes_the_music_colour_only_when_asked() {
        let song = Rgba(0xE0, 0xE0, 0xE0, 0xFF);
        assert_eq!(slim_glow(Some(song), true), Some(Rgba(0xE0, 0xE0, 0xE0, 0xCC)));
        assert_eq!(slim_glow(Some(song), false), None, "off: the line keeps the island's own colour");
        assert_eq!(slim_glow(None, true), None, "nothing playing");
    }

    #[test]
    fn a_solid_closed_island_hides_what_is_behind_but_the_open_one_stays_glass() {
        use crate::config::{Backdrop, Rgba, Theme};
        for size in [SizeClass::Slim, SizeClass::Idle, SizeClass::Collapsed] {
            assert!(solid_closed(true, size));
            assert!(!solid_closed(false, size));
        }
        assert!(!solid_closed(true, SizeClass::Expanded));
        let glass = Theme { tint: Rgba(0x20, 0x30, 0x40, 0x80), ..Theme::default() };
        let s = solid_of(glass.clone());
        assert_eq!((s.backdrop, s.tint), (Backdrop::Solid, Rgba(0x20, 0x30, 0x40, 0xFF)));
        assert_eq!(s.text, glass.text);
    }

    #[test]
    fn the_music_colour_is_on_the_closed_island_only() {
        let c = Some(Rgba(250, 250, 250, 255));
        for size in [SizeClass::Slim, SizeClass::Idle, SizeClass::Collapsed, SizeClass::Level, SizeClass::Popup] {
            assert_eq!(music_colour(c, true, size), c, "{size:?}");
        }
        assert_eq!(music_colour(c, true, SizeClass::Expanded), None, "open, the text must stay easy to read");
        assert_eq!(music_colour(c, false, SizeClass::Collapsed), None, "not chosen");
        assert_eq!(music_colour(None, true, SizeClass::Collapsed), None);
    }

    #[test]
    fn notch_opened_from_the_dock_waits_for_the_pointer() {
        assert!(held_open(Some(6_000), 1_000));
        assert!(!held_open(Some(6_000), 6_000));
        assert!(!held_open(None, 1_000));
    }

    #[test]
    fn the_calendar_stands_in_for_silent_music_only() {
        let (m, c) = (Some(0), Some(1));
        assert_eq!(first_tab(0, m, c, false, false), (1, true));
        assert_eq!(first_tab(1, m, c, true, true), (0, false));
        // Picked by hand, it stays; other tabs always do.
        assert_eq!(first_tab(1, m, c, true, false), (1, false));
        assert_eq!(first_tab(4, m, c, false, false), (4, false));
        assert_eq!(first_tab(0, m, None, false, false), (0, false));
    }

    #[test]
    fn characters_that_come_in_two_are_put_together() {
        let mut half = None;
        assert_eq!(joined(&mut half, u16::from(b'a')), Some('a'));
        assert_eq!(joined(&mut half, 0xD83D), None);
        assert_eq!(joined(&mut half, 0xDC4D), Some('👍'));
        assert_eq!(joined(&mut half, 0xD83D), None);
        assert_eq!(joined(&mut half, u16::from(b'b')), Some('b'));
        assert_eq!(joined(&mut half, 0xDC4D), None);
    }

    #[test]
    fn slim_line_redraws_when_the_music_colour_changes() {
        let (a, b) = (Some(Rgba(1, 2, 3, 255)), Some(Rgba(9, 9, 9, 255)));
        assert!(needs_redraw(SizeClass::Slim, true, a, b));
        assert!(needs_redraw(SizeClass::Slim, true, None, a));
        assert!(!needs_redraw(SizeClass::Slim, true, a, a));
        assert!(needs_redraw(SizeClass::Collapsed, true, a, a));
        assert!(!needs_redraw(SizeClass::Expanded, false, a, b));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_closed() {
        let theme = crate::config::Theme::default();
        crate::ui::painter::shot::clear("closed", 84, 30, |p| draw_idle(p, RectF { x: 0.0, y: 0.0, w: 84.0, h: 30.0 }, &theme, None, None, crate::config::Idle::Icon, (0.0, 0.0)));
    }
}
