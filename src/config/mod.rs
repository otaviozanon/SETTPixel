//! Configuration: types, defaults, parsing and live-reload holder.
//!
//! The config file is `<exe dir>\data\config.toml`. Every key is optional;
//! an empty file means "all defaults". Unknown keys are errors so typos are
//! reported instead of silently ignored.

pub mod accent;
pub mod watch;

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Deserializer};

use crate::wallpaper::sources::Section;
use crate::window::hotkeys::Hotkey;

/// An RGBA colour, written in the config as `"#RRGGBB"` or `"#RRGGBBAA"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn parse(s: &str) -> Option<Rgba> {
        let hex = s.strip_prefix('#')?;
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        match hex.len() {
            6 => Some(Rgba(byte(0)?, byte(2)?, byte(4)?, 0xFF)),
            8 => Some(Rgba(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgba::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!("invalid colour {s:?}, expected \"#RRGGBB\" or \"#RRGGBBAA\""))
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FollowMode {
    #[default]
    Follow,
    Primary,
    Fixed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Floating,
    /// Flush with the top edge, with curved shoulders (like a laptop notch).
    #[default]
    Hanging,
}

/// What the closed island shows while nothing is going on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Idle {
    /// Only our icon, in a small pill.
    #[default]
    Icon,
    /// The empty pill.
    Pill,
    /// A small pill with the time and the day.
    Clock,
    /// Only the thin line at the top edge.
    Line,
    /// Nothing at all, over maximised windows too: no part of the screen
    /// stays lit (OLED, #136). The pointer at the top still opens it.
    Hidden,
}

/// What the collapsed island does when a maximized window is under it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Dodge {
    /// Shrink to a thin line at the top edge; grows back on hover.
    #[default]
    Slim,
    /// Stay as the normal pill.
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    #[default]
    Glass,
    Solid,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub start_with_windows: bool,
    /// Look for new versions on GitHub.
    pub updates: bool,
    /// The tray (notification area) icon. Off: the commands it offers stay on
    /// the dock's right-click menu.
    pub show_tray_icon: bool,
    pub follow: FollowMode,
    pub fixed_monitor: Option<String>,
    /// The words' language: `system` (Windows' own), `en` or `pt-BR`.
    /// Anything else follows Windows too.
    pub language: String,
    /// Themes that don't choose an accent of their own use Windows' accent
    /// colour, and follow it when it changes. Off: the usual cyan.
    pub windows_accent: bool,
}

impl Default for General {
    fn default() -> Self {
        Self { start_with_windows: true, updates: true, show_tray_icon: true, follow: FollowMode::Follow, fixed_monitor: None, language: crate::i18n::SYSTEM.to_string(), windows_accent: false }
    }
}

/// Island geometry. All sizes are in DIPs (scaled by monitor DPI at runtime).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IslandCfg {
    pub shape: Shape,
    pub collapsed_w: f32,
    pub collapsed_h: f32,
    pub expanded_w: f32,
    pub expanded_h: f32,
    pub radius_collapsed: f32,
    pub radius_expanded: f32,
    /// Gap from the top edge; ignored when `shape = "hanging"`.
    pub top_offset: f32,
    pub collapse_delay_ms: u32,
    /// How long the pointer must rest on the closed island before it opens.
    pub hover_delay_ms: u32,
    pub hide_in_fullscreen: bool,
    pub dodge: Dodge,
    pub idle: Idle,
    pub slim_w: f32,
    pub slim_h: f32,
    /// Width and height of the closed island while music plays.
    pub music_w: f32,
    pub music_h: f32,
    /// The closed island in its theme's colour, solid: what is behind it
    /// doesn't show through (the music's colour still does).
    pub solid: bool,
    /// How solid the island and the dock are, in percent, whatever the theme
    /// says (#150). Not there: as the theme has it.
    pub opacity: Option<f32>,
    /// The closed island stays a thin line while music plays too.
    pub music_line: bool,
    /// While music plays, the closed island is wider and shows the song's
    /// title and artist between the cover and the bars (#47).
    pub music_title: bool,
    /// Windows keeps a strip at the top free for the island, so maximised
    /// and snapped windows stop below it (#28).
    pub reserve: bool,
    /// Former option: the pill followed the pointer. Kept only so older
    /// config files with this key still load; it does nothing.
    #[serde(default)]
    pub follow_mouse: bool,
}

