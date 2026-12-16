//! Keeps a strip of the work area free above the island (#28), through the
//! Windows app bar API, so Explorer doesn't argue with us.

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{ABE_TOP, ABM_NEW, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage};

use crate::events::WM_APP_APPBAR;
use crate::layout::RectI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Hold { strip: RectI, new: bool },
    Remove,
}

/// From the strip Windows holds (`held`) to the one it should (`want`). An
/// unchanged strip sends nothing, so a reply can't loop.
pub fn step(held: Option<RectI>, want: Option<RectI>) -> Step {
    match (held, want) {
        (h, Some(w)) if h == Some(w) => Step::Nothing,
        (h, Some(w)) => Step::Hold { strip: w, new: h.is_none() },
        (Some(_), None) => Step::Remove,
        (None, None) => Step::Nothing,
    }
}

fn data(hwnd: HWND, strip: RectI) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: WM_APP_APPBAR,
        uEdge: ABE_TOP,
        rc: RECT { left: strip.left, top: strip.top, right: strip.right, bottom: strip.bottom },
        lParam: LPARAM(0),
    }
}

/// Makes `held` the strip Windows holds for the island `hwnd`. Returns the
/// new `held`: `None` when Windows refused, so the caller keeps the space.
pub fn apply(hwnd: HWND, held: Option<RectI>, want: Option<RectI>) -> Option<RectI> {
    match step(held, want) {
        Step::Nothing => held,
        Step::Remove => {
            remove(hwnd);
            None
        }
        Step::Hold { strip, new } => {
            let mut d = data(hwnd, strip);
            if new && unsafe { SHAppBarMessage(ABM_NEW, &mut d) } == 0 {
                return None;
            }
            unsafe { SHAppBarMessage(ABM_SETPOS, &mut d) };
            Some(strip)
        }
    }
}

/// Windows holds nothing for `hwnd` any more (harmless if it held nothing).
pub fn remove(hwnd: HWND) {
    let mut d = data(hwnd, RectI::default());
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRIP: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 34 };

    #[test]
    fn a_new_strip_is_registered_then_held() {
        assert_eq!(step(None, Some(STRIP)), Step::Hold { strip: STRIP, new: true });
    }

    #[test]
    fn an_unchanged_strip_sends_nothing() {
        assert_eq!(step(Some(STRIP), Some(STRIP)), Step::Nothing);
        assert_eq!(step(None, None), Step::Nothing);
    }

    #[test]
    fn a_dock_that_hides_holds_nothing() {
        assert_eq!(step(Some(STRIP), None), Step::Remove);
    }
}
