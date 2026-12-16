//! Music panel state, panel hooks and user actions.

use super::*;
use super::draw::*;

impl MusicPanel {
    /// Re-reads the default speaker (it may have changed) and the volume
    /// row: the followed player's own level when its session is found, so
    /// the slider moves that player and not everything; else the master.
    pub(super) fn refresh_volume(&mut self) {
        self.audio = Audio::new().ok();
        self.volume_key = None;
        self.volume = self.audio.as_ref().and_then(Audio::volume);
        let row = match (&self.audio, &self.snap) {
            (Some(audio), Some(snap)) => player_row(&audio.apps(), &snap.app_id).map(|r| (r.level, r.muted, r.key.clone())),
            _ => None,
        };
        if let Some((level, muted, key)) = row {
            self.volume = Some((level, muted));
            self.volume_key = Some(key);
        }
    }

    pub(super) fn lines_for(&self, key: &TrackKey) -> Option<&Vec<LyricLine>> {
        self.lyrics.iter().find(|(k, _)| k == key).map(|(_, l)| l)
    }

    /// Asks LRCLIB once per track, only when lyrics are turned on.
    pub(super) fn maybe_fetch_lyrics(&mut self, ctx: &Ctx) {
        self.lyrics_on = ctx.cfg.music.lyrics;
        let Some(s) = &self.snap else { return };
        if !self.lyrics_on || s.title.is_empty() {
            return;
        }
        let key = (s.title.clone(), s.artist.clone());
        if self.lines_for(&key).is_some() || self.lyrics_pending.as_ref() == Some(&key) {
            return;
        }
        self.lyrics_pending = Some(key.clone());
        fetch(ctx.tx.clone(), TrackQuery { key, album: s.album.clone(), duration_ms: s.duration_ms });
    }

    /// The current and next lyric lines, when lyrics are on and known.
    pub(super) fn lyric_pair(&self, s: &MediaSnapshot, pos_ms: u64) -> Option<(String, String)> {
        if !self.lyrics_on {
            return None;
        }
        let lines = self.lines_for(&(s.title.clone(), s.artist.clone()))?;
        let i = current_line(lines, pos_ms)?;
        let next = lines.get(i + 1).map(|l| l.text.clone()).unwrap_or_default();
        Some((lines[i].text.clone(), next))
    }

    pub(super) fn accent(&self, theme_accent: Rgba) -> Rgba {
        self.art_accent.unwrap_or(theme_accent)
    }

    pub(super) fn update_art(&mut self, ctx: &Ctx) {
        let src = self.snap.as_ref().and_then(|s| s.art.clone());
        let same = match (&src, &self.art_src) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.art = None;
        self.art_accent = None;
        if let Some(bytes) = &src {
            match decode_art(ctx.dev, bytes, ART_DECODE_PX) {
                Ok(a) => {
                    self.art = Some(a.bitmap);
                    self.art_accent = a.accent;
                }
                Err(e) => log::debug(&format!("album art decode failed: {e}")),
            }
        }
        self.art_src = src;
    }

    /// Optimistic local update so buttons feel instant; the next snapshot
    /// from the session replaces it.
    pub(super) fn apply_local(&mut self, a: MusicAction) {
        let now = now_ms();
        if !matches!(a, MusicAction::Seek(_)) {
            self.pressed = Some((a, now));
        }
        if let Some(s) = &mut self.snap {
            local_update(s, a, now);
        }
        // A seek or track change is a real jump: don't hold the old time.
        self.shown_pos = None;
    }
}

