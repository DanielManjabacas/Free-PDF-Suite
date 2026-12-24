//! Reads the notes of a page: the comments that people leave on it.

use hayro::hayro_interpret::TransformExt;
use hayro::hayro_syntax::object::{Array, Dict, Name, Rect as PdfRect, String as PdfString};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::Rect as KurboRect;

use crate::text_string::decode;
use crate::{Note, Rect};

/// Damaged files can have endless lists.
const MAX_NOTES: usize = 5_000;

/// What can have a comment. The others are parts of the document, such as links and forms.
const KINDS: [&[u8]; 13] = [
    b"Text",
    b"Highlight",
    b"Underline",
    b"Squiggly",
    b"StrikeOut",
    b"Line",
    b"Square",
    b"Circle",
    b"Polygon",
    b"PolyLine",
    b"Ink",
    b"Stamp",
    b"Caret",
];

const HIDDEN: u32 = 1 << 1;
const NOT_ON_SCREEN: u32 = 1 << 5;

pub fn read(page: &Page<'_>) -> Vec<Note> {
    let Some(annotations) = page.raw().get::<Array<'_>>("Annots") else {
        return Vec::new();
    };
    let to_page = page.initial_transform(true).to_kurbo();
    let read = |annotation: Dict<'_>| {
        let kind = annotation.get::<Name<'_>>("Subtype")?;
        let flags = annotation.get::<u32>("F").unwrap_or(0);
        if !KINDS.contains(&kind.as_ref()) || flags & (HIDDEN | NOT_ON_SCREEN) != 0 {
            return None;
        }
        let string = |key: &str| {
            let string = annotation.get::<PdfString<'_>>(key);
            lines(&string.map(|string| decode(string.as_bytes())).unwrap_or_default())
        };
        let text = string("Contents");
        if text.is_empty() {
            return None;
        }
        let rect = annotation.get::<PdfRect>("Rect")?;
        let corners = KurboRect::new(rect.x0, rect.y0, rect.x1, rect.y1).abs();
        let place = to_page.transform_rect_bbox(corners);
        let rect = Rect {
            left: place.x0 as f32,
            top: place.y0 as f32,
            right: place.x1 as f32,
            bottom: place.y1 as f32,
        };
        let invisible = kind.as_ref() == b"Text" && annotation.get::<Dict<'_>>("AP").is_none();
        Some(Note { rect, author: string("T"), text, invisible })
    };
    annotations.filter_iter::<Dict<'_>>().filter_map(read).take(MAX_NOTES).collect()
}

/// Files end their lines in several ways. Other control characters can't be shown.
fn lines(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.replace(|char: char| char.is_control() && char != '\n', " ").trim().to_owned()
}
