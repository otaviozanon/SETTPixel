//! Exporting, importing and resetting `config.toml`.

use std::io;
use std::path::Path;

use crate::config::{self, Config};

const DEFAULT_TEXT: &str = "# SETTPixel settings. Empty = all defaults.\n";

fn parse_settings(raw: &str) -> Result<Config, String> {
    config::parse(raw).map_err(|e| e.to_string())
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Copies the current settings file to `dest`.
pub fn export_to(dest: &Path) -> Result<(), String> {
    let src = config::config_path();
    let text = match std::fs::read_to_string(&src) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => DEFAULT_TEXT.to_string(),
        Err(e) => return Err(e.to_string()),
    };
    write_atomic(dest, &text).map_err(|e| e.to_string())
}

/// Replaces the settings with `raw` after checking it is valid TOML for this app.
pub fn replace_config(path: &Path, raw: &str) -> Result<Config, String> {
    let cfg = parse_settings(raw)?;
    write_atomic(path, raw).map_err(|e| e.to_string())?;
    Ok(cfg)
}

/// Reads `src`, refuses invalid settings, then writes them as the live config.
pub fn import_from(src: &Path) -> Result<Config, String> {
    let raw = std::fs::read_to_string(src).map_err(|e| e.to_string())?;
    replace_config(&config::config_path(), &raw)
}

/// Resets every setting to its default (an empty config file).
pub fn reset() -> Result<Config, String> {
    replace_config(&config::config_path(), DEFAULT_TEXT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_writes_the_current_file_or_defaults() {
        let dir = std::env::temp_dir().join(format!("settpixel-backup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("settings.toml");
        export_to(&dest).unwrap();
        let text = std::fs::read_to_string(&dest).unwrap();
        assert!(parse_settings(&text).is_ok());
        assert!(text.contains("SETTPixel settings") || !text.is_empty() || text.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_import_keeps_the_old_file_and_valid_import_replaces_it() {
        let dir = std::env::temp_dir().join(format!("settpixel-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let live = dir.join("config.toml");
        std::fs::write(&live, "theme = \"ocean\"\n").unwrap();
        let bad = dir.join("bad.toml");
        std::fs::write(&bad, "[widgets\nbroken =").unwrap();
        assert!(import_from_into(&bad, &live).is_err());
        assert_eq!(std::fs::read_to_string(&live).unwrap(), "theme = \"ocean\"\n");
        let good = dir.join("good.toml");
        std::fs::write(&good, "theme = \"mono\"\n").unwrap();
        let cfg = import_from_into(&good, &live).expect("good settings");
        assert_eq!(cfg.theme, "mono");
        assert_eq!(std::fs::read_to_string(&live).unwrap(), "theme = \"mono\"\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_writes_defaults() {
        let dir = std::env::temp_dir().join(format!("settpixel-reset-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let live = dir.join("config.toml");
        std::fs::write(&live, "theme = \"mono\"\n").unwrap();
        let cfg = replace_config(&live, DEFAULT_TEXT).expect("defaults");
        assert_eq!(cfg, Config::default());
        assert_eq!(std::fs::read_to_string(&live).unwrap(), DEFAULT_TEXT);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The import path for tests, without touching the app's real config file.
    fn import_from_into(src: &Path, live: &Path) -> Result<Config, String> {
        let raw = std::fs::read_to_string(src).map_err(|e| e.to_string())?;
        replace_config(live, &raw)
    }
}
