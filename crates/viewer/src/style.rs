//! The look of the apps: letters, colors and pages, for the light and the dark theme of Windows.

use std::sync::Arc;

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2,
    Rect, Shadow, Shape, Stroke, StrokeKind, Style, TextStyle, Theme, Vec2, Visuals, pos2, vec2,
};

use crate::icons;

/// The family for buttons, a little heavier than plain text.
pub const MEDIUM: &str = "medium";
/// The family for titles.
pub const SEMIBOLD: &str = "semibold";

/// The green of the logo.
const GREEN: Color32 = Color32::from_rgb(11, 107, 82);
/// The amber of the logo, which also marks what the user searches for.
pub const AMBER: Color32 = Color32::from_rgb(245, 185, 46);

/// The colors of a theme that `Visuals` has no place for, or that build it.
struct Palette {
    /// The menus, the headers and the line at the bottom.
    bar: Color32,
    /// The buttons and the panels at the sides.
    panel: Color32,
    line: Color32,
    text: Color32,
    weak_text: Color32,
    /// The color behind the pages. It is neither the color of the controls nor that of most pages.
    page_background: Color32,
    /// The main action and what is selected, and the text on it.
    accent: Color32,
    on_accent: Color32,
    /// What is on, and the text on it.
    on: Color32,
    on_text: Color32,
    field: Color32,
    button: Color32,
    hovered: Color32,
    pressed: Color32,
    error: Color32,
}

const LIGHT: Palette = Palette {
    bar: Color32::from_rgb(244, 247, 246),
    panel: Color32::WHITE,
    line: Color32::from_rgb(213, 221, 217),
    text: Color32::from_rgb(20, 35, 30),
    weak_text: Color32::from_rgb(80, 97, 90),
    page_background: Color32::from_rgb(195, 204, 200),
    accent: GREEN,
    on_accent: Color32::WHITE,
    on: Color32::from_rgb(217, 235, 228),
    on_text: Color32::from_rgb(8, 81, 62),
    field: Color32::WHITE,
    button: Color32::from_rgb(231, 237, 234),
    hovered: Color32::from_rgb(231, 237, 234),
    pressed: Color32::from_rgb(213, 221, 217),
    error: Color32::from_rgb(176, 32, 32),
};

const DARK: Palette = Palette {
    bar: Color32::from_rgb(23, 32, 29),
    panel: Color32::from_rgb(29, 40, 36),
    line: Color32::from_rgb(52, 66, 60),
    text: Color32::from_rgb(232, 239, 236),
    weak_text: Color32::from_rgb(163, 181, 173),
    page_background: Color32::from_rgb(74, 87, 82),
    accent: Color32::from_rgb(47, 181, 140),
    on_accent: Color32::from_rgb(6, 35, 26),
    on: Color32::from_rgb(35, 72, 59),
    on_text: Color32::from_rgb(143, 227, 196),
    field: Color32::from_rgb(17, 25, 22),
    button: Color32::from_rgb(43, 57, 51),
    hovered: Color32::from_rgb(43, 57, 51),
    pressed: Color32::from_rgb(58, 75, 68),
    error: Color32::from_rgb(255, 140, 130),
};

fn palette(visuals: &Visuals) -> &'static Palette {
    if visuals.dark_mode { &DARK } else { &LIGHT }
}

/// Gives the apps their look. The letters are ready in the next frame, so call it before the first.
pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    for (theme, colors) in [(Theme::Light, &LIGHT), (Theme::Dark, &DARK)] {
        ctx.style_mut_of(theme, |style| {
            style.visuals = visuals(theme, colors);
            sizes(style);
        });
    }
}

fn fonts() -> FontDefinitions {
    // The fonts of egui stay behind this one, for the symbols that it does not have.
    let mut fonts = FontDefinitions::default();
    let others = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let plain: &[u8] = include_bytes!("../fonts/IBMPlexSans-Regular.ttf");
    let medium: &[u8] = include_bytes!("../fonts/IBMPlexSans-Medium.ttf");
    let semibold: &[u8] = include_bytes!("../fonts/IBMPlexSans-SemiBold.ttf");
    let icons: &[u8] = include_bytes!("../fonts/lucide-subset.ttf");
    for (family, name, data) in [
        (FontFamily::Proportional, "plain", plain),
        (family(MEDIUM), MEDIUM, medium),
        (family(SEMIBOLD), SEMIBOLD, semibold),
        (family(icons::FAMILY), icons::FAMILY, icons),
    ] {
        let mut data = FontData::from_static(data);
        if name == icons::FAMILY {
            // In the middle of the text next to them.
            data.tweak.y_offset_factor = 0.06;
        }
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        let names = std::iter::once(name.to_owned()).chain(others.iter().cloned());
        fonts.families.insert(family, names.collect());
    }
    fonts
}

