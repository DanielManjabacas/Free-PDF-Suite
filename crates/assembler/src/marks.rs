//! What the user puts on top of a page: text, notes, images and drawings.

use std::fmt::{self, Debug, Formatter};
use std::sync::{Arc, LazyLock};

use image::{ImageFormat, ImageReader, RgbaImage};
use ttf_parser::Face;

/// The font of the text. Apps should show the text with it too.
pub const FONT: &[u8] = include_bytes!("../fonts/LiberationSans-Regular.ttf");
/// The distance between lines, for each point of the size of the text.
pub const LINE_HEIGHT: f32 = 1.15;
/// The side of the icon of a note.
pub const NOTE_SIDE: f32 = 20.0;

pub(crate) static FACE: LazyLock<Face> =
    LazyLock::new(|| Face::parse(FONT, 0).expect("the font comes with the app"));

/// Something on top of a page.
///
/// Places and sizes are in points. They start at the top left corner of the page as it looks
/// before the quarter turns of its `PageChoice`.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// The top left corner.
    pub x: f32,
    pub y: f32,
    /// How the content is turned on the page, clockwise.
    pub quarter_turns: u8,
    pub content: Content,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Text {
        text: String,
        /// The size of the font.
        size: f32,
        color: Color,
    },
    /// A text that is behind an icon.
    Note(String),
    Image {
        picture: Arc<Picture>,
        width: f32,
    },
    Drawing {
        ink: Arc<Ink>,
        width: f32,
        color: Color,
    },
}

/// Red, green and blue.
pub type Color = [u8; 3];

/// Lines drawn by hand. All measures are parts of the width of the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Ink {
    pub height: f32,
    /// How thick the lines are.
    pub thickness: f32,
    pub strokes: Vec<Vec<[f32; 2]>>,
}

/// A PNG or JPEG image.
pub struct Picture {
    file: Vec<u8>,
    pixels: RgbaImage,
}

impl Mark {
    /// The width and height of the content before it is turned.
    pub fn content_size(&self) -> (f32, f32) {
        match &self.content {
            Content::Text { text, size, .. } => {
                let width =
                    text.split('\n').map(|line| line_width(line, *size)).fold(0.0, f32::max);
                (width, text.split('\n').count() as f32 * LINE_HEIGHT * size)
            }
            Content::Note(_) => (NOTE_SIDE, NOTE_SIDE),
            Content::Image { picture, width } => {
                let (across, down) = picture.pixels.dimensions();
                (*width, width * down as f32 / across as f32)
            }
            Content::Drawing { ink, width, .. } => (*width, width * ink.height),
        }
    }

    /// The width and height on the page.
    pub fn size(&self) -> (f32, f32) {
        let (width, height) = self.content_size();
        if self.quarter_turns % 2 == 1 { (height, width) } else { (width, height) }
    }

    /// Where a point of the content is on the page.
    pub fn to_page(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let (width, height) = self.content_size();
        let [x, y] = match self.quarter_turns % 4 {
            0 => [x, y],
            1 => [height - y, x],
            2 => [width - x, height - y],
            _ => [y, width - x],
        };
        [self.x + x, self.y + y]
    }
}

/// How wide a line of text is.
pub fn line_width(line: &str, size: f32) -> f32 {
    let units: f32 = line.chars().map(|letter| advance(glyph(letter))).sum();
    units * size
}

/// The glyph of a letter, or the one for missing letters.
pub(crate) fn glyph(letter: char) -> u16 {
    FACE.glyph_index(letter).map_or(0, |glyph| glyph.0)
}

/// How wide a glyph is, for each point of the size of the text.
pub(crate) fn advance(glyph: u16) -> f32 {
    let advance = FACE.glyph_hor_advance(ttf_parser::GlyphId(glyph)).unwrap_or(0);
    f32::from(advance) / f32::from(FACE.units_per_em())
}

impl Ink {
    /// Fits lines in a box around them. Returns it with its left and top sides and its width, or
    /// nothing if there are no lines.
    pub fn new(mut strokes: Vec<Vec<[f32; 2]>>, thickness: f32) -> Option<(Self, [f32; 2], f32)> {
        strokes.retain(|stroke| !stroke.is_empty());
        let points = || strokes.iter().flatten();
        points().next()?;
        let limits = |axis: usize| {
            let (start, end) = points()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), point| {
                    (a.min(point[axis]), b.max(point[axis]))
                });
            (start - thickness / 2.0, end + thickness / 2.0)
        };
        let ((left, right), (top, bottom)) = (limits(0), limits(1));
        let width = right - left;
        for [x, y] in strokes.iter_mut().flatten() {
            *x = (*x - left) / width;
            *y = (*y - top) / width;
        }
        let ink = Self { height: (bottom - top) / width, thickness: thickness / width, strokes };
        Some((ink, [left, top], width))
    }
}

impl Picture {
    /// Reads a PNG or JPEG file, or nothing if it is not one.
    pub fn read(file: Vec<u8>) -> Option<Self> {
        let reader = ImageReader::new(std::io::Cursor::new(&file)).with_guessed_format().ok()?;
        if !matches!(reader.format()?, ImageFormat::Png | ImageFormat::Jpeg) {
            return None;
        }
        let pixels = reader.decode().ok()?.into_rgba8();
        (pixels.width() > 0 && pixels.height() > 0).then_some(Self { file, pixels })
    }

    /// The file as it was.
    pub fn file(&self) -> &[u8] {
        &self.file
    }

    /// The width and height in pixels.
    pub fn dimensions(&self) -> (u32, u32) {
        self.pixels.dimensions()
    }

    /// Red, green, blue and opacity of each pixel, by rows.
    pub fn rgba(&self) -> &[u8] {
        &self.pixels
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.file == other.file
    }
}

impl Debug for Picture {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "Picture {:?}", self.dimensions())
    }
}
