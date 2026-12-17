//! The newest GitHub release, as far as the app cares: its tag and the
//! `SETTPixel.exe` asset to fetch. Integrity is GitHub over TLS plus the
//! expected executable shape.

use serde::Deserialize;

const ASSET: &str = "SETTPixel.exe";
/// The release executable is about 2 MB; anything near these bounds isn't one.
const MIN_SIZE: u64 = 300 * 1024;
const MAX_SIZE: u64 = 30 * 1024 * 1024;

pub type Version = [u32; 3];

/// "1.2.3"; anything else isn't a release's number.
pub fn version_of(s: &str) -> Option<Version> {
    let parts: Vec<u32> = s.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// This program's own.
pub fn current() -> Version {
    version_of(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

#[derive(Deserialize)]
struct Raw {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// A newer version, with where its executable lies.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    pub url: String,
    size: u64,
}

/// What became of a look at the newest release.
#[derive(Debug, PartialEq)]
pub enum Found {
    Newer(Offer),
    Latest,
    /// Not a release with the expected asset, or not a release at all.
    Refused,
}

pub fn read(json: serde_json::Value, now: Version) -> Found {
    let Ok(r) = serde_json::from_value::<Raw>(json) else { return Found::Refused };
    let Some(version) = version_of(r.tag_name.trim_start_matches(['v', 'V'])) else { return Found::Refused };
    let Some(asset) = r.assets.into_iter().find(|a| a.name == ASSET) else { return Found::Refused };
    if !(MIN_SIZE..=MAX_SIZE).contains(&asset.size) || asset.browser_download_url.is_empty() {
        return Found::Refused;
    }
    if version > now {
        Found::Newer(Offer { version: format!("{}.{}.{}", version[0], version[1], version[2]), url: asset.browser_download_url, size: asset.size })
    } else {
        Found::Latest
    }
}

impl Offer {
    /// `file` is the executable GitHub said this release has.
    pub fn matches(&self, file: &[u8]) -> bool {
        file.len() as u64 == self.size && file.starts_with(b"MZ")
    }
}

#[cfg(test)]
pub const RELEASE: &str = r#"{"tag_name":"v0.0.1","assets":[{"name":"SETTPixel.exe","size":400000,"browser_download_url":"https://example.invalid/SETTPixel.exe"}]}"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn look(text: &str, now: Version) -> Found {
        read(serde_json::from_str(text).unwrap(), now)
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(version_of("1.10.0") > version_of("1.9.9"));
        assert!(version_of("1.0").is_none() && version_of("1.0.0-beta").is_none() && version_of("").is_none());
        assert_ne!(current(), [0, 0, 0]);
    }

    #[test]
    fn a_release_with_the_exe_is_taken_only_when_it_is_newer() {
        let Found::Newer(o) = look(RELEASE, [0, 0, 0]) else { panic!("refused") };
        assert_eq!(o.version, "0.0.1");
        let mut exe = b"MZ".to_vec();
        exe.resize(400_000, 0);
        assert!(o.matches(&exe));
        assert!(!o.matches(&exe[1..]) && !o.matches(b"not a program"));
        assert_eq!(look(RELEASE, [0, 0, 1]), Found::Latest);
        assert_eq!(look(RELEASE, [1, 0, 0]), Found::Latest);
    }

    #[test]
    fn a_release_without_the_exe_is_refused() {
        assert_eq!(look(&RELEASE.replace("SETTPixel.exe", "setup.exe"), [0, 0, 0]), Found::Refused);
        assert_eq!(look(&RELEASE.replace("v0.0.1", "nightly"), [0, 0, 0]), Found::Refused);
        assert_eq!(look(&RELEASE.replace("400000", "10"), [0, 0, 0]), Found::Refused);
        assert_eq!(look("[]", [0, 0, 0]), Found::Refused);
    }
}
