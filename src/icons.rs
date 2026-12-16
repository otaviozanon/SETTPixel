//! App icons and thumbnails from the Windows shell.

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeMedianCut, WICBitmapUsePremultipliedAlpha,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW};
use windows::core::{HSTRING, Interface, PCWSTR, Result};

use crate::render::device::RenderDevice;
use crate::render::image::upload_pbgra;

/// The icon of a program or `shell:AppsFolder\<id>`, at least `px` square.
pub fn shell_icon(dev: &RenderDevice, source: &str, px: i32) -> Result<ID2D1Bitmap1> {
    let (w, h, buf) = icon_pixels(source, px)?;
    upload_pbgra(dev, w, h, &buf)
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

/// The shell's icon, asked for at exactly `px` (the app's own image of that
/// size when it has one), as premultiplied pixels.
fn shell_pixels(wic: &IWICImagingFactory, source: &str, px: i32, what: SIIGBF) -> Result<(u32, u32, Vec<u8>)> {
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&HSTRING::from(source), None)? };
    factory_pixels(wic, &factory, px, what)
}

fn factory_pixels(wic: &IWICImagingFactory, factory: &IShellItemImageFactory, px: i32, what: SIIGBF) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let hbm = factory.GetImage(windows::Win32::Foundation::SIZE { cx: px, cy: px }, what)?;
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
