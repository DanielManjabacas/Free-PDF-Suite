//! How pages look in the apps: always apart from the background, whatever their color.

use egui::{Color32, CornerRadius, Painter, Rect, Shadow, Stroke, StrokeKind, Visuals};

/// The color behind the pages. It is neither the color of the controls nor that of most pages.
pub fn page_background(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(92, 98, 108)
    } else {
        Color32::from_rgb(168, 175, 186)
    }
}

/// The color of text that is directly on the background of the pages.
pub fn page_caption(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode { Color32::WHITE } else { Color32::BLACK }
}

/// Draws a white page with a shadow. Its content goes on top of this.
pub fn paint_page(painter: &Painter, page: Rect) {
    let shadow =
        Shadow { offset: [0, 3], blur: 10, spread: 1, color: Color32::from_black_alpha(110) };
    painter.add(shadow.as_shape(page, CornerRadius::ZERO));
    painter.rect_filled(page, 0.0, Color32::WHITE);
}

/// Draws the frame of a page, outside of it. The light line keeps dark pages visible, and the dark
/// one, light pages.
pub fn paint_page_frame(painter: &Painter, page: Rect) {
    let light = Stroke::new(1.0, Color32::from_gray(235));
    let dark = Stroke::new(1.5, Color32::from_gray(20));
    painter.rect_stroke(page, 0.0, light, StrokeKind::Outside);
    painter.rect_stroke(page.expand(1.0), 0.0, dark, StrokeKind::Outside);
}