impl Panel for MusicPanel {
    fn id(&self) -> PanelId {
        PanelId::Music
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if self.snap.is_none() {
            self.places = empty::places(ctx.dev, &ctx.cfg.music.player, ctx.cfg.music.icons_only);
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.drag = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let Some(s) = self.snap.clone() else { return empty::draw(p, area, self.last.as_ref(), &self.places, &mut self.brands, hits) };
        let accent = self.accent(theme.accent);
        let now = now_ms();
        let key = (s.title.clone(), s.artist.clone());
        let last = self.shown_pos.as_ref().filter(|(k, _)| *k == key).map(|(_, p)| *p);
        let pos = steady_position(last, estimate_position(&s, now), s.playing);
        let lyric = self.lyric_pair(&s, pos);
        let note = lyric_note(self.lyrics_on, self.lines_for(&key));
        self.shown_pos = Some((key, pos));
        let block = ART + SEEK_GAP + 26.0 + if lyric.is_some() || note.is_some() { LYRIC_H } else { 0.0 };
        let top = (area.y + (area.h - block) / 2.0).max(area.y).round();
        let (art, text, ctl) = row_boxes(area, top);
        let phase = s.playing.then(|| wave_phase(now));
        self.draw_art(p, art, accent, phase);
        draw_titles(p, text, &s, accent, s.playing);
        let glow = self.pressed.and_then(|(a, at)| press_glow(now.saturating_sub(at)).map(|k| (a, k)));
        draw_controls(p, ctl, s.playing, accent, glow, hits);
        self.draw_volume(p, ctl, accent, hits);

        let duration = s.duration_ms;
        let frac = match (self.drag, duration) {
            (Some(f), _) => f,
            (None, 0) => 0.0,
            (None, d) => pos as f32 / d as f32,
        };
        let seek_y = art.y + ART + SEEK_GAP;
        draw_seek(p, RectF { x: area.x, y: seek_y, w: area.w, h: 0.0 }, frac, phase, accent);
        if duration > 0 {
            hits.push(HitRegion {
                rect: RectF { x: area.x, y: seek_y - 12.0, w: area.w, h: 24.0 },
                action: Action::Music(MusicAction::Seek(0.0)),
                drag: true,
            });
        }
        let shown_ms = (frac.clamp(0.0, 1.0) as f64 * duration as f64) as u64;
        let times = RectF { x: area.x, y: seek_y + 9.0, w: area.w, h: 18.0 };
        let mono = TextStyle { size: 12.5, weight: 600, color: theme.subtext, mono: true, ..TextStyle::default() };
        p.text(&fmt_time(shown_ms), times, &mono);
        let rem = format!("-{}", fmt_time(left_ms(duration, shown_ms)));
        p.text(&rem, times, &TextStyle { align: Align::Right, ..mono });

        if let Some((cur, next)) = lyric {
            let y = times.y + 24.0;
            let st = TextStyle { size: 14.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() };
            p.text(&cur, RectF { x: area.x, y, w: area.w, h: 20.0 }, &st);
            let nx = TextStyle { size: 12.0, weight: 400, color: theme.subtext, ..st };
            p.text(&next, RectF { x: area.x, y: y + 20.0, w: area.w, h: 18.0 }, &nx);
        } else if let Some(n) = note {
            let st = TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr(n), RectF { x: area.x, y: times.y + 32.0, w: area.w, h: 18.0 }, &st);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        match a {
            Action::Listen(i) => {
                if let Some(place) = self.places.get(*i) {
                    crate::controls::system::open(&place.target);
                    ctx.tx.send(AppEvent::CloseIsland);
                }
                false
            }
            Action::Music(m) => {
                self.drag = None;
                self.svc.act(*m);
                self.apply_local(*m);
                true
            }
            Action::SeekPreview(f) => {
                self.drag = Some(f.clamp(0.0, 1.0));
                true
            }
            Action::SetVolume(f) => {
                let f = f.clamp(0.0, 1.0);
                if let Some(a) = &self.audio {
                    let done = match &self.volume_key {
                        Some(key) => a.set_app_volume(key, f),
                        None => a.set_volume(f),
                    };
                    if let Err(e) = done {
                        log::debug(&format!("music volume: {e}"));
                    }
                }
                if let Some(v) = &mut self.volume {
                    v.0 = f;
                    if f > 0.0 {
                        v.1 = false;
                    }
                }
                true
            }
            Action::ToggleMute => {
                if let (Some(a), Some(v)) = (&self.audio, &mut self.volume) {
                    let m = !v.1;
                    let done = match &self.volume_key {
                        Some(key) => a.set_app_mute(key, m),
                        None => a.set_speaker_mute(m),
                    };
                    match done {
                        Ok(()) => v.1 = m,
                        Err(e) => log::debug(&format!("music mute: {e}")),
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Media(snap) => {
                let before = std::mem::replace(&mut self.snap, snap.clone());
                if let (Some(s), None) = (before, snap) {
                    self.last = Some(empty::Last { title: s.title, artist: s.artist, art: self.art.clone() });
                    self.places = empty::places(ctx.dev, &ctx.cfg.music.player, ctx.cfg.music.icons_only);
                }
                self.update_art(ctx);
                self.maybe_fetch_lyrics(ctx);
                self.refresh_volume();
                true
            }
            AppEvent::Volume { level, muted } => {
                // The master volume moved; the row shows the player's own
                // level when it has one, and that did not change.
                if self.volume_key.is_some() {
                    false
                } else {
                    self.volume = Some((*level, *muted));
                    self.snap.is_some()
                }
            }
            AppEvent::Lyrics { key, lines } => {
                if self.lyrics_pending.as_ref() == Some(key) {
                    self.lyrics_pending = None;
                }
                if self.lyrics.len() >= LYRICS_CACHE {
                    self.lyrics.pop_front();
                }
                self.lyrics.push_back((key.clone(), lines.clone()));
                true
            }
            _ => false,
        }
    }

    fn tick_ms(&self) -> Option<u32> {
        let moving = self.snap.as_ref().is_some_and(|s| s.playing && s.duration_ms > 0);
        let age = self.pressed.map(|(_, at)| now_ms().saturating_sub(at));
        frame_interval(moving, age)
    }

    fn live(&self) -> Option<Live> {
        let s = self.snap.as_ref()?;
        if !s.playing {
            return None;
        }
        Some(Live {
            art: self.art.clone(),
            color: self.art_accent.unwrap_or(Rgba(0xFF, 0xFF, 0xFF, 0xFF)),
            title: s.title.clone(),
            artist: s.artist.clone(),
        })
    }
}
