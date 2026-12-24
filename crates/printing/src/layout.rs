//! Where pages go on the paper.

use engine::PageSize;

/// Printers often have more dots than this for each inch, but images with all of them would take
/// very long to print, and look the same.
const MAX_DOTS_PER_INCH: i32 = 400;

/// What the printer says about its paper, in dots.
#[derive(Clone, Copy, Debug)]
pub struct Paper {
    /// The whole sheet.
    pub size: [i32; 2],
    /// The part where the printer can put ink, and its distance to the left and the top of the
    /// sheet. Places on the paper start at its corner.
    pub printable: [i32; 2],
    pub offset: [i32; 2],
    /// Across and down.
    pub dots_per_inch: [i32; 2],
}

/// A page on the paper, in dots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// Whether the page lies on its side.
    pub turned: bool,
    /// How big it is, compared with its real size.
    pub zoom: f32,
}

impl Paper {
    /// Puts a page in the middle of the sheet at its real size, or smaller if it doesn't fit. Wide
    /// pages are turned on tall paper, and tall pages on wide paper.
    pub fn place(&self, page: PageSize) -> Placement {
        let turned = (page.width > page.height) != (self.size[0] > self.size[1])
            && page.width != page.height;
        let page = if turned { [page.height, page.width] } else { [page.width, page.height] };
        let dots = |axis: usize| page[axis] * self.dots_per_inch[axis] as f32 / 72.0;
        let zoom = |axis: usize| self.printable[axis] as f32 / dots(axis);
        let zoom = zoom(0).min(zoom(1)).min(1.0);
        let side = |axis: usize| {
            ((dots(axis) * zoom).round() as i32).clamp(1, self.printable[axis].max(1))
        };
        // The middle of the sheet can be out of the middle of the part with ink.
        let start = |axis: usize| {
            let middle = (self.size[axis] - side(axis)) / 2 - self.offset[axis];
            middle.clamp(0, (self.printable[axis] - side(axis)).max(0))
        };
        Placement { left: start(0), top: start(1), width: side(0), height: side(1), turned, zoom }
    }

    /// The pixels for each point of a page that is drawn for this place.
    pub fn image_scale(&self, place: Placement) -> f32 {
        let dots = self.dots_per_inch[0].max(self.dots_per_inch[1]).max(1);
        // Each pixel is then a whole number of dots, so all of them are as big.
        let dots_per_pixel = (dots + MAX_DOTS_PER_INCH - 1) / MAX_DOTS_PER_INCH;
        dots as f32 / dots_per_pixel as f32 / 72.0 * place.zoom
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sheet of A4 with margins of 100 dots, except at the bottom.
    const A4: Paper = Paper {
        size: [4960, 7016],
        printable: [4760, 6716],
        offset: [100, 100],
        dots_per_inch: [600, 600],
    };

    fn place(width: f32, height: f32) -> Placement {
        A4.place(PageSize { width, height })
    }

    #[test]
    fn keeps_the_real_size_in_the_middle() {
        let place = place(288.0, 360.0);
        assert_eq!((place.width, place.height, place.zoom), (2400, 3000, 1.0));
        assert_eq!(place.left + 100 + place.width / 2, 4960 / 2);
        assert_eq!(place.top + 100 + place.height / 2, 7016 / 2);
        assert_eq!(A4.image_scale(place), 300.0 / 72.0);
    }

    #[test]
    fn makes_pages_smaller_to_fit() {
        for (width, height) in [(595.0, 842.0), (2000.0, 3000.0), (595.0, 9000.0)] {
            let place = place(width, height);
            assert!(place.zoom < 1.0);
            assert!(place.left >= 0 && place.left + place.width <= A4.printable[0]);
            assert!(place.top >= 0 && place.top + place.height <= A4.printable[1]);
            let shape = place.width as f32 / place.height as f32;
            assert!((shape - width / height).abs() < 0.001);
        }
    }

    #[test]
    fn turns_wide_pages_on_tall_paper() {
        let place = place(842.0, 595.0);
        assert!(place.turned && place.height > place.width);
        let wide = Paper {
            size: [7016, 4960],
            printable: [6816, 4760],
            offset: [100, 100],
            dots_per_inch: [600, 600],
        };
        assert!(!wide.place(PageSize { width: 842.0, height: 595.0 }).turned);
        assert!(wide.place(PageSize { width: 595.0, height: 842.0 }).turned);
        assert!(!wide.place(PageSize { width: 500.0, height: 500.0 }).turned);
    }
}
