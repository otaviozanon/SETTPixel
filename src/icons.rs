//! App icons and thumbnails from the Windows shell, cached per source.
//! taskbar and Start show), cached per app.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeMedianCut, WICBitmapUsePremultipliedAlpha,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{ExtractIconExW, IShellItem, IShellItemImageFactory, SHCreateItemFromIDList, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY, SIIGBF, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, LoadIconW, LoadImageW, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_GETICON,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result};

use crate::render::device::RenderDevice;
use crate::render::image::{icon_bitmap, upload_pbgra};

/// How a running window's own icon is named among an app's icon sources.
const WINDOW_PREFIX: &str = "window:";
/// How long a window gets to hand over its icon.
const WINDOW_ASK_MS: u32 = 50;
/// A window with no icon yet (an app sets it a moment after it opens) is
/// asked again this often, this many times.
const WINDOW_RETRY_MS: u64 = 2000;
const WINDOW_TRIES: u32 = 10;
/// WM_GETICON's sizes: the big one, the small one, the one Windows makes.
const ICON_SIZES: [usize; 3] = [1, 0, 2];

/// The icon source that is window `hwnd`'s own icon.
pub fn window_source(hwnd: isize) -> String {
    format!("{WINDOW_PREFIX}{hwnd}")
}

/// The icon source for icon `icon` that window `hwnd` set for itself: it
/// names the icon too, so one the app sets while running is drawn.
pub fn custom_source(hwnd: isize, icon: usize) -> String {
    format!("{WINDOW_PREFIX}{hwnd}:{icon}")
}

/// The window an icon source names, if it names one.
fn window_of(source: &str) -> Option<isize> {
    source.strip_prefix(WINDOW_PREFIX)?.split(':').next()?.parse().ok()
}

/// How often a window's own icon is looked at again: an app may change it.
const CUSTOM_CHECK: Duration = Duration::from_secs(2);
/// Icons are told apart at this size.
const COMPARE_PX: i32 = 32;
/// Closer than this on average, per colour channel (0-255), is the same
/// picture drawn again at another size.
const SAME_ICON_DIFF: u64 = 24;
/// Past this many windows looked at, the ones not seen lately are forgotten.
const CUSTOM_KEEP: usize = 256;

thread_local! {
    /// Per window: when its icon was last looked at, which icon it was, and
    /// whether that differs from its program's.
    static CUSTOM: RefCell<HashMap<isize, (Instant, usize, bool)>> = RefCell::new(HashMap::new());
}

/// Whether two icons' pixels (same size, PBGRA) show the same picture.
fn looks_alike(a: &[u8], b: &[u8]) -> bool {
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let diff: u64 = a.iter().zip(b).map(|(x, y)| u64::from(x.abs_diff(*y))).sum();
    diff <= SAME_ICON_DIFF * a.len() as u64
}

/// WM_GETICON's ICON_BIG.
const ICON_BIG: usize = 1;

/// The large icon window `hwnd` set for itself (WM_SETICON), not its
/// class's. Only the large one: a 16 px icon drawn bigger would look unlike
/// the program's sharp one, and would wrongly pass for an icon of its own.
fn set_icon(hwnd: isize) -> Option<usize> {
    let h = HWND(hwnd as *mut _);
    let mut icon = 0usize;
    let sent = unsafe { SendMessageTimeoutW(h, WM_GETICON, WPARAM(ICON_BIG), LPARAM(0), SMTO_ABORTIFHUNG, WINDOW_ASK_MS, Some(&mut icon)) };
    (sent.0 != 0 && icon != 0).then_some(icon)
}

/// An icon's pixels, `px` square (PBGRA).
fn hicon_pixels(icon: HICON, px: i32) -> Result<Vec<u8>> {
    let side = px.max(1) as u32;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let src = wic.CreateBitmapFromHICON(icon)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&conv, side, side, WICBitmapInterpolationModeHighQualityCubic)?;
        let mut out = vec![0u8; (side * side * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), side * 4, &mut out)?;
        Ok(out)
    }
}

