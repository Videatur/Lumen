//! Application and file icons through the shell (`IShellItemImageFactory`),
//! the same images Explorer and the Start menu show. One code path covers
//! packaged apps (`shell:AppsFolder\<AUMID>`), Start-menu shortcuts and
//! executables on disk.

use std::ffi::c_void;

use lumen_core::Result;
use lumen_core::platform::{IconImage, IconLoader};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY,
    SIIGBF_RESIZETOFIT,
};
use windows::core::HSTRING;

use crate::com::{ComGuard, win_err};

/// Largest icon edge accepted, in pixels; guards the pixel buffer size.
const MAX_SIZE: u32 = 256;

/// Loads icons and thumbnails through the shell.
#[derive(Debug, Default, Clone, Copy)]
pub struct ShellIconLoader;

impl IconLoader for ShellIconLoader {
    fn load(&self, source: &str, size: u32) -> Result<Option<IconImage>> {
        shell_image(source, size, SIIGBF_ICONONLY)
    }

    fn preview(&self, source: &str, size: u32) -> Result<Option<IconImage>> {
        // Thumbnail when the shell has one, scaled to fit; icon otherwise.
        shell_image(source, size, SIIGBF_RESIZETOFIT)
    }
}

fn shell_image(source: &str, size: u32, flags: SIIGBF) -> Result<Option<IconImage>> {
    let _com = ComGuard::apartment()?;
    let size = size.clamp(16, MAX_SIZE);
    // SAFETY: COM is initialised on this thread; the path is a valid
    // NUL-terminated wide string that outlives the call.
    let factory: IShellItemImageFactory =
        match unsafe { SHCreateItemFromParsingName(&HSTRING::from(source), None) } {
            Ok(factory) => factory,
            // The item vanished (uninstalled app, deleted file).
            Err(_) => return Ok(None),
        };
    let edge = i32::try_from(size).unwrap_or(32);
    // SAFETY: `factory` is a live COM interface; the bitmap is ours.
    let bitmap = unsafe { factory.GetImage(SIZE { cx: edge, cy: edge }, flags) }
        .map_err(|e| win_err("IShellItemImageFactory::GetImage", &e))?;
    let bitmap = OwnedBitmap(bitmap);
    Ok(read_pixels(&bitmap).map(|mut image| {
        straighten_alpha(&mut image.bgra);
        image
    }))
}

/// Deletes the GDI bitmap when dropped.
struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        // SAFETY: the bitmap was returned to us by the shell and is not
        // selected into any device context.
        let _ = unsafe { DeleteObject(HGDIOBJ::from(self.0)) };
    }
}

/// Copies the bitmap out as 32-bit, top-down BGRA.
fn read_pixels(bitmap: &OwnedBitmap) -> Option<IconImage> {
    let mut info = BITMAP::default();
    let info_size = i32::try_from(size_of::<BITMAP>()).ok()?;
    // SAFETY: `info` is a writable BITMAP of exactly `info_size` bytes.
    let written = unsafe {
        GetObjectW(
            HGDIOBJ::from(bitmap.0),
            info_size,
            Some((&raw mut info).cast::<c_void>()),
        )
    };
    if written == 0 {
        return None;
    }
    let width = u32::try_from(info.bmWidth)
        .ok()
        .filter(|w| (1..=MAX_SIZE).contains(w))?;
    let height = Some(info.bmHeight.unsigned_abs()).filter(|h| (1..=MAX_SIZE).contains(h))?;

    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).ok()?,
            biWidth: info.bmWidth,
            // Negative height: rows top-down.
            biHeight: -info.bmHeight.abs(),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    // SAFETY: a null window asks for the screen DC, released below.
    let dc = unsafe { GetDC(None) };
    // SAFETY: `bgra` holds `height` rows of `width` 32-bit pixels, matching
    // the format requested in `header`, and both outlive the call.
    let lines = unsafe {
        GetDIBits(
            dc,
            bitmap.0,
            0,
            height,
            Some(bgra.as_mut_ptr().cast::<c_void>()),
            &raw mut header,
            DIB_RGB_COLORS,
        )
    };
    // SAFETY: `dc` came from `GetDC(None)` above.
    unsafe { ReleaseDC(None, dc) };
    (u32::try_from(lines).ok() == Some(height)).then_some(IconImage {
        width,
        height,
        bgra,
    })
}

/// The shell hands out premultiplied alpha, or no alpha at all for old
/// icons; GPUI wants straight alpha.
fn straighten_alpha(bgra: &mut [u8]) {
    if bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        // No alpha channel: the icon is opaque.
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel[3] = u8::MAX;
        }
        return;
    }
    // A colour channel brighter than its alpha cannot be premultiplied.
    let premultiplied = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
    if !premultiplied {
        return;
    }
    for pixel in bgra.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut pixel[..3] {
            let straight = (u16::from(*channel) * 255 + alpha / 2) / alpha;
            *channel = u8::try_from(straight).unwrap_or(u8::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_when_alpha_is_missing() {
        let mut pixels = vec![10, 20, 30, 0, 40, 50, 60, 0];
        straighten_alpha(&mut pixels);
        assert_eq!(pixels, [10, 20, 30, 255, 40, 50, 60, 255]);
    }

    #[test]
    fn undoes_premultiplication() {
        // 50% white, premultiplied; fully transparent; fully opaque.
        let mut pixels = vec![128, 128, 128, 128, 0, 0, 0, 0, 1, 2, 3, 255];
        straighten_alpha(&mut pixels);
        assert_eq!(pixels, [255, 255, 255, 128, 0, 0, 0, 0, 1, 2, 3, 255]);
    }

    #[test]
    fn leaves_straight_alpha_alone() {
        let mut pixels = vec![200, 200, 200, 100];
        straighten_alpha(&mut pixels);
        assert_eq!(pixels, [200, 200, 200, 100]);
    }

    #[test]
    fn loads_the_icon_of_a_system_executable() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let image = ShellIconLoader
            .load(&format!(r"{root}\explorer.exe"), 32)
            .unwrap()
            .expect("explorer.exe has an icon");
        assert_eq!((image.width, image.height), (32, 32));
        assert_eq!(image.bgra.len(), 32 * 32 * 4);
        assert!(
            image.bgra.as_chunks::<4>().0.iter().any(|p| p[3] > 0),
            "not blank"
        );
    }

    #[test]
    fn missing_items_have_no_icon() {
        let missing = ShellIconLoader.load(r"C:\does\not\exist\nothing.exe", 32);
        assert!(matches!(missing, Ok(None)), "{missing:?}");
    }
}
