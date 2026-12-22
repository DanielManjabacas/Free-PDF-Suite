//! Reads the outline of a PDF: its chapters, and where each of them starts.

use std::collections::{HashMap, HashSet};

use hayro::hayro_interpret::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{
    Array, Dict, Name, Number, Object, ObjectIdentifier, String as PdfString,
};
use hayro::kurbo::Point;

use crate::{OutlineItem, Place};

/// Damaged files can have endless outlines.
const MAX_ITEMS: usize = 20_000;

pub fn read(pdf: &Pdf) -> Vec<OutlineItem> {
    let Some(catalog) = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id()) else {
        return Vec::new();
    };
    let Some(outlines) = catalog.get::<Dict<'_>>("Outlines") else {
        return Vec::new();
    };
    let places = Places::new(pdf, &catalog);

    let mut items = Vec::new();
    let mut seen = HashSet::new();
    // The entries still to visit. Children go on top of the next sibling, so they come first.
    let mut waiting = Vec::from_iter(outlines.get::<Dict<'_>>("First").map(|first| (first, 0)));
    while let Some((entry, depth)) = waiting.pop() {
        if items.len() == MAX_ITEMS || entry.obj_id().is_some_and(|id| !seen.insert(id)) {
            continue;
        }
        let title = entry.get::<PdfString<'_>>("Title").map(|title| decode(title.as_bytes()));
        items.push(OutlineItem {
            title: title.unwrap_or_default(),
            depth,
            place: places.of_entry(&entry),
        });
        waiting.extend(entry.get::<Dict<'_>>("Next").map(|next| (next, depth)));
        waiting.extend(entry.get::<Dict<'_>>("First").map(|first| (first, depth + 1)));
    }
    items
}

/// Turns the destinations of a PDF into places on its pages.
struct Places<'a> {
    pdf: &'a Pdf,
    pages: HashMap<ObjectIdentifier, usize>,
    named: HashMap<Vec<u8>, Object<'a>>,
}

impl<'a> Places<'a> {
    fn new(pdf: &'a Pdf, catalog: &Dict<'a>) -> Self {
        let ids = pdf.pages().iter().enumerate();
        let pages = ids.filter_map(|(index, page)| Some((page.raw().obj_id()?, index))).collect();
        let mut named = HashMap::new();
        // Old files keep names in a dictionary, and newer ones in a tree.
        if let Some(names) = catalog.get::<Dict<'_>>("Dests") {
            for key in names.keys() {
                if let Some(value) = names.get::<Object<'_>>(&*key) {
                    named.insert(key.as_ref().to_vec(), value);
                }
            }
        }
        let tree = catalog.get::<Dict<'_>>("Names").and_then(|names| names.get("Dests"));
        let mut waiting: Vec<Dict<'_>> = Vec::from_iter(tree);
        let mut seen = HashSet::new();
        while let Some(node) = waiting.pop() {
            if node.obj_id().is_some_and(|id| !seen.insert(id)) {
                continue;
            }
            if let Some(names) = node.get::<Array<'_>>("Names") {
                let mut names = names.iter::<Object<'_>>();
                while let (Some(name), Some(value)) = (names.next(), names.next()) {
                    if let Some(name) = name.into_string() {
                        named.insert(name.as_bytes().to_vec(), value);
                    }
                }
            }
            if let Some(kids) = node.get::<Array<'_>>("Kids") {
                waiting.extend(kids.filter_iter::<Dict<'_>>());
            }
        }
        Self { pdf, pages, named }
    }

    fn of_entry(&self, entry: &Dict<'a>) -> Option<Place> {
        let destination = entry.get::<Object<'_>>("Dest").or_else(|| {
            let action = entry.get::<Dict<'_>>("A")?;
            let kind = action.get::<Name<'_>>("S")?;
            (kind.as_ref() == b"GoTo").then(|| action.get::<Object<'_>>("D"))?
        })?;
        self.of_destination(destination)
    }

    fn of_destination(&self, destination: Object<'a>) -> Option<Place> {
        let destination = match destination {
            Object::String(name) => self.named.get(name.as_bytes())?.clone(),
            Object::Name(name) => self.named.get(name.as_ref())?.clone(),
            other => other,
        };
        let array = match destination {
            Object::Array(array) => array,
            Object::Dict(dictionary) => dictionary.get::<Array<'_>>("D")?,
            _ => return None,
        };

        let page = match array.raw_iter().next()?.as_obj_ref() {
            Some(reference) => *self.pages.get(&reference.into())?,
            None => {
                let number = array.iter::<Object<'_>>().next()?.into_number()?;
                usize::try_from(number.as_i64()).ok()?
            }
        };
        let page_data = self.pdf.pages().get(page)?;

        let parts: Vec<Object<'_>> = array.iter::<Object<'_>>().skip(1).collect();
        let kind = parts.first().cloned().and_then(Object::into_name);
        let number = |index: usize| {
            parts.get(index).cloned().and_then(Object::into_number).map(|it: Number| it.as_f64())
        };
        // Which of the numbers are the left and the top of the place, by kind of destination.
        let corner = match kind.as_ref().map(|kind| kind.as_ref()) {
            Some(b"XYZ") => number(2).map(|top| (number(1).unwrap_or(0.0), top)),
            Some(b"FitH" | b"FitBH") => number(1).map(|top| (0.0, top)),
            Some(b"FitR") => number(1).zip(number(4)),
            _ => None,
        };
        let top = corner.map_or(0.0, |(left, top)| {
            let transform = page_data.initial_transform(true).to_kurbo();
            (transform * Point::new(left, top)).y as f32
        });
        let (_, height) = page_data.render_dimensions();
        Some(Place { page, top: if top.is_finite() { top.clamp(0.0, height) } else { 0.0 } })
    }
}

/// Decodes a text string, which is UTF-16, UTF-8 or in an encoding of its own, close to Latin-1.
fn decode(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| read([pair[0], pair[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes.iter().map(|&byte| decode_byte(byte)).collect(),
    };
    text.split(|char: char| char.is_whitespace() || char.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The characters of PDFDocEncoding that differ from Latin-1.
fn decode_byte(byte: u8) -> char {
    const FROM_18: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const FROM_80: [char; 33] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚',
        '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž', '\u{fffd}', '€',
    ];
    match byte {
        0x18..=0x1f => FROM_18[usize::from(byte - 0x18)],
        0x80..=0xa0 => FROM_80[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn decodes_titles() {
        assert_eq!(decode(b"\xfe\xff\x00A\x00\xf1\x00o"), "Año");
        assert_eq!(decode(b"\xff\xfeA\x00\xf1\x00o\x00"), "Año");
        assert_eq!(decode(b"\xef\xbb\xbfA\xc3\xb1o"), "Año");
        assert_eq!(decode(b"A\xf1o \x84 \xa0"), "Año — €");
        assert_eq!(decode(b" two\r\nlines\x00"), "two lines");
    }
}