impl Default for IslandCfg {
    fn default() -> Self {
        Self {
            shape: Shape::Hanging,
            collapsed_w: 200.0,
            collapsed_h: 34.0,
            expanded_w: 560.0,
            expanded_h: 260.0,
            radius_collapsed: 17.0,
            radius_expanded: 28.0,
            top_offset: 8.0,
            collapse_delay_ms: 350,
            hover_delay_ms: 250,
            hide_in_fullscreen: true,
            dodge: Dodge::Slim,
            idle: Idle::Icon,
            slim_w: 120.0,
            slim_h: 6.0,
            music_w: 200.0,
            music_h: 34.0,
            solid: false,
            opacity: None,
            music_line: false,
            music_title: false,
            reserve: false,
            follow_mouse: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub backdrop: Backdrop,
    pub tint: Rgba,
    pub text: Rgba,
    pub subtext: Rgba,
    pub accent: Rgba,
    /// The user chose how solid it is: used as it is, even without a blur.
    #[serde(skip)]
    pub chosen: bool,
}

const ACCENT: Rgba = Rgba(0x2B, 0xE4, 0xEA, 0xFF);
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const WHITE_DIM: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x99);
const INK: Rgba = Rgba(0x1C, 0x1C, 0x1E, 0xFF);
const INK_DIM: Rgba = Rgba(0x1C, 0x1C, 0x1E, 0x99);

impl Default for Theme {
    /// A dark glass theme; user themes fill missing fields from this.
    fn default() -> Self {
        Self {
            backdrop: Backdrop::Glass,
            tint: Rgba(0x1C, 0x1C, 0x1E, 0x80),
            text: WHITE,
            subtext: WHITE_DIM,
            accent: ACCENT,
            chosen: false,
        }
    }
}

/// The least of `[island] opacity`: below it words get hard to read.
pub const OPACITY_MIN: f32 = 20.0;

impl Theme {
    /// How solid it is, in percent.
    pub fn opacity(&self) -> f32 {
        (f32::from(self.tint.3) / 2.55).round()
    }

    /// The same colours, `percent` solid: all of it is one plain colour, less
    /// is glass, also for a theme that was plain.
    fn with_opacity(&self, percent: f32) -> Theme {
        let a = (percent.clamp(OPACITY_MIN, 100.0) * 2.55).round() as u8;
        let backdrop = if a == 0xFF { Backdrop::Solid } else { Backdrop::Glass };
        Theme { backdrop, tint: Rgba(self.tint.0, self.tint.1, self.tint.2, a), chosen: true, ..self.clone() }
    }
}

/// Every tab, in the usual order.
pub const PANELS: [&str; 12] = [
    "music", "search", "ai", "calendar", "todo", "notes", "widgets", "wallpapers", "tools", "shelf", "clipboard", "controls",
];

/// Which tabs there were when `panels` was written.
pub const PANELS_VERSION: u32 = 3;

/// Tabs that came later, and with which version.
const LATER_PANELS: [(&str, u32); 3] = [("notes", 1), ("shelf", 1), ("todo", 2)];

/// `list` with the tab `name` after the one it usually comes after (or the
/// next one before that which is there).
pub fn with_panel(list: &[String], name: &str) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|p| p.as_str() != name).cloned().collect();
    let before = PANELS.iter().position(|p| *p == name).unwrap_or(PANELS.len());
    let at = PANELS[..before].iter().rev().find_map(|b| out.iter().position(|p| p == b)).map_or(0, |i| i + 1);
    out.insert(at, name.to_string());
    out
}

/// The theme whose colours come from the desktop's picture.
pub const WALLPAPER_THEME: &str = "wallpaper";

/// Those colours, once the picture has been looked at.
static FROM_WALLPAPER: Mutex<Option<Theme>> = Mutex::new(None);

