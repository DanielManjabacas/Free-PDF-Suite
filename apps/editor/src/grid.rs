//! The final document as thumbnails: in rows, or in one column at the side of the pages.

use eframe::egui::{
    self, Align2, FontId, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use viewer::style;

use crate::form;
use crate::{Editor, Places, show_target};

/// How many rows of thumbnails to keep ready above and below the visible ones.
const ROWS_AHEAD: usize = 2;

impl Editor {
    /// Shows thumbnails of a size. If there is a page on display elsewhere, it is marked.
    pub(crate) fn grid(&mut self, ui: &mut Ui, side: f32, current: Option<usize>) {
        let cell = vec2(side + 24.0, side + 52.0);
        let count = self.pages.items().len();
        let place = ui.max_rect();
        let bar = ui.spacing().scroll.allocated_width();
        let columns = ((ui.available_width() - bar) / cell.x).max(1.0) as usize;
        let rows = count.div_ceil(columns);
        let output = ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, viewport| {
            let size = vec2(ui.available_width(), rows as f32 * cell.y);
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            let first = (viewport.top() / cell.y).max(0.0) as usize;
            let last = ((viewport.bottom() / cell.y).ceil().max(0.0) as usize).min(rows);
            let grid = Grid { origin: area.min, cell, columns, count };
            for index in first * columns..(last * columns).min(count) {
                self.cell(ui, index, &grid, current == Some(index));
            }
            if let Some(index) = self.reveal.take() {
                ui.scroll_to_rect(grid.cell(index), None);
            }
            self.carry(ui, place, &grid);
            first..last
        });

        let rows = output.inner;
        let near = rows.start.saturating_sub(ROWS_AHEAD) * columns
            ..((rows.end + ROWS_AHEAD) * columns).min(self.pages.items().len());
        // Removing pages can leave the rows of this frame past the end.
        let near = near.start.min(near.end)..near.end;
        for item in &self.pages.items()[near] {
            self.files.want(item.choice.origin);
        }
    }

    fn cell(&mut self, ui: &mut Ui, index: usize, grid: &Grid, current: bool) {
        // A click on an earlier cell can't change how many pages there are, so the index is valid.
        let item = self.pages.items()[index].clone();
        let rect = grid.cell(index);
        let id = ui.scope_id().with(("page", index));
        let response = ui.interact(rect.shrink(4.0), id, Sense::click_and_drag());
        let page = item.choice.origin;
        let description = self.files.describe(page);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::CheckBox, true, item.selected, &description)
        });

        if current {
            let stroke = Stroke::new(2.0, style::page_caption(ui.visuals()));
            ui.painter().rect_stroke(rect.shrink(4.0), 4.0, stroke, StrokeKind::Inside);
        }
        let side = grid.cell.x - 24.0;
        let center = rect.center_top() + vec2(0.0, 12.0 + side / 2.0);
        let square = Rect::from_center_size(center, Vec2::splat(side));
        let picture = self.files.paint(ui.painter(), page, item.choice.quarter_turns, square);
        let view = self.page_view(index, picture);
        self.files.paint_highlights(ui.painter(), page, view, &item.choice.marks);
        form::paint(ui.painter(), view, &self.files, &item.choice);
        self.marking.painter.paint(ui.painter(), view, &item.choice);
        let number =
            Rect::from_center_size(rect.center_bottom() - vec2(0.0, 16.0), vec2(30.0, 20.0));
        let mut color = style::page_caption(ui.visuals());
        if item.selected {
            let (accent, on_accent) = style::accent(ui.visuals());
            let stroke = Stroke::new(3.0, accent);
            ui.painter().rect_stroke(picture.expand(4.0), 2.0, stroke, StrokeKind::Outside);
            ui.painter().rect_filled(number, 5.0, accent);
            color = on_accent;
        }
        let font = FontId::new(14.0, style::family(style::SEMIBOLD));
        ui.painter().text(number.center(), Align2::CENTER_CENTER, index + 1, font, color);

        if response.clicked() {
            self.leave_mark();
            self.click(ui, index);
            self.column.go_to(index);
        }
        if response.drag_started() && !item.selected {
            self.leave_mark();
            self.pages.select_only(index);
        }
        if let Some(pointer) = response.interact_pointer_pos()
            && (response.dragged() || response.drag_stopped())
        {
            let target = grid.gap_at(pointer);
            if response.drag_stopped() {
                self.leave_mark();
                self.pages.move_selected(target);
            } else {
                show_target(ui, grid, target, pointer);
            }
        }
        response.on_hover_text(description);
    }
}

/// Where the cells are on the screen.
struct Grid {
    origin: Pos2,
    cell: Vec2,
    columns: usize,
    count: usize,
}

impl Grid {
    fn cell(&self, index: usize) -> Rect {
        let place = vec2((index % self.columns) as f32, (index / self.columns) as f32);
        Rect::from_min_size(self.origin + place * self.cell, self.cell)
    }
}

impl Places for Grid {
    fn gap_at(&self, point: Pos2) -> usize {
        let place = (point - self.origin) / self.cell;
        if self.columns == 1 {
            return (place.y.max(0.0).round() as usize).min(self.count);
        }
        let row = place.y.max(0.0) as usize;
        let column = (place.x.max(0.0).round() as usize).min(self.columns);
        (row * self.columns + column).min(self.count)
    }

    /// At the end of a row, a gap can also be at the start of the next one, so this takes the side
    /// where the pointer is.
    fn gap(&self, index: usize, pointer: Pos2) -> [Pos2; 2] {
        if self.columns == 1 {
            let cell = self.cell(index);
            return [cell.left_top(), cell.right_top()];
        }
        let after = index > 0 && (index == self.count || pointer.y < self.cell(index).top());
        if after {
            let cell = self.cell(index - 1);
            [cell.right_top(), cell.right_bottom()]
        } else {
            let cell = self.cell(index);
            [cell.left_top(), cell.left_bottom()]
        }
    }
}
