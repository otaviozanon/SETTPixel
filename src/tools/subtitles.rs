//! Subtitle files between SRT, WebVTT and ASS/SSA: timing and plain text,
//! no styling carried across formats.

use std::path::Path;

use super::convert::To;

#[derive(Debug, PartialEq)]
struct Cue {
    start: u64,
    end: u64,
    lines: Vec<String>,
}

/// Converts a subtitle file's text into `to`'s format.
pub fn convert(file: &Path, to: To) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let text = decode(&bytes);
    let ending = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let cues = match ending.as_str() {
        "srt" => parse_srt(&text),
        "vtt" => parse_vtt(&text),
        "ass" | "ssa" => parse_ass(&text),
        _ => Err(format!("unsupported subtitle .{ending}")),
    }?;
    if cues.is_empty() {
        return Err("no cues".into());
    }
    let out = match to {
        To::Srt => write_srt(&cues),
        To::Vtt => write_vtt(&cues),
        To::Ass => write_ass(&cues),
        _ => return Err(format!("unsupported target {:?}", to.ending())),
    };
    Ok(out.into_bytes())
}

/// UTF-8 (with or without a BOM), UTF-16 with a BOM, else UTF-8 lossy.
fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    let rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(rest) {
        Ok(text) => text.to_string(),
        // Legacy subtitle files (especially Portuguese ones) are Windows-1252/ANSI.
        Err(_) => cp1252(rest),
    }
}

/// Windows-1252 bytes as text, for ANSI subtitle files that aren't UTF-8.
fn cp1252(bytes: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
        '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}', '\u{017D}', '\u{FFFD}',
        '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
        '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
    ];
    bytes
        .iter()
        .map(|&b| if (0x80..0xA0).contains(&b) { HIGH[(b - 0x80) as usize] } else { char::from(b) })
        .collect()
}

/// "00:01:02,500", "00:01:02.500" or "01:02.500" as milliseconds.
fn timestamp(s: &str) -> Option<u64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, rest) = match parts.as_slice() {
        [h, m, s] => (h.parse::<u64>().ok()?, m.parse::<u64>().ok()?, *s),
        [m, s] => (0, m.parse::<u64>().ok()?, *s),
        _ => return None,
    };
    if m > 59 {
        return None;
    }
    let (sec, frac) = rest.split_once('.').unwrap_or((rest, ""));
    let sec = sec.parse::<u64>().ok().filter(|v| *v <= 59)?;
    let mut ms = frac.chars().take(3).collect::<String>();
    while ms.len() < 3 {
        ms.push('0');
    }
    let ms: u64 = ms.parse().ok()?;
    Some(((h * 60 + m) * 60 + sec) * 1000 + ms)
}

fn timing_line(line: &str) -> Option<Result<(u64, u64), String>> {
    let (a, b) = line.split_once("-->")?;
    let end = b.split_whitespace().next().unwrap_or("");
    match (timestamp(a), timestamp(end)) {
        (Some(s), Some(e)) => Some(Ok((s, e))),
        _ => Some(Err(format!("bad timing: {line}"))),
    }
}

fn strip_tags(line: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in line.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&quot;", "\"")
}

fn parse_cues(text: &str, vtt: bool) -> Result<Vec<Cue>, String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    let mut timing: Option<(u64, u64)> = None;
    let mut lines: Vec<String> = Vec::new();
    let mut saw_timing = false;
    let flush = |cues: &mut Vec<Cue>, timing: &mut Option<(u64, u64)>, lines: &mut Vec<String>| {
        if let Some((start, end)) = timing.take() {
            cues.push(Cue { start, end, lines: std::mem::take(lines) });
        }
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            flush(&mut cues, &mut timing, &mut lines);
            continue;
        }
        if line.contains("-->") {
            flush(&mut cues, &mut timing, &mut lines);
            timing = Some(timing_line(line).ok_or_else(|| format!("bad timing: {line}"))??);
            saw_timing = true;
            continue;
        }
        if timing.is_some() {
            lines.push(if vtt { strip_tags(line) } else { line.to_string() });
        }
    }
    flush(&mut cues, &mut timing, &mut lines);
    if !saw_timing {
        return Err("no timing lines".into());
    }
    cues.retain(|c| !c.lines.is_empty());
    Ok(cues)
}

fn parse_srt(text: &str) -> Result<Vec<Cue>, String> {
    parse_cues(text, false)
}

fn parse_vtt(text: &str) -> Result<Vec<Cue>, String> {
    parse_cues(text, true)
}

