use std::io::Cursor;
use std::sync::Arc;

use assembler::{
    Content, Mark, PageChoice, PageOrigin, Picture, Quality, Source, assemble, assemble_smaller,
};
use image::{ImageFormat, Rgba, RgbaImage};

const THREE_PAGES: &[u8] = include_bytes!("../../engine/tests/samples/three-pages.pdf");

/// Something like a photo, with a transparent corner if `transparent` is set.
fn photo(side: u32, transparent: bool) -> Arc<Picture> {
    let wave = |x: u32, y: u32, size: f32| {
        let noise = ((x * 7919) ^ (y * 104_729)) % 13;
        (((x as f32 / size).sin() + (y as f32 / size).cos()) * 50.0 + 120.0) as u8 + noise as u8
    };
    let pixels = RgbaImage::from_fn(side, side, |x, y| {
        let clear = transparent && x < side / 4 && y < side / 4;
        let opacity = if clear { 0 } else { 255 };
        Rgba([wave(x, y, 90.0), wave(y, x, 60.0), wave(x, x, 120.0), opacity])
    });
    let mut file = Vec::new();
    pixels.write_to(&mut Cursor::new(&mut file), ImageFormat::Png).unwrap();
    Arc::new(Picture::read(file).unwrap())
}

fn with_photo(picture: Arc<Picture>) -> PageChoice {
    let content = Content::Image { picture, width: 200.0 };
    let mark = Mark { x: 100.0, y: 300.0, quarter_turns: 0, content };
    let page = PageOrigin::Source { source: 0, page: 0 };
    PageChoice { marks: Arc::new(vec![mark]), ..page.into() }
}

fn look(data: Vec<u8>) -> Vec<u8> {
    engine::open(data, "").unwrap().render(0, 1.0, 10_000).rgba
}

/// How different the colors are, on average and at most.
fn difference(a: &[u8], b: &[u8]) -> (f32, u8) {
    assert_eq!(a.len(), b.len());
    let differences = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    let sum: f32 = differences.clone().map(f32::from).sum();
    (sum / a.len() as f32, differences.max().unwrap())
}

#[test]
fn makes_photos_smaller_and_keeps_how_pages_look() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    for transparent in [false, true] {
        let pages = [with_photo(photo(700, transparent))];
        let normal = assemble(&[&source], &pages).unwrap();
        let mut last = normal.len();
        for quality in [Quality::High, Quality::Medium, Quality::Low] {
            let smaller = assemble_smaller(&[&source], &pages, quality).unwrap();
            assert!(smaller.len() < last, "{quality:?}: {} {last}", smaller.len());
            last = smaller.len();
            let (average, _) = difference(&look(normal.clone()), &look(smaller));
            assert!(average < 2.0, "{quality:?}: {average}");
        }
        assert!(last * 8 < normal.len(), "{last} {}", normal.len());
    }
}

#[test]
fn never_changes_text_or_makes_files_bigger() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let pages: Vec<_> = (0..3).map(|page| PageOrigin::Source { source: 0, page }.into()).collect();
    let normal = assemble(&[&source], &pages).unwrap();
    let smaller = assemble_smaller(&[&source], &pages, Quality::Low).unwrap();
    assert!(smaller.len() <= normal.len());
    assert_eq!(difference(&look(normal), &look(smaller.clone())), (0.0, 0));
    assert_eq!(engine::open(smaller, "").unwrap().text(2).find("Página tres").len(), 1);
}

#[test]
fn makes_an_already_small_file_no_worse() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let once = assemble_smaller(&[&source], &[with_photo(photo(900, false))], Quality::Medium);
    let once = once.unwrap();
    let again = Source::read(&once, "").unwrap();
    let page = PageOrigin::Source { source: 0, page: 0 };
    let again = assemble_smaller(&[&again], &[page.into()], Quality::High).unwrap();
    assert_eq!(difference(&look(once), &look(again)), (0.0, 0));
}
