//! Pointer input and config writes for the Settings window.

use std::path::PathBuf;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, IFileOpenDialog, IFileSaveDialog,
    IShellItem, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO, MessageBoxW};

use super::*;

pub(super) fn shell_open(path: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
    }
}

fn path_of(item: IShellItem) -> Option<PathBuf> {
    unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Some(PathBuf::from(path))
    }
}

fn pick_open(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST).ok()?;
        dialog.SetTitle(&HSTRING::from(tr("Import SETTPixel settings"))).ok()?;
        dialog
            .SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("TOML settings (*.toml)"), pszSpec: w!("*.toml") }])
            .ok()?;
        dialog.Show(Some(hwnd)).ok()?;
        path_of(dialog.GetResult().ok()?)
    }
}

fn pick_save(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST).ok()?;
        dialog.SetTitle(&HSTRING::from(tr("Export SETTPixel settings"))).ok()?;
        dialog.SetDefaultExtension(&HSTRING::from("toml")).ok()?;
        dialog.SetFileName(&HSTRING::from("SETTPixel-settings.toml")).ok()?;
        dialog.Show(Some(hwnd)).ok()?;
        path_of(dialog.GetResult().ok()?)
    }
}

fn message(hwnd: HWND, text: &str, style: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(text), &HSTRING::from(tr("SETTPixel Settings")), style) }
}