/// Whether `icon` is another picture than the one inside program `exe`
/// and than Windows' plain program icon.
fn differs_from_program(icon: usize, exe: &str) -> bool {
    let Ok(mine) = hicon_pixels(HICON(icon as *mut _), COMPARE_PX) else { return false };
    let program = icon_pixels(exe, COMPARE_PX).map(|(_, _, b)| b).unwrap_or_default();
    let plain = unsafe { LoadIconW(None, IDI_APPLICATION) }.ok().and_then(|i| hicon_pixels(i, COMPARE_PX).ok()).unwrap_or_default();
    !looks_alike(&mine, &program) && !looks_alike(&mine, &plain)
}

/// The icon window `hwnd` set for itself when it is not the one inside its
/// program `exe`: one picked in the app's settings, or a web app's (#63).
/// Looked at again every few seconds; compared only when it changed.
pub fn custom_window_icon(hwnd: isize, exe: &str) -> Option<usize> {
    let known = CUSTOM.with_borrow(|m| m.get(&hwnd).copied());
    if let Some((at, icon, custom)) = known
        && at.elapsed() < CUSTOM_CHECK
    {
        return custom.then_some(icon);
    }
    let icon = set_icon(hwnd);
    let custom = match (icon, known) {
        (None, _) => false,
        (Some(i), Some((_, was, custom))) if was == i => custom,
        (Some(i), _) => differs_from_program(i, exe),
    };
    CUSTOM.with_borrow_mut(|m| {
        if m.len() > CUSTOM_KEEP {
            m.retain(|_, (at, _, _)| at.elapsed() < CUSTOM_CHECK * 30);
        }
        m.insert(hwnd, (Instant::now(), icon.unwrap_or(0), custom));
    });
    icon.filter(|_| custom)
}

thread_local! {
    /// Whether each program has an icon inside it, as found.
    static HAS_ICON: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
}

/// Whether the program `exe` has an icon of its own inside it. Without
/// one the shell shows Windows' plain program icon, and the app's icon is
/// only on its windows (Avalonia apps, #49). Unknown programs count as
/// having one.
pub fn has_icon(exe: &str) -> bool {
    if exe.is_empty() {
        return true;
    }
    HAS_ICON.with_borrow_mut(|m| *m.entry(exe.to_ascii_lowercase()).or_insert_with(|| unsafe { ExtractIconExW(&HSTRING::from(exe), -1, None, None, 0) } > 0))
}

/// The icon window `hwnd` shows in its title bar and Alt+Tab, at most `px`.
fn window_icon(dev: &RenderDevice, hwnd: isize, px: i32) -> Result<ID2D1Bitmap1> {
    let h = HWND(hwnd as *mut _);
    let ask = |size: usize| {
        let mut icon = 0usize;
        let sent = unsafe { SendMessageTimeoutW(h, WM_GETICON, WPARAM(size), LPARAM(0), SMTO_ABORTIFHUNG, WINDOW_ASK_MS, Some(&mut icon)) };
        (sent.0 != 0 && icon != 0).then_some(icon)
    };
    let class = |which| Some(unsafe { GetClassLongPtrW(h, which) }).filter(|&i| i != 0);
    let icon = ICON_SIZES.into_iter().find_map(ask).or_else(|| class(GCLP_HICON)).or_else(|| class(GCLP_HICONSM)).ok_or_else(|| windows::core::Error::from_hresult(E_FAIL))?;
    // The icon stays the window's.
    icon_bitmap(dev, HICON(icon as *mut _), px.max(1) as u32)
}

/// Whether an app whose window had no icon is due to be asked again, after
/// `tries` and `since` the last.
fn retry_due(tries: u32, since: Duration) -> bool {
    tries < WINDOW_TRIES && since >= Duration::from_millis(WINDOW_RETRY_MS)
}

/// The icon of a pin entry, program or `shell:AppsFolder\<id>`, at least
/// `px` square.
pub fn shell_icon(dev: &RenderDevice, source: &str, px: i32) -> Result<ID2D1Bitmap1> {
    let (w, h, buf) = icon_pixels(source, px)?;
    upload_pbgra(dev, w, h, &buf)
}

/// Icon sizes Windows apps ship (the sizes Windows itself asks for at its
/// usual scales).
const STOCK_PX: [i32; 7] = [16, 20, 24, 32, 40, 48, 64];

