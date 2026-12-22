use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::Sender;

use eframe::egui::{
    Align2, Color32, ColorImage, Context, FontId, Mesh, Painter, Rect, Shape, TextureHandle,
    TextureOptions, Vec2, pos2, vec2,
};
use engine::{PageImage, PageSize};
use language::{fill, texts};
use viewer::style;

use crate::worker::{Command, Drawing, THUMBNAIL_SIDE};

/// A page of a source: the number of the source and the index of the page.
pub type PageId = (usize, usize);

/// The source documents, and pictures of the pages that are on the screen.
#[derive(Default)]
pub struct Files {
    /// By the number that the worker gave them, which is also the order in which they came.
    pub list: BTreeMap<usize, File>,
    /// Missing textures are of pages that could not be drawn.
    thumbnails: HashMap<PageId, Option<TextureHandle>>,
    /// Pictures to read, and how big they are.
    full: HashMap<PageId, (u32, Option<TextureHandle>)>,
    /// The thumbnails that this frame needs.
    wanted: Vec<PageId>,
    /// The other pictures that it needs, and how big.
    wanted_full: Vec<(PageId, u32)>,
    requested: HashSet<Drawing>,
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

    /// Asks for a picture to read a page that has this size on the screen.
    pub fn want_full(&mut self, ctx: &Context, page: PageId, size: Vec2) {
        // Bigger pictures would take a lot of memory. The page is then a little blurry.
        const MAX_SIDE: usize = 5000;

        let max_side = ctx.input(|input| input.max_texture_side).min(MAX_SIDE);
        let side = (size.max_elem() * ctx.pixels_per_point()).round().max(1.0) as u32;
        self.wanted_full.push((page, side.min(max_side as u32)));
    }

    /// The width and height of a page once it is turned.
    pub fn size(&self, page: PageId, quarter_turns: u8) -> (f32, f32) {
        let size = self.list[&page.0].sizes[page.1];
        if quarter_turns % 2 == 1 { (size.height, size.width) } else { (size.width, size.height) }
    }

    /// Paints the thumbnail of a page as big as it fits in the middle of a square.
    pub fn paint(
        &mut self,
        painter: &Painter,
        page: PageId,
        quarter_turns: u8,
        square: Rect,
    ) -> Rect {
        self.want(page);
        let (width, height) = self.size(page, quarter_turns);
        let size = vec2(width, height) * (square.width() / width.max(height));
        let rect = Rect::from_center_size(square.center(), size);
        paint_picture(painter, self.thumbnails.get(&page), quarter_turns, rect);
        rect
    }

    /// Paints a page to read it, or its thumbnail until there is something better.
    pub fn paint_full(&self, painter: &Painter, page: PageId, quarter_turns: u8, rect: Rect) {
        let full = self.full.get(&page).map(|(_, texture)| texture);
        let picture = full.or_else(|| self.thumbnails.get(&page));
        paint_picture(painter, picture, quarter_turns, rect);
    }

    pub fn drawn(&mut self, ctx: &Context, drawing: Drawing, image: Option<PageImage>) {
        let texture = image.map(|image| {
            let size = [image.width, image.height];
            let image = ColorImage::from_rgba_premultiplied(size, &image.rgba);
            ctx.load_texture(format!("page {:?}", drawing.page), image, TextureOptions::LINEAR)
        });
        if drawing.full {
            self.full.insert(drawing.page, (drawing.side, texture));
        } else {
            self.thumbnails.insert(drawing.page, texture);
        }
    }

    /// Ends a frame: asks the worker for the pictures that are missing and drops the unused ones.
    pub fn request(&mut self, ctx: &Context, commands: &Sender<Command>) {
        let wanted = std::mem::take(&mut self.wanted);
        let wanted_full = std::mem::take(&mut self.wanted_full);
        let pages: HashSet<PageId> = wanted.iter().copied().collect();
        self.thumbnails.retain(|page, _| pages.contains(page));
        let pages: HashSet<PageId> = wanted_full.iter().map(|(page, _)| *page).collect();
        self.full.retain(|page, _| pages.contains(page));

        let side = (THUMBNAIL_SIDE * ctx.pixels_per_point()) as u32;
        let thumbnails = wanted
            .into_iter()
            .filter(|page| !self.thumbnails.contains_key(page))
            .map(|page| Drawing { page, side, full: false });
        let full = wanted_full
            .into_iter()
            .filter(|(page, side)| self.full.get(page).is_none_or(|(drawn, _)| drawn != side))
            .map(|(page, side)| Drawing { page, side, full: true });
        let mut seen = HashSet::new();
        // What the user reads comes first.
        let missing: Vec<Drawing> =
            full.chain(thumbnails).filter(|drawing| seen.insert(*drawing)).collect();
        // Pictures that arrive only shorten the list, and the worker already knows the rest.
        let known = seen.is_subset(&self.requested);
        self.requested = seen;
        if !known {
            let command = Command::Draw(missing);
            commands.send(command).expect("the file thread runs as long as the editor");
        }
    }
}

/// Paints a page with a picture, if it is there yet. An empty one is of a page that failed.
fn paint_picture(
    painter: &Painter,
    picture: Option<&Option<TextureHandle>>,
    quarter_turns: u8,
    rect: Rect,
) {
    style::paint_page(painter, rect);
    match picture {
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
