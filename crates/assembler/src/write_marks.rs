//! Writes marks in a new PDF.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::sync::Arc;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use subsetter::GlyphRemapper;

use crate::PageChoice;
use crate::marks::{Area, Color, Content, FACE, FONT, LINE_HEIGHT, Mark, NOTE_SIDE, Picture};
use crate::marks::{advance, glyph};

/// A4, which is what readers take if a page does not say its size.
const DEFAULT_BOX: [f32; 4] = [0.0, 0.0, 595.0, 842.0];

/// Things that all pages share.
pub struct MarkWriter {
    font: ObjectId,
    glyphs: GlyphRemapper,
    /// The letter of each glyph of the new font.
    letters: BTreeMap<u16, char>,
    images: HashMap<*const Picture, ObjectId>,
}

impl MarkWriter {
    pub fn new(output: &mut Document) -> Self {
        Self {
            font: output.new_object_id(),
            glyphs: GlyphRemapper::new(),
            letters: BTreeMap::new(),
            images: HashMap::new(),
        }
    }

    /// Puts the marks and the watermark on a page. `rotation` is the one that it had in its source.
    pub fn add(
        &mut self,
        page: &mut Dictionary,
        rotation: i64,
        choice: &PageChoice,
        output: &mut Document,
    ) {
        let to_page = page_matrix(page, rotation, output);
        let mut content = format!("q {} cm\n", numbers(&to_page));
        let mut images = Dictionary::new();
        let mut states = Dictionary::new();
        let mut annotations = Vec::new();
        if let Some(watermark) = &choice.watermark {
            let [left, bottom, right, top] = page_box(page, output);
            let mut size = [right - left, top - bottom];
            if rotation.rem_euclid(180) == 90 {
                size.reverse();
            }
            let middle = size.map(|side| side / 2.0);
            if choice.quarter_turns % 2 == 1 {
                size.reverse();
            }
            let stamp = watermark.content(size);
            let turned = watermark.angle + 90.0 * f32::from(choice.quarter_turns);
            let (sine, cosine) = (-turned).to_radians().sin_cos();
            let matrix = [cosine, sine, -sine, cosine, middle[0], middle[1]];
            let (width, height) = stamp.size();
            let corner = [1.0, 0.0, 0.0, 1.0, -width / 2.0, -height / 2.0];
            let _ = writeln!(content, "q /S gs {} cm {} cm", numbers(&matrix), numbers(&corner));
            self.write(&stamp, &mut content, &mut images, output);
            content.push_str("Q\n");
            let opacity = Object::from(watermark.opacity);
            states.set("S", dictionary! { "ca" => opacity.clone(), "CA" => opacity });
        }
        for mark in choice.marks.iter() {
            // Other apps can change these too.
            match &mark.content {
                Content::Note(text) => {
                    annotations.push(add_note(mark, text, &to_page, output));
                    continue;
                }
                Content::Highlight { areas, color } => {
                    annotations.push(add_highlight(mark, areas, *color, &to_page, output));
                    continue;
                }
                _ => {}
            }
            let [x, y] = mark.to_page([0.0, 0.0]);
            let [a, b] = mark.to_page([1.0, 0.0]);
            let [c, d] = mark.to_page([0.0, 1.0]);
            let matrix = [a - x, b - y, c - x, d - y, x, y];
            let _ = writeln!(content, "q {} cm", numbers(&matrix));
            self.write(&mark.content, &mut content, &mut images, output);
            content.push_str("Q\n");
        }
        content.push_str("Q\n");

        if choice.watermark.is_some() || annotations.len() < choice.marks.len() {
            let bounds = page_box(page, output);
            let form = output.add_object(Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Form",
                    "BBox" => bounds.map(Object::from).to_vec(),
                    "Resources" => dictionary! {
                        "Font" => dictionary! { "F" => self.font },
                        "XObject" => images,
                        "ExtGState" => states,
                    },
                },
                content.into_bytes(),
            ));
            draw_on_top(page, form, output);
        }
        if !annotations.is_empty() {
            let mut all = resolved(page, b"Annots", output)
                .and_then(|annotations| annotations.as_array().ok().cloned())
                .unwrap_or_default();
            all.extend(annotations.into_iter().map(Object::Reference));
            page.set("Annots", all);
        }
    }

    /// Writes something, with its top left corner at 0, 0 and y going down.
    fn write(
        &mut self,
        what: &Content,
        content: &mut String,
        images: &mut Dictionary,
        output: &mut Document,
    ) {
        let (width, height) = what.size();
        match what {
            Content::Text { text, size, color } => {
                let ascent = f32::from(FACE.ascender()) / f32::from(FACE.units_per_em());
                let _ = writeln!(content, "BT /F {} Tf {} rg", number(*size), color_of(*color));
                for (index, line) in text.split('\n').enumerate() {
                    let baseline = (index as f32 * LINE_HEIGHT + ascent) * size;
                    let glyphs = self.glyphs(line);
                    let _ = writeln!(content, "1 0 0 -1 0 {} Tm <{glyphs}> Tj", number(baseline));
                }
                content.push_str("ET\n");
            }
            Content::Image { picture, .. } => {
                let id = *self
                    .images
                    .entry(Arc::as_ptr(picture))
                    .or_insert_with(|| add_image(picture, output));
                let name = format!("I{}", id.0);
                let matrix = [width, 0.0, 0.0, -height, 0.0, height];
                let _ = writeln!(content, "{} cm /{name} Do", numbers(&matrix));
                images.set(name, id);
            }
            Content::Drawing { ink, color, .. } => {
                let thickness = number(ink.thickness * width);
                let _ = writeln!(content, "1 J 1 j {thickness} w {} RG", color_of(*color));
                for stroke in &ink.strokes {
                    let points = stroke.iter().map(|point| numbers(&point.map(|it| it * width)));
                    for (index, point) in points.enumerate() {
                        let _ = write!(content, "{point} {} ", if index == 0 { "m" } else { "l" });
                    }
                    // A line without length is a dot, because the ends are round.
                    if let [[x, y]] = stroke[..] {
                        let _ = write!(content, "{} l ", numbers(&[x * width, y * width]));
                    }
                    content.push_str("S\n");
                }
            }
            Content::Note(_) | Content::Highlight { .. } => {}
        }
    }

    /// The font of the glyphs below.
    pub fn font(&self) -> ObjectId {
        self.font
    }

    /// The codes of some letters in the font, which will have them.
    pub fn glyphs(&mut self, text: &str) -> String {
        text.chars().fold(String::new(), |mut codes, letter| {
            let new = self.glyphs.remap(glyph(letter));
            self.letters.entry(new).or_insert(letter);
            let _ = write!(codes, "{new:04X}");
            codes
        })
    }

    /// Writes the font with the letters that were used. Call it after the last page.
    pub fn finish(self, output: &mut Document) {
        if self.letters.is_empty() {
            return;
        }
        // The whole font works too, but it is much bigger.
        let data = subsetter::subset(FONT, 0, &self.glyphs).expect("the font comes with the app");
        let length = data.len() as i64;
        let file = output.add_object(compressed(dictionary! { "Length1" => length }, data));
        let units = |value: i16| i64::from(value) * 1000 / i64::from(FACE.units_per_em());
        let bounds = FACE.global_bounding_box();
        let name = "FREPDF+LiberationSans";
        let descriptor = output.add_object(dictionary! {
            "Type" => "FontDescriptor",
            "FontName" => name,
            "Flags" => 4,
            "FontBBox" => [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max]
                .map(|side| Object::Integer(units(side)))
                .to_vec(),
            "ItalicAngle" => 0,
            "Ascent" => units(FACE.ascender()),
            "Descent" => units(FACE.descender()),
            "CapHeight" => units(FACE.capital_height().unwrap_or(FACE.ascender())),
            "StemV" => 80,
            "FontFile2" => file,
        });
        let widths = self.glyphs.remapped_gids().map(|old| Object::from(advance(old) * 1000.0));
        let descendant = output.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "CIDFontType2",
            "BaseFont" => name,
            "CIDSystemInfo" => dictionary! {
                "Registry" => Object::string_literal("Adobe"),
                "Ordering" => Object::string_literal("Identity"),
                "Supplement" => 0,
            },
            "FontDescriptor" => descriptor,
            "CIDToGIDMap" => "Identity",
            "W" => vec![Object::Integer(0), widths.collect::<Vec<_>>().into()],
        });
        let letters = output.add_object(compressed(Dictionary::new(), self.letter_map()));
        let font = dictionary! {
            "Type" => "Font",
            "Subtype" => "Type0",
            "BaseFont" => name,
            "Encoding" => "Identity-H",
            "DescendantFonts" => vec![descendant.into()],
            "ToUnicode" => letters,
        };
        output.objects.insert(self.font, font.into());
    }

    /// Says which letter each glyph is, so that the text can be found and copied.
    fn letter_map(&self) -> Vec<u8> {
        let mut map = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
            /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
            /CMapName /Adobe-Identity-UCS def /CMapType 2 def\n\
            1 begincodespacerange <0000> <FFFF> endcodespacerange\n"
            .to_owned();
        let letters: Vec<_> = self.letters.iter().collect();
        for letters in letters.chunks(100) {
            let _ = writeln!(map, "{} beginbfchar", letters.len());
            for (glyph, letter) in letters {
                let _ = writeln!(map, "<{glyph:04X}> <{}>", utf16(&letter.to_string()));
            }
            map.push_str("endbfchar\n");
        }
        map.push_str("endcmap CMapName currentdict /CMap defineresource pop end end\n");
        map.into_bytes()
    }
}

