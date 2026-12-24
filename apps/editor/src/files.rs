use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use assembler::{Content, Field, Mark, PageOrigin};
use eframe::egui::{
    Align2, Color32, ColorImage, Context, FontId, Painter, Rect, TextureHandle, TextureOptions,
    Vec2, vec2,
};
use engine::{PageImage, PageSize, PageText};
use language::{fill, texts};
use viewer::style;

use crate::page_view::{PageView, color_of, turned_image};
use crate::worker::{Command, Drawing, THUMBNAIL_SIDE};

/// A page of a source, by the number of the source, or a blank one.
pub type PageId = PageOrigin;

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
    /// The text of pages, or nothing while it is being read.
    texts: HashMap<PageId, Option<PageText>>,
    /// The pages whose text is needed for the first time.
    wanted_texts: Vec<PageId>,
}

pub struct File {
    pub name: String,
    pub sizes: Vec<PageSize>,
    /// The fields of each page that can be filled in.
    pub fields: Arc<Vec<Vec<Field>>>,
    /// Whether the list of sources shows its pages.
    pub open: bool,
}

impl Files {
    /// How a page is called in hints and for screen readers.
    pub fn describe(&self, page: PageId) -> String {
        let PageOrigin::Source { source, page } = page else {
            return texts().blank_page.clone();
        };
        let values: [(&str, &dyn std::fmt::Display); 2] =
            [("name", &self.list[&source].name), ("number", &(page + 1))];
        fill(&texts().page_of_file, &values)
    }

    /// Asks for a picture of a page that may be needed soon.
    pub fn want(&mut self, page: PageId) {
        if matches!(page, PageOrigin::Source { .. }) {
            self.wanted.push(page);
        }
    }

    /// Asks for a picture to read a page that has this size on the screen.
    pub fn want_full(&mut self, ctx: &Context, page: PageId, size: Vec2) {
        // Bigger pictures would take a lot of memory. The page is then a little blurry.
        const MAX_SIDE: usize = 5000;

        if matches!(page, PageOrigin::Blank { .. }) {
            return;
        }
        let max_side = ctx.input(|input| input.max_texture_side).min(MAX_SIDE);
        let side = (size.max_elem() * ctx.pixels_per_point()).round().max(1.0) as u32;
        self.wanted_full.push((page, side.min(max_side as u32)));
    }

    /// The width and height of a page once it is turned.
    pub fn size(&self, page: PageId, quarter_turns: u8) -> (f32, f32) {
        let (width, height) = match page {
            PageOrigin::Source { source, page } => {
                let size = self.list[&source].sizes[page];
                (size.width, size.height)
            }
            PageOrigin::Blank { width, height } => (width as f32, height as f32),
        };
        if quarter_turns % 2 == 1 { (height, width) } else { (width, height) }
    }

    /// The fields of a page and of the others of its source.
    pub fn fields(&self, page: PageId) -> Option<(usize, Arc<Vec<Vec<Field>>>)> {
        let PageOrigin::Source { source, page } = page else { return None };
        let fields = &self.list.get(&source)?.fields;
        fields.get(page).is_some_and(|fields| !fields.is_empty()).then(|| (page, fields.clone()))
    }

    /// The text of a page, once it has been read.
    pub fn text(&mut self, page: PageId) -> Option<&PageText> {
        if let PageOrigin::Source { .. } = page
            && !self.texts.contains_key(&page)
        {
            self.wanted_texts.push(page);
            self.texts.insert(page, None);
        }
        self.texts.get(&page)?.as_ref()
    }

    pub fn text_read(&mut self, page: PageId, text: PageText) {
        self.texts.insert(page, Some(text));
    }

    /// Paints the highlights of a page that has just been painted, without hiding what is there.
    pub fn paint_highlights(
        &self,
        painter: &Painter,
        page: PageId,
        view: PageView,
        marks: &[Mark],
    ) {
        let full = self.full.get(&page).and_then(|(_, texture)| texture.as_ref());
        let texture = full.or_else(|| self.thumbnails.get(&page)?.as_ref());
        for mark in marks {
            let Content::Highlight { areas, color } = &mark.content else { continue };
            for &[left, top, right, bottom] in areas.iter() {
                let corners = [[left, top], [right, bottom]];
                let [start, end] = corners.map(|corner| view.to_screen(mark.to_page(corner)));
                let area = Rect::from_two_pos(start, end).intersect(view.rect);
                if !area.is_positive() || !painter.clip_rect().intersects(area) {
                    continue;
                }
                let color = color_of(*color);
                // The same picture again, seen through the color.
                match texture {
                    Some(texture) => painter.add(view.part_of_image(texture, area, color)),
                    None => painter.rect_filled(area, 0.0, color),
                };
            }
        }
    }

    /// Paints the thumbnail of a page as big as it fits in the middle of a square, and returns where
    /// the page is.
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

        for page in std::mem::take(&mut self.wanted_texts) {
            let command = Command::ReadText(page);
            commands.send(command).expect("the file thread runs as long as the editor");
        }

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
            painter.add(turned_image(texture, rect, quarter_turns, Color32::WHITE));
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
