use std::ops::Range;

use egui::{Pos2, Rect, Vec2, pos2, vec2};
use engine::PageSize;

/// The space around and between pages.
pub const MARGIN: f32 = 16.0;

/// Where each page goes in one long, centered column.
pub struct Layout {
    pages: Vec<Rect>,
    size: Vec2,
}

impl Layout {
    /// `scale` is in screen points per page point.
    pub fn new(sizes: &[PageSize], scale: f32, min_width: f32) -> Self {
        let widest = sizes.iter().map(|size| size.width).fold(0.0, f32::max);
        let width = (widest * scale + 2.0 * MARGIN).max(min_width);
        let mut top = MARGIN;
        let pages = sizes
            .iter()
            .map(|page| {
                let size = vec2(page.width, page.height) * scale;
                let rect = Rect::from_min_size(pos2((width - size.x) / 2.0, top), size);
                top = rect.bottom() + MARGIN;
                rect
            })
            .collect();
        Self { pages, size: vec2(width, top) }
    }

    pub fn size(&self) -> Vec2 {
        self.size
    }

    pub fn page(&self, index: usize) -> Rect {
        self.pages[index]
    }

    /// The pages that overlap a vertical range.
    pub fn visible(&self, top: f32, bottom: f32) -> Range<usize> {
        let start = self.pages.partition_point(|page| page.bottom() < top);
        let end = self.pages.partition_point(|page| page.top() <= bottom);
        start..end.max(start)
    }

    /// Describes a point relative to the nearest page, so that it can be found at another scale.
    pub fn anchor(&self, point: Pos2) -> Anchor {
        let page = self.page_at(point.y);
        let rect = self.pages[page];
        Anchor { page, offset: (point - rect.min) / rect.size() }
    }

    pub fn locate(&self, anchor: Anchor) -> Pos2 {
        let rect = self.pages[anchor.page];
        rect.min + anchor.offset * rect.size()
    }

    /// The page at a height, or the next one if that height is between two pages.
    pub fn page_at(&self, y: f32) -> usize {
        self.pages.partition_point(|page| page.bottom() < y).min(self.pages.len() - 1)
    }
}

#[derive(Clone, Copy)]
pub struct Anchor {
    pub page: usize,
    /// The position in the page, where 0 is its top left corner and 1 its bottom right one.
    offset: Vec2,
}

impl Anchor {
    /// How far down the page it is, from 0 to 1. It can be out of that range between two pages.
    pub fn height(&self) -> f32 {
        self.offset.y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes() -> Vec<PageSize> {
        [(100.0, 200.0), (300.0, 100.0), (100.0, 200.0)]
            .map(|(width, height)| PageSize { width, height })
            .to_vec()
    }

    #[test]
    fn centers_pages_in_a_column() {
        let layout = Layout::new(&sizes(), 1.0, 500.0);
        assert_eq!(layout.page(0), Rect::from_min_size(pos2(200.0, 16.0), vec2(100.0, 200.0)));
        assert_eq!(layout.page(1), Rect::from_min_size(pos2(100.0, 232.0), vec2(300.0, 100.0)));
        assert_eq!(layout.size(), vec2(500.0, 564.0));
    }

    #[test]
    fn finds_visible_pages() {
        let layout = Layout::new(&sizes(), 1.0, 0.0);
        assert_eq!(layout.visible(0.0, 100.0), 0..1);
        assert_eq!(layout.visible(100.0, 340.0), 0..2);
        assert_eq!(layout.visible(340.0, 900.0), 2..3);
        assert_eq!(layout.visible(218.0, 228.0), 1..1);
    }

    #[test]
    fn anchors_survive_a_change_of_scale() {
        let before = Layout::new(&sizes(), 1.0, 0.0);
        let after = Layout::new(&sizes(), 2.0, 0.0);
        let anchor = before.anchor(before.page(1).center());
        assert_eq!(anchor.page, 1);
        assert_eq!(after.locate(anchor), after.page(1).center());
    }
}