/// Keeps them for every config read from now on; whether they are new.
pub fn set_wallpaper_theme(t: Theme) -> bool {
    let mut kept = FROM_WALLPAPER.lock().unwrap_or_else(|e| e.into_inner());
    let new = kept.as_ref() != Some(&t);
    *kept = Some(t);
    new
}

fn wallpaper_theme() -> Theme {
    FROM_WALLPAPER.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// In the order Settings shows them.
fn builtin_themes() -> [(&'static str, Theme); 11] {
    let solid = |tint| Theme { backdrop: Backdrop::Solid, tint, ..Theme::default() };
    let glass = |(r, g, b), accent| Theme { tint: Rgba(r, g, b, 0xB8), accent, ..Theme::default() };
    [
        (WALLPAPER_THEME, wallpaper_theme()),
        ("glass", Theme::default()),
        // Glass in greys only: no colour at all.
        ("mono", Theme { tint: Rgba(0x1C, 0x1C, 0x1E, 0xB8), accent: Rgba(0xE5, 0xE5, 0xEA, 0xFF), ..Theme::default() }),
        ("black", solid(Rgba(0x00, 0x00, 0x00, 0xFF))),
        ("graphite", solid(Rgba(0x2B, 0x2B, 0x2E, 0xFF))),
        (
            "light",
            Theme {
                backdrop: Backdrop::Glass,
                tint: Rgba(0xF2, 0xF2, 0xF7, 0xB3),
                text: INK,
                subtext: INK_DIM,
                accent: ACCENT,
                chosen: false,
            },
        ),
        ("ocean", glass((0x0B, 0x25, 0x3B), Rgba(0x66, 0xCC, 0xFF, 0xFF))),
        ("forest", glass((0x0F, 0x29, 0x1C), Rgba(0x83, 0xE3, 0xA2, 0xFF))),
        ("sunset", glass((0x35, 0x18, 0x14), Rgba(0xFF, 0xA5, 0x6E, 0xFF))),
        ("rose", glass((0x34, 0x13, 0x28), Rgba(0xFF, 0x98, 0xC8, 0xFF))),
        ("violet", glass((0x22, 0x18, 0x3A), Rgba(0xBE, 0xA6, 0xFF, 0xFF))),
    ]
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PopupsCfg {
    pub volume: bool,
    pub mic: bool,
    pub caps_lock: bool,
    pub brightness: bool,
    pub bluetooth: bool,
    /// A Bluetooth device went away (#74). Off at first: devices leave on
    /// every sleep.
    pub bluetooth_gone: bool,
    /// A Wi-Fi network joined or left (#74). Off at first: waking from sleep
    /// leaves and joins it again.
    pub wifi: bool,
    pub duration_ms: u32,
}

impl Default for PopupsCfg {
    fn default() -> Self {
        Self { volume: true, mic: true, caps_lock: true, brightness: true, bluetooth: true, bluetooth_gone: false, wifi: false, duration_ms: 1500 }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct MusicCfg {
    /// Synced lyrics from LRCLIB. The only network feature; off by default.
    pub lyrics: bool,
    /// The island takes on the music's colour while it plays.
    pub tint: bool,
    /// The player the island follows when several have music: its
    /// AppUserModelID as Windows' media controls give it; "" = the one
    /// playing (#27).
    pub player: String,
    /// The buttons under the record show only the app icons, no names.
    pub icons_only: bool,
    /// The time between the cover and the bars on the closed island (#57).
    pub clock: bool,
}

/// The AI tab (#27): which of the well-known assistants it shows, and the
/// user's own, apps on this PC or websites.
#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AiCfg {
    /// Built-in assistants left out, by their id (`crate::ai::Link::id`).
    pub hidden: Vec<String>,
    /// Added ones, after the built-in ones.
    pub apps: Vec<AiApp>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AiApp {
    pub name: String,
    /// What opens: `https://…`, a program's path or `shell:AppsFolder\<id>`.
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CalendarCfg {
    /// A note on the island shortly before a followed calendar's events.
    pub notes: bool,
}

impl Default for CalendarCfg {
    fn default() -> Self {
        Self { notes: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClipboardCfg {
    pub enabled: bool,
    pub max_items: usize,
    /// Also keep copies from password managers (masked, encrypted on disk).
    pub capture_private: bool,
    /// Clicking a card also pastes it into the app you were typing in.
    pub paste_on_click: bool,
    /// Programs (file names) whose copies aren't kept (#22).
    pub skip_apps: Vec<String>,
}

impl Default for ClipboardCfg {
    fn default() -> Self {
        Self { enabled: true, max_items: 200, capture_private: true, paste_on_click: true, skip_apps: Vec::new() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TempUnit {
    /// As they do where the weather is.
    #[default]
    Auto,
    Celsius,
    Fahrenheit,
}

impl TempUnit {
    pub fn name(self) -> &'static str {
        match self {
            TempUnit::Auto => "auto",
            TempUnit::Celsius => "celsius",
            TempUnit::Fahrenheit => "fahrenheit",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WidgetsCfg {
    /// The town whose weather to show; none is asked for while empty.
    pub place: String,
    pub units: TempUnit,
    /// Pomodoro focus and break lengths, in minutes (25 / 5 by default).
    pub pomodoro_focus: u32,
    pub pomodoro_break: u32,
    /// Loudness of the chime when the timer or a Pomodoro phase ends (0..=100).
    pub timer_volume: u32,
    /// Which sound plays when the timer or a Pomodoro phase ends.
    pub timer_sound: String,
}

impl Default for WidgetsCfg {
    fn default() -> Self {
        Self {
            place: String::new(),
            units: TempUnit::default(),
            pomodoro_focus: 25,
            pomodoro_break: 5,
            timer_volume: 70,
            timer_sound: "soft".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct WallpapersCfg {
    /// Put a new picture on the desktop every day by itself.
    pub daily: bool,
    /// The section of the Wallpapers tab it comes from.
    pub from: Section,
}

impl WallpapersCfg {
    /// Where a new picture comes from every day, if that is on.
    pub fn section(&self) -> Option<Section> {
        self.daily.then_some(self.from)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SearchCfg {
    /// Opens the Search tab from any app.
    pub key: Hotkey,
}

impl Default for SearchCfg {
    fn default() -> Self {
        Self { key: Hotkey::parse("alt+space").unwrap_or_default() }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScreenshotsCfg {
    /// Takes one from any app.
    pub key: Hotkey,
    /// Each one goes on the clipboard too, ready to paste.
    pub copy: bool,
}

impl Default for ScreenshotsCfg {
    fn default() -> Self {
        Self { key: Hotkey::parse("ctrl+printscreen").unwrap_or_default(), copy: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub general: General,
    pub island: IslandCfg,
    pub theme: String,
    pub themes: BTreeMap<String, Theme>,
    pub panels: Vec<String>,
    /// `PANELS_VERSION` when `panels` was written: tabs that came later are
    /// added to it, those left out on purpose aren't.
    pub panels_version: u32,
    pub popups: PopupsCfg,
    pub music: MusicCfg,
    pub calendar: CalendarCfg,
    pub clipboard: ClipboardCfg,
    pub widgets: WidgetsCfg,
    pub wallpapers: WallpapersCfg,
    pub search: SearchCfg,
    pub screenshots: ScreenshotsCfg,
    pub ai: AiCfg,
}

impl Default for Config {
    fn default() -> Self {
        let mut c = Self {
            general: General::default(),
            island: IslandCfg::default(),
            theme: "glass".into(),
            themes: BTreeMap::new(),
            panels: PANELS.map(String::from).to_vec(),
            panels_version: 0,
            popups: PopupsCfg::default(),
            music: MusicCfg::default(),
            calendar: CalendarCfg::default(),
            clipboard: ClipboardCfg::default(),
            widgets: WidgetsCfg::default(),
            wallpapers: WallpapersCfg::default(),
            search: SearchCfg::default(),
            screenshots: ScreenshotsCfg::default(),
            ai: AiCfg::default(),
        };
        c.add_builtin_themes();
        c
    }
}

impl Config {
    /// Adds built-in themes that the user hasn't overridden.
    fn add_builtin_themes(&mut self) {
        for (name, theme) in builtin_themes() {
            self.themes.entry(name.to_string()).or_insert(theme);
        }
    }

    /// Every theme's name: the built-in ones, then the user's own.
    pub fn theme_names(&self) -> Vec<&str> {
        let built_in = builtin_themes().map(|(n, _)| n);
        let own = self.themes.keys().map(String::as_str).filter(|n| !built_in.contains(n));
        built_in.into_iter().chain(own).collect()
    }

    /// Adds the tabs that are newer than the user's list of them.
    fn add_later_panels(&mut self) {
        if self.panels.is_empty() {
            return;
        }
        for (name, since) in LATER_PANELS {
            if since > self.panels_version && !self.panels.iter().any(|p| p.eq_ignore_ascii_case(name)) {
                self.panels = with_panel(&self.panels, name);
            }
        }
    }

    /// The selected theme, or `glass` when the name is unknown.
    pub fn active_theme(&self) -> &Theme {
        self.themes
            .get(&self.theme)
            .or_else(|| self.themes.get("glass"))
            // `add_builtin_themes` always inserts "glass", so this cannot fail.
            .expect("built-in glass theme is always present")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigError {
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(l) => write!(f, "config.toml line {l}: {}", self.message),
            None => write!(f, "config.toml: {}", self.message),
        }
    }
}

/// Parses config text. Missing keys take defaults; built-in themes are always present.
pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let mut cfg: Config = toml::from_str(text).map_err(|e| ConfigError {
        line: e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1),
        message: e.message().to_string(),
    })?;
    cfg.add_builtin_themes();
    accent::apply(&mut cfg, text);
    if let Some(percent) = cfg.island.opacity {
        cfg.themes = cfg.themes.iter().map(|(name, t)| (name.clone(), t.with_opacity(percent))).collect();
    }
    cfg.add_later_panels();
    Ok(cfg)
}

/// `<dir of current exe>\data`, created if missing. Never under %APPDATA%.
pub fn data_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("data")));
    let dir = beside.unwrap_or_else(|| PathBuf::from("data"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.toml")
}

/// Holds the live config; a failed reload keeps the last good one.
pub struct ConfigHolder {
    pub current: Config,
}

impl ConfigHolder {
    pub fn reload(&mut self, text: &str) -> Result<(), ConfigError> {
        self.current = parse(text)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_opacity_goes_for_every_theme_and_keeps_its_colours() {
        let plain = parse("theme = \"black\"").unwrap();
        assert_eq!((plain.active_theme().opacity(), plain.active_theme().chosen), (100.0, false));
        let c = parse("theme = \"black\"\n[island]\nopacity = 60").unwrap();
        // A plain theme becomes see-through; its colour stays.
        assert_eq!((c.active_theme().backdrop, c.active_theme().tint), (Backdrop::Glass, Rgba(0, 0, 0, 153)));
        assert!(c.themes.values().all(|t| t.opacity() == 60.0 && t.chosen));
        // All of it: one plain colour, with nothing to blur behind it.
        assert_eq!(parse("[island]\nopacity = 100").unwrap().active_theme().backdrop, Backdrop::Solid);
        // Never so little that the words can't be read.
        assert_eq!(parse("[island]\nopacity = 0").unwrap().active_theme().opacity(), OPACITY_MIN);
    }

    #[test]
    fn wifi_popups_are_off_until_chosen() {
        // Waking from sleep drops and finds the network again: two popups.
        assert!(!PopupsCfg::default().wifi);
        assert!(PopupsCfg::default().bluetooth);
        // A device going away is new (#74): asked for, not given to everyone.
        assert!(!PopupsCfg::default().bluetooth_gone);
    }

    #[test]
    fn the_clock_beside_the_music_is_off_until_chosen() {
        assert!(!MusicCfg::default().clock);
        assert!(parse("[music]
clock = true
").unwrap().music.clock);
    }

    #[test]
    fn the_music_colour_on_the_island_is_off_until_chosen() {
        assert!(!MusicCfg::default().tint);
        assert!(parse("[music]
tint = true
").unwrap().music.tint);
    }

    #[test]
    fn the_tray_icon_shows_until_it_is_turned_off() {
        assert!(parse("").unwrap().general.show_tray_icon);
        assert!(!parse("[general]\nshow_tray_icon = false\n").unwrap().general.show_tray_icon);
    }

    #[test]
    fn the_language_follows_windows_unless_chosen() {
        assert_eq!(parse("").unwrap().general.language, "system");
        assert_eq!(parse("[general]\nlanguage = \"pt-BR\"").unwrap().general.language, "pt-BR");
        // A language we don't have isn't an error: it follows Windows.
        let odd = parse("[general]\nlanguage = \"tlh\"").expect("unknown language still loads");
        assert_eq!(crate::i18n::resolve(&odd.general.language, "pt-BR"), crate::i18n::Lang::PtBr);
        assert!(parse("[general]\nlanguage = 3").is_err());
    }

    #[test]
    fn empty_text_gives_defaults() {
        let c = parse("").unwrap();
        assert_eq!(c.panels, PANELS);
        assert_eq!(c.theme, "glass");
        assert!(!c.music.lyrics);
        assert_eq!(c.clipboard.max_items, 200);
        assert_eq!(c.island.collapsed_w, 200.0);
        assert_eq!(c.island.shape, Shape::Hanging);
    }

    #[test]
    fn new_tabs_join_an_older_list_once() {
        let panels = |text: &str| parse(text).unwrap().panels;
        assert_eq!(panels("panels = [\"controls\", \"calendar\", \"clipboard\"]"), ["controls", "calendar", "todo", "notes", "shelf", "clipboard"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]"), ["music", "todo", "notes", "tools", "shelf"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 1"), ["music", "todo", "tools"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 2"), ["music", "tools"]);
        assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 3"), ["music", "tools"]);
    }

    #[test]
    fn user_theme_overrides_builtin_and_builtins_remain() {
        let c = parse("[themes.black]\nbackdrop=\"solid\"\ntint=\"#101010\"").unwrap();
        assert_eq!(c.themes["black"].tint, Rgba(0x10, 0x10, 0x10, 0xFF));
        assert!(c.themes.contains_key("glass"));
    }

    #[test]
    fn themes_are_listed_built_in_ones_first() {
        let c = parse("[themes.aqua]\ntint=\"#101010\"").unwrap();
        let names = c.theme_names();
        assert_eq!((names[0], names[1], *names.last().unwrap()), ("wallpaper", "glass", "aqua"));
        assert_eq!(names.len(), c.themes.len());
        assert_eq!(parse("theme = \"ocean\"").unwrap().active_theme().accent, Rgba(0x66, 0xCC, 0xFF, 0xFF));
    }

    #[test]
    fn unknown_key_is_error_with_line() {
        let e = parse("theme = \"glass\"\ntheem = \"x\"").unwrap_err();
        assert_eq!(e.line, Some(2));
    }

    #[test]
    fn bad_color_is_error() {
        assert!(parse("[themes.x]\ntint=\"blue\"").is_err());
    }

    #[test]
    fn reload_keeps_last_good_on_error() {
        let mut h = ConfigHolder { current: parse("theme=\"black\"").unwrap() };
        assert!(h.reload("theme = ").is_err());
        assert_eq!(h.current.theme, "black");
    }

    #[test]
    fn island_defaults_include_hover_dwell_and_slim_dodge() {
        let i = parse("").unwrap().island;
        assert_eq!(i.hover_delay_ms, 250);
        assert_eq!(i.dodge, Dodge::Slim);
        assert_eq!((i.slim_w, i.slim_h), (120.0, 6.0));
        assert_eq!((i.music_w, i.music_h), (200.0, 34.0));
        assert_eq!(parse("[island]
dodge = \"off\"").unwrap().island.dodge, Dodge::Off);
    }

    #[test]
    fn parse_accepts_utf8_bom_from_editors() {
        assert_eq!(parse("\u{FEFF}theme = \"black\"").unwrap().theme, "black");
    }

    #[test]
    fn unknown_theme_name_falls_back_to_glass() {
        let c = parse("theme=\"nope\"").unwrap();
        assert_eq!(c.active_theme().backdrop, Backdrop::Glass);
    }
}
