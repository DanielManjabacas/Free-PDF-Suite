use engine::{Document, OpenError, Rect};

const THREE_PAGES: &[u8] = include_bytes!("samples/three-pages.pdf");
const CHAPTERS: &[u8] = include_bytes!("samples/chapters.pdf");
const NOTES: &[u8] = include_bytes!("samples/notes.pdf");
const ENCRYPTED: &[u8] = include_bytes!("samples/password-secreto.pdf");

fn open(data: &[u8]) -> Box<dyn Document> {
    engine::open(data.to_vec(), "").unwrap()
}

#[test]
fn draws_pages_at_the_requested_scale() {
    let document = open(THREE_PAGES);
    let sizes = document.page_sizes();
    assert_eq!(sizes.len(), 3);

    let image = document.render(0, 2.0, 10_000);
    assert_eq!(image.width, (sizes[0].width * 2.0) as usize);
    assert_eq!(image.height, (sizes[0].height * 2.0) as usize);
    assert_eq!(image.rgba.len(), image.width * image.height * 4);
    let dark = image.rgba.chunks(4).filter(|pixel| pixel[0] < 64).count();
    assert!(dark > 500, "the text should be visible, but only {dark} pixels are dark");
    assert!(image.rgba.chunks(4).all(|pixel| pixel[3] == 255));
}

#[test]
fn limits_the_size_of_images() {
    let image = open(THREE_PAGES).render(0, 100.0, 500);
    assert!(image.width.max(image.height) <= 500);
    assert!(image.width.max(image.height) >= 499);
}

#[test]
fn finds_text_where_it_is_drawn() {
    let document = open(THREE_PAGES);
    assert_eq!(document.text(0).find("camion rojo").len(), 1);
    assert_eq!(document.text(1).find("camión").len(), 0);
    assert_eq!(document.text(2).find("camión").len(), 2);

    // The match must cover ink, and the space above the heading must not.
    let rect = document.text(0).find("Página uno")[0][0];
    let image = document.render(0, 1.0, 10_000);
    let has_ink = |top: f32, bottom: f32| {
        (top as usize..bottom as usize).any(|y| {
            (rect.left as usize..rect.right as usize)
                .any(|x| image.rgba[(y * image.width + x) * 4] < 128)
        })
    };
    assert!(has_ink(rect.top, rect.bottom));
    assert!(!has_ink(0.0, rect.top));
}

#[test]
fn asks_for_the_password() {
    let error = |password| engine::open(ENCRYPTED.to_vec(), password).err();
    assert_eq!(error(""), Some(OpenError::Password));
    assert_eq!(error("otra"), Some(OpenError::Password));
    let document = engine::open(ENCRYPTED.to_vec(), "secreto").unwrap();
    assert_eq!(document.text(0).find("camión").len(), 1);
}

#[test]
fn rejects_other_files() {
    assert_eq!(engine::open(Vec::new(), "").err(), Some(OpenError::Invalid));
    assert_eq!(engine::open(b"not a PDF".to_vec(), "").err(), Some(OpenError::Invalid));
}

#[test]
fn reads_the_chapters_and_where_they_start() {
    let document = open(CHAPTERS);
    let outline = document.outline();
    let found: Vec<_> = outline.iter().map(|item| (item.depth, item.title.as_str())).collect();
    assert_eq!(
        found,
        [(0, "Capítulo uno"), (1, "Sección A"), (1, "Sección B"), (0, "Capítulo dos")]
    );
    for item in &outline {
        let place = item.place.unwrap();
        let title = document.text(place.page).find(&item.title)[0][0];
        // Section B only says its page, so its place is the top of it.
        assert!((title.top - place.top).abs() < 45.0, "{item:?} should lead to {title:?}");
    }
    assert!(open(THREE_PAGES).outline().is_empty());
}

#[test]
fn reads_the_notes_and_where_they_are() {
    let document = open(NOTES);
    let notes = document.notes(0);
    let found: Vec<_> =
        notes.iter().map(|note| (note.author.as_str(), note.text.as_str())).collect();
    assert_eq!(found, [("Lucía", "Falta la fecha.\n¿La añades?"), ("", "Muy bien")]);
    assert_eq!(notes[0].rect, Rect { left: 100.0, top: 80.0, right: 120.0, bottom: 100.0 });
    // The file only has a picture for the second one.
    assert!(notes[0].invisible && !notes[1].invisible);

    let turned = &document.notes(1)[0];
    assert_eq!(turned.rect, Rect { left: 20.0, top: 10.0, right: 40.0, bottom: 30.0 });
    assert!(open(THREE_PAGES).notes(0).is_empty());
}