/// The shipped icon size nearest a `dip` slot at `scale` (a tie takes the
/// larger): drawn at that size, an icon shows its own hand-made pixels
/// instead of a resampled blur (a 20 DIP slot at 125% is 25 px, a size no
/// app ships; 24 px is crisp).
pub fn native_icon_px(dip: f32, scale: f32) -> i32 {
    let want = dip * scale;
    let off = |s: i32| (s as f32 - want).abs();
    STOCK_PX.into_iter().min_by(|a, b| off(*a).total_cmp(&off(*b)).then(b.cmp(a))).unwrap_or(24)
}

/// BGRA pixels with their colour multiplied by their alpha. The shell hands
/// out both kinds without saying which; only plain alpha has a colour
/// brighter than its alpha.
fn premultiplied(px: Vec<u8>) -> Vec<u8> {
    let brightest = |p: &[u8]| p[0].max(p[1]).max(p[2]);
    if px.chunks_exact(4).all(|p| brightest(p) <= p[3]) {
        return px;
    }
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        // No alpha kept at all: a solid picture.
        return px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    }
    let times = |c: u8, a: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
    px.chunks_exact(4).flat_map(|p| [times(p[0], p[3]), times(p[1], p[3]), times(p[2], p[3]), p[3]]).collect()
}

/// The icon as premultiplied BGRA pixels, `px` square: (width, height,
/// pixels). Our own program's comes straight from its resources (the
/// shell's icon cache can hold an old one).
pub fn icon_pixels(source: &str, px: i32) -> Result<(u32, u32, Vec<u8>)> {
    let own = std::env::current_exe().map(|p| p.to_string_lossy().eq_ignore_ascii_case(source)).unwrap_or(false);
    let side = px.max(1) as u32;
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let (w, h, buf) = if own { own_icon(&wic, px)? } else { shell_pixels(&wic, source, px, SIIGBF_ICONONLY)? };
    resized(&wic, (w, h, buf), side)
}

/// Pixels made `side` square, smoothly (as they are when they already are).
fn resized(wic: &IWICImagingFactory, (w, h, buf): (u32, u32, Vec<u8>), side: u32) -> Result<(u32, u32, Vec<u8>)> {
    if (w, h) == (side, side) {
        return Ok((w, h, buf));
    }
    unsafe {
        let src = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppPBGRA, w * 4, &buf)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&src, side, side, WICBitmapInterpolationModeHighQualityCubic)?;
        let mut out = vec![0u8; (side * side * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), side * 4, &mut out)?;
        Ok((side, side, out))
    }
}

/// How far apart two same-size icons' outlines are: the mean difference of
/// their alpha, 0 to 255.
fn shape_distance(a: &[u8], b: &[u8]) -> f32 {
    let n = (a.len() / 4).max(1) as f32;
    a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(x, y)| (x[3] as i32 - y[3] as i32).unsigned_abs()).sum::<u32>() as f32 / n
}

/// Outlines this close are the same drawing at another size; apps that
/// ship another drawing for large sizes (DBeaver: the whole beaver, small
/// it is a head in a ring) are much further apart.
const SAME_SHAPE: f32 = 20.0;

/// The icon at `large` px for the dock's zoom: the largest size the app
/// ships that is the drawing shown at `small` px, else that drawing made
/// larger, so the icon doesn't change under the pointer.
pub fn zoom_pixels(source: &str, small: i32, large: i32) -> Result<(u32, u32, Vec<u8>)> {
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let base = icon_pixels(source, small)?;
    let mut sizes = vec![large];
    sizes.extend(STOCK_PX.into_iter().rev().filter(|p| *p > small && *p < large));
    for px in sizes {
        let Ok(big) = icon_pixels(source, px) else { continue };
        let down = resized(&wic, (big.0, big.1, big.2.clone()), base.0)?;
        if shape_distance(&base.2, &down.2) <= SAME_SHAPE {
            return resized(&wic, big, large.max(1) as u32);
        }
    }
    resized(&wic, base, large.max(1) as u32)
}

/// Windows' picture of what is in a file (a video's, a document's first
/// page), at most `px` square. Fails for files it has none of.
pub fn thumbnail_pixels(path: &str, px: i32) -> Result<(u32, u32, Vec<u8>)> {
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    shell_pixels(&wic, path, px, SIIGBF_THUMBNAILONLY)
}

