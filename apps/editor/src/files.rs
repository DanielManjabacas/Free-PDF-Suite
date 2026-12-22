use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::Sender;

use eframe::egui::{
    Align2, Color32, ColorImage, Context, FontId, Mesh, Painter, Rect, Shape, TextureHandle,
    TextureOptions, pos2, vec2,
};
use engine::{PageImage, PageSize};
use language::{fill, texts};
use viewer::style;

use crate::worker::Command;

/// A page of a source: the number of the source and the index of the page.
pub type PageId = (usize, usize);

/// The source documents, and pictures of the pages that are on the screen.
#[derive(Default)]
pub struct Files {
    /// By the number that the worker gave them, which is also the order in which they came.
    pub list: BTreeMap<usize, File>,
    /// Missing textures are of pages that could not be drawn.
    thumbnails: HashMap<PageId, Option<TextureHandle>>,
    /// The pages that this frame needs.
    wanted: Vec<PageId>,
    requested: HashSet<PageId>,
}

pub struct File {
    pub name: String,
    pub sizes: Vec<PageSize>,
    /// Whether the list of sources shows its pages.
    pub open: bool,
}

impl Files {
    /// How a page is called in hints and for screen readers.
    pub fn describe(&self, (source, page): PageId) -> String {
        let values: [(&str, &dyn std::fmt::Display); 2] =
            [("name", &self.list[&source].name), ("number", &(page + 1))];
        fill(&texts().page_of_file, &values)
    }

    /// Asks for a picture of a page that may be needed soon.
    pub fn want(&mut self, page: PageId) {
        self.wanted.push(page);
    }

    /// Paints a page as big as it fits in the middle of a square.
    pub fn paint(&mut self, painter: &Painter, page: PageId, quarter_turns: u8, square: Rect) {
        self.want(page);
        let size = self.list[&page.0].sizes[page.1];
        let (width, height) = if quarter_turns % 2 == 1 {
            (size.height, size.width)
        } else {
            (size.width, size.height)
        };
        let size = vec2(width, height) * (square.width() / width.max(height));
        let rect = Rect::from_center_size(square.center(), size);

        style::paint_page(painter, rect);
        match self.thumbnails.get(&page) {
            Some(Some(texture)) => {
                painter.add(turned_image(texture, rect, quarter_turns));
            }
            Some(None) => {
                let font = FontId::proportional(14.0);
                let center = Align2::CENTER_CENTER;
                painter.text(rect.center(), center, &texts().no_preview, font, Color32::DARK_RED);
            }
            None => {}
        }
        style::paint_page_frame(painter, rect);
    }

    pub fn drawn(&mut self, ctx: &Context, page: PageId, image: Option<PageImage>) {
        let texture = image.map(|image| {
            let size = [image.width, image.height];
            let image = ColorImage::from_rgba_premultiplied(size, &image.rgba);
            ctx.load_texture(format!("page {page:?}"), image, TextureOptions::LINEAR)
        });
        self.thumbnails.insert(page, texture);
    }

    /// Ends a frame: asks the worker for the pictures that are missing and drops the unused ones.
    pub fn request(&mut self, ctx: &Context, commands: &Sender<Command>) {
        let mut wanted = HashSet::new();
        let mut missing = std::mem::take(&mut self.wanted);
        missing.retain(|page| wanted.insert(*page) && !self.thumbnails.contains_key(page));
        self.thumbnails.retain(|page, _| wanted.contains(page));
        // Pictures that arrive only shorten the list, and the worker already knows the rest.
        let known = missing.iter().all(|page| self.requested.contains(page));
        self.requested = missing.iter().copied().collect();
        if !known {
            let pixels_per_point = ctx.pixels_per_point();
            let command = Command::Draw { pages: missing, pixels_per_point };
            commands.send(command).expect("the file thread runs as long as the editor");
        }
    }
}

/// Paints a texture turned clockwise.
fn turned_image(texture: &TextureHandle, rect: Rect, quarter_turns: u8) -> Shape {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let texture_corners = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    let mut mesh = Mesh::with_texture(texture.id());
    for (index, pos) in corners.into_iter().enumerate() {
        let uv = texture_corners[(index + 4 - usize::from(quarter_turns % 4)) % 4];
        mesh.vertices.push(eframe::egui::epaint::Vertex { pos, uv, color: Color32::WHITE });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    Shape::mesh(mesh)
}
