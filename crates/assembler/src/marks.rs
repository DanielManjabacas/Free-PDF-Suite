//! What the user puts on top of a page: text, notes, images and drawings.

use std::borrow::Cow;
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
    /// Colors what is below, as a marker pen.
    Highlight {
        areas: Arc<Vec<Area>>,
        /// How white paper looks below it.
        color: Color,
    },
}

/// The left, top, right and bottom sides of something, in points.
pub type Area = [f32; 4];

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
    /// Highlights some areas of a page, or nothing if there are none.
    pub fn highlight(mut areas: Vec<Area>, color: Color) -> Option<Self> {
        areas.retain(|[left, top, right, bottom]| left < right && top < bottom);
        let near = |side: usize| areas.iter().map(|area| area[side]).reduce(f32::min);
        let (x, y) = (near(0)?, near(1)?);
        for [left, top, right, bottom] in &mut areas {
            (*left, *right) = (*left - x, *right - x);
            (*top, *bottom) = (*top - y, *bottom - y);
        }
        let content = Content::Highlight { areas: Arc::new(areas), color };
        Some(Self { x, y, quarter_turns: 0, content })
    }

    /// The width and height of the content before it is turned.
    pub fn content_size(&self) -> (f32, f32) {
        self.content.size()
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

impl Content {
    /// The width and height.
    pub fn size(&self) -> (f32, f32) {
        match self {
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
            Content::Highlight { areas, .. } => {
                let far = |side: usize| areas.iter().map(|area| area[side]).fold(0.0, f32::max);
                (far(2), far(3))
            }
        }
    }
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

    /// The width, height and pixels, made smaller if a side is longer than this.
    pub fn preview(&self, max_side: u32) -> (u32, u32, Cow<'_, [u8]>) {
        let (width, height) = self.dimensions();
        let longer = width.max(height);
        if longer <= max_side {
            return (width, height, self.rgba().into());
        }
        let side = |side: u32| {
            let side = u64::from(side) * u64::from(max_side) / u64::from(longer);
            (side as u32).max(1)
        };
        let (width, height) = (side(width), side(height));
        let small = image::imageops::thumbnail(&self.pixels, width, height);
        (width, height, small.into_raw().into())
    }

    /// Makes white paper transparent, for signatures that come from a photo or a scanner.
    pub fn without_paper(&self) -> Self {
        // From the first brightness down, a pixel is ink. From the second one up, it is paper.
        const INK: f32 = 110.0;
        const PAPER: f32 = 200.0;

        let mut pixels = self.pixels.clone();
        for pixel in pixels.pixels_mut() {
            let [red, green, blue, opacity] = pixel.0.map(f32::from);
            // Colored ink is dark in one of these at least.
            let brightness = red.min(green).min(blue);
            let ink = ((PAPER - brightness) / (PAPER - INK)).clamp(0.0, 1.0);
            pixel.0[3] = (opacity * ink) as u8;
        }
        let mut file = std::io::Cursor::new(Vec::new());
        pixels.write_to(&mut file, ImageFormat::Png).expect("PNG can have any pixels");
        Self { file: file.into_inner(), pixels }
    }

    /// Red, green, blue and opacity of each pixel, by rows.
    pub fn rgba(&self) -> &[u8] {
        &self.pixels
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        // Most of the time they are the same one, and files can be big.
        std::ptr::eq(self, other) || self.file == other.file
    }
}

impl Debug for Picture {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "Picture {:?}", self.dimensions())
    }
}
