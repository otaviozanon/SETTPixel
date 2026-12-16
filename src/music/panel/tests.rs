//! Tests for the music panel.

use super::*;
use super::draw::*;

use crate::ui::painter::shot;

#[test]
fn no_lyrics_note_shows_only_after_a_lookup_found_none() {
    let line = LyricLine { at_ms: 0, text: "la".into() };
    assert_eq!(lyric_note(true, Some(&Vec::new())), Some(NO_LYRICS));
    assert_eq!(lyric_note(true, Some(&vec![line])), None);
    assert_eq!(lyric_note(true, None), None);
    assert_eq!(lyric_note(false, Some(&Vec::new())), None);
}

#[test]
fn redraws_fast_only_while_playing_or_a_press_fades() {
    assert_eq!(frame_interval(true, None), Some(FRAME_MS));
    assert_eq!(frame_interval(false, None), None);
    assert_eq!(frame_interval(false, Some(50)), Some(FRAME_MS));
    assert_eq!(frame_interval(false, Some(PRESS_MS + 1)), None);
}

#[test]
fn press_glow_fades_out() {
    assert_eq!(press_glow(0), Some(1.0));
    let mid = press_glow(PRESS_MS / 2).unwrap();
    assert!(mid > 0.0 && mid < 1.0);
    assert_eq!(press_glow(PRESS_MS), None);
}

#[test]
fn wave_phase_advances_with_time() {
    assert!(wave_phase(100) != wave_phase(400));
    assert!((0.0..std::f32::consts::TAU).contains(&wave_phase(123_456)));
}

#[test]
fn skipping_restarts_the_bar_at_once() {
    for a in [MusicAction::Next, MusicAction::Prev] {
        let mut s = MediaSnapshot {
            playing: true,
            position_ms: 90_000,
            duration_ms: 200_000,
            updated_at_ms: 1_000,
            rate: 1.0,
            ..Default::default()
        };
        local_update(&mut s, a, 5_000);
        assert_eq!(estimate_position(&s, 5_000), 0);
    }
}

#[test]
fn time_formats_as_minutes_and_hours() {
    // Both change at the same moment.
    assert_eq!((left_ms(10_700, 2_999), left_ms(10_700, 3_000), left_ms(0, 5)), (8_000, 7_000, 0));
    assert_eq!(fmt_time(0), "0:00");
    assert_eq!(fmt_time(187_400), "3:07");
    assert_eq!(fmt_time(3_725_000), "1:02:05");
}

