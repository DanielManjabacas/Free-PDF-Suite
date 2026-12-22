//! The panel with the source documents, from which pages go to the final document.

use eframe::egui::{
    self, Align2, Button, CursorIcon, FontId, Rect, RichText, ScrollArea, Sense, Ui, vec2,
};
use language::{fill, texts, with_ctrl};
use viewer::icons::{Icon, icon_button};

use crate::files::{Files, PageId};
use crate::pages::Pages;

const SIDE: f32 = 88.0;
const CELL: egui::Vec2 = vec2(SIDE + 16.0, SIDE + 32.0);

pub enum Action {
    Attach,
    /// Add these pages at the end of the final document.
    Add(Vec<PageId>),
    /// The user started to drag a page.
    Carry(PageId),
    Detach(usize),
}

pub fn show(ui: &mut Ui, files: &mut Files, pages: &Pages) -> Option<Action> {
    let mut action = None;
    ui.add_space(4.0);
    ui.heading(&texts().sources);
    ui.label(RichText::new(&texts().sources_hint).weak());
    let attach = ui.button(&texts().attach_pdf);
    if attach.on_hover_text(with_ctrl(&texts().attach_pdf_hint, "D")).clicked() {
        action = Some(Action::Attach);
    }
    ui.separator();
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let sources: Vec<usize> = files.list.keys().copied().collect();
        for source in sources {
            ui.push_id(source, |ui| {
                if let Some(chosen) = document(ui, files, pages, source) {
                    action = Some(chosen);
                }
            });
            ui.separator();
        }
    });
    action
}

fn document(ui: &mut Ui, files: &mut Files, pages: &Pages, source: usize) -> Option<Action> {
    let mut action = None;
    let file = files.list.get_mut(&source)?;
    let count = file.sizes.len();
    let used = pages.count_from(source);
    ui.horizontal(|ui| {
        let (icon, label) = if file.open {
            (Icon::Open, &texts().collapse)
        } else {
            (Icon::Closed, &texts().expand)
        };
        if icon_button(ui, true, icon, label).clicked() {
            file.open ^= true;
        }
        ui.add(egui::Label::new(RichText::new(&file.name).strong()).truncate());
    });
    ui.label(
        RichText::new(fill(&texts().source_pages, &[("count", &count), ("used", &used)])).weak(),
    );
    ui.horizontal_wrapped(|ui| {
        let add = ui.button(&texts().add_all);
        if add.on_hover_text(&texts().add_hint).clicked() {
            action = Some(Action::Add((0..count).map(|page| (source, page)).collect()));
        }
        let detach = ui
            .add_enabled(used == 0, Button::new(&texts().remove_source))
            .on_disabled_hover_text(&texts().source_in_use);
        if detach.clicked() {
            action = Some(Action::Detach(source));
        }
    });
    if !file.open {
        return action;
    }

    let columns = (ui.available_width() / CELL.x).max(1.0) as usize;
    let size = vec2(ui.available_width(), count.div_ceil(columns) as f32 * CELL.y);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let visible = ui.clip_rect();
    let row = |y: f32| ((y - area.top()) / CELL.y).max(0.0) as usize * columns;
    let last = (row(visible.bottom()) + columns).min(count);
    for page in row(visible.top())..last {
        let place = vec2((page % columns) as f32, (page / columns) as f32);
        let cell = Rect::from_min_size(area.min + place * CELL, CELL);
        if let Some(chosen) = page_cell(ui, files, pages, (source, page), cell) {
            action = Some(chosen);
        }
    }
    action
}

fn page_cell(
    ui: &mut Ui,
    files: &mut Files,
    pages: &Pages,
    page: PageId,
    cell: Rect,
) -> Option<Action> {
    let description = files.describe(page);
    let id = ui.scope_id().with(("page", page.1));
    let response = ui
        .interact(cell.shrink(2.0), id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Grab)
        .on_hover_text(format!("{description}\n{}", texts().drag_hint));
    if response.hovered() {
        ui.painter().rect_filled(cell.shrink(2.0), 4.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let square =
        Rect::from_center_size(cell.center_top() + vec2(0.0, 6.0 + SIDE / 2.0), vec2(SIDE, SIDE));
    files.paint(ui.painter(), page, 0, square);

    let used = pages.contains(page);
    let caption = if used {
        fill(&texts().page_in_use, &[("number", &(page.1 + 1))])
    } else {
        (page.1 + 1).to_string()
    };
    ui.painter().text(
        cell.left_bottom() + vec2(10.0, -6.0),
        Align2::LEFT_BOTTOM,
        caption,
        FontId::proportional(12.0),
        ui.visuals().text_color(),
    );
    let button = Rect::from_min_size(cell.right_bottom() - vec2(28.0, 24.0), vec2(22.0, 20.0));
    let add = ui.put(button, Button::new("+"));
    let label = fill(&texts().add_page, &[("page", &description)]);
    add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if add.on_hover_text(&texts().add_hint).clicked() || response.double_clicked() {
        Some(Action::Add(vec![page]))
    } else if response.drag_started() {
        Some(Action::Carry(page))
    } else {
        None
    }
}
