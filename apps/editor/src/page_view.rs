//! Where a page is on the screen, and what is on top of it.

use std::collections::HashMap;
use std::sync::Arc;

use assembler::{Color, Content, LINE_HEIGHT, Mark, NOTE_SIDE, PageChoice, Picture, Watermark};
use eframe::egui::emath::{Rot2, TSTransform};
use eframe::egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
use eframe::egui::epaint::{TextShape, Vertex};
use eframe::egui::{
    Color32, ColorImage, Context, FontData, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2, pos2, vec2,
};

const FONT_NAME: &str = "marks";

/// Makes the font of the marks available from the next frame on.
pub fn add_font(ctx: &Context) {
    ctx.add_font(FontInsert::new(
        FONT_NAME,
        FontData::from_static(assembler::FONT),
        vec![InsertFontFamily {
            family: FontFamily::Name(FONT_NAME.into()),
            priority: FontPriority::Highest,
        }],
    ));
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_NAME.into()))
}

/// Takes places on a page to the screen and back.
#[derive(Clone, Copy)]
pub struct PageView {
    pub rect: Rect,
    /// The width and height of the page before it is turned.
    pub size: Vec2,
    /// How the page is turned, clockwise.
    pub quarter_turns: u8,
}

impl PageView {
    /// How many points of the screen there are in one of the page.
    pub fn scale(&self) -> f32 {
        let width = if self.quarter_turns % 2 == 1 { self.size.y } else { self.size.x };
        self.rect.width() / width
    }

    pub fn to_screen(self, [x, y]: [f32; 2]) -> Pos2 {
        let Vec2 { x: width, y: height } = self.size;
        let place = match self.quarter_turns % 4 {
            0 => vec2(x, y),
            1 => vec2(height - y, x),
            2 => vec2(width - x, height - y),
            _ => vec2(y, width - x),
        };
        self.rect.min + place * self.scale()
    }

    pub fn to_page(self, point: Pos2) -> [f32; 2] {
        let Vec2 { x: width, y: height } = self.size;
        let Vec2 { x, y } = (point - self.rect.min) / self.scale();
        match self.quarter_turns % 4 {
            0 => [x, y],
            1 => [y, height - x],
            2 => [width - x, height - y],
            _ => [width - y, x],
        }
    }

    /// The part of a picture of the page that goes in an area of the screen.
    pub fn part_of_image(self, texture: &TextureHandle, area: Rect, color: Color32) -> Shape {
        let corners = [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom()];
        let mut mesh = Mesh::with_texture(texture.id());
        mesh.vertices.extend(corners.map(|pos| {
            let uv = (Vec2::from(self.to_page(pos)) / self.size).to_pos2();
            Vertex { pos, uv, color }
        }));
        mesh.indices = vec![0, 1, 2, 0, 2, 3];
        Shape::mesh(mesh)
    }

    /// Where a mark is on the screen.
    pub fn mark(&self, mark: &Mark) -> Rect {
        let (width, height) = mark.size();
        Rect::from_two_pos(
            self.to_screen([mark.x, mark.y]),
            self.to_screen([mark.x + width, mark.y + height]),
        )
    }

    /// Makes a mark that is upright on the screen, with its top left corner at this point.
    pub fn place(&self, content: Content, point: Pos2) -> Mark {
        let quarter_turns = (4 - self.quarter_turns % 4) % 4;
        let mut mark = Mark { x: 0.0, y: 0.0, quarter_turns, content };
        put_corner(&mut mark, self.to_page(point));
        mark
    }
}

/// Moves a mark so that the first corner of its content is at a point of the page.
pub fn put_corner(mark: &mut Mark, [x, y]: [f32; 2]) {
    let [corner_x, corner_y] = mark.to_page([0.0, 0.0]);
    mark.x += x - corner_x;
    mark.y += y - corner_y;
}

/// Paints marks, and keeps the images that they need.
#[derive(Default)]
pub struct MarkPainter {
    images: HashMap<*const Picture, (Arc<Picture>, TextureHandle)>,
}

