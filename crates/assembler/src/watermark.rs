//! A text or an image across a page, that lets see what is below.

use std::sync::Arc;

use crate::marks::{Color, Content, Picture, line_width};

/// Goes in the middle of the page, upright for those who read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Watermark {
    pub stamp: Stamp,
    /// How wide it is before it is turned, as a part of the width of the page.
    pub width: f32,
    /// In degrees, counterclockwise.
    pub angle: f32,
    /// From 0 to 1.
    pub opacity: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stamp {
    /// One line.
    Text {
        text: String,
        color: Color,
    },
    Image(Arc<Picture>),
}

impl Watermark {
    /// What to draw on a page with this width and height, once it is turned.
    pub fn content(&self, page: [f32; 2]) -> Content {
        let width = page[0] * self.width;
        match &self.stamp {
            Stamp::Text { text, color } => {
                // Short texts would be higher than the page.
                let size = (width / line_width(text, 1.0).max(0.01)).min(page[1] * self.width);
                Content::Text { text: text.clone(), size, color: *color }
            }
            Stamp::Image(picture) => {
                let (across, down) = picture.dimensions();
                let width = width.min(page[1] * self.width * across as f32 / down as f32);
                Content::Image { picture: picture.clone(), width }
            }
        }
    }
}