/// Our own program's icon, as premultiplied pixels.
fn own_icon(wic: &IWICImagingFactory, px: i32) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let h = LoadImageW(Some(GetModuleHandleW(None)?.into()), PCWSTR(1 as _), IMAGE_ICON, px, px, LR_DEFAULTCOLOR)?;
        let icon = HICON(h.0);
        let bmp = wic.CreateBitmapFromHICON(icon);
        let _ = DestroyIcon(icon);
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&bmp?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        pixels_of(&conv.cast()?)
    }
}

/// Converts a borrowed `HICON` into a crisp, premultiplied `px`-square D2D bitmap.
pub(super) fn hicon_bitmap(dev: &RenderDevice, icon: HICON, px: i32) -> Result<ID2D1Bitmap1> {
    let side = px.max(1) as u32;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let src = wic.CreateBitmapFromHICON(icon)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (w, h, buf) = pixels_of(&conv.cast()?)?;
        let (w, h, buf) = resized(&wic, (w, h, premultiplied(buf)), side)?;
        upload_pbgra(dev, w, h, &buf)
    }
}

/// Decodes an image file (`.png`, `.jpg`, etc.) into a `px`-square D2D bitmap.
pub(super) fn image_file_bitmap(dev: &RenderDevice, path: &str, px: i32) -> Result<ID2D1Bitmap1> {
    let side = px.max(1) as u32;
    // An icon is small; anything larger isn't one and would hold up the menu.
    const MOST: u64 = 4 << 20;
    let fail = || windows::core::Error::from_hresult(E_FAIL);
    if std::fs::metadata(path).map_err(|_| fail())?.len() > MOST {
        return Err(fail());
    }
    let bytes = std::fs::read(path).map_err(|_| fail())?;
    let (w, h, buf) = crate::render::image::decode_pixels(&bytes, side)?;
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let (w, h, buf) = resized(&wic, (w, h, buf), side)?;
    upload_pbgra(dev, w, h, &buf)
}

/// Loads the shell icon for a serialized PIDL using `IShellItemImageFactory`.
pub(super) fn pidl_icon(dev: &RenderDevice, pidl: &[u8], px: i32) -> Result<ID2D1Bitmap1> {
    let side = px.max(1) as u32;
    let mut aligned = vec![0u16; pidl.len() / 2 + 2];
    unsafe { std::ptr::copy_nonoverlapping(pidl.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), pidl.len()) };
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromIDList(aligned.as_ptr().cast::<ITEMIDLIST>()) }?;
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let (w, h, buf) = factory_pixels(&wic, &factory, px, SIIGBF_ICONONLY)?;
    let (w, h, buf) = resized(&wic, (w, h, buf), side)?;
    upload_pbgra(dev, w, h, &buf)
}

/// The shell's icon, asked for at exactly `px` (the app's own image of that
/// size when it has one), as premultiplied pixels.
fn shell_pixels(wic: &IWICImagingFactory, source: &str, px: i32, what: SIIGBF) -> Result<(u32, u32, Vec<u8>)> {
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&HSTRING::from(source), None)? };
    factory_pixels(wic, &factory, px, what)
}

fn factory_pixels(wic: &IWICImagingFactory, factory: &IShellItemImageFactory, px: i32, what: SIIGBF) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let hbm = factory.GetImage(SIZE { cx: px, cy: px }, what)?;
        // The bytes exactly as the shell made them.
        let bmp = wic.CreateBitmapFromHBITMAP(hbm, HPALETTE::default(), WICBitmapUsePremultipliedAlpha);
        let _ = DeleteObject(hbm.into());
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&bmp?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (w, h, buf) = pixels_of(&conv.cast()?)?;
        Ok((w, h, premultiplied(buf)))
    }
}

fn pixels_of(src: &IWICBitmapSource) -> Result<(u32, u32, Vec<u8>)> {
    let (mut w, mut h) = (0u32, 0u32);
    unsafe {
        src.GetSize(&mut w, &mut h)?;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        src.CopyPixels(std::ptr::null(), w * 4, &mut buf)?;
        Ok((w, h, buf))
    }
}


/// Whether the shell can still find an entry (an uninstalled app's pin
/// can't be found).
pub fn opens(entry: &str) -> bool {
    let item: Result<IShellItem> = unsafe { SHCreateItemFromParsingName(&HSTRING::from(entry), None) };
    item.is_ok()
}

/// An app's name as Start shows it.
pub fn shell_name(source: &str) -> Option<String> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(source), None).ok()?;
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
    }
}