pub fn family(name: &'static str) -> FontFamily {
    FontFamily::Name(name.into())
}

fn sizes(style: &mut Style) {
    style.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
    style.text_styles.insert(TextStyle::Button, FontId::new(14.0, family(MEDIUM)));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Heading, FontId::new(16.0, family(SEMIBOLD)));
    style.spacing.button_padding = vec2(10.0, 4.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.item_spacing = vec2(6.0, 4.0);
}

fn visuals(theme: Theme, colors: &Palette) -> Visuals {
    let mut visuals = theme.default_visuals();
    visuals.panel_fill = colors.panel;
    visuals.window_fill = colors.panel;
    visuals.window_stroke = Stroke::new(1.0, colors.line);
    visuals.extreme_bg_color = colors.field;
    visuals.faint_bg_color = colors.bar;
    visuals.weak_text_color = Some(colors.weak_text);
    visuals.error_fg_color = colors.error;
    visuals.hyperlink_color = colors.accent;
    visuals.selection.bg_fill = colors.on;
    visuals.selection.stroke = Stroke::new(1.0, colors.on_text);

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, colors.line);
    for (state, fill, border) in [
        (&mut widgets.noninteractive, colors.panel, colors.line),
        (&mut widgets.inactive, colors.button, colors.weak_text),
        (&mut widgets.hovered, colors.hovered, colors.text),
        (&mut widgets.active, colors.pressed, colors.text),
        (&mut widgets.open, colors.pressed, colors.text),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.fg_stroke = Stroke::new(state.fg_stroke.width, colors.text);
        state.bg_stroke = Stroke::new(1.0, border);
        state.corner_radius = CornerRadius::same(6);
        state.expansion = 0.0;
    }
    visuals
}

/// The color of the menus, the headers and the line at the bottom.
pub fn bar_background(visuals: &Visuals) -> Color32 {
    palette(visuals).bar
}

/// The color behind the pages.
pub fn page_background(visuals: &Visuals) -> Color32 {
    palette(visuals).page_background
}

/// The color of text that is directly on the background of the pages.
pub fn page_caption(visuals: &Visuals) -> Color32 {
    palette(visuals).text
}

/// The color of the main action and of selected pages, and the color of text on it.
pub fn accent(visuals: &Visuals) -> (Color32, Color32) {
    let colors = palette(visuals);
    (colors.accent, colors.on_accent)
}

/// Paints the open pages of the logo in a square.
pub fn paint_logo(painter: &Painter, square: Rect) {
    let place = |(x, y): (f32, f32)| square.min + Vec2::new(x, y) * (square.width() / 64.0);
    let left = [(30.5, 17.0), (6.0, 10.0), (6.0, 47.0), (30.5, 54.0)];
    let right = [(33.5, 17.0), (58.0, 10.0), (58.0, 47.0), (33.5, 54.0)];
    let green = accent(&painter.ctx().global_style().visuals).0;
    for (corners, color) in [(left, green), (right, AMBER)] {
        let corners: Vec<Pos2> = corners.into_iter().map(place).collect();
        painter.add(Shape::convex_polygon(corners, color, Stroke::NONE));
    }
}

/// Shows that there is nothing yet, and what to do.
pub fn paint_welcome(painter: &Painter, place: Rect, text: &str) {
    let middle = place.center();
    let square = Rect::from_center_size(middle - vec2(0.0, 40.0), Vec2::splat(96.0));
    paint_logo(painter, square);
    painter.text(
        pos2(middle.x, square.bottom() + 16.0),
        egui::Align2::CENTER_TOP,
        text,
        FontId::proportional(18.0),
        page_caption(&painter.ctx().global_style().visuals),
    );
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
    let dark = if painter.ctx().global_style().visuals.dark_mode {
        Stroke::new(1.5, Color32::from_gray(20))
    } else {
        Stroke::new(1.0, LIGHT.weak_text)
    };
    painter.rect_stroke(page, 0.0, light, StrokeKind::Outside);
    painter.rect_stroke(page.expand(1.0), 0.0, dark, StrokeKind::Outside);
}
