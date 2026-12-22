use std::sync::Arc;

use assembler::{
    Content, Error, Ink, Mark, PageChoice, PageOrigin, Picture, Source, Stamp, Watermark, assemble,
};

const THREE_PAGES: &[u8] = include_bytes!("../../engine/tests/samples/three-pages.pdf");
const ENCRYPTED: &[u8] = include_bytes!("../../engine/tests/samples/password-secreto.pdf");

fn page(source: usize, page: usize) -> PageChoice {
    PageOrigin::Source { source, page }.into()
}

/// Opens a result with the engine of the apps, which shares no code with the assembler.
fn open(data: Vec<u8>) -> Box<dyn engine::Document> {
    engine::open(data, "").unwrap()
}

fn image(document: &dyn engine::Document, page: usize) -> Vec<u8> {
    document.render(page, 1.0, 10_000).rgba
}

#[test]
fn copies_pages_without_changing_how_they_look() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let result = open(assemble(&[&source], &[page(0, 2), page(0, 0)]).unwrap());
    let original = open(THREE_PAGES.to_vec());
    assert_eq!(result.page_sizes().len(), 2);
    assert!(image(&*result, 0) == image(&*original, 2));
    assert!(image(&*result, 1) == image(&*original, 0));
    assert_eq!(result.text(0).find("CAMION azul").len(), 1);
}

#[test]
fn merges_files_and_repeats_pages() {
    let first = Source::read(THREE_PAGES, "").unwrap();
    let second = Source::read(ENCRYPTED, "secreto").unwrap();
    let pages = [page(0, 0), page(1, 1), page(1, 1), page(0, 2)];
    // The result opens without a password, although one of the files has one.
    let result = open(assemble(&[&first, &second], &pages).unwrap());
    let titles = ["Página uno", "Página dos", "Página dos", "Página tres"];
    assert_eq!(result.page_sizes().len(), titles.len());
    for (index, title) in titles.iter().enumerate() {
        assert_eq!(result.text(index).find(title).len(), 1, "page {index} should say {title}");
    }
}

#[test]
fn leaves_out_what_the_chosen_pages_do_not_use() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let one = assemble(&[&source], &[page(0, 1)]).unwrap();
    let all = assemble(&[&source], &[page(0, 0), page(0, 1), page(0, 2)]).unwrap();
    assert!(one.len() < all.len());
    let result = Source::read(&one, "").unwrap();
    assert_eq!(result.page_count(), 1);
}

#[test]
fn turns_pages() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let turned = PageChoice { quarter_turns: 1, ..page(0, 0) };
    let result = open(assemble(&[&source], &[turned, page(0, 0)]).unwrap());
    let sizes = result.page_sizes();
    assert_eq!((sizes[0].width, sizes[0].height), (sizes[1].height, sizes[1].width));
}

#[test]
fn reports_what_goes_wrong() {
    assert_eq!(Source::read(b"not a PDF", "").err(), Some(Error::Unreadable));
    assert_eq!(Source::read(ENCRYPTED, "").err(), Some(Error::Unreadable));
    assert_eq!(Source::read(ENCRYPTED, "otra").err(), Some(Error::Unreadable));
    let source = Source::read(THREE_PAGES, "").unwrap();
    assert_eq!(assemble(&[&source], &[page(0, 3)]).err(), Some(Error::MissingPage));
    assert_eq!(assemble(&[&source], &[page(1, 0)]).err(), Some(Error::MissingPage));
}

fn text(x: f32, y: f32, quarter_turns: u8, text: &str) -> Mark {
    let content = Content::Text { text: text.to_owned(), size: 20.0, color: [200, 0, 0] };
    Mark { x, y, quarter_turns, content }
}

fn marked(page: PageChoice, marks: Vec<Mark>) -> PageChoice {
    PageChoice { marks: Arc::new(marks), ..page }
}

