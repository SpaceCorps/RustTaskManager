use crate::{Icon, SIZE};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, HBITMAP, ReleaseDC,
    },
    UI::{
        Shell::SHDefExtractIconW,
        WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO},
    },
};

#[derive(Default)]
pub struct Icons {}

impl Icons {
    /// The first icon in the program file, which is the one Explorer shows.
    pub fn find(&mut self, program: &str) -> Option<Icon> {
        let path: Vec<u16> = program.encode_utf16().chain([0]).collect();
        let mut icon: HICON = null_mut();
        // SAFETY: the path ends with a zero, and a null pointer skips the small icon.
        let code = unsafe { SHDefExtractIconW(path.as_ptr(), 0, 0, &mut icon, null_mut(), SIZE) };
        if code != 0 || icon.is_null() {
            return None;
        }
        let pixels = read(icon);
        // SAFETY: the icon was created above and is not used again.
        unsafe { DestroyIcon(icon) };
        pixels
    }
}

fn read(icon: HICON) -> Option<Icon> {
    let mut info = ICONINFO::default();
    // SAFETY: the icon and the structure are valid.
    if unsafe { GetIconInfo(icon, &mut info) } == 0 {
        return None;
    }
    let result = (|| {
        // An icon with only a mask is black and white, and no longer in use.
        let (size, mut pixels) = bitmap(info.hbmColor)?;
        let old_style = pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0);
        if old_style {
            // Without alpha, the mask tells which pixels to leave out.
            let mask = bitmap(info.hbmMask).filter(|mask| mask.0 == size);
            for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let hidden = mask.as_ref().is_some_and(|mask| mask.1[index * 4] != 0);
                pixel[3] = if hidden { 0 } else { 255 };
            }
        }
        Some(Icon::Rgba { size, pixels })
    })();
    for bitmap in [info.hbmColor, info.hbmMask] {
        if !bitmap.is_null() {
            // SAFETY: `GetIconInfo` made copies that belong to the caller.
            unsafe { DeleteObject(bitmap) };
        }
    }
    result
}

fn bitmap(bitmap: HBITMAP) -> Option<([usize; 2], Vec<u8>)> {
    let mut about = BITMAP::default();
    let bytes = size_of::<BITMAP>() as i32;
    // SAFETY: the structure has the size given. A null bitmap gives 0.
    if unsafe { GetObjectW(bitmap, bytes, (&raw mut about).cast()) } == 0 {
        return None;
    }
    let (width, height) = (about.bmWidth, about.bmHeight);
    if !(1..=256).contains(&width) || !(1..=256).contains(&height) {
        return None;
    }
    let size = [width as usize, height as usize];
    let mut pixels = vec![0u8; size[0] * size[1] * 4];
    let mut format = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative means that the first row is the top one.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: null stands for the whole screen, and the context is released below.
    let screen = unsafe { GetDC(null_mut()) };
    // SAFETY: the buffer holds `height` rows of 32-bit pixels.
    let rows = unsafe {
        GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr().cast(),
            &mut format,
            DIB_RGB_COLORS,
        )
    };
    // SAFETY: the context came from `GetDC` with the same window.
    unsafe { ReleaseDC(null_mut(), screen) };
    if rows != height {
        return None;
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        // Windows stores blue first.
        pixel.swap(0, 2);
    }
    Some((size, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_has_no_icon() {
        assert_eq!(Icons::default().find(r"C:\nothing\here.exe"), None);
    }

    #[test]
    fn explorer_has_an_icon() {
        let icon = Icons::default().find(r"C:\Windows\explorer.exe");
        let Some(Icon::Rgba { size, pixels }) = icon else {
            // Wine and the smallest editions of Windows have no icon here.
            return;
        };
        assert_eq!(pixels.len(), size[0] * size[1] * 4);
        assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0));
    }
}
