use assembler::{Error, PageChoice, Source, assemble};

const THREE_PAGES: &[u8] = include_bytes!("../../engine/tests/samples/three-pages.pdf");
const ENCRYPTED: &[u8] = include_bytes!("../../engine/tests/samples/password-secreto.pdf");

fn page(source: usize, page: usize) -> PageChoice {
    PageChoice { source, page, quarter_turns: 0 }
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