/// The left, top, right and bottom sides of what is different, in points.
fn changes(a: &dyn engine::Document, b: &dyn engine::Document, page: usize) -> [usize; 4] {
    let (before, after) = (a.render(page, 1.0, 10_000), b.render(page, 1.0, 10_000));
    assert_eq!((before.width, before.height), (after.width, after.height));
    let changed = before.rgba.chunks(4).zip(after.rgba.chunks(4)).enumerate();
    let changed = changed.filter(|(_, (before, after))| before != after);
    changed.fold([usize::MAX, usize::MAX, 0, 0], |[left, top, right, bottom], (index, _)| {
        let (x, y) = (index % before.width, index / before.width);
        [left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)]
    })
}

fn is_near(found: [usize; 4], expected: [f32; 4]) -> bool {
    found.iter().zip(expected).all(|(found, expected)| (*found as f32 - expected).abs() <= 1.5)
}

#[test]
fn writes_text_that_can_be_found() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let lines = "Añadido: 5 €\nДобро, καλημέρα";
    let result = marked(page(0, 0), vec![text(100.0, 400.0, 0, lines)]);
    let result = open(assemble(&[&source], &[result, page(0, 1)]).unwrap());
    for line in lines.lines() {
        let found = result.text(0).find(line);
        assert_eq!(found.len(), 1, "{line}");
        let rect = found[0][0];
        assert!((rect.left - 100.0).abs() < 1.0);
        let width = assembler::line_width(line, 20.0);
        assert!((rect.right - rect.left - width).abs() < 1.0);
    }
    // The original text and the other page are still the same.
    assert_eq!(result.text(0).find("Página uno").len(), 1);
    let original = open(THREE_PAGES.to_vec());
    assert!(image(&*result, 1) == image(&*original, 1));
}

#[test]
fn puts_marks_where_they_should_be_on_turned_pages() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let ink = |width| {
        let corners = vec![vec![[1.0, 1.0], [39.0, 1.0], [39.0, 19.0], [1.0, 19.0], [1.0, 1.0]]];
        let (ink, corner, whole) = Ink::new(corners, 2.0).unwrap();
        assert_eq!((corner, whole, ink.height), ([0.0, 0.0], 40.0, 0.5));
        Content::Drawing { ink: Arc::new(ink), width, color: [0, 0, 160] }
    };
    for turns in 0..4 {
        // A file that is already turned, and then its marks.
        let turned = PageChoice { quarter_turns: turns, ..page(0, 1) };
        let turned = assemble(&[&source], &[turned]).unwrap();
        let before = open(turned.clone());
        let turned = Source::read(&turned, "").unwrap();
        for mark_turns in 0..4 {
            let (x, y) = (300.0, 200.0);
            let mark = Mark { x, y, quarter_turns: mark_turns, content: ink(80.0) };
            let (width, height) = mark.size();
            assert_eq!(width > height, mark_turns % 2 == 0);
            let after = assemble(&[&turned], &[marked(page(0, 0), vec![mark])]).unwrap();
            let changes = changes(&*before, &*open(after), 0);
            assert!(is_near(changes, [x, y, x + width, y + height]), "{turns}: {changes:?}");
        }
    }
}

#[test]
fn turns_the_text_too() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let before = open(THREE_PAGES.to_vec());
    let after = marked(page(0, 0), vec![text(300.0, 300.0, 1, "LLLLL")]);
    let after = assemble(&[&source], &[after]).unwrap();
    let [left, top, right, bottom] = changes(&*before, &*open(after), 0);
    // It goes down, with the feet of the letters on the left.
    assert!(bottom - top > 3 * (right - left));
    assert!((300..302 + 2).contains(&top));
    assert!(left > 300 && right < 323);
}

#[test]
fn adds_images_and_notes() {
    let mut file = Vec::new();
    let pixels = image::RgbaImage::from_fn(4, 2, |x, _| {
        image::Rgba(if x < 2 { [255, 0, 0, 255] } else { [0, 0, 0, 0] })
    });
    pixels.write_to(&mut std::io::Cursor::new(&mut file), image::ImageFormat::Png).unwrap();
    let picture = Arc::new(Picture::read(file).unwrap());
    assert!(Picture::read(b"no".to_vec()).is_none());

    let source = Source::read(THREE_PAGES, "").unwrap();
    let before = open(THREE_PAGES.to_vec());
    let content = Content::Image { picture, width: 100.0 };
    let mark = Mark { x: 200.0, y: 300.0, quarter_turns: 0, content };
    let data = assemble(&[&source], &[marked(page(0, 0), vec![mark])]).unwrap();
    // Only the half that is not transparent changes.
    let changed = changes(&*before, &*open(data), 0);
    assert!(is_near(changed, [200.0, 300.0, 250.0, 350.0]), "{changed:?}");

    let content = Content::Note("Revisar".to_owned());
    let note = Mark { x: 200.0, y: 300.0, quarter_turns: 0, content };
    let data = assemble(&[&source], &[marked(page(0, 0), vec![note])]).unwrap();
    let changed = changes(&*before, &*open(data), 0);
    assert!(is_near(changed, [200.0, 300.0, 220.0, 320.0]), "{changed:?}");
}