impl Win {
    /// Slides the switch for `table`.`key` over to `on`.
    pub(super) fn start_slide(&mut self, table: &'static str, key: &'static str, on: bool) {
        self.view.flip = Some((table, key, on, Instant::now()));
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_SLIDE, SLIDE_FRAME_MS, None);
        }
    }

    /// What is under (`x`, `y`): the topmost hit.
    pub(super) fn hit_at(&self, (x, y): (f32, f32)) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h).map(|(_, h)| h.clone())
    }

    pub(super) fn on_down(&mut self, (x, y): (f32, f32)) {
        let Some(hit) = self.hit_at((x, y)) else {
            self.view.search.let_go();
            return;
        };
        if !matches!(&hit, Hit::Search | Hit::ClearSearch) {
            self.view.search.let_go();
        }
        match hit {
            Hit::Nav(i) => {
                self.view.search.text.clear();
                self.view.search.let_go();
                self.view.page = i;
                self.view.scroll = 0.0;
                self.view.apps_said = None;
                self.view.sync_search();
                if self.view.pages[i].rows.iter().any(|r| matches!(r.control, Control::AiAdd)) {
                    // What was installed since is found too.
                    apps::look_again();
                    unsafe {
                        SetTimer(Some(self.hwnd), TIMER_APPS, CHECK_MS, None);
                    }
                }
            }
            Hit::Toggle(t, k, on) => {
                self.start_slide(t, k, on);
                self.write(t, k, &on.to_string());
            }
            Hit::Choice(t, k, v) => self.write(t, k, &toml_string(v)),
            Hit::Panel(name, on) => {
                let list = toggle_panel(&self.view.cfg.panels, name, on);
                if list.is_empty() {
                    // At least one tab stays.
                    self.redraw();
                    return;
                }
                self.start_slide("panels", name, on);
                self.write_all("", &[("panels", &toml_array(&list)), ("panels_version", &config::PANELS_VERSION.to_string())]);
            }
            Hit::MovePanel(name) => {
                self.view.panel_drag = Some((name, y));
                self.view.ptr.down = true;
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.redraw();
                return;
            }
            Hit::Theme(name) => self.write("", "theme", &toml_string(&name)),
            Hit::Language(code) => self.write("general", "language", &toml_string(code)),
            Hit::Unskip(app) => {
                let list: Vec<String> = self.view.cfg.clipboard.skip_apps.iter().filter(|a| **a != app).cloned().collect();
                self.write("clipboard", "skip_apps", &toml_array(&list));
            }
            Hit::OpenData => shell_open(&config::data_dir().to_string_lossy()),
            Hit::OpenConfig => shell_open(&config::config_path().to_string_lossy()),
            Hit::ExportConfig => self.export_config(),
            Hit::ImportConfig => self.import_config(),
            Hit::ResetConfig => self.reset_config(),
            Hit::Project => shell_open(crate::update::PAGE),
            Hit::Support => shell_open(crate::update::SPONSOR),
            Hit::CheckUpdate => crate::update::check_now(),
            Hit::InstallUpdate => crate::update::ask_install(),
            Hit::TestSound => crate::sound::play_timer(self.view.cfg.widgets.timer_volume, &self.view.cfg.widgets.timer_sound),
            Hit::Search => self.view.search.focus(self.hwnd),
            Hit::ClearSearch => {
                self.view.search.text.clear();
                self.view.search.focus(self.hwnd);
                self.view.scroll = 0.0;
                self.view.sync_search();
            }
            Hit::Slider(i, track) => {
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.view.drag = Some((i, track, 0.0));
                self.on_drag(x);
                return;
            }
            Hit::Cal(h) => self.on_calendar(h),
            Hit::Apps(h) => self.on_apps(h),
        }
        self.redraw();
    }

    pub(super) fn export_config(&mut self) {
        let Some(path) = pick_save(self.hwnd) else { return };
        match crate::settings::backup::export_to(&path) {
            Ok(()) => {
                let shown = path.display().to_string();
                let _ = message(self.hwnd, &trf("Settings exported to {}", &[&shown]), MB_OK | MB_ICONINFORMATION);
            }
            Err(e) => {
                let _ = message(self.hwnd, &trf("Couldn't export settings: {}", &[&e]), MB_OK | MB_ICONWARNING);
            }
        }
    }

    pub(super) fn import_config(&mut self) {
        let Some(path) = pick_open(self.hwnd) else { return };
        match crate::settings::backup::import_from(&path) {
            Ok(cfg) => {
                self.adopt_config(cfg);
                self.redraw();
                let _ = message(self.hwnd, tr("Settings imported"), MB_OK | MB_ICONINFORMATION);
            }
            Err(e) => {
                let _ = message(self.hwnd, &trf("Couldn't import settings: {}", &[&e]), MB_OK | MB_ICONWARNING);
            }
        }
    }

    pub(super) fn reset_config(&mut self) {
        let question = tr("Reset all settings to their defaults? Clipboard history, wallpapers and screenshots stay as they are.");
        if message(self.hwnd, question, MB_YESNO | MB_ICONQUESTION).0 != IDYES.0 {
            return;
        }
        match crate::settings::backup::reset() {
            Ok(cfg) => {
                self.adopt_config(cfg);
                self.redraw();
                let _ = message(self.hwnd, tr("Settings restored to their defaults"), MB_OK | MB_ICONINFORMATION);
            }
            Err(e) => {
                let _ = message(self.hwnd, &trf("Couldn't reset settings: {}", &[&e]), MB_OK | MB_ICONWARNING);
            }
        }
    }

    fn adopt_config(&mut self, c: Config) {
        // The words change at once; the island follows when it reads the file.
        if crate::i18n::apply(&c.general.language) {
            self.retitle();
        }
        self.view.cfg = c;
        sync_tab_rows(&mut self.view.pages, &self.view.cfg.panels);
        self.view.sync_search();
    }

    pub(super) fn on_apps(&mut self, h: AppsHit) {
        let cfg = &self.view.cfg;
        let add = |w: &mut Self, new: config::AiApp| match apps::apps_after_adding(&w.view.cfg, new) {
            Some(list) => {
                w.write("ai", "apps", &crate::ai::apps_toml(&list));
                w.view.apps_said = None;
            }
            None => w.view.apps_said = Some(k!("It is in the AI tab already.")),
        };
        match h {
            AppsHit::Show(id, show) => {
                if let Some(list) = apps::hidden_after(cfg, id, show) {
                    self.write("ai", "hidden", &toml_array(&list));
                }
            }
            AppsHit::Remove(i) => {
                let list: Vec<config::AiApp> = cfg.ai.apps.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| a.clone()).collect();
                self.write("ai", "apps", &crate::ai::apps_toml(&list));
            }
            AppsHit::Add(new) => add(self, new),
            AppsHit::Paste => {
                // Only on a press: the clipboard is read once and not kept.
                let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                match crate::ai::from_paste(&text) {
                    Some(new) => add(self, new),
                    None => self.view.apps_said = Some(k!("The clipboard has no link or program path.")),
                }
            }
            AppsHit::Player(id) => self.write("music", "player", &toml_string(&id)),
        }
    }

    pub(super) fn on_calendar(&mut self, h: CalHit) {
        match h {
            CalHit::Provider(i) => self.view.provider = i,
            CalHit::Open(i) => shell_open(PROVIDERS[i.min(PROVIDERS.len() - 1)].page),
            CalHit::Paste => {
                // Only on a press: the clipboard is read once and not kept.
                let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                feeds::add(&text);
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_CHECK, CHECK_MS, None);
                }
            }
            CalHit::Remove(i) => feeds::remove(i),
        }
    }

    pub(super) fn on_drag(&mut self, x: f32) {
        let Some((i, track, _)) = self.view.drag else { return };
        let Some((_, _, min, max, step)) = self.view.slider_of(i) else { return };
        let v = slider_value((x - track.x) / track.w, min, max, step);
        self.view.drag = Some((i, track, v));
        self.redraw();
    }

    pub(super) fn on_drag_end(&mut self) {
        // Taken before letting go, which runs WM_CAPTURECHANGED at once.
        let drag = self.view.drag.take();
        unsafe {
            let _ = ReleaseCapture();
        }
        // A finger leaves nothing under it to light up.
        self.view.ptr = if touch::from_finger() { Pointer::default() } else { Pointer { down: false, ..self.view.ptr } };
        let Some((i, _, v)) = drag else { return };
        if let Some((t, k, _, _, step)) = self.view.slider_of(i) {
            self.write(t, k, &slider_toml(v, step));
        }
        self.redraw();
    }

    /// A tab dragged over another row: swap it one place and keep going.
    pub(super) fn on_panel_move(&mut self, y: f32) {
        let Some((name, start_y)) = self.view.panel_drag else { return };
        let dir = if y - start_y >= ROW_H { 1 } else if start_y - y >= ROW_H { -1 } else { return };
        let Some(next) = moved_tab(&self.view.cfg.panels, name, dir) else { return };
        self.view.cfg.panels = next;
        self.view.panel_drag = Some((name, start_y + dir as f32 * ROW_H));
        sync_tab_rows(&mut self.view.pages, &self.view.cfg.panels);
        self.redraw();
    }

    /// Let go of a tab: its new place is written to the config.
    pub(super) fn on_panel_drag_end(&mut self) {
        let drag = self.view.panel_drag.take();
        unsafe {
            let _ = ReleaseCapture();
        }
        self.view.ptr = if touch::from_finger() { Pointer::default() } else { Pointer { down: false, ..self.view.ptr } };
        if drag.is_none() {
            return;
        }
        let list = self.view.cfg.panels.clone();
        let toml = toml_array(&list);
        let version = config::PANELS_VERSION.to_string();
        self.write_all("", &[("panels", &toml), ("panels_version", &version)]);
        self.redraw();
    }

    /// Sets one key in config.toml (the island reloads it by itself).
    pub(super) fn write(&mut self, table: &str, key: &str, value: &str) {
        self.write_all(table, &[(key, value)]);
    }

    /// The title bar, in the current language.
    pub(super) fn retitle(&self) {
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(tr("SETTPixel Settings")));
        }
    }

    pub(super) fn write_all(&mut self, table: &str, keys: &[(&str, &str)]) {
        match crate::settings::edit::save_keys(table, keys) {
            Ok(c) => self.adopt_config(c),
            Err(e) => log::debug(&format!("settings: {e}")),
        }
    }

    pub(super) fn dip(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        (x / self.scale, y / self.scale)
    }

    /// The mouse moved: redraws only when it is over something else now.
    pub(super) fn on_hover(&mut self, at: (f32, f32), down: bool) {
        if touch::from_finger() {
            return;
        }
        self.track_leave();
        let was = (under(&self.hits, self.view.ptr.at), self.view.ptr.down);
        self.view.ptr = Pointer { at: Some(at), down };
        if (under(&self.hits, self.view.ptr.at), down) != was {
            self.redraw();
        }
    }

    pub(super) fn on_leave(&mut self) {
        self.tracking = false;
        let was = under(&self.hits, self.view.ptr.at);
        self.view.ptr = Pointer::default();
        if was.is_some() {
            self.redraw();
        }
    }

    /// Asks Windows for WM_MOUSELEAVE, once each time the mouse comes in.
    pub(super) fn track_leave(&mut self) {
        if self.tracking {
            return;
        }
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
        self.tracking = unsafe { TrackMouseEvent(&mut t).is_ok() };
    }
}