/// "0:00:01.50" (ASS/SSA: centiseconds, or milliseconds) as milliseconds.
fn ass_timestamp(s: &str) -> Option<u64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    let [h, m, rest] = parts.as_slice() else { return None };
    let (h, m) = (h.parse::<u64>().ok()?, m.parse::<u64>().ok().filter(|m| *m <= 59)?);
    let (sec, frac) = rest.split_once('.').unwrap_or((*rest, ""));
    let sec = sec.parse::<u64>().ok().filter(|v| *v <= 59)?;
    let scale = match frac.len() {
        3 => 1,
        _ => 10,
    };
    let frac: u64 = frac.chars().take(3).collect::<String>().parse().ok()?;
    Some(((h * 60 + m) * 60 + sec) * 1000 + frac * scale)
}

fn clean_ass(text: &str) -> Vec<String> {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                for d in chars.by_ref() {
                    if d == '}' {
                        break;
                    }
                }
            }
            '\\' => match chars.peek() {
                Some('N') | Some('n') => {
                    chars.next();
                    out.push('\n');
                }
                Some('h') => {
                    chars.next();
                    out.push(' ');
                }
                _ => out.push('\\'),
            },
            _ => out.push(c),
        }
    }
    out.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

fn parse_ass(text: &str) -> Result<Vec<Cue>, String> {
    let mut fields: Vec<String> = ["Layer", "Start", "End", "Style", "Name", "MarginL", "MarginR", "MarginV", "Effect", "Text"]
        .into_iter()
        .map(String::from)
        .collect();
    let mut in_events = false;
    let mut cues = Vec::new();
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.starts_with('[') {
            in_events = line.eq_ignore_ascii_case("[Events]");
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(rest) = line.strip_prefix("Format:") {
            fields = rest.split(',').map(|f| f.trim().to_string()).collect();
            continue;
        }
        let Some(rest) = line.strip_prefix("Dialogue:") else { continue };
        let n = fields.len().max(1);
        let parts: Vec<&str> = rest.splitn(n, ',').collect();
        if parts.len() < n {
            continue;
        }
        let at = |name: &str, fallback: usize| fields.iter().position(|f| f.eq_ignore_ascii_case(name)).unwrap_or(fallback);
        let start = ass_timestamp(parts[at("Start", 1)]).ok_or_else(|| format!("bad ASS start: {line}"))?;
        let end = ass_timestamp(parts[at("End", 2)]).ok_or_else(|| format!("bad ASS end: {line}"))?;
        let lines = clean_ass(parts[at("Text", n - 1)]);
        if !lines.is_empty() {
            cues.push(Cue { start, end, lines });
        }
    }
    Ok(cues)
}

fn srt_time(ms: u64) -> String {
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1_000 % 60, ms % 1_000)
}

fn vtt_time(ms: u64) -> String {
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1_000 % 60, ms % 1_000)
}

fn ass_time(ms: u64) -> String {
    let cs = ms / 10;
    format!("{}:{:02}:{:02}.{:02}", ms / 3_600_000, ms / 60_000 % 60, ms / 1_000 % 60, cs % 100)
}

fn write_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, srt_time(c.start), srt_time(c.end), c.lines.join("\n")));
    }
    out
}

fn write_vtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for c in cues {
        out.push_str(&format!("{} --> {}\n{}\n\n", vtt_time(c.start), vtt_time(c.end), c.lines.join("\n")));
    }
    out
}

