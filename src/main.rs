#![windows_subsystem = "windows"]

#[macro_use]
#[allow(dead_code)] // leftovers from removed upstream features
mod i18n;
mod ai;
mod app;
mod appbar;
mod autostart;
#[allow(dead_code)] // leftovers from removed upstream features
mod calendar;
#[allow(dead_code)] // leftovers from removed upstream features
mod clipboard;
#[allow(dead_code)] // leftovers from removed upstream features
mod clock;
#[allow(dead_code)] // leftovers from removed upstream features
mod controls;
mod notes;
mod config;
#[allow(dead_code)] // leftovers from removed upstream features
mod events;
#[allow(dead_code)] // leftovers from removed upstream features
mod icons;
#[allow(dead_code)] // leftovers from removed upstream features
mod kept;
#[allow(dead_code)] // leftovers from removed upstream features
mod layout;
mod log;
mod monitors;
#[allow(dead_code)] // leftovers from removed upstream features
mod music;
mod net;
#[allow(dead_code)] // leftovers from removed upstream features
mod panels;
#[allow(dead_code)] // leftovers from removed upstream features
mod proc;
mod settings;
mod shell;
mod shelf;
mod setup;
mod sound;
mod support;
mod popups;
mod presence;
#[allow(dead_code)] // leftovers from removed upstream features
mod render;
mod search;
mod todo;
#[allow(dead_code)] // leftovers from removed upstream features
mod tools;
#[allow(dead_code)] // leftovers from removed upstream features
mod ui;
mod update;
mod wallpaper;
#[allow(dead_code)] // leftovers from removed upstream features
mod widgets;
#[allow(dead_code)] // leftovers from removed upstream features
mod window;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, FindWindowW, GetMessageW, MSG, PostMessageW, TranslateMessage};
use windows::System::DispatcherQueueController;
use windows::core::{Result, w};

fn main() {
    if let Err(e) = run() {
        log::debug(&format!("fatal: {e}"));
        std::process::exit(1);
    }
}

/// What windows with glass need on their thread. Keep it while they are there.
pub fn ui_thread() -> Result<DispatcherQueueController> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        // Drag-out of clipboard items needs OLE on the UI thread.
        windows::Win32::System::Ole::OleInitialize(None)?;
        // The compositor needs a DispatcherQueue on this (UI) thread.
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })
    }
}

fn run() -> Result<()> {
    // `SETTPixel.exe --settings` opens the Settings window.
    let args: Vec<String> = std::env::args().collect();
    // The words' language, for the setup window too.
    i18n::apply(&app::load_startup_config().0.general.language);
    // Installing, updating, removing.
    let exe = std::env::current_exe().unwrap_or_default();
    if let Some(job) = setup::job(&exe, &args[1.min(args.len())..]) {
        std::process::exit(setup::run(job));
    }
    let settings = args.iter().any(|a| a == "--settings");
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\SETTPixel.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(existing) = FindWindowW(window::overlay::CLASS_NAME, None) {
                let _ = PostMessageW(Some(existing), events::WM_APP_SHOW, WPARAM(settings as usize), LPARAM(0));
            }
            return Ok(());
        }

        let (cfg, cfg_err) = app::load_startup_config();
        let _queue = ui_thread()?;

        let hwnd = window::overlay::create()?;
        let (tx, rx) = events::EventSender::new(hwnd);
        if let Some(e) = cfg_err {
            log::debug(&e.to_string());
        }
        let app = app::App::new(cfg, tx, rx, mutex)?;
        window::overlay::attach(hwnd, Box::new(app));
        if settings {
            let _ = PostMessageW(Some(hwnd), events::WM_APP_SHOW, WPARAM(1), LPARAM(0));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}