impl MarkPainter {
    /// Paints all that is on top of a page.
    pub fn paint(&mut self, painter: &Painter, view: PageView, page: &PageChoice) {
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(view.rect));
        if let Some(watermark) = &page.watermark {
            self.paint_watermark(&painter, view.rect, view.scale(), watermark);
        }
        for mark in page.marks.iter() {
            self.paint_mark(&painter, view, mark, 1.0);
        }
    }

    pub fn paint_mark(&mut self, painter: &Painter, view: PageView, mark: &Mark, opacity: f32) {
        let rect = view.mark(mark);
        if !painter.clip_rect().intersects(rect.expand(2.0)) {
            return;
        }
        let scale = view.scale();
        let turns = (mark.quarter_turns + view.quarter_turns) % 4;
        let place = |point| view.to_screen(mark.to_page(point));
        match &mark.content {
            Content::Text { text, size, color } => {
                for (index, line) in text.split('\n').enumerate() {
                    let start = place([0.0, index as f32 * LINE_HEIGHT * size]);
                    let color = color_of(*color).gamma_multiply(opacity);
                    let angle = f32::from(turns) * std::f32::consts::FRAC_PI_2;
                    painter.add(line_shape(painter, line, size * scale, color, start, angle));
                }
            }
            Content::Note(_) => {
                painter.rect(
                    rect.shrink(scale),
                    0.0,
                    Color32::from_rgb(255, 217, 77),
                    Stroke::new(scale, Color32::from_rgb(89, 64, 0)),
                    StrokeKind::Middle,
                );
                for (y, end) in [(6.0, 15.0), (10.0, 15.0), (14.0, 11.0)] {
                    let line = [place([5.0, y]), place([end, y])];
                    painter.line_segment(line, Stroke::new(scale, Color32::from_rgb(89, 64, 0)));
                }
                debug_assert_eq!(mark.content_size().0, NOTE_SIDE);
            }
            Content::Image { picture, .. } => {
                let texture = self.image(painter.ctx(), picture);
                let tint = Color32::WHITE.gamma_multiply(opacity);
                painter.add(turned_image(texture, rect, turns, tint));
            }
            Content::Drawing { ink, width, color } => {
                let stroke = Stroke::new(
                    ink.thickness * width * scale,
                    color_of(*color).gamma_multiply(opacity),
                );
                for points in &ink.strokes {
                    let points = points.iter().map(|point| place(point.map(|side| side * width)));
                    paint_ink(painter, points.collect(), stroke);
                }
            }
            // They are part of the picture of the page: see `Files::paint_highlights`.
            Content::Highlight { .. } => {}
        }
    }

    /// Paints a watermark on a page that is in this place, with this many points of the screen in
    /// one of the page.
    pub fn paint_watermark(
        &mut self,
        painter: &Painter,
        rect: Rect,
        scale: f32,
        watermark: &Watermark,
    ) {
        let content = watermark.content((rect.size() / scale).into());
        let (width, height) = content.size();
        let size = vec2(width, height) * scale;
        let angle = -watermark.angle.to_radians();
        let turn = Rot2::from_angle(angle);
        match &content {
            Content::Text { text, size: letters, color } => {
                let color = color_of(*color).gamma_multiply(watermark.opacity);
                let start = rect.center() - turn * (size / 2.0);
                painter.add(line_shape(painter, text, letters * scale, color, start, angle));
            }
            Content::Image { picture, .. } => {
                let texture = self.image(painter.ctx(), picture);
                let tint = Color32::WHITE.gamma_multiply(watermark.opacity);
                let mut mesh = Mesh::with_texture(texture.id());
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                mesh.add_rect_with_uv(Rect::from_center_size(rect.center(), size), whole, tint);
                mesh.rotate(turn, rect.center());
                painter.add(Shape::mesh(mesh));
            }
            Content::Note(_) | Content::Drawing { .. } | Content::Highlight { .. } => {}
        }
    }

    fn image(&mut self, ctx: &Context, picture: &Arc<Picture>) -> &TextureHandle {
        // More would not be seen, and big textures take a lot of memory.
        const MAX_SIDE: u32 = 2048;

        let (_, texture) = self.images.entry(Arc::as_ptr(picture)).or_insert_with(|| {
            let (width, height, rgba) = picture.preview(MAX_SIDE);
            let size = [width as usize, height as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, &rgba);
            // Keeping the picture makes sure that its address is not used for another one.
            (picture.clone(), ctx.load_texture("mark", image, TextureOptions::LINEAR))
        });
        texture
    }
}

/// Lays out a line of text turned around its start, in radians.
fn line_shape(
    painter: &Painter,
    line: &str,
    size: f32,
    color: Color32,
    start: Pos2,
    angle: f32,
) -> TextShape {
    // Letters go in a texture, and bigger ones would not fit. They are painted a little blurry.
    const MAX_SIZE: f32 = 300.0;

    let laid_out = size.min(MAX_SIZE);
    let galley = painter.layout_no_wrap(line.to_owned(), font(laid_out), color);
    let mut shape = TextShape::new(Pos2::ZERO, galley, color).with_angle(angle);
    if laid_out < size {
        shape.transform(TSTransform::from_scaling(size / laid_out));
    }
    shape.pos = start;
    shape
}

/// Paints a line drawn by hand, with round ends.
pub fn paint_ink(painter: &Painter, points: Vec<Pos2>, stroke: Stroke) {
    for end in [points.first(), points.last()].into_iter().flatten() {
        painter.circle_filled(*end, stroke.width / 2.0, stroke.color);
    }
    if points.len() > 1 {
        painter.add(Shape::line(points, stroke));
    }
}

pub fn color_of([red, green, blue]: Color) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

/// Makes a texture turned clockwise.
pub fn turned_image(
    texture: &TextureHandle,
    rect: Rect,
    quarter_turns: u8,
    color: Color32,
) -> Shape {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let texture_corners = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    let mut mesh = Mesh::with_texture(texture.id());
    for (index, pos) in corners.into_iter().enumerate() {
        let uv = texture_corners[(index + 4 - usize::from(quarter_turns % 4)) % 4];
        mesh.vertices.push(Vertex { pos, uv, color });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    Shape::mesh(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_to_the_screen_and_back() {
        let size = vec2(600.0, 800.0);
        for quarter_turns in 0..4 {
            let turned = if quarter_turns % 2 == 1 { size.yx() } else { size };
            let rect = Rect::from_min_size(pos2(50.0, 20.0), turned * 1.5);
            let view = PageView { rect, size, quarter_turns };
            assert_eq!(view.scale(), 1.5);
            for point in [[0.0, 0.0], [600.0, 800.0], [120.0, 700.0]] {
                let screen = view.to_screen(point);
                assert!(rect.expand(0.1).contains(screen));
                let [x, y] = view.to_page(screen);
                assert!((x - point[0]).abs() < 0.01 && (y - point[1]).abs() < 0.01);
            }
            // New marks are upright and start where the user clicks.
            let content = Content::Text { text: "Hello".to_owned(), size: 20.0, color: [0; 3] };
            let mark = view.place(content, pos2(200.0, 300.0));
            let place = view.mark(&mark);
            assert!((place.min - pos2(200.0, 300.0)).length() < 0.01, "{place:?}");
            assert!(place.width() > place.height());
        }
    }
}
