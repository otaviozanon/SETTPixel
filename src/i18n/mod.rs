//! Languages: the words SETTPixel shows, in the language chosen in Settings
//! (`general.language`), or Windows' own when it is "system". English and
//! Portuguese (Brazil) only.
//!
//! # Marking a string
//!
//! The English text is the key. Every word the user sees goes through one
//! of these, always with a string literal, so the test in `keys` can find
//! it by reading the source:
//!
//! - `tr("Wi-Fi")` gives the text in the current language (`&'static str`
//!   for a literal). Use it where the text is drawn or made.
//! - `trf("Volume {}%", &[&pct])` fills each `{}` with the next value, in
//!   order. A translation may move the `{}` within its sentence, or write
//!   `{0}`, `{1}` to put them in another order.
//! - `k!("Thin line")` only marks a key and gives the literal back. Use it
//!   in tables, consts and statics, where a function can't be called; the
//!   code that draws the text translates it with `tr(value)`.
//!
//! # Files
//!
//! `src/i18n/lang/pt-BR.txt`, UTF-8, one entry per line:
//! `English text<TAB>Translated text`. Lines starting with `#` are comments.
//! `keys.txt` lists every key, sorted; `NP_WRITE_KEYS=1 cargo test keys`
//! writes it again after strings change in the code.

#[cfg(test)]
mod keys;

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Marks `$s` as a key to translate later with `tr`; gives it back as it is.
macro_rules! k {
    ($s:literal) => {
        $s
    };
}

/// A language SETTPixel can show.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum Lang {
    En,
    PtBr,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::PtBr];

    /// Its value for `general.language`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::PtBr => "pt-BR",
        }
    }

    /// Its name in its own language (never translated).
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::PtBr => "Português (Brasil)",
        }
    }

    /// The locale DirectWrite is told.
    pub fn locale(self) -> &'static str {
        match self {
            Lang::En => "en-us",
            Lang::PtBr => "pt-BR",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code().eq_ignore_ascii_case(code))
    }

    /// The translations file, as built into the program.
    fn file(self) -> &'static str {
        match self {
            Lang::En => "",
            Lang::PtBr => include_str!("lang/pt-BR.txt"),
        }
    }

    fn from_u8(v: u8) -> Lang {
        Lang::ALL.get(v as usize).copied().unwrap_or(Lang::En)
    }
}

/// The value of `general.language` that follows Windows.
pub const SYSTEM: &str = "system";

/// The language shown now. Read from any thread: errors and tips are made
/// on worker threads too.
static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn current() -> Lang {
    Lang::from_u8(CURRENT.load(Ordering::Relaxed))
}

/// Shows `lang` from now on; whether it is another one than before.
pub fn set(lang: Lang) -> bool {
    CURRENT.swap(lang as u8, Ordering::Relaxed) != lang as u8
}

/// Follows `general.language` (`system`, a code, or anything else, which
/// means `system`); whether the language changed.
pub fn apply(setting: &str) -> bool {
    set(resolve(setting, &windows_language()))
}

/// The language "Same as Windows" means on this PC.
pub fn windows_lang() -> Lang {
    from_locale(&windows_language()).unwrap_or(Lang::En)
}

/// The language for `setting`, with Windows showing `windows`.
pub fn resolve(setting: &str, windows: &str) -> Lang {
    Lang::from_code(setting).unwrap_or_else(|| from_locale(windows).unwrap_or(Lang::En))
}

/// The closest language we have for a Windows locale name ("pt-PT"); none
/// when we don't have it.
pub fn from_locale(name: &str) -> Option<Lang> {
    let lower = name.trim().to_ascii_lowercase().replace('_', "-");
    let lang = lower.split('-').next()?;
    Some(match lang {
        "en" => Lang::En,
        "pt" => Lang::PtBr,
        _ => return None,
    })
}

/// The name of the language Windows shows ("en-US"), or of the user's
/// regional format when that can't be had.
fn windows_language() -> String {
    use windows::Win32::Globalization::{GetUserDefaultLocaleName, GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut buf = [0u16; 85];
    unsafe {
        let n = LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut buf), 0);
        if n > 1 {
            return String::from_utf16_lossy(&buf[..n as usize - 1]);
        }
        let n = GetUserDefaultLocaleName(&mut buf);
        if n > 1 {
            return String::from_utf16_lossy(&buf[..n as usize - 1]);
        }
    }
    String::new()
}

/// The entries of a language file: English key to translation. Lines that
/// aren't `key<TAB>translation` are left out (the tests point them out).
pub fn parse(text: &str) -> HashMap<&str, &str> {
    text.strip_prefix('\u{FEFF}')
        .unwrap_or(text)
        .lines()
        .filter_map(entry)
        .collect()
}

/// One line of a language file as (key, translation).
fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_end_matches('\r');
    if line.starts_with('#') {
        return None;
    }
    let (key, text) = line.split_once('\t')?;
    (!key.is_empty() && !text.trim().is_empty() && !text.contains('\t')).then_some((key, text))
}