/// Draws a form after everything else on the page.
fn draw_on_top(page: &mut Dictionary, form: ObjectId, output: &mut Document) {
    let dictionary = |object: Option<Object>| {
        object.and_then(|object| object.as_dict().ok().cloned()).unwrap_or_default()
    };
    let mut resources = dictionary(resolved(page, b"Resources", output));
    let mut forms = dictionary(resolved(&resources, b"XObject", output));
    let name = (1..)
        .map(|number| format!("Marks{number}"))
        .find(|name| !forms.has(name.as_bytes()))
        .expect("numbers don't end");
    forms.set(name.clone(), form);
    resources.set("XObject", forms);
    page.set("Resources", resources);

    // The page can leave its own state behind, so it goes between a `q` and a `Q`.
    let before = output.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let after = format!("\nQ q /{name} Do Q\n");
    let after = output.add_object(Stream::new(Dictionary::new(), after.into_bytes()));
    let mut contents = vec![before.into()];
    match resolved(page, b"Contents", output) {
        Some(Object::Array(streams)) => contents.extend(streams),
        Some(Object::Stream(_)) => contents.extend(page.get(b"Contents").ok().cloned()),
        _ => {}
    }
    contents.push(after.into());
    page.set("Contents", contents);
}

fn add_note(mark: &Mark, text: &str, to_page: &[f32; 6], output: &mut Document) -> ObjectId {
    // A sheet of paper with lines, for a box of this side.
    const ICON: &str = "1 0.85 0.3 rg 0.35 0.25 0 RG 1 w 1 1 18 18 re B\n\
        5 14 m 15 14 l 5 10 m 15 10 l 5 6 m 11 6 l S\n";

    let start = transform(to_page, [mark.x, mark.y]);
    let end = transform(to_page, [mark.x + NOTE_SIDE, mark.y + NOTE_SIDE]);
    let rect =
        [start[0].min(end[0]), start[1].min(end[1]), start[0].max(end[0]), start[1].max(end[1])];
    let side = Object::from(NOTE_SIDE);
    // Turns the icon so that it is upright on the screen.
    let [a, b, c, d, ..] = *to_page;
    let [right, down] = match mark.quarter_turns % 4 {
        0 => [[a, b], [c, d]],
        1 => [[c, d], [-a, -b]],
        2 => [[-a, -b], [-c, -d]],
        _ => [[-c, -d], [a, b]],
    };
    let matrix = [right[0], right[1], -down[0], -down[1], 0.0, 0.0];
    let icon = output.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), side.clone(), side],
            "Matrix" => matrix.map(Object::from).to_vec(),
        },
        ICON.as_bytes().to_vec(),
    ));
    let mut bytes = vec![0xFE, 0xFF];
    bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    output.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => rect.map(Object::from).to_vec(),
        "Contents" => Object::String(bytes, StringFormat::Hexadecimal),
        "Name" => "Note",
        "C" => vec![Object::Real(1.0), Object::Real(0.85), Object::Real(0.3)],
        // Print it.
        "F" => 4,
        "AP" => dictionary! { "N" => icon },
    })
}

