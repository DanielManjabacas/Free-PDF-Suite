//! Talks to the printers of Windows. All the unsafe code of the crate is here.

use std::io;
use std::path::Path;

use engine::PageImage;
use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_PRINT_CANCELLED, GlobalFree};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, DIB_RGB_COLORS, DeleteDC,
    GET_DEVICE_CAPS_INDEX, GetDeviceCaps, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT,
    PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, RGBQUAD, SRCCOPY, SetStretchBltMode,
    StretchDIBits, VERTRES,
};
use windows::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows::Win32::UI::Controls::Dialogs::{
    COMMON_DLG_ERRORS, CommDlgExtendedError, PD_HIDEPRINTTOFILE, PD_NOPAGENUMS, PD_NOSELECTION,
    PD_PAGENUMS, PD_RETURNDC, PD_USEDEVMODECOPIESANDCOLLATE, PDERR_NODEFAULTPRN, PRINTDLGW,
    PrintDlgW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_core::{HSTRING, PCWSTR};

use crate::Job;
use crate::layout::{Paper, Placement};
use crate::strips::{self, Strip};

/// A printer. Windows forgets what it got if this is dropped before `finish`.
pub struct Device {
    context: HDC,
    /// Whether Windows has the start of a document, and not its end.
    started: bool,
}

// SAFETY: a printer is not tied to a thread, and only one at a time has this.
unsafe impl Send for Device {}

pub fn choose(name: &str, count: usize) -> Result<Option<Job>, String> {
    // Windows can't count further.
    let last = u16::try_from(count).unwrap_or(u16::MAX);
    let mut flags =
        PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION | PD_HIDEPRINTTOFILE;
    if last < 2 {
        flags |= PD_NOPAGENUMS;
    }
    let mut dialog = PRINTDLGW {
        lStructSize: size_of::<PRINTDLGW>() as u32,
        // SAFETY: it only asks.
        hwndOwner: unsafe { GetActiveWindow() },
        Flags: flags,
        nFromPage: 1,
        nToPage: last,
        nMinPage: 1,
        nMaxPage: last,
        nCopies: 1,
        ..Default::default()
    };
    // SAFETY: `dialog` says its own size, and what it leaves empty is optional. Windows makes place
    // for the options of the printer, and leaves it to be freed here.
    let (accepted, error) = unsafe {
        let accepted = PrintDlgW(&mut dialog).as_bool();
        let error = CommDlgExtendedError();
        for memory in [dialog.hDevMode, dialog.hDevNames] {
            if !memory.is_invalid() {
                // It returns an error when it works, because then there is no memory left.
                let _ = GlobalFree(Some(memory));
            }
        }
        (accepted, error)
    };
    if !accepted {
        // Windows has already told the user that there are no printers.
        return match error {
            COMMON_DLG_ERRORS(0) | PDERR_NODEFAULTPRN => Ok(None),
            COMMON_DLG_ERRORS(code) => Err(format!("PrintDlg {code:#x}")),
        };
    }
    let Some(mut device) = Device::new(dialog.hDC) else {
        return Err("PrintDlg".to_owned());
    };
    // Some printers, such as the one that makes PDFs, now ask for a file.
    if !device.start(name, None)? {
        return Ok(None);
    }
    let pages = if dialog.Flags.contains(PD_PAGENUMS) {
        usize::from(dialog.nFromPage.max(1)) - 1..usize::from(dialog.nToPage)
    } else {
        0..count
    };
    Ok(Some(Job { device, pages }))
}

impl Device {
    fn new(context: HDC) -> Option<Self> {
        (!context.is_invalid()).then_some(Self { context, started: false })
    }

    /// Returns false if the user cancels. With a file, what is printed goes there.
    fn start(&mut self, name: &str, file: Option<&Path>) -> Result<bool, String> {
        let name = HSTRING::from(name);
        let file = file.map(HSTRING::from);
        let document = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: PCWSTR(name.as_ptr()),
            lpszOutput: file.as_ref().map_or(PCWSTR::null(), |file| PCWSTR(file.as_ptr())),
            ..Default::default()
        };
        // SAFETY: the texts live longer than the call.
        if unsafe { StartDocW(self.context, &document) } > 0 {
            self.started = true;
            return Ok(true);
        }
        let error = io::Error::last_os_error();
        let code = error.raw_os_error().unwrap_or(0) as u32;
        if code == ERROR_CANCELLED.0 || code == ERROR_PRINT_CANCELLED.0 {
            Ok(false)
        } else {
            Err(error.to_string())
        }
    }

    pub fn paper(&self) -> Paper {
        // SAFETY: the printer is there until `self` is dropped.
        let get =
            |index: GET_DEVICE_CAPS_INDEX| unsafe { GetDeviceCaps(Some(self.context), index) };
        Paper {
            size: [get(PHYSICALWIDTH), get(PHYSICALHEIGHT)],
            printable: [get(HORZRES), get(VERTRES)],
            offset: [get(PHYSICALOFFSETX), get(PHYSICALOFFSETY)],
            dots_per_inch: [get(LOGPIXELSX), get(LOGPIXELSY)],
        }
    }

    pub fn print_page(&mut self, image: PageImage, place: Placement) -> Result<(), String> {
        // SAFETY: the printer is there until `self` is dropped.
        check(unsafe { StartPage(self.context) } > 0)?;
        draw(self.context, image, place)?;
        // SAFETY: as before.
        check(unsafe { EndPage(self.context) } > 0)
    }

    pub fn finish(mut self) -> Result<(), String> {
        // SAFETY: as before.
        check(unsafe { EndDoc(self.context) } > 0)?;
        self.started = false;
        Ok(())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: nobody else has the printer, and it is not used after this.
        unsafe {
            if self.started {
                AbortDoc(self.context);
            }
            let _ = DeleteDC(self.context);
        }
    }
}

