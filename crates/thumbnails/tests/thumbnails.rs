//! Asks for thumbnails in the way that the Explorer does.

#![cfg(windows)]

use std::ffi::c_void;

use free_pdf_thumbnails::{CLASS, DllGetClassObject};
use windows::Win32::Foundation::CLASS_E_CLASSNOTAVAILABLE;
use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW, HBITMAP};
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::{IThumbnailProvider, SHCreateMemStream, WTSAT_RGB, WTSAT_UNKNOWN};
use windows_core::{GUID, Interface, Result};

const THREE_PAGES: &[u8] = include_bytes!("../../engine/tests/samples/three-pages.pdf");
const ENCRYPTED: &[u8] = include_bytes!("../../engine/tests/samples/password-secreto.pdf");

struct Thumbnail {
    width: i32,
    height: i32,
    /// 4 bytes per pixel: blue, green, red and nothing.
    pixels: Vec<u8>,
}

fn factory(class: GUID) -> Result<IClassFactory> {
    let mut factory: *mut c_void = std::ptr::null_mut();
    // SAFETY: all pointers are valid, and the library gives a class factory.
    unsafe {
        DllGetClassObject(&class, &IClassFactory::IID, &mut factory).ok()?;
        Ok(IClassFactory::from_raw(factory))
    }
}

fn thumbnail(file: &[u8], side: u32) -> Result<Thumbnail> {
    // SAFETY: all pointers are valid, and the image is only read before it is deleted.
    unsafe {
        let file_reader: IInitializeWithStream = factory(CLASS)?.CreateInstance(None)?;
        file_reader.Initialize(&SHCreateMemStream(Some(file)).unwrap(), 0)?;
        let provider: IThumbnailProvider = file_reader.cast()?;
        let (mut image, mut alpha) = (HBITMAP::default(), WTSAT_UNKNOWN);
        provider.GetThumbnail(side, &mut image, &mut alpha)?;
        assert_eq!(alpha, WTSAT_RGB);
        let mut info = BITMAP::default();
        let size = size_of::<BITMAP>() as i32;
        assert_eq!(GetObjectW(image.into(), size, Some((&raw mut info).cast())), size);
        let count = (info.bmWidthBytes * info.bmHeight) as usize;
        let pixels = std::slice::from_raw_parts(info.bmBits.cast::<u8>(), count).to_vec();
        assert!(DeleteObject(image.into()).as_bool());
        Ok(Thumbnail { width: info.bmWidth, height: info.bmHeight, pixels })
    }
}

#[test]
fn shows_the_first_page() {
    for side in [32, 96, 256, 1024] {
        let thumbnail = thumbnail(THREE_PAGES, side).unwrap();
        assert!((side as i32 - 1..=side as i32).contains(&thumbnail.height));
        assert!(thumbnail.width < thumbnail.height && thumbnail.width > thumbnail.height / 2);
        let dark = thumbnail.pixels.chunks(4).filter(|pixel| pixel[0] < 200).count();
        assert!(dark > 0, "the page of {side} pixels is empty");
        assert_eq!(thumbnail.pixels[..3], [255; 3]);
    }
}

#[test]
fn files_that_cannot_be_shown_keep_their_icon() {
    let damaged = &THREE_PAGES[..200];
    for file in [ENCRYPTED, damaged, b"not a PDF", b""] {
        assert!(thumbnail(file, 256).is_err());
    }
}

#[test]
fn other_classes_are_not_here() {
    let error = factory(GUID::zeroed()).err().unwrap();
    assert_eq!(error.code(), CLASS_E_CLASSNOTAVAILABLE);
}