fn write_ass(cues: &[Cue]) -> String {
    let mut out = String::new();
    out.push_str("[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\nWrapStyle: 0\n\n");
    out.push_str("[V4+ Styles]\n");
    out.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
    out.push_str("Style: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1\n\n");
    out.push_str("[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
    for c in cues {
        let text = c.lines.join("\\N");
        out.push_str(&format!("Dialogue: 0,{},{},Default,,0,0,0,,{}\n", ass_time(c.start), ass_time(c.end), text));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_parse_all_three_shapes() {
        assert_eq!(timestamp("00:01:02,500"), Some(62_500));
        assert_eq!(timestamp("00:01:02.500"), Some(62_500));
        assert_eq!(timestamp("01:02.5"), Some(62_500));
        assert_eq!(timestamp("bad"), None);
        assert_eq!(ass_timestamp("0:00:01.50"), Some(1_500));
        assert_eq!(ass_timestamp("1:02:03.004"), Some(3_723_004));
    }

    #[test]
    fn srt_to_vtt_and_back_keeps_timing_and_lines() {
        let srt = "1\r\n00:00:01,500 --> 00:00:03,250\r\nOla mundo\r\nsegunda linha\r\n\r\n2\r\n00:01:00,000 --> 00:01:02,000\r\nBye\r\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0], Cue { start: 1_500, end: 3_250, lines: vec!["Ola mundo".into(), "segunda linha".into()] });
        let vtt = write_vtt(&cues);
        assert!(vtt.starts_with("WEBVTT\n\n00:00:01.500 --> 00:00:03.250\n"));
        let back = parse_vtt(&vtt).unwrap();
        assert_eq!(back, cues);
        let srt2 = write_srt(&back);
        assert!(srt2.contains("1\n00:00:01,500 --> 00:00:03,250\nOla mundo\nsegunda linha\n"));
    }

    #[test]
    fn vtt_tags_and_cue_ids_are_cleaned() {
        let text = "WEBVTT\n\nNOTE ignore me\n\ncue-1\n00:01.000 --> 00:02.250 align:start\n<v Ana>Hi &amp; bye</v>\n";
        let cues = parse_vtt(text).unwrap();
        assert_eq!(cues, vec![Cue { start: 1_000, end: 2_250, lines: vec!["Hi & bye".into()] }]);
    }

    #[test]
    fn ass_dialogue_text_drops_override_codes_and_keeps_newlines() {
        let text = "[Script Info]\nTitle: x\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.50,0:00:03.25,Default,,0,0,0,,{\\i1}Hello{\\i0}\\Nworld, again\n";
        let cues = parse_ass(text).unwrap();
        assert_eq!(cues, vec![Cue { start: 1_500, end: 3_250, lines: vec!["Hello".into(), "world, again".into()] }]);
        let ass = write_ass(&cues);
        assert!(ass.contains("Dialogue: 0,0:00:01.50,0:00:03.25,Default,,0,0,0,,Hello\\Nworld, again"));
    }

    #[test]
    fn legacy_windows_1252_subtitles_keep_accents() {
        let text = decode(&[b'O', b'l', 0xE1, b' ', 0x93, b'o', b't', b'i', b'm', b'o', 0x94]);
        assert_eq!(text, "Ol\u{e1} \u{201c}otimo\u{201d}");
        let srt = b"1\n00:00:01,000 --> 00:00:02,000\nA\xe7\xe3o\n";
        let cues = parse_srt(&decode(srt)).unwrap();
        assert_eq!(cues[0].lines, ["A\u{e7}\u{e3}o"]);
    }

    /// Real subtitle files from `NP_SUBS`: each one becomes every other
    /// format, with timing lines and non-empty text.
    #[test]
    #[ignore = "needs real subtitles in NP_SUBS"]
    fn real_subtitles_convert() {
        use crate::tools::convert::{Kind, To, convert};
        use std::sync::atomic::AtomicBool;
        let dir = std::path::PathBuf::from(std::env::var("NP_SUBS").expect("NP_SUBS"));
        let go = AtomicBool::new(false);
        let mut seen = 0;
        for entry in std::fs::read_dir(&dir).expect("NP_SUBS folder").flatten() {
            let path = entry.path();
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !["srt", "vtt", "ass", "ssa"].contains(&ext.as_str()) {
                continue;
            }
            for to in [To::Srt, To::Vtt, To::Ass] {
                if to.ending() == ext {
                    continue;
                }
                let files = vec![path.to_string_lossy().into_owned()];
                let o = convert(&files, Kind::Subtitle, to, &go, &|_| {});
                assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{} -> {:?}: {:?}", path.display(), to, path);
                let out = std::fs::read_to_string(&o.made[0]).unwrap();
                assert!(out.contains("-->") || out.contains("Dialogue:"), "{:?} -> {:?}: {out}", path, to);
                assert!(out.lines().count() > 2, "{:?} -> {:?}", path, to);
                let _ = std::fs::remove_file(&o.made[0]);
            }
            println!("{}: ok", path.file_name().unwrap().to_string_lossy());
            seen += 1;
        }
        assert!(seen > 0, "no real subtitle in {}", dir.display());
    }

    #[test]
    fn unreadable_input_is_an_error() {
        assert!(parse_srt("just text").is_err());
        assert!(parse_ass("[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,hi\n").is_ok());
        assert!(parse_ass("[Script Info]\nTitle: x\n").unwrap().is_empty());
    }

    #[test]
    fn srt_file_converts_to_vtt_beside_it() {
        use crate::tools::convert::{Kind, To, convert};
        use std::sync::atomic::AtomicBool;
        let p = std::env::temp_dir().join(format!("settpixel-sub-{}.srt", std::process::id()));
        std::fs::write(&p, "1\n00:00:01,000 --> 00:00:02,000\nHello\n").unwrap();
        let go = AtomicBool::new(false);
        let files = vec![p.to_string_lossy().into_owned()];
        let o = convert(&files, Kind::Subtitle, To::Vtt, &go, &|_| {});
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""));
        assert_eq!(std::fs::read_to_string(&o.made[0]).unwrap(), "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\n\n");
        let _ = std::fs::remove_file(&o.made[0]);
        let _ = std::fs::remove_file(p);
    }
}
