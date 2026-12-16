//! The timer's chime: three bundled WAVs, their samples scaled by the user's
//! volume setting (0 to 100).

use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

/// The sounds the settings offer: config value and bundled WAV.
const SOUNDS: [(&str, &[u8]); 3] = [
    ("soft", include_bytes!("../res/sounds/soft.wav")),
    ("reminder", include_bytes!("../res/sounds/reminder.wav")),
    ("chimes", include_bytes!("../res/sounds/chimes.wav")),
];

/// Plays the timer chime at `volume` (0..=100), using the chosen `sound`.
/// Zero volume stays silent.
pub fn play_timer(volume: u32, sound: &str) {
    let volume = volume.min(100) as u8;
    if volume == 0 {
        return;
    }
    let Some(wav) = scale_pcm16(wav_for(sound), volume) else {
        return;
    };
    // The worker owns the bytes until PlaySoundW (synchronous by default)
    // finishes, so the UI thread never waits on the sound.
    std::thread::spawn(move || unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_NODEFAULT);
    });
}

/// The bundled WAV for `sound`; unknown names get the soft one.
fn wav_for(sound: &str) -> &'static [u8] {
    SOUNDS.iter().find(|(name, _)| *name == sound).map_or(SOUNDS[0].1, |(_, wav)| *wav)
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
    if volume == 0 {
        return Some(zero_samples(raw, start, end));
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

/// A silent copy of `raw` with its PCM samples zeroed.
fn zero_samples(raw: &[u8], start: usize, end: usize) -> Vec<u8> {
    let mut out = raw.to_vec();
    out[start..end].fill(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(w: &[u8]) -> u32 {
        w[44..].chunks_exact(2).filter_map(|c| Some(u32::from(i16::from_le_bytes([c[0], c[1]]).unsigned_abs()))).max().unwrap_or(0)
    }

    #[test]
    fn every_bundled_sound_is_valid_and_audible() {
        for (name, raw) in SOUNDS {
            assert!(raw.len() > 44 && &raw[..4] == b"RIFF" && &raw[8..12] == b"WAVE", "{name}");
            let full = scale_pcm16(raw, 100).expect(name);
            let half = scale_pcm16(raw, 50).expect(name);
            assert!(peak(&full) > peak(&half) && peak(&half) > 1000, "{name}");
            assert!(peak(&full) < 32767, "{name}: clipped safely");
        }
        assert_eq!(wav_for("nope"), wav_for("soft"));
        assert_ne!(wav_for("soft"), wav_for("reminder"));
        assert_ne!(wav_for("reminder"), wav_for("chimes"));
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
        assert_eq!(scale_pcm16(&wav, 0).map(|w| peak(&w)), Some(0));
        assert!(scale_pcm16(b"nope", 50).is_none());
    }
}
