//! The timer's chime: Windows' own notification sound, its samples scaled
//! by the user's volume setting (0 to 100); a small synthesized chime is the
//! fallback when Windows has no notification file.

use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::OnceLock;

use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

const RATE: u32 = 44_100;
const DURATION_MS: u32 = 760;
/// Fallback chime notes: (frequency Hz, start ms, length ms, gain).
const NOTES: [(f32, u32, u32, f32); 3] = [(659.25, 0, 430, 0.50), (783.99, 130, 470, 0.45), (1046.50, 270, 490, 0.50)];
/// The sounds the settings offer: config value and Windows' file name.
const SYSTEM_SOUNDS: [(&str, &str); 3] = [
    ("soft", "Windows Notify System Generic.wav"),
    ("reminder", "Windows Notify Calendar.wav"),
    ("chimes", "chimes.wav"),
];

/// Plays the timer chime at `volume` (0..=100), using the chosen `sound`.
/// Zero volume stays silent.
pub fn play_timer(volume: u32, sound: &str) {
    let volume = volume.min(100) as u8;
    if volume == 0 {
        return;
    }
    let wav = system_sound(sound)
        .and_then(|raw| scale_pcm16(raw, volume))
        .unwrap_or_else(|| fallback_wav(volume));
    if wav.is_empty() {
        return;
    }
    // The thread owns the bytes while Windows reads them (SND_MEMORY).
    std::thread::spawn(move || unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_NODEFAULT);
    });
}

/// The index of `sound` in `SYSTEM_SOUNDS`; unknown names get the soft one.
fn sound_index(sound: &str) -> usize {
    SYSTEM_SOUNDS.iter().position(|(name, _)| *name == sound).unwrap_or(0)
}

/// The chosen Windows notification WAV, read once per sound.
fn system_sound(sound: &str) -> Option<&'static [u8]> {
    static CACHE: [OnceLock<Option<Vec<u8>>>; SYSTEM_SOUNDS.len()] = [const { OnceLock::new() }; SYSTEM_SOUNDS.len()];
    CACHE[sound_index(sound)]
        .get_or_init(|| {
            let media = std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
                .join("Media");
            std::fs::read(media.join(SYSTEM_SOUNDS[sound_index(sound)].1)).ok().filter(|b| !b.is_empty())
        })
        .as_deref()
}

/// A copy of 16-bit PCM `raw` whose samples are scaled by `volume` (0..=100).
pub fn scale_pcm16(raw: &[u8], volume: u8) -> Option<Vec<u8>> {
    if raw.len() < 12 || &raw[..4] != b"RIFF" || &raw[8..12] != b"WAVE" {
        return None;
    }
    let mut i = 12;
    let mut pcm = false;
    let mut data: Option<(usize, usize)> = None;
    while i + 8 <= raw.len() {
        let id = &raw[i..i + 4];
        let size = u32::from_le_bytes(raw[i + 4..i + 8].try_into().ok()?) as usize;
        let body = i + 8;
        let end = body.checked_add(size)?;
        if end > raw.len() {
            break;
        }
        if id == b"fmt " && size >= 16 {
            let format = u16::from_le_bytes([raw[body], raw[body + 1]]);
            let bits = u16::from_le_bytes([raw[body + 14], raw[body + 15]]);
            pcm = format == 1 && bits == 16;
        } else if id == b"data" && data.is_none() {
            data = Some((body, end));
        }
        i = end + (size & 1);
    }
    let (start, end) = data?;
    if !pcm {
        return None;
    }
    let gain = f32::from(volume.min(100)) / 100.0;
    let mut out = raw.to_vec();
    let mut p = start;
    while p + 1 < end {
        let sample = i16::from_le_bytes([out[p], out[p + 1]]) as f32 * gain;
        let scaled = sample.round().clamp(-32768.0, 32767.0) as i16;
        out[p..p + 2].copy_from_slice(&scaled.to_le_bytes());
        p += 2;
    }
    Some(out)
}

/// The synthesized chime, used when no Windows notification sound is found.
fn fallback_wav(volume: u8) -> Vec<u8> {
    let gain = f32::from(volume.min(100)) / 100.0;
    if gain <= 0.0 {
        return Vec::new();
    }
    let count = (RATE * DURATION_MS / 1000) as usize;
    let mut buf = vec![0.0f32; count];
    for &(freq, start, len, g) in &NOTES {
        let at = (RATE * start / 1000) as usize;
        let n = (RATE * len / 1000) as usize;
        let secs = len as f32 / RATE as f32;
        for i in 0..n {
            if at + i >= buf.len() {
                break;
            }
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.008).min(1.0);
            let decay = (-t * 4.5).exp();
            let tail = ((secs - t) / 0.02).clamp(0.0, 1.0);
            buf[at + i] += (TAU * freq * t).sin() * g * gain * attack * decay * tail;
        }
    }
    let mut out = Vec::with_capacity(44 + count * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + count * 2) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&((count * 2) as u32).to_le_bytes());
    for v in buf {
        let sample = (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_empty() {
        assert!(fallback_wav(0).is_empty());
        assert!(scale_pcm16(&fallback_wav(100), 0).is_some(), "scaled to zero still plays silence");
    }

    #[test]
    fn volume_scales_pcm_samples() {
        // A tiny mono 16-bit WAV with samples 1000 and -2000.
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + 4).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&4u32.to_le_bytes());
        wav.extend_from_slice(&1000i16.to_le_bytes());
        wav.extend_from_slice(&(-2000i16).to_le_bytes());
        let half = scale_pcm16(&wav, 50).expect("pcm");
        assert_eq!(&half[..4], b"RIFF");
        assert_eq!(i16::from_le_bytes([half[44], half[45]]), 500);
        assert_eq!(i16::from_le_bytes([half[46], half[47]]), -1000);
        assert_eq!(scale_pcm16(&wav, 100), Some(wav.clone()));
        assert!(scale_pcm16(b"nope", 50).is_none());
        let loud = fallback_wav(100);
        let quiet = fallback_wav(50);
        let peak = |w: &[u8]| w[44..].chunks_exact(2).filter_map(|c| Some(i16::from_le_bytes([c[0], c[1]]).unsigned_abs())).max().unwrap_or(0);
        assert!(peak(&loud) > peak(&quiet) && peak(&quiet) > 0);
    }

    #[test]
    fn every_sound_option_resolves() {
        assert_eq!(sound_index("soft"), 0);
        assert_eq!(sound_index("reminder"), 1);
        assert_eq!(sound_index("chimes"), 2);
        assert_eq!(sound_index("nope"), 0);
        for (name, file) in SYSTEM_SOUNDS {
            assert!(file.ends_with(".wav"), "{name}");
            if let Some(raw) = system_sound(name) {
                assert!(scale_pcm16(raw, 70).is_some(), "{name}: the system WAV is 16-bit PCM");
            }
        }
    }
}
