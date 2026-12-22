//! The panel with the source documents, from which pages go to the final document.

use eframe::egui::{
    self, Align, Align2, CursorIcon, FontId, Label, Layout, Rect, RichText, ScrollArea, Sense, Ui,
    vec2,
};
use language::{fill, texts};
use viewer::icons::{Icon, ToolButton, icon_button};
use viewer::style::{self, MEDIUM, family};

use assembler::PageOrigin;

use crate::files::{Files, PageId};
use crate::pages::Pages;

const SIDE: f32 = 88.0;
const CELL: egui::Vec2 = vec2(SIDE + 28.0, SIDE + 48.0);

/// The panel is wide enough for two pages in a row.
pub const WIDTH: f32 = 2.0 * CELL.x + 28.0;

pub enum Action {
    /// Add these pages at the end of the final document.
    Add(Vec<PageId>),
    /// The user started to drag a page.
    Carry(PageId),
    Detach(usize),
}

pub fn show(ui: &mut Ui, files: &mut Files, pages: &Pages) -> Option<Action> {
    let mut action = None;
    ui.add_space(8.0);
    ui.heading(&texts().sources);
    ui.label(RichText::new(&texts().sources_hint).small().weak());
    ui.add_space(4.0);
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
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let detach = ToolButton::icon(Icon::Remove, &texts().remove_source)
                .enabled(used == 0)
                .show(ui)
                .on_hover_text(&texts().remove_source)
                .on_disabled_hover_text(&texts().source_in_use);
            if detach.clicked() {
                action = Some(Action::Detach(source));
            }
            let add = ToolButton::icon(Icon::AddAll, &texts().add_all).show(ui);
            let hint = format!("{}: {}", texts().add_all, texts().add_hint);
            if add.on_hover_text(hint).clicked() {
                action = Some(Action::Add(
                    (0..count).map(|page| PageOrigin::Source { source, page }).collect(),
                ));
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let name = RichText::new(&file.name).family(family(MEDIUM));
                ui.add(Label::new(name).truncate()).on_hover_text(&file.name);
                let pages = fill(&texts().source_pages, &[("count", &count), ("used", &used)]);
                ui.add(Label::new(RichText::new(pages).small().weak()).truncate());
            });
        });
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
    (source, index): (usize, usize),
    cell: Rect,
) -> Option<Action> {
    let page = PageOrigin::Source { source, page: index };
    let description = files.describe(page);
    let id = ui.scope_id().with(("page", index));
    let response = ui
        .interact(cell.shrink(2.0), id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Grab)
        .on_hover_text(format!("{description}\n{}", texts().drag_hint));
    if response.hovered() {
        ui.painter().rect_filled(cell.shrink(2.0), 4.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let square =
        Rect::from_center_size(cell.center_top() + vec2(0.0, 12.0 + SIDE / 2.0), vec2(SIDE, SIDE));
    let picture = files.paint(ui.painter(), page, 0, square);

    let used = pages.contains(page);
    let caption = if used {
        fill(&texts().page_in_use, &[("number", &(index + 1))])
    } else {
        (index + 1).to_string()
    };
    if used {
        let (accent, on_accent) = style::accent(ui.visuals());
        ui.painter().circle_filled(picture.right_top(), 9.0, accent);
        Icon::Check.paint(ui.painter(), picture.right_top(), 12.0, on_accent);
    }
    ui.painter().text(
        cell.left_bottom() + vec2(12.0, -10.0),
        Align2::LEFT_BOTTOM,
        caption,
        FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
    let button = Rect::from_min_size(cell.right_bottom() - vec2(34.0, 34.0), vec2(32.0, 32.0));
    let label = fill(&texts().add_page, &[("page", &description)]);
    let add = ui.place(button, |ui: &mut Ui| ToolButton::icon(Icon::Add, &label).show(ui));
    if add.on_hover_text(&texts().add_hint).clicked() || response.double_clicked() {
        Some(Action::Add(vec![page]))
    } else if response.drag_started() {
        Some(Action::Carry(page))
    } else {
        None
    }
}
