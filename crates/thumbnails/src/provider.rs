use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, PoisonError};

use engine::PageImage;
use windows::Win32::Foundation::{E_FAIL, E_POINTER, E_UNEXPECTED};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Com::IStream;
use windows::Win32::UI::Shell::PropertiesSystem::{
    IInitializeWithStream, IInitializeWithStream_Impl,
};
use windows::Win32::UI::Shell::{
    IThumbnailProvider, IThumbnailProvider_Impl, WTS_ALPHATYPE, WTSAT_RGB,
};
use windows_core::{Ref, Result, implement};

use crate::bitmap;

/// Bigger files keep the icon, because all of them has to be in memory.
const MAX_FILE: usize = 256 * 1024 * 1024;
/// The biggest side that Windows asks for is smaller than this.
const MAX_SIDE: usize = 2560;

/// Makes the thumbnail of one file.
#[implement(IInitializeWithStream, IThumbnailProvider)]
#[derive(Default)]
pub struct Provider {
    file: Mutex<Option<Vec<u8>>>,
}

impl IInitializeWithStream_Impl for Provider_Impl {
    fn Initialize(&self, stream: Ref<IStream>, _: u32) -> Result<()> {
        let file = read(stream.ok()?)?;
        *self.file.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
        Ok(())
    }
}

impl IThumbnailProvider_Impl for Provider_Impl {
    fn GetThumbnail(
        &self,
        side: u32,
        bitmap: *mut HBITMAP,
        alpha: *mut WTS_ALPHATYPE,
    ) -> Result<()> {
        if bitmap.is_null() || alpha.is_null() {
            return Err(E_POINTER.into());
        }
        let file = self.file.lock().unwrap_or_else(PoisonError::into_inner).take();
        let file = file.ok_or(E_UNEXPECTED)?;
        // A panic must not go through Windows.
        let image = catch_unwind(AssertUnwindSafe(|| first_page(file, side as usize)));
        let image = image.ok().flatten().ok_or(E_FAIL)?;
        // SAFETY: Windows gives valid pointers, and they are not null.
        unsafe {
            *bitmap = bitmap::new(&image)?;
            *alpha = WTSAT_RGB;
        }
        Ok(())
    }
}

/// Draws the first page, with its longest side as big as asked. There is no picture for damaged
/// files and those with a password, which keep the icon.
fn first_page(file: Vec<u8>, side: usize) -> Option<PageImage> {
    let document = engine::open(file, "").ok()?;
    let side = side.clamp(1, MAX_SIDE);
    Some(document.render(0, f32::MAX, side))
}

fn read(stream: &IStream) -> Result<Vec<u8>> {
    const STEP: usize = 1024 * 1024;

    let mut data = Vec::new();
    loop {
        let start = data.len();
        if start > MAX_FILE {
            return Err(E_FAIL.into());
        }
        data.resize(start + STEP, 0);
        let mut count = 0;
        // SAFETY: there is place for that many bytes.
        unsafe {
            let place = data[start..].as_mut_ptr();
            stream.Read(place.cast(), STEP as u32, Some(&mut count)).ok()?;
        }
        data.truncate(start + count as usize);
        if count == 0 {
            return Ok(data);
        }
    }
}
