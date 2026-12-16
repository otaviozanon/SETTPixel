//! What the foreground watcher needs to know about a window.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GW_OWNER, GetClassNameW, GetPropW, GetWindow, GetWindowLongPtrW, IsWindowVisible, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::w;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct WinFacts {
    pub visible: bool,
    pub cloaked: bool,
    pub owned: bool,
    pub tool: bool,
    pub app_window: bool,
    pub no_activate: bool,
    pub deleted: bool,
    pub class: String,
}

/// Classes that never count: Windows' shell and our own window.
const IGNORED_CLASSES: [&str; 10] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "Windows.UI.Core.CoreWindow",
    "SETTPixelBar",
    "SETTPixelFlyout",
    "SETTPixelTip",
    "SETTPixelPeek",
    "SETTPixelOverlay",
];

pub fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn facts(hwnd: HWND) -> WinFacts {
    unsafe {
        let mut cloaked = 0u32;
        let cloaked_ok = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), size_of::<u32>() as u32);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        WinFacts {
            visible: IsWindowVisible(hwnd).as_bool(),
            cloaked: cloaked_ok.is_ok() && cloaked != 0,
            owned: GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()),
            tool: ex & WS_EX_TOOLWINDOW.0 != 0,
            app_window: ex & WS_EX_APPWINDOW.0 != 0,
            no_activate: ex & WS_EX_NOACTIVATE.0 != 0,
            deleted: !GetPropW(hwnd, w!("ITaskList_Deleted")).is_invalid(),
            class: class_of(hwnd),
        }
    }
}

pub fn counts_as_task(f: &WinFacts) -> bool {
    f.visible
        && !f.cloaked
        && !f.deleted
        && !IGNORED_CLASSES.contains(&f.class.as_str())
        && (f.app_window || (!f.owned && !f.tool && !f.no_activate))
}
