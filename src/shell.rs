//! Opening apps and files through the Windows shell, and checking app ids.

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{IShellItem, SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST, SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SHGetIDListFromObject, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::HSTRING;

const APPS_FOLDER_SHELL: &str = "shell:AppsFolder\\";
const MAX_APP_ID: usize = 512;

/// Whether an app id is safe to look up and open. Any program can set its
/// window's app id, so ids with quotes, control characters or the like are
/// refused rather than passed on.
pub fn valid_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_APP_ID
        && id.trim() == id
        && !id.chars().any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '*' | '?' | '/' | '%'))
}

/// Opens what the shell finds at `parsing` by invoking its item directly,
/// so nothing is ever parsed as a command line.
pub fn invoke_item(parsing: &str) -> bool {
    unsafe {
        let item: windows::core::Result<IShellItem> = SHCreateItemFromParsingName(&HSTRING::from(parsing), None);
        let Ok(item) = item else { return false };
        let Ok(pidl) = SHGetIDListFromObject(&item) else { return false };
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI,
            lpIDList: pidl.cast(),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let ok = ShellExecuteExW(&mut info).is_ok();
        CoTaskMemFree(Some(pidl as *const _));
        ok
    }
}

/// Opens an app by its id (packaged or desktop) from the Applications folder.
pub fn launch_app(id: &str) -> bool {
    valid_app_id(id) && invoke_item(&format!("{APPS_FOLDER_SHELL}{id}"))
}

/// The version in a folder named `app-<version>`, to compare.
fn version_of(dir: &str) -> Option<Vec<u64>> {
    dir.to_lowercase().strip_prefix("app-")?.split('.').map(|p| p.parse().ok()).collect()
}

/// The newest `app-<version>` among a folder's `dirs`.
pub fn newest_version(dirs: &[String]) -> Option<&str> {
    dirs.iter().filter_map(|d| version_of(d).map(|v| (v, d))).max_by(|a, b| a.0.cmp(&b.0)).map(|(_, d)| d.as_str())
}

/// Where `exe`, in an app's version folder, is in the newest of `dirs`
/// (its root's folders); None when `exe` isn't in a version folder.
pub fn moved_to(exe: &str, dirs: &[String]) -> Option<String> {
    let (rest, name) = exe.rsplit_once('\\')?;
    let (root, dir) = rest.rsplit_once('\\')?;
    version_of(dir)?;
    Some(format!("{root}\\{}\\{name}", newest_version(dirs)?))
}

/// A program that updated itself into a newer version folder.
fn current_path(p: &str) -> String {
    if std::path::Path::new(p).exists() {
        return p.to_string();
    }
    let root = p.rsplitn(3, '\\').nth(2).unwrap_or_default();
    let dirs: Vec<String> = std::fs::read_dir(root)
        .map(|it| it.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    moved_to(p, &dirs).filter(|n| std::path::Path::new(n).exists()).unwrap_or_else(|| p.to_string())
}

/// Opens an app id, `shell:` entry or program path. False when it couldn't.
pub fn launch(entry: &str) -> bool {
    let ok = match entry.strip_prefix(APPS_FOLDER_SHELL) {
        Some(id) => launch_app(id),
        None => !entry.chars().any(char::is_control) && invoke_item(&current_path(entry)),
    };
    if !ok {
        crate::log::debug("shell: an app failed to open");
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_app_ids_are_refused() {
        assert!(valid_app_id("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(!valid_app_id(""));
        assert!(!valid_app_id("a\"b"));
        assert!(!valid_app_id("a/b"));
    }

    #[test]
    fn an_app_in_a_version_folder_that_is_gone_opens_the_newest_one() {
        let dirs = ["app-1.0.9100".to_string(), "app-1.0.10".to_string(), "packages".to_string(), "app-1.0.9213".to_string()];
        assert_eq!(newest_version(&dirs), Some("app-1.0.9213"));
        assert_eq!(newest_version(&["packages".to_string()]), None);
        let old = r"C:\L\Discord\app-1.0.9100\Discord.exe";
        assert_eq!(moved_to(old, &dirs), Some(r"C:\L\Discord\app-1.0.9213\Discord.exe".to_string()));
        assert_eq!(moved_to(r"C:\Tools\Discord.exe", &dirs), None);
    }
}