#[test]
fn app_names_are_friendly() {
    assert_eq!(app_name("Spotify.exe"), "Spotify");
    assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
    assert_eq!(app_name("Chrome"), "Chrome");
    assert_eq!(app_name("Opera.exe"), "Opera");
    assert_eq!(app_name("MSEdge"), "Edge");
    assert_eq!(app_name("308046B0AF4A39CB"), "Firefox");
    assert_eq!(app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
    assert_eq!(app_name("vlc.exe"), "Vlc");
}

#[test]
fn the_player_row_is_found_by_program_name() {
    let app = |key: &str| AppVolume { key: key.into(), name: String::new(), level: 0.5, muted: false };
    let apps = vec![app(r"c:\apps\Spotify.exe"), app(r"c:\apps\chrome.exe"), app(r"c:\apps\msedge.exe"), app(r"c:\apps\firefox.exe")];
    let key = |id| player_row(&apps, id).map(|r| r.key.as_str());
    assert_eq!(key("Spotify.exe"), Some(r"c:\apps\Spotify.exe"));
    assert_eq!(key("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), Some(r"c:\apps\Spotify.exe"));
    assert_eq!(key("Chrome"), Some(r"c:\apps\chrome.exe"));
    assert_eq!(key("MSEdge"), Some(r"c:\apps\msedge.exe"));
    assert_eq!(key("308046B0AF4A39CB"), Some(r"c:\apps\firefox.exe"));
    assert_eq!(key("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), None);
    assert_eq!(key(""), None);
}

fn playing() -> MusicPanel {
    let (tx, _rx) = EventSender::new(Default::default());
    let mut m = MusicPanel::new(tx);
    m.snap = Some(MediaSnapshot {
        app_id: String::new(),
        title: "Evening over the hills".into(),
        artist: "The Paper Lanterns".into(),
        album: "Slow Roads".into(),
        playing: true,
        position_ms: 83_000,
        duration_ms: 214_000,
        updated_at_ms: now_ms(),
        rate: 1.0,
        art: None,
    });
    m.art_accent = Some(Rgba(0xFF, 0xA8, 0x8C, 0xFF));
    m.volume = Some((0.62, false));
    m.lyrics_on = true;
    let line = |at_ms, text: &str| LyricLine { at_ms, text: text.into() };
    m.lyrics.push_back((("Evening over the hills".into(), "The Paper Lanterns".into()), vec![line(80_000, "And the lights come on below"), line(88_000, "One by one by one")]));
    m
}

#[test]
#[ignore = "a picture for the README"]
fn picture_music() {
    let mut m = playing();
    shot::tab(PanelId::Music, |p, area, hits| {
        m.art = Some(shot::landscape(p, 320, 320, 0));
        m.draw(p, area, hits);
    });
}

#[test]
fn the_title_ends_well_before_the_buttons_at_any_width() {
    for w in [488.0, 504.0, 640.0, 760.0] {
        let area = RectF { x: 16.0, y: 46.0, w, h: 200.0 };
        let (art, text, ctl) = row_boxes(area, 60.0);
        let first_button = ctl.x + ctl.w - PREV_FROM_RIGHT - BUTTON_R;
        assert!(text.x + text.w + TEXT_GAP <= first_button, "{w}");
        assert!(text.x >= art.x + art.w + 16.0 && ctl.x + ctl.w <= area.x + area.w, "{w}");
    }
}

#[test]
fn the_play_button_icon_reads_on_light_and_dark_colours() {
    assert_eq!(ink_on(Rgba(0xFF, 0xA8, 0x8C, 0xFF)), ON_ACCENT);
    assert_eq!(ink_on(Rgba(0x2B, 0xE4, 0xEA, 0xFF)), ON_ACCENT);
    assert_eq!(ink_on(Rgba(0x5A, 0x2D, 0x82, 0xFF)), Rgba(0xFF, 0xFF, 0xFF, 0xFF));
}

#[test]
fn the_badge_bars_move_while_playing_and_rest_when_paused() {
    let rest = eq_bars(None);
    assert!(rest.iter().all(|h| *h == rest[0]));
    let (a, b) = (eq_bars(Some(0.4)), eq_bars(Some(2.1)));
    assert_ne!(a, b);
    assert!(a.iter().chain(&b).all(|h| (0.25..=1.0).contains(h)));
}

#[test]
#[ignore = "a picture to look at"]
fn picture_music_long_title_paused() {
    let mut m = playing();
    if let Some(s) = m.snap.as_mut() {
        s.title = "Evening over the hills (the long version, live)".into();
        s.playing = false;
        s.app_id = "Spotify.exe".into();
    }
    shot::tab_as("tab-music-paused", PanelId::Music, |p, area, hits| {
        m.art = Some(shot::landscape(p, 320, 320, 0));
        m.draw(p, area, hits);
    });
}

/// The wave once round, a picture every 40 ms. It goes by the clock, so
/// each waits a whole round and those 40 ms.
#[test]
#[ignore = "for scripts/film.py; takes a minute"]
fn film_music() {
    // As in the app: the music service needs COM on the thread that drops it.
    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
    let mut m = playing();
    let start = std::time::Instant::now();
    for i in 0..(WAVE_PERIOD_MS / 40) {
        let at = std::time::Duration::from_millis(i * (WAVE_PERIOD_MS + 40));
        std::thread::sleep(at.saturating_sub(start.elapsed()));
        shot::tab_as(&format!("film-music-{i:03}"), PanelId::Music, |p, area, hits| {
            m.art = Some(shot::landscape(p, 320, 320, 0));
            m.snap.as_mut().unwrap().updated_at_ms = now_ms();
            m.draw(p, area, hits);
        });
    }
}
