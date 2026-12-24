//! PDF access for the suite.
//!
//! The apps only see the types in this file. The library that parses and draws PDFs is used in
//! `hayro_engine`, `notes` and `outline` alone, so it can be replaced without touching the apps.

mod hayro_engine;
mod notes;
mod outline;
mod text;
mod text_string;

use std::sync::Arc;

use hayro_engine::HayroDocument;
pub use text::{Glyph, PageText};

/// A rectangle in page points (1/72 inch), with the origin at the top left of the displayed page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }

    pub fn height(self) -> f32 {
        self.bottom - self.top
    }
}

/// The displayed size of a page in points, with its rotation applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// An opaque page image: 4 bytes per pixel, RGBA, row by row.
pub struct PageImage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// An entry of the outline of a document, such as a chapter or a section.
#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    /// 0 for a chapter, 1 for a section in it, and so on.
    pub depth: usize,
    /// Where it starts. Missing if it leads nowhere in this document.
    pub place: Option<Place>,
}

/// A comment on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// The icon or the part of the page that it is on.
    pub rect: Rect,
    /// Empty if the file doesn't tell.
    pub author: String,
    pub text: String,
    /// Whether there is nothing on the page to show where it is, so that the app has to.
    pub invisible: bool,
}

/// A height on a page, in points from its top.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Place {
    pub page: usize,
    pub top: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// The document is encrypted, and the password is missing or wrong.
    Password,
    /// The document uses a kind of encryption that is not supported.
    UnsupportedEncryption,
    /// The file is not a PDF, or it is too damaged to read.
    Invalid,
}

/// An open document. Page indices start at 0 and must be below `page_sizes().len()`.
pub trait Document {
    fn page_sizes(&self) -> Vec<PageSize>;

    /// Draws a page at `scale` pixels per point, or smaller where a side would pass `max_side`.
    fn render(&self, page: usize, scale: f32, max_side: usize) -> PageImage;

    fn text(&self, page: usize) -> PageText;

    fn notes(&self, page: usize) -> Vec<Note>;

    /// The entries of the outline in reading order: each one comes before those inside it.
    fn outline(&self) -> Vec<OutlineItem>;
}

/// Opens a document from the bytes of a PDF file.
pub fn open(data: impl Into<Arc<Vec<u8>>>, password: &str) -> Result<Box<dyn Document>, OpenError> {
    Ok(Box::new(HayroDocument::open(data.into(), password)?))
}