fn table(lang: Lang) -> &'static HashMap<&'static str, &'static str> {
    static TABLES: [OnceLock<HashMap<&'static str, &'static str>>; 2] = [const { OnceLock::new() }; 2];
    TABLES[lang as usize].get_or_init(|| parse(lang.file()))
}

/// `key` in the current language; `key` itself when there is no translation.
pub fn tr(key: &str) -> &str {
    tr_lang(current(), key)
}

/// `key` in `lang`; `key` itself when there is no translation.
pub fn tr_lang(lang: Lang, key: &str) -> &str {
    match lang {
        Lang::En => key,
        lang => table(lang).get(key).copied().unwrap_or(key),
    }
}

/// `key` in the current language with its `{}` filled by `args`, in order.
pub fn trf(key: &str, args: &[&dyn Display]) -> String {
    let words: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    fill(tr(key), &words)
}

/// `template` with each `{}` replaced by the next of `args`, and each
/// `{0}`, `{1}`… by that one. Other braces stay as they are.
pub fn fill(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len() + args.iter().map(String::len).sum::<usize>());
    let mut next = 0;
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}').filter(|&c| after[..c].bytes().all(|b| b.is_ascii_digit()));
        match close {
            Some(c) => {
                let index = if c == 0 {
                    next += 1;
                    next - 1
                } else {
                    after[..c].parse().unwrap_or(usize::MAX)
                };
                match args.get(index) {
                    Some(a) => out.push_str(a),
                    None => out.push_str(&rest[open..open + c + 2]),
                }
                rest = &after[c + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// How many values `text` takes: its `{}`, `{0}`, `{1}`…
#[cfg(test)]
pub fn placeholders(text: &str) -> usize {
    let mut n = 0;
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(c) if after[..c].bytes().all(|b| b.is_ascii_digit()) => {
                n += 1;
                rest = &after[c + 1..];
            }
            _ => rest = after,
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_languages_map_to_the_closest_we_have() {
        assert_eq!(from_locale("en-US"), Some(Lang::En));
        assert_eq!(from_locale("en-GB"), Some(Lang::En));
        assert_eq!(from_locale("pt-PT"), Some(Lang::PtBr));
        assert_eq!(from_locale("pt-BR"), Some(Lang::PtBr));
        assert_eq!(from_locale("es-MX"), None);
        assert_eq!(from_locale("ja-JP"), None);
        assert_eq!(from_locale("nl-NL"), None);
        assert_eq!(from_locale(""), None);
    }

    #[test]
    fn the_setting_picks_a_language_or_follows_windows() {
        assert_eq!(resolve("system", "pt-BR"), Lang::PtBr);
        assert_eq!(resolve("system", "nl-NL"), Lang::En);
        assert_eq!(resolve("pt-BR", "en-US"), Lang::PtBr);
        assert_eq!(resolve("pt-br", "en-US"), Lang::PtBr);
        assert_eq!(resolve("klingon", "pt-PT"), Lang::PtBr);
        assert_eq!(resolve("en", "pt-BR"), Lang::En);
        assert_eq!(resolve("", "pt-BR"), Lang::PtBr);
    }

    #[test]
    fn codes_round_trip_and_each_language_has_its_file() {
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), Some(l));
            assert_eq!(Lang::from_u8(l as u8), l);
            assert!(!l.native_name().is_empty() && !l.locale().is_empty());
        }
        assert_eq!(Lang::from_code("system"), None);
    }

    #[test]
    fn a_file_is_lines_of_key_tab_translation() {
        let t = parse("\u{FEFF}# comment\r\nWi-Fi\tWLAN\r\n\nNo tab here\nVolume {}%\tVolume {} %\n#Off\tAus\nEmpty\t \nTwo\ttabs\there\n\tNo key\n");
        assert_eq!(t.len(), 2, "{t:?}");
        assert_eq!(t.get("Wi-Fi"), Some(&"WLAN"));
        assert_eq!(t.get("Volume {}%"), Some(&"Volume {} %"));
    }

    #[test]
    fn values_fill_the_placeholders_in_order_or_by_number() {
        let args = ["3".to_string(), "Music".to_string()];
        assert_eq!(fill("{} of {}", &args), "3 of Music");
        assert_eq!(fill("{1}: {0}", &args), "Music: 3");
        assert_eq!(fill("Volume {}%", &args[..1]), "Volume 3%");
        assert_eq!(fill("no values", &args), "no values");
        assert_eq!(fill("{} {} {}", &args), "3 Music {}");
        assert_eq!(fill("{x} {", &args), "{x} {");
        assert_eq!(fill("{5}", &args), "{5}");
    }

    #[test]
    fn placeholders_are_counted() {
        assert_eq!(placeholders("Volume {}%"), 1);
        assert_eq!(placeholders("{1} {0}"), 2);
        assert_eq!(placeholders("{x} {"), 0);
        assert_eq!(placeholders("none"), 0);
    }

    #[test]
    fn english_is_the_key_itself() {
        assert_eq!(current(), Lang::En);
        assert_eq!(tr("Wi-Fi"), "Wi-Fi");
        assert_eq!(trf("Volume {}%", &[&40]), "Volume 40%");
    }
}