#[test]
fn marks_can_be_added_to_a_file_that_has_some() {
    let mut data = THREE_PAGES.to_vec();
    for (index, word) in ["primero", "segundo", "tercero"].into_iter().enumerate() {
        let source = Source::read(&data, "").unwrap();
        let mark = text(100.0, 300.0 + 40.0 * index as f32, 0, word);
        let note = Mark { content: Content::Note(word.to_owned()), ..mark.clone() };
        data = assemble(&[&source], &[marked(page(0, 0), vec![mark, note])]).unwrap();
    }
    let result = open(data).text(0);
    for word in ["Página uno", "primero", "segundo", "tercero"] {
        assert_eq!(result.find(word).len(), 1, "{word}");
    }
}

#[test]
fn makes_blank_pages() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let blank = PageChoice::from(PageOrigin::Blank { width: 300, height: 500 });
    let turned = PageChoice { quarter_turns: 1, ..blank.clone() };
    let written = marked(blank, vec![text(20.0, 30.0, 0, "Hola")]);
    let result = open(assemble(&[&source], &[written.clone(), page(0, 0), turned]).unwrap());
    let sizes: Vec<_> = result.page_sizes().iter().map(|size| (size.width, size.height)).collect();
    assert_eq!((sizes[0], sizes[2]), ((300.0, 500.0), (500.0, 300.0)));
    assert_eq!(result.text(0).find("Hola").len(), 1);
    // A document can be made of them alone.
    assert_eq!(open(assemble(&[], &[written]).unwrap()).page_sizes().len(), 1);
}

#[test]
fn puts_watermarks_in_the_middle_of_the_page() {
    let blank = PageChoice::from(PageOrigin::Blank { width: 300, height: 500 });
    let stamp = Stamp::Text { text: "BORRADOR".to_owned(), color: [0, 0, 0] };
    let watermark = |angle| Watermark { stamp: stamp.clone(), width: 0.5, angle, opacity: 0.5 };
    let result = |quarter_turns, angle| {
        let plain = PageChoice { quarter_turns, ..blank.clone() };
        let stamped = PageChoice { watermark: Some(Arc::new(watermark(angle))), ..plain.clone() };
        let (before, after) = (assemble(&[], &[plain]), assemble(&[], &[stamped]));
        let after = open(after.unwrap());
        if angle == 0.0 {
            assert_eq!(after.text(0).find("BORRADOR").len(), 1);
        }
        let darkest = image(&*after, 0).into_iter().min().unwrap();
        assert!((126..=129).contains(&darkest), "{darkest}");
        changes(&*open(before.unwrap()), &*after, 0)
    };
    // It takes half of the width of the page as it looks, however the page is turned.
    for (turns, [width, height]) in [(0, [300.0, 500.0]), (1, [500.0, 300.0]), (2, [300.0, 500.0])]
    {
        let [left, top, right, bottom] = result(turns, 0.0).map(|side| side as f32);
        assert!((right - left - width / 2.0).abs() < width * 0.03, "{turns}: {left} {right}");
        assert!(((left + right) / 2.0 - width / 2.0).abs() < 3.0);
        assert!(((top + bottom) / 2.0 - height / 2.0).abs() < 5.0, "{turns}: {top} {bottom}");
        assert!(bottom - top < 40.0);
    }
    let [left, top, right, bottom] = result(1, 90.0);
    assert!(right - left < 60 && bottom - top > 200, "{left} {top} {right} {bottom}");
}
