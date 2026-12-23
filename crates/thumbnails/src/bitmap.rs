use std::ffi::c_void;

use engine::PageImage;
use windows::Win32::Foundation::E_OUTOFMEMORY;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, HBITMAP,
};
use windows_core::Result;

/// Makes an image as Windows wants it. Whoever gets it has to delete it.
pub fn new(image: &PageImage) -> Result<HBITMAP> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: image.width as i32,
            // Negative, because the first row is the one at the top.
            biHeight: -(image.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let size = image.width * image.height * 4;
    assert_eq!(image.rgba.len(), size);
    let mut bits: *mut c_void = std::ptr::null_mut();
    // SAFETY: `info` describes an image of `size` bytes, which Windows makes place for.
    let (bitmap, pixels) = unsafe {
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        if bits.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        (bitmap, std::slice::from_raw_parts_mut(bits.cast::<u8>(), size))
    };
    let old_pixels = image.rgba.as_chunks().0;
    for (new, &[red, green, blue, _]) in pixels.as_chunks_mut().0.iter_mut().zip(old_pixels) {
        *new = [blue, green, red, 255];
    }
    Ok(bitmap)
}
