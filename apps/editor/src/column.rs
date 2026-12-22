//! The final document as in the reader: one page below the other, at any size.

use eframe::egui::{self, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use engine::PageSize;
use viewer::controls::{PageBar, Zoom, scroll_with_keys};
use viewer::layout::{Anchor, Layout, MARGIN};
use viewer::style;

use crate::{Editor, Places};

/// How many pages to keep ready before and after the visible ones.
const PAGES_AHEAD: usize = 1;

/// What is on display of the column.
#[derive(Default)]
pub struct Column {
    pub zoom: Zoom,
    pub bar: PageBar,
    pub current: usize,
    /// The scale and the middle of the view in the last frame.
    shown_scale: f32,
    center: Option<Anchor>,
    go_to: Option<usize>,
}

impl Column {
    pub fn go_to(&mut self, page: usize) {
        self.go_to = Some(page);
    }

    /// Where to scroll to, if the view must move by itself.
    fn new_offset(
        &mut self,
        layout: &Layout,
        scale: f32,
        view: Vec2,
        count: usize,
    ) -> Option<Vec2> {
        if let Some(page) = self.go_to.take().filter(|page| *page < count) {
            let top = layout.page(page).top() - MARGIN;
            return Some(vec2((layout.size().x - view.x) / 2.0, top));
        }
        let center =
            self.center.filter(|center| self.shown_scale != scale && center.page < count)?;
        Some(layout.locate(center).to_vec2() - view / 2.0)
    }
}

impl Editor {
    /// Shows the pages. There must be at least one.
    pub(crate) fn column(&mut self, ui: &mut Ui) {
        let sizes: Vec<PageSize> = self
            .pages
            .items()
            .iter()
            .map(|item| {
                let page = (item.choice.source, item.choice.page);
                let (width, height) = self.files.size(page, item.choice.quarter_turns);
                PageSize { width, height }
            })
            .collect();
        let place = ui.max_rect();
        let view = ui.available_size();
        let min_width = view.x - ui.spacing().scroll.allocated_width();
        let widest = sizes.iter().map(|size| size.width).fold(0.0, f32::max);
        let scale = self.column.zoom.scale(min_width, widest);
        let layout = Layout::new(&sizes, scale, min_width);

        let mut scroll_area = ScrollArea::both().auto_shrink(false);
        if let Some(offset) = self.column.new_offset(&layout, scale, view, sizes.len()) {
            scroll_area = scroll_area.scroll_offset(offset.max(Vec2::ZERO));
        }
        let keys = !self.asking();
        let output = scroll_area.show_viewport(ui, |ui, viewport| {
            if keys {
                scroll_with_keys(ui, view);
            }
            let (area, _) = ui.allocate_exact_size(layout.size(), Sense::hover());
            let origin = area.min.to_vec2();
            let visible = layout.visible(viewport.top(), viewport.bottom());
            let mut selected = None;
            for index in visible.clone() {
                let rect = layout.page(index).translate(origin);
                self.full_page(ui, index, rect);
                selected = selected.or(self.selected_mark(index, rect));
            }
            self.mark_options(ui, place, selected);
            let near = visible.start.saturating_sub(PAGES_AHEAD)
                ..(visible.end + PAGES_AHEAD).min(sizes.len());
            for index in near {
                let choice = &self.pages.items()[index].choice;
                let size = layout.page(index).size();
                self.files.want_full(ui.ctx(), (choice.source, choice.page), size);
            }
            let places = Stack { layout: &layout, origin, count: sizes.len() };
            self.carry(ui, place, &places);
        });

        let offset = output.state.clamped_offset();
        self.column.shown_scale = scale;
        self.column.center = Some(layout.anchor((offset + view / 2.0).to_pos2()));
        // The page that takes up the upper part of the window is the current one.
        let current = layout.page_at(offset.y + view.y / 3.0);
        if current != self.column.current {
            self.column.current = current;
            // Keep it on display in the thumbnails too.
            self.reveal = Some(current);
            ui.ctx().request_repaint();
        }
    }

    fn full_page(&mut self, ui: &mut Ui, index: usize, rect: Rect) {
        let item = self.pages.items()[index].clone();
        let page = (item.choice.source, item.choice.page);
        let response = ui.interact(rect, ui.scope_id().with(("page", index)), Sense::click());
        let description = self.files.describe(page);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::CheckBox, true, item.selected, &description)
        });
        self.files.paint_full(ui.painter(), page, item.choice.quarter_turns, rect);
        if item.selected {
            let stroke = Stroke::new(4.0, style::accent(ui.visuals()).0);
            ui.painter().rect_stroke(rect.expand(2.0), 0.0, stroke, StrokeKind::Outside);
        }
        let for_page = self.marks(ui, index, rect, response.id);
        if response.clicked() && for_page {
            if self.marking.selected() {
                self.leave_mark();
                return;
            }
            self.click(ui, index);
        }
    }
}

/// Where the pages are on the screen.
struct Stack<'a> {
    layout: &'a Layout,
    origin: Vec2,
    count: usize,
}

impl Places for Stack<'_> {
    fn gap_at(&self, point: Pos2) -> usize {
        let y = point.y - self.origin.y;
        let page = self.layout.page_at(y);
        if y > self.layout.page(page).center().y { page + 1 } else { page }
    }

    fn gap(&self, index: usize, _: Pos2) -> [Pos2; 2] {
        let near = self.layout.page(index.min(self.count - 1));
        let y = if index < self.count { near.top() } else { near.bottom() + MARGIN };
        let y = y - MARGIN / 2.0;
        [pos2(near.left(), y) + self.origin, pos2(near.right(), y) + self.origin]
    }
}