fn add_highlight(
    mark: &Mark,
    areas: &[Area],
    color: Color,
    to_page: &[f32; 6],
    output: &mut Document,
) -> ObjectId {
    let mut corners = Vec::new();
    let mut commands = format!("/M gs {} rg\n", color_of(color));
    let mut rect = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for &[left, top, right, bottom] in areas {
        let area = [[left, top], [right, top], [left, bottom], [right, bottom]]
            .map(|corner| transform(to_page, mark.to_page(corner)));
        for [x, y] in area {
            rect = [rect[0].min(x), rect[1].min(y), rect[2].max(x), rect[3].max(y)];
        }
        let [start, .., end] = area;
        let sides = [start[0], start[1], end[0] - start[0], end[1] - start[1]];
        let _ = writeln!(commands, "{} re", numbers(&sides));
        corners.extend(area.into_iter().flatten().map(Object::from));
    }
    // All at once, so that areas that meet don't get darker.
    commands.push_str("f\n");
    let rect = rect.map(Object::from).to_vec();
    let look = output.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => rect.clone(),
            "Resources" => dictionary! {
                "ExtGState" => dictionary! { "M" => dictionary! { "BM" => "Multiply" } },
            },
        },
        commands.into_bytes(),
    ));
    let color = color.map(|part| Object::from(f32::from(part) / 255.0));
    output.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Highlight",
        "Rect" => rect,
        "QuadPoints" => corners,
        "C" => color.to_vec(),
        // Print it.
        "F" => 4,
        "AP" => dictionary! { "N" => look },
    })
}

