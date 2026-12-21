//! What the Settings window shows: pages of rows, each bound to one config
//! key. Pure data plus the small maths the window needs.

use std::ops::Range;

use crate::config::{Config, Dodge, FollowMode, Idle, PANELS, Rgba, Shape, with_panel};
use crate::i18n::Lang;
use crate::layout::{OPEN_WIDTH_MIN, SLIM_H_MAX, SLIM_H_MIN};
use crate::panels::PanelId;
use crate::window::hotkeys::Hotkey;

/// What to say about a tab besides its name.
fn panel_words(_id: PanelId) -> &'static str {
    ""
}

const SEARCH_KEYS: &[(&str, &str)] = &[("alt+space", k!("Alt+Space")), ("ctrl+space", k!("Ctrl+Space")), ("off", k!("Off"))];
const SHOT_KEYS: &[(&str, &str)] = &[("ctrl+printscreen", k!("Ctrl+Print Screen")), ("ctrl+shift+s", k!("Ctrl+Shift+S")), ("off", k!("Off"))];

/// Which of `options` is in use; none when config.toml has other keys.
fn chosen_key(options: &'static [(&'static str, &'static str)], key: Hotkey) -> &'static str {
    options.iter().find(|(v, _)| key.is(v)).map_or("", |(v, _)| v)
}

#[derive(Clone)]
pub enum Control {
    Toggle { table: &'static str, key: &'static str, get: fn(&Config) -> bool },
    Choice { table: &'static str, key: &'static str, options: &'static [(&'static str, &'static str)], get: fn(&Config) -> &'static str },
    Slider { table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32 },
    /// One tab on or off (the top-level `panels` list).
    Panel(&'static str),
    /// Theme cards with colour swatches (top-level `theme`).
    Themes,
    /// Apps whose copies the clipboard skips, as chips; × keeps them again.
    Skipped,
    /// Data folder path and buttons.
    DataFolder,
    /// The version, whether there is a newer one, and a button.
    Updates,
    /// Calendars followed by their link, and how to add one.
    Calendars,
    /// The AI tab's assistants, each shown or hidden; the user's own with × (#27).
    AiAssistants,
    /// Assistants found on this PC, and Paste link.
    AiAdd,
    /// The music player the island follows.
    Player,
    /// The languages as chips (`general.language`).
    Language,
    /// A section title above the rows of a card; no setting of its own.
    Heading,
    /// A button that plays the timer's chime at the chosen volume.
    TestSound,
}

#[derive(Clone)]
pub struct Row {
    pub label: &'static str,
    pub desc: &'static str,
    pub control: Control,
    /// Starts a new card, apart from the rows above.
    pub apart: bool,
}

impl Control {
    /// A switch: pressing anywhere on its row flips it.
    pub fn flips(&self) -> bool {
        matches!(self, Control::Toggle { .. } | Control::Panel(_))
    }

    /// Shows more than one line of things, so it has a card to itself.
    pub fn is_block(&self) -> bool {
        matches!(
            self,
            Control::Themes
                                | Control::Skipped
                | Control::DataFolder
                | Control::Updates
                | Control::Calendars
                | Control::Language
                | Control::AiAssistants
                | Control::AiAdd
                | Control::Player
        )
    }
}

pub struct Page {
    pub title: &'static str,
    pub glyph: char,
    /// One line under the page's title.
    pub subtitle: &'static str,
    /// Behind the page's icon in the sidebar.
    pub colour: Rgba,
    pub rows: Vec<Row>,
}

fn row(label: &'static str, desc: &'static str, control: Control) -> Row {
    Row { label, desc, control, apart: false }
}

/// A section title at the top of a card of its own.
fn heading(label: &'static str) -> Row {
    Row { label, desc: "", control: Control::Heading, apart: true }
}

/// Which rows share a card: a block control has one to itself, the tabs
/// switched on and off share one, and a row marked apart starts a new one.
pub fn cards(rows: &[Row]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        // A section heading (or an explicit start) opens a card; every row
        // under it, blocks included, shares that card.
        let joins = i > 0 && !r.apart && !matches!(r.control, Control::Heading);
        match out.last_mut() {
            Some(card) if joins => card.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

fn toggle(table: &'static str, key: &'static str, get: fn(&Config) -> bool) -> Control {
    Control::Toggle { table, key, get }
}

#[allow(clippy::too_many_arguments)]
fn slider(table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32) -> Control {
    Control::Slider { table, key, min, max, step, unit, get }
}

pub fn pages() -> Vec<Page> {
    vec![
        Page {
            title: k!("General"),
            glyph: '\u{E713}',
            subtitle: k!("Startup, updates and where the island shows"),
            colour: Rgba(0x8A, 0x8F, 0x98, 0xFF),
            rows: vec![
                heading(k!("Startup")),
                row(k!("Start with Windows"), k!("Open SETTPixel when you sign in"), toggle("general", "start_with_windows", |c| c.general.start_with_windows)),
                row(k!("Look for updates"), k!("On GitHub, every hour; they are installed when you say so"), toggle("general", "updates", |c| c.general.updates)),
                row(
                    k!("Show tray icon"),
                    k!("Without it, right-click the island for Settings and Quit"),
                    toggle("general", "show_tray_icon", |c| c.general.show_tray_icon),
                ),
                heading(k!("Screen")),
                row(
                    k!("Screen"),
                    k!("Which monitor shows the island"),
                    Control::Choice {
                        table: "general",
                        key: "follow",
                        options: &[("follow", k!("Follow mouse")), ("primary", k!("Main screen"))],
                        get: |c| match c.general.follow {
                            FollowMode::Primary => "primary",
                            _ => "follow",
                        },
                    },
                ),
                row(k!("Hide in fullscreen"), k!("Games and videos get the whole screen"), toggle("island", "hide_in_fullscreen", |c| c.island.hide_in_fullscreen)),
                heading(k!("Closed island")),
                row(
                    k!("Over maximised windows"),
                    k!("Shrink to a thin line so it never covers tabs"),
                    Control::Choice {
                        table: "island",
                        key: "dodge",
                        options: &[("slim", k!("Thin line")), ("off", k!("Keep pill"))],
                        get: |c| if c.island.dodge == Dodge::Slim { "slim" } else { "off" },
                    },
                ),
                row(k!("Keep room for the island"), k!("Maximised and snapped windows stop below it"), toggle("island", "reserve", |c| c.island.reserve)),
                row(k!("Thin line thickness"), k!("How thick the line is over maximised windows"), slider("island", "slim_h", SLIM_H_MIN, SLIM_H_MAX, 1.0, "", |c| c.island.slim_h.clamp(SLIM_H_MIN, SLIM_H_MAX))),
                row(
                    k!("When nothing is playing"),
                    k!("What the closed island shows"),
                    Control::Choice {
                        table: "island",
                        key: "idle",
                        options: &[("icon", k!("Icon")), ("pill", k!("Pill")), ("clock", k!("Clock")), ("line", k!("Thin line")), ("hidden", k!("Hidden"))],
                        get: |c| match c.island.idle {
                            Idle::Icon => "icon",
                            Idle::Pill => "pill",
                            Idle::Clock => "clock",
                            Idle::Line => "line",
                            Idle::Hidden => "hidden",
                        },
                    },
                ),
                row(
                    k!("Thin line while music plays"),
                    k!("The closed island stays a thin line; hover it to see the music"),
                    toggle("island", "music_line", |c| c.island.music_line),
                ),
                row(
                    k!("Song title on the closed island"),
                    k!("Wider while music plays, with the title and artist beside the cover"),
                    toggle("island", "music_title", |c| c.island.music_title),
                ),
                row(k!("Playing width"), k!("Width of the closed island while music plays"), slider("island", "music_w", 140.0, 320.0, 2.0, "", |c| c.island.music_w)),
                row(k!("Playing height"), k!("Height of the closed island while music plays"), slider("island", "music_h", 26.0, 44.0, 1.0, "", |c| c.island.music_h)),
                heading(k!("Language & region")),
                row(k!("Language"), k!("Of the words in the island, the dock and Settings"), Control::Language),
            ],
        },
        Page {
            title: k!("Appearance"),
            glyph: '\u{E790}',
            subtitle: k!("Theme, shape and size of the island"),
            colour: Rgba(0xC9, 0x4F, 0xE0, 0xFF),
            rows: vec![
                heading(k!("Colours")),
                row(k!("Theme"), k!("Colours of the island"), Control::Themes),
                row(
                    k!("Windows accent colour"),
                    k!("Themes without an accent of their own use it, and follow when it changes"),
                    toggle("general", "windows_accent", |c| c.general.windows_accent),
                ),
                row(
                    k!("Opacity"),
                    k!("Lower shows more of what is behind the island and the dock"),
                    slider("island", "opacity", crate::config::OPACITY_MIN, 100.0, 5.0, "%", |c| c.active_theme().opacity()),
                ),
                row(k!("Solid when closed"), k!("Windows behind don't show through; music colours still do"), toggle("island", "solid", |c| c.island.solid)),
                heading(k!("Shape & size")),
                row(
                    k!("Shape"),
                    k!("Hanging joins the top edge like a laptop notch"),
                    Control::Choice {
                        table: "island",
                        key: "shape",
                        options: &[("hanging", k!("Hanging")), ("floating", k!("Floating"))],
                        get: |c| if c.island.shape == Shape::Hanging { "hanging" } else { "floating" },
                    },
                ),
                row(k!("Closed width"), "", slider("island", "collapsed_w", 140.0, 320.0, 2.0, "", |c| c.island.collapsed_w)),
                row(k!("Closed height"), "", slider("island", "collapsed_h", 26.0, 44.0, 1.0, "", |c| c.island.collapsed_h)),
                row(k!("Open width"), "", slider("island", "expanded_w", OPEN_WIDTH_MIN, 800.0, 10.0, "", |c| c.island.expanded_w)),
                row(k!("Open height"), "", slider("island", "expanded_h", 200.0, 400.0, 10.0, "", |c| c.island.expanded_h)),
                row(k!("Closed corners"), "", slider("island", "radius_collapsed", 4.0, 22.0, 1.0, "", |c| c.island.radius_collapsed)),
                row(k!("Open corners"), "", slider("island", "radius_expanded", 12.0, 40.0, 1.0, "", |c| c.island.radius_expanded)),
                row(k!("Gap from top"), k!("Floating shape only"), slider("island", "top_offset", 0.0, 24.0, 1.0, "", |c| c.island.top_offset)),
            ],
        },
        Page {
            title: k!("Behaviour"),
            glyph: '\u{E916}',
            subtitle: k!("How quickly the island opens and closes"),
            colour: Rgba(0xF5, 0x82, 0x2A, 0xFF),
            rows: vec![
                heading(k!("Timings")),
                row(k!("Open after hovering"), k!("How long the pointer rests before it opens"), slider("island", "hover_delay_ms", 0.0, 1000.0, 50.0, " ms", |c| c.island.hover_delay_ms as f32)),
                row(k!("Close after leaving"), "", slider("island", "collapse_delay_ms", 100.0, 1500.0, 50.0, " ms", |c| c.island.collapse_delay_ms as f32)),
                row(k!("Popup time"), k!("How long volume, caps lock… popups stay"), slider("popups", "duration_ms", 800.0, 5000.0, 100.0, " ms", |c| c.popups.duration_ms as f32)),
            ],
        },
        Page {
            title: k!("Popups"),
            glyph: '\u{E7E7}',
            subtitle: k!("What drops down from the island"),
            colour: Rgba(0x7C, 0x5C, 0xF5, 0xFF),
            rows: vec![
                heading(k!("Indicators")),
                row(k!("Volume"), "", toggle("popups", "volume", |c| c.popups.volume)),
                row(k!("Microphone mute"), "", toggle("popups", "mic", |c| c.popups.mic)),
                row(k!("Caps Lock"), "", toggle("popups", "caps_lock", |c| c.popups.caps_lock)),
                row(k!("Brightness"), "", toggle("popups", "brightness", |c| c.popups.brightness)),
                heading(k!("Devices")),
                row(k!("Bluetooth devices"), "", toggle("popups", "bluetooth", |c| c.popups.bluetooth)),
                row(k!("Bluetooth devices disconnecting"), "", toggle("popups", "bluetooth_gone", |c| c.popups.bluetooth_gone)),
                row(k!("Wi-Fi"), k!("When a network connects or disconnects"), toggle("popups", "wifi", |c| c.popups.wifi)),
            ],
        },
        Page {
            title: k!("Tabs"),
            glyph: '\u{E8A9}',
            subtitle: k!("Which tabs the open island has, and their keys"),
            colour: Rgba(0x13, 0xAF, 0xA8, 0xFF),
            rows: PANELS
                .iter()
                .filter_map(|name| PanelId::from_config_name(name).map(|id| row(id.title(), panel_words(id), Control::Panel(name))))
                .chain([
                    heading(k!("Shortcuts")),
                    row(
                        k!("Search key"),
                        k!("Opens the Search tab from any app"),
                        Control::Choice {
                            table: "search",
                            key: "key",
                            options: SEARCH_KEYS,
                            get: |c| chosen_key(SEARCH_KEYS, c.search.key),
                        },
                    ),
                    row(
                        k!("Screenshot key"),
                        k!("Pick an area or a window, from any app"),
                        Control::Choice {
                            table: "screenshots",
                            key: "key",
                            options: SHOT_KEYS,
                            get: |c| chosen_key(SHOT_KEYS, c.screenshots.key),
                        },
                    ),
                    row(k!("Copy screenshots"), k!("Ready to paste; each one is saved in your Screenshots folder too"), toggle("screenshots", "copy", |c| c.screenshots.copy)),
                    heading(k!("Wallpaper")),
                    row(k!("New wallpaper every day"), k!("From the section you switch \"Daily\" on for in the Wallpapers tab"), toggle("wallpapers", "daily", |c| c.wallpapers.daily)),
                    heading(k!("Weather")),
                    row(
                        k!("Temperature"),
                        k!("For the weather in the Widgets tab"),
                        Control::Choice {
                            table: "widgets",
                            key: "units",
                            options: &[("auto", k!("Auto")), ("celsius", "°C"), ("fahrenheit", "°F")],
                            get: |c| c.widgets.units.name(),
                        },
                    ),
                    heading(k!("Pomodoro")),
                    row(k!("Pomodoro focus"), k!("Minutes of focus before a break"), slider("widgets", "pomodoro_focus", 5.0, 120.0, 5.0, " min", |c| c.widgets.pomodoro_focus.clamp(5, 120) as f32)),
                    row(k!("Pomodoro break"), k!("Minutes of rest after focus"), slider("widgets", "pomodoro_break", 1.0, 60.0, 1.0, " min", |c| c.widgets.pomodoro_break.clamp(1, 60) as f32)),
                    row(k!("Timer volume"), k!("Sound level when the timer or a Pomodoro phase ends"), slider("widgets", "timer_volume", 0.0, 100.0, 5.0, "%", |c| c.widgets.timer_volume.clamp(0, 100) as f32)),
                    row(
                        k!("Timer sound"),
                        k!("Which sound plays when the timer or a Pomodoro phase ends"),
                        Control::Choice {
                            table: "widgets",
                            key: "timer_sound",
                            options: &[("soft", k!("Soft")), ("reminder", k!("Reminder")), ("chimes", k!("Chimes"))],
                            get: |c| match c.widgets.timer_sound.as_str() {
                                "reminder" => "reminder",
                                "chimes" => "chimes",
                                _ => "soft",
                            },
                        },
                    ),
                    row(k!("Test timer sound"), k!("Plays once at the volume above"), Control::TestSound),
                ])
                .collect(),
        },
        Page {
            title: k!("AI"),
            glyph: '\u{E99A}',
            subtitle: k!("Which assistants the AI tab shows"),
            colour: Rgba(0x6E, 0x5B, 0xF0, 0xFF),
            rows: vec![
                heading(k!("Assistants")),
                row(k!("Assistants"), k!("Click one to show or hide it in the AI tab"), Control::AiAssistants),
                row(k!("Add your own"), k!("AI apps on this PC, a website, or any program"), Control::AiAdd),
            ],
        },
        Page {
            title: k!("Music"),
            glyph: '\u{E8D6}',
            subtitle: k!("Lyrics and colours while something plays"),
            colour: Rgba(0xF0, 0x48, 0x7F, 0xFF),
            rows: vec![
                heading(k!("Lyrics")),
                row(
                    k!("Synced lyrics"),
                    k!("Fetched from LRCLIB using only the song title and artist"),
                    toggle("music", "lyrics", |c| c.music.lyrics),
                ),
                heading(k!("Island & buttons")),
                row(k!("Island in the music's colour"), k!("While something plays"), toggle("music", "tint", |c| c.music.tint)),
                row(k!("Clock while music plays"), k!("On the closed island, between the cover and the bars"), toggle("music", "clock", |c| c.music.clock)),
                row(k!("Only icons on the buttons"), k!("Under the record: the apps' icons, without their names"), toggle("music", "icons_only", |c| c.music.icons_only)),
                heading(k!("Player")),
                row(k!("Player to follow"), k!("When several apps have music, the island shows this one"), Control::Player),
            ],
        },
        Page {
            title: k!("Calendar"),
            glyph: '\u{E787}',
            subtitle: k!("Events from the calendars you use"),
            colour: Rgba(0xE8, 0x45, 0x45, 0xFF),
            rows: vec![
                heading(k!("Calendars")),
                row(k!("Your calendars"), k!("Google Calendar, Outlook or Todoist, by their secret link"), Control::Calendars),
                heading(k!("Reminders")),
                row(k!("A note before events"), k!("On the island, 10 minutes before each one starts"), toggle("calendar", "notes", |c| c.calendar.notes)),
            ],
        },
        Page {
            title: k!("Clipboard"),
            glyph: '\u{E77F}',
            subtitle: k!("What you copy, kept for later"),
            colour: Rgba(0xE3, 0x9D, 0x12, 0xFF),
            rows: vec![
                heading(k!("History")),
                row(k!("Clipboard history"), k!("Keep what you copy"), toggle("clipboard", "enabled", |c| c.clipboard.enabled)),
                row(k!("Paste on click"), k!("Clicking an item also pastes it where you were typing"), toggle("clipboard", "paste_on_click", |c| c.clipboard.paste_on_click)),
                row(k!("Items to keep"), k!("Pinned items are always kept"), slider("clipboard", "max_items", 20.0, 500.0, 10.0, "", |c| c.clipboard.max_items as f32)),
                heading(k!("Privacy")),
                row(k!("Keep password copies"), k!("Hidden on screen and encrypted for your Windows account"), toggle("clipboard", "capture_private", |c| c.clipboard.capture_private)),
                row(k!("Apps not kept"), k!("Their copies stay out of the history"), Control::Skipped),
            ],
        },
        Page { title: k!("Data & about"), glyph: '\u{E946}', subtitle: k!("Where things are kept, and the version"), colour: Rgba(0xA0, 0x71, 0x4F, 0xFF), rows: vec![heading(k!("Data")), row(k!("Data folder"), k!("Settings and clipboard history live here"), Control::DataFolder), heading(k!("Updates")), row(k!("Updates"), "", Control::Updates)] },
    ]
}

/// The `panels` list after switching `name` on or off; switched-on tabs go
/// back to their usual place relative to the others.
pub fn toggle_panel(current: &[String], name: &str, on: bool) -> Vec<String> {
    if on { with_panel(current, name) } else { current.iter().filter(|p| p.as_str() != name).cloned().collect() }
}

/// The slider value under `frac` (0..=1 along the track), snapped to `step`.
pub fn slider_value(frac: f32, min: f32, max: f32, step: f32) -> f32 {
    let v = min + frac.clamp(0.0, 1.0) * (max - min);
    ((v - min) / step).round() * step + min
}

/// A slider value as TOML: whole numbers without a decimal point where the
/// config field is an integer.
pub fn slider_toml(v: f32, step: f32) -> String {
    if step >= 1.0 && v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v:.1}") }
}

/// The choices of `general.language`: its value and what the chip says,
/// following Windows first. Each language's name is in its own words.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    std::iter::once((crate::i18n::SYSTEM, k!("Same as Windows"))).chain(Lang::ALL.into_iter().map(|l| (l.code(), l.native_name()))).collect()
}

/// Which of `languages` is chosen: an unknown value follows Windows.
pub fn chosen_language(value: &str) -> &'static str {
    Lang::from_code(value).map_or(crate::i18n::SYSTEM, Lang::code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::edit::{set_value, toml_string};

    #[test]
    fn every_row_writes_a_key_the_config_accepts() {
        let c = Config::default();
        for page in pages() {
            for r in page.rows {
                let (table, key, value) = match r.control {
                    Control::Toggle { table, key, get } => (table, key, get(&c).to_string()),
                    Control::Choice { table, key, get, .. } => (table, key, toml_string(get(&c))),
                    Control::Slider { table, key, step, get, .. } => (table, key, slider_toml(get(&c), step)),
                    _ => continue,
                };
                let text = set_value("", table, key, &value);
                let parsed = crate::config::parse(&text);
                assert!(parsed.is_ok(), "{table}.{key} = {value}: {:?}", parsed.err());
                // Until it is moved, the opacity shown is the theme's own.
                if key == "opacity" {
                    assert_eq!(parsed.unwrap().active_theme().tint, c.active_theme().tint);
                    continue;
                }
                assert_eq!(parsed.unwrap(), c, "{table}.{key} default must round-trip");
            }
        }
    }

    #[test]
    fn choice_options_are_valid_values() {
        for page in pages() {
            for r in page.rows {
                if let Control::Choice { table, key, options, .. } = r.control {
                    for (v, _) in options {
                        assert!(crate::config::parse(&set_value("", table, key, &toml_string(v))).is_ok(), "{table}.{key} = {v}");
                    }
                }
            }
        }
    }

    #[test]
    fn panels_switch_back_on_in_their_usual_place() {
        let cur = ["music", "clipboard"].map(String::from);
        assert_eq!(toggle_panel(&cur, "todo", true), ["music", "todo", "clipboard"]);
        assert_eq!(toggle_panel(&cur, "music", false), ["clipboard"]);
        assert_eq!(toggle_panel(&cur, "music", true), ["music", "clipboard"]);
    }

    fn cards_of(title: &str) -> Vec<std::ops::Range<usize>> {
        cards(&pages().into_iter().find(|p| p.title == title).expect("page").rows)
    }

    #[test]
    fn rows_are_grouped_into_cards() {
        assert_eq!(cards_of("General"), [0..4, 4..7, 7..16, 16..18]);
        // Each heading heads its own card, even above a block control.
        assert_eq!(cards_of("Appearance"), [0..5, 5..14]);
        assert_eq!(cards_of("Behaviour"), [0..4]);
        assert_eq!(cards_of("Data & about"), [0..2, 2..4]);
        let tabs = cards_of("Tabs");
        assert_eq!(tabs[0], 0..PANELS.len(), "tabs on and off share the first card");
        // Every cards starts with a section heading, except the tab list.
        for page in pages() {
            for (i, card) in cards(&page.rows).into_iter().enumerate() {
                if page.title == "Tabs" && i == 0 {
                    continue;
                }
                assert!(matches!(page.rows[card.start].control, Control::Heading), "{} card {i}", page.title);
            }
        }
    }

    #[test]
    fn every_row_is_in_exactly_one_card() {
        for page in pages() {
            let all: Vec<usize> = cards(&page.rows).into_iter().flatten().collect();
            assert_eq!(all, (0..page.rows.len()).collect::<Vec<_>>(), "{}", page.title);
        }
    }

    #[test]
    fn each_page_has_its_own_colour_and_a_subtitle() {
        let all = pages();
        for (i, a) in all.iter().enumerate() {
            assert!(!a.subtitle.is_empty(), "{}", a.title);
            assert_eq!(a.colour.3, 0xFF, "{}", a.title);
            for b in &all[i + 1..] {
                assert_ne!(a.colour, b.colour, "{} and {}", a.title, b.title);
            }
        }
    }

    #[test]
    fn every_language_is_offered_after_following_windows() {
        let all = languages();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0], ("system", "Same as Windows"));
        assert!(all.iter().any(|&(v, name)| v == "pt-BR" && name == "Português (Brasil)"));
        for (v, _) in &all {
            let text = set_value("", "general", "language", &toml_string(v));
            assert_eq!(crate::config::parse(&text).expect("language parses").general.language, *v);
            assert_eq!(chosen_language(v), *v);
        }
        assert_eq!(chosen_language("tlh"), "system");
        assert_eq!(chosen_language("PT-br"), "pt-BR");
    }

    #[test]
    fn slider_snaps_to_its_step() {
        assert_eq!(slider_value(0.0, 0.0, 1000.0, 50.0), 0.0);
        assert_eq!(slider_value(0.26, 0.0, 1000.0, 50.0), 250.0);
        assert_eq!(slider_value(2.0, 4.0, 12.0, 1.0), 12.0);
        assert_eq!(slider_toml(250.0, 50.0), "250");
    }
}