fn check(worked: bool) -> Result<(), String> {
    if worked { Ok(()) } else { Err(io::Error::last_os_error().to_string()) }
}

fn draw(context: HDC, image: PageImage, place: Placement) -> Result<(), String> {
    let image = if place.turned { strips::turn(&image) } else { image };
    let edge = |start: i32, length: i32, pixel: usize, pixels: usize| {
        start + (pixel as i64 * i64::from(length) / pixels as i64) as i32
    };
    for strip in strips::cut(&image) {
        // Strips that touch in the image also do on the paper.
        let left = edge(place.left, place.width, strip.left, image.width);
        let right = edge(place.left, place.width, strip.left + strip.width, image.width);
        let top = edge(place.top, place.height, strip.top, image.height);
        let bottom = edge(place.top, place.height, strip.top + strip.height, image.height);
        draw_strip(context, &strip, [left, top, (right - left).max(1), (bottom - top).max(1)])?;
    }
    Ok(())
}

/// `place` has the left, the top, the width and the height.
fn draw_strip(context: HDC, strip: &Strip, place: [i32; 4]) -> Result<(), String> {
    /// The header of an image, and the colors of one with one byte per pixel.
    #[repr(C)]
    struct Info {
        header: BITMAPINFOHEADER,
        grays: [RGBQUAD; 256],
    }

    let bytes_per_pixel = if strip.gray { 1 } else { 3 };
    let row = (strip.width * bytes_per_pixel).next_multiple_of(4);
    assert_eq!(strip.pixels.len(), row * strip.height);
    let info = Info {
        header: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: strip.width as i32,
            // Negative, because the first row is the one at the top.
            biHeight: -(strip.height as i32),
            biPlanes: 1,
            biBitCount: 8 * bytes_per_pixel as u16,
            biCompression: BI_RGB.0,
            biClrUsed: if strip.gray { 256 } else { 0 },
            ..Default::default()
        },
        grays: std::array::from_fn(|gray| {
            let gray = gray as u8;
            RGBQUAD { rgbBlue: gray, rgbGreen: gray, rgbRed: gray, rgbReserved: 0 }
        }),
    };
    let [left, top, width, height] = place;
    // SAFETY: `info` starts as a BITMAPINFO, with all the colors that it can have, and describes an
    // image with as many bytes as `pixels`.
    let rows = unsafe {
        SetStretchBltMode(context, COLORONCOLOR);
        StretchDIBits(
            context,
            left,
            top,
            width,
            height,
            0,
            0,
            strip.width as i32,
            strip.height as i32,
            Some(strip.pixels.as_ptr().cast()),
            (&raw const info).cast::<BITMAPINFO>(),
            DIB_RGB_COLORS,
            SRCCOPY,
        )
    };
    check(rows > 0)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDCW, CreateDIBSection, DeleteObject, SelectObject,
    };
    use windows_core::w;

    use super::*;

    const THREE_PAGES: &[u8] = include_bytes!("../../engine/tests/samples/three-pages.pdf");

    #[test]
    fn draws_images_where_they_go() {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 40,
                biHeight: -30,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // Two rows of three pixels: black, white, red and white, gray, white.
        let mut rgba = vec![255; 24];
        rgba[..3].fill(0);
        rgba[9..11].fill(0);
        rgba[16..19].fill(100);
        let image = PageImage { width: 3, height: 2, rgba };
        let gray = PageImage { width: 2, height: 1, rgba: vec![0, 0, 0, 255, 180, 180, 180, 255] };
        let place = Placement { left: 5, top: 4, width: 20, height: 30, turned: true, zoom: 1.0 };
        // SAFETY: the image has 40 x 30 pixels of 4 bytes, and is only read while it exists.
        let pixels = unsafe {
            let context = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(context, bitmap.into());
            draw(context, image, place).unwrap();
            draw(context, gray, Placement { left: 30, width: 6, turned: false, ..place }).unwrap();
            let pixels = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), 40 * 30).to_vec();
            SelectObject(context, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(context);
            pixels
        };
        let color = |x: usize, y: usize| pixels[y * 40 + x][..3].to_vec();
        // On its side, the first row is the column at the right. What is white was not drawn, unless
        // it is between other colors.
        assert_eq!(color(20, 9), [0, 0, 0]);
        assert_eq!(color(20, 28), [0, 0, 255]);
        assert_eq!(color(10, 19), [100, 100, 100]);
        assert_eq!(color(10, 9), [255, 255, 255]);
        assert_eq!(color(2, 9), [0, 0, 0]);
        assert_eq!(color(31, 9), [0, 0, 0]);
        assert_eq!(color(34, 9), [180, 180, 180]);
    }

    /// Prints on the printer of Windows that makes PDFs, and looks at what comes out.
    #[test]
    fn prints_pages() {
        // SAFETY: the names are valid, and the others are optional.
        let context =
            unsafe { CreateDCW(w!("WINSPOOL"), w!("Microsoft Print to PDF"), None, None) };
        let Some(mut device) = Device::new(context) else {
            eprintln!("This system has no printer that makes PDFs, so nothing was printed.");
            return;
        };
        let file = std::env::temp_dir().join(format!("printed-{}.pdf", std::process::id()));
        let paper = device.paper();
        assert!(device.start("three-pages.pdf", Some(&file)).unwrap());
        let job = Job { device, pages: 1..3 };
        let mut printing = job.start(Arc::new(THREE_PAGES.to_vec()), String::new());
        let result = loop {
            if let Some(result) = printing.result() {
                break result;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(result, Ok(()));
        assert_eq!(printing.progress(), (2, 2));

        // Another program of Windows writes the file.
        let printed = (0..300).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(200));
            engine::open(std::fs::read(&file).ok()?, "").ok()
        });
        let printed = printed.expect("the PDF is written");
        let _ = std::fs::remove_file(&file);
        assert_eq!(printed.page_sizes().len(), 2);

        // The ink has to be where the paper says, with the page in the middle.
        let original = engine::open(THREE_PAGES.to_vec(), "").unwrap();
        for page in 0..2 {
            let place = paper.place(original.page_sizes()[page + 1]);
            let points =
                |dots: i32, axis: usize| dots as f32 * 72.0 / paper.dots_per_inch[axis] as f32;
            let [left, top] = ink(&*original, page + 1).map(|start| start * place.zoom);
            let expected = [
                left + points(place.left + paper.offset[0], 0),
                top + points(place.top + paper.offset[1], 1),
            ];
            let found = ink(&*printed, page);
            for axis in 0..2 {
                assert!(
                    (found[axis] - expected[axis]).abs() < 3.0,
                    "page {page} starts at {found:?} instead of {expected:?}"
                );
            }
        }
    }

    /// The left and the top of what there is on a page, in points.
    fn ink(document: &dyn engine::Document, page: usize) -> [f32; 2] {
        let image = document.render(page, 2.0, usize::MAX);
        let mut start = [usize::MAX; 2];
        for (index, pixel) in image.rgba.chunks(4).enumerate() {
            if pixel[0] < 128 {
                start = [start[0].min(index % image.width), start[1].min(index / image.width)];
            }
        }
        start.map(|pixels| pixels as f32 / 2.0)
    }
}