fn add_image(picture: &Picture, output: &mut Document) -> ObjectId {
    let (width, height) = picture.dimensions();
    let base = |space: &str| {
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => i64::from(width),
            "Height" => i64::from(height),
            "ColorSpace" => space,
            "BitsPerComponent" => 8,
        }
    };
    let (pixels, _) = picture.rgba().as_chunks::<4>();
    let mut image = base("DeviceRGB");
    if pixels.iter().any(|pixel| pixel[3] < 255) {
        let opacity = pixels.iter().map(|pixel| pixel[3]).collect();
        image.set("SMask", output.add_object(compressed(base("DeviceGray"), opacity)));
    }
    let colors = pixels.iter().flat_map(|&[red, green, blue, _]| [red, green, blue]).collect();
    output.add_object(compressed(image, colors))
}

fn compressed(dictionary: Dictionary, data: Vec<u8>) -> Stream {
    let mut stream = Stream::new(dictionary, data);
    // Without compression it is only bigger.
    let _ = stream.compress();
    stream
}

/// The part of the page that is shown, as left, bottom, right and top.
fn page_box(page: &Dictionary, output: &Document) -> [f32; 4] {
    let read = |key| {
        let sides = resolved(page, key, output)?;
        let mut sides = sides.as_array().ok()?.iter().map(|side| {
            let (_, side) = output.dereference(side).ok()?;
            side.as_float().ok()
        });
        let [x0, y0, x1, y1] = std::array::from_fn(|_| sides.next().flatten());
        let (x0, y0, x1, y1) = (x0?, y0?, x1?, y1?);
        Some([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
    };
    let media = read(b"MediaBox").unwrap_or(DEFAULT_BOX);
    let crop = read(b"CropBox").unwrap_or(media);
    let [left, bottom] = [0, 1].map(|side: usize| media[side].max(crop[side]));
    let [right, top] = [2, 3].map(|side: usize| media[side].min(crop[side]));
    if left < right && bottom < top { [left, bottom, right, top] } else { DEFAULT_BOX }
}

/// Takes points of the page as it looks, from its top left corner down, to those of the PDF.
pub(crate) fn page_matrix(page: &Dictionary, rotation: i64, output: &Document) -> [f32; 6] {
    let [left, bottom, right, top] = page_box(page, output);
    match rotation.rem_euclid(360) {
        90 => [0.0, 1.0, 1.0, 0.0, left, bottom],
        180 => [-1.0, 0.0, 0.0, 1.0, right, bottom],
        270 => [0.0, -1.0, -1.0, 0.0, right, top],
        _ => [1.0, 0.0, 0.0, -1.0, left, top],
    }
}

fn transform([a, b, c, d, e, f]: &[f32; 6], [x, y]: [f32; 2]) -> [f32; 2] {
    [a * x + c * y + e, b * x + d * y + f]
}

/// The way back of `transform`.
pub(crate) fn to_view([a, b, c, d, e, f]: &[f32; 6], [x, y]: [f32; 2]) -> [f32; 2] {
    // These matrices only turn and move, so this is enough.
    let (x, y) = (x - e, y - f);
    [a * x + b * y, c * x + d * y]
}

/// A value of a dictionary, also if it is somewhere else in the file.
fn resolved(dictionary: &Dictionary, key: &[u8], output: &Document) -> Option<Object> {
    dictionary.get_deref(key, output).ok().cloned()
}

fn color_of(color: Color) -> String {
    numbers(&color.map(|part| f32::from(part) / 255.0))
}

pub(crate) fn numbers(values: &[f32]) -> String {
    values.iter().map(|&value| number(value)).collect::<Vec<_>>().join(" ")
}

/// PDFs don't have exponents. Four decimals are far smaller than a dot of a printer.
pub(crate) fn number(value: f32) -> String {
    format!("{value:.4}")
}

fn utf16(text: &str) -> String {
    text.encode_utf16().fold(String::new(), |mut hex, unit| {
        let _ = write!(hex, "{unit:04X}");
        hex
    })
}
