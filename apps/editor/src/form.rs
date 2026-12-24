//! Fills in the forms of the pages.

use assembler::{Color, Field, FieldKind, FieldValue, Mark, OFF, PageChoice, line_width};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Painter, Popup, Pos2, Rect, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, TextEdit, Ui, UiBuilder, Vec2, epaint::TextShape, vec2,
};
use language::texts;

use crate::files::Files;
use crate::marking::Tool;
use crate::page_view::{PageView, color_of, font};
use crate::{Editor, Message, View};

/// The background of what can be filled in. The text on it is always black.
const BACKGROUND: Color = [226, 236, 253];
const INK: Color32 = Color32::BLACK;
/// Between the text and the sides of its field, in points of the page.
const SPACE: f32 = 2.0;

impl Editor {
    /// The first page of the final document with something to fill in.
    pub(crate) fn first_form(&self) -> Option<usize> {
        let has_fields = |choice: &PageChoice| self.files.fields(choice.origin).is_some();
        self.pages.items().iter().position(|item| has_fields(&item.choice))
    }

    /// Takes the user to the form.
    pub(crate) fn fill_form(&mut self) {
        let Some(page) = self.first_form() else { return };
        self.choose_tool(Tool::Select);
        self.view = View::Column;
        self.column.go_to(page);
        self.message = Some(Message::Done(texts().fill_form_hint.clone()));
    }

    /// Shows the fields of a page, ready to write in them.
    pub(crate) fn fields(&mut self, ui: &mut Ui, view: PageView, index: usize) {
        let choice = self.pages.items()[index].choice.clone();
        let Some((page, fields)) = self.files.fields(choice.origin) else { return };
        // The picture of the page shows what these say, so they only get the color.
        let unchanged = fields[page].iter().filter(|field| !choice.filled.contains_key(&field.id));
        let areas = unchanged.map(|field| field.area).collect();
        if let Some(mark) = Mark::highlight(areas, BACKGROUND) {
            self.files.paint_highlights(ui.painter(), choice.origin, view, &[mark]);
        }
        for (number, field) in fields[page].iter().enumerate() {
            let rect = place(view, field);
            let filled = choice.filled.get(&field.id);
            let value = filled.unwrap_or(&field.value);
            let id = ui.scope_id().with(("field", index, number));
            let new = match (&field.kind, value) {
                (FieldKind::Check { state, radio }, FieldValue::State(value)) => {
                    let on = state == value;
                    let response = ui.interact(rect, id, Sense::click());
                    response.widget_info(|| {
                        let role =
                            if *radio { egui::Role::RadioButton } else { egui::Role::CheckBox };
                        egui::WidgetInfo::selected(role, true, on, &field.name)
                    });
                    show_place(ui, rect, &response);
                    if filled.is_some() {
                        paint_check(ui.painter(), rect, on, *radio, color_of(BACKGROUND));
                    }
                    let new = if on && !radio { OFF } else { state };
                    response.clicked().then(|| FieldValue::State(new.to_owned()))
                }
                (FieldKind::Text { multiline, max_length }, FieldValue::Text(text)) => {
                    let mut new = text.clone();
                    let edit = Edit { multiline: *multiline, max_length: *max_length };
                    write(ui, view, field, rect, id, &mut new, edit);
                    (new != *text).then_some(FieldValue::Text(new))
                }
                (FieldKind::Choice { editable, .. }, FieldValue::Text(text)) => {
                    let mut new = text.clone();
                    let mut button = rect;
                    if *editable {
                        button.min.x = button.max.x - rect.height().min(rect.width() / 2.0);
                        let rest = rect.with_max_x(button.min.x);
                        let edit = Edit { multiline: false, max_length: None };
                        write(ui, view, field, rest, id, &mut new, edit);
                    }
                    let changed = filled.is_some() && !editable;
                    choose(ui, view, field, button, id.with("options"), changed, &mut new);
                    (new != *text).then_some(FieldValue::Text(new))
                }
                _ => None,
            };
            if let Some(new) = new {
                self.leave_mark();
                self.pages.fill(index, field, new);
            }
        }
    }
}

/// Paints what the user wrote in the form of a page. The rest is in the picture of the page.
pub fn paint(painter: &Painter, view: PageView, files: &Files, choice: &PageChoice) {
    if choice.filled.is_empty() {
        return;
    }
    let Some((page, fields)) = files.fields(choice.origin) else { return };
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(view.rect));
    for field in &fields[page] {
        let rect = place(view, field);
        let Some(value) = choice.filled.get(&field.id) else { continue };
        match (&field.kind, value) {
            (FieldKind::Check { state, radio }, FieldValue::State(value)) => {
                paint_check(&painter, rect, state == value, *radio, Color32::WHITE);
            }
            (_, FieldValue::Text(text)) => {
                painter.rect_filled(rect.shrink(view.scale().max(1.0)), 0.0, Color32::WHITE);
                paint_text(&painter, view, field, shown(field, text));
            }
            _ => {}
        }
    }
}

/// Where a field is on the screen.
fn place(view: PageView, field: &Field) -> Rect {
    let [left, top, right, bottom] = field.area;
    Rect::from_two_pos(view.to_screen([left, top]), view.to_screen([right, bottom]))
}

/// What a value looks like. Lists can keep something else in the file.
fn shown<'a>(field: &'a Field, value: &'a str) -> &'a str {
    let FieldKind::Choice { options, .. } = &field.kind else { return value };
    options.iter().find(|(kept, _)| kept == value).map_or(value, |(_, shown)| shown)
}

/// The size of the letters on the page, as the new PDF will have it.
fn text_size(field: &Field, text: &str) -> f32 {
    field.size.unwrap_or_else(|| {
        if is_high(field) {
            return 12.0;
        }
        let [left, top, right, bottom] = field.area;
        let room = [right - left - 2.0 * SPACE, bottom - top - SPACE];
        let width = line_width(text, 1.0).max(0.01);
        (room[1] / assembler::LINE_HEIGHT).min(room[0] / width).max(4.0)
    })
}

/// Whether the text of a field starts at the top, and not in the middle.
fn is_high(field: &Field) -> bool {
    match field.kind {
        FieldKind::Text { multiline, .. } => multiline,
        _ => field.area[3] - field.area[1] > 2.5 * field.size.unwrap_or(12.0),
    }
}

fn align(field: &Field) -> Align {
    [Align::Min, Align::Center, Align::Max][usize::from(field.alignment.min(2))]
}

/// The keyboard can go to fields that are out of the view.
fn show_focused(ui: &Ui, rect: Rect, response: &egui::Response) {
    if response.gained_focus() {
        ui.scroll_to_rect(rect.expand(20.0), None);
    }
}

/// Shows that something can be done with a field.
fn show_place(ui: &Ui, rect: Rect, response: &egui::Response) {
    show_focused(ui, rect, response);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.hovered() || response.has_focus() {
        let stroke = Stroke::new(1.5, ui.visuals().selection.bg_fill);
        ui.painter().rect_stroke(rect, 0.0, stroke, StrokeKind::Outside);
    }
}

fn paint_check(painter: &Painter, rect: Rect, on: bool, radio: bool, background: Color32) {
    let side = rect.size().min_elem();
    let center = rect.center();
    // The border of the box is in the picture of the page.
    if radio {
        painter.circle_filled(center, side * 0.4, background);
        if on {
            painter.circle_filled(center, side * 0.22, INK);
        }
        return;
    }
    painter.rect_filled(rect.shrink(side * 0.1), 0.0, background);
    if on {
        let points = [(-0.3, 0.0), (-0.08, 0.25), (0.3, -0.28)];
        let points = points.map(|(x, y)| center + vec2(x, y) * side);
        painter.add(Shape::line(points.to_vec(), Stroke::new(side * 0.1, INK)));
    }
}

/// Paints the text of a field, turned as its page.
fn paint_text(painter: &Painter, view: PageView, field: &Field, text: &str) {
    let scale = view.scale();
    let [left, top, right, bottom] = field.area;
    let size = text_size(field, text) * scale;
    let width = (right - left - 2.0 * SPACE) * scale;
    let wrap = if matches!(field.kind, FieldKind::Text { multiline: true, .. }) {
        width
    } else {
        f32::INFINITY
    };
    let galley = painter.layout(text.to_owned(), font(size), INK, wrap);
    let room = vec2(width - galley.size().x, (bottom - top) * scale - galley.size().y);
    let down = if is_high(field) { SPACE } else { room.y.max(0.0) / 2.0 / scale };
    let across = align(field).to_factor() * room.x.max(0.0) / scale + SPACE;
    let start = view.to_screen([left + across, top + down]);
    let angle = f32::from(view.quarter_turns % 4) * std::f32::consts::FRAC_PI_2;
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(place(view, field)));
    painter.add(TextShape::new(start, galley, INK).with_angle(angle));
}

struct Edit {
    multiline: bool,
    max_length: Option<usize>,
}

/// Lets the user write in a field.
fn write(
    ui: &mut Ui,
    view: PageView,
    field: &Field,
    rect: Rect,
    id: egui::Id,
    text: &mut String,
    Edit { multiline, max_length }: Edit,
) {
    let scale = view.scale();
    // Lets see the border of the field.
    ui.painter().rect_filled(rect.shrink(scale), 0.0, color_of(BACKGROUND));
    let size = text_size(field, text) * scale;
    let edit = if multiline { TextEdit::multiline(text) } else { TextEdit::singleline(text) };
    let edit = edit
        .id(id)
        .font(font(size))
        .text_color(INK)
        .frame(egui::Frame::new().inner_margin(Vec2::splat(SPACE * scale)))
        .align(egui::Align2([align(field), if multiline { Align::Min } else { Align::Center }]))
        .char_limit(max_length.unwrap_or(usize::MAX))
        .desired_rows(1)
        .desired_width(rect.width())
        .min_size(rect.size());
    let mut place = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(id));
    place.shrink_clip_rect(rect);
    // Fields can be lower than the controls of the app.
    place.spacing_mut().interact_size = Vec2::ZERO;
    let response = if multiline {
        // Without its bars, which would take room from small fields.
        let area = ScrollArea::vertical()
            .id_salt(id)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        area.show(&mut place, |ui| ui.add(edit)).inner
    } else {
        place.put(rect, edit)
    };
    show_focused(ui, rect, &response);
    ui.ctx().accesskit_node_builder(id, |node| node.set_label(field.name.clone()));
    if response.has_focus() {
        let stroke = Stroke::new(1.5, ui.visuals().selection.bg_fill);
        ui.painter().rect_stroke(rect, 0.0, stroke, StrokeKind::Outside);
    }
    if !field.name.is_empty() && !response.has_focus() {
        response.on_hover_text(&field.name);
    }
}

/// Lets the user choose one of the options of a list. `rect` is where to click. `changed` is for
/// texts that are not the ones of the file, and have to be painted.
fn choose(
    ui: &mut Ui,
    view: PageView,
    field: &Field,
    rect: Rect,
    id: egui::Id,
    changed: bool,
    value: &mut String,
) {
    let FieldKind::Choice { options, .. } = &field.kind else { return };
    let response = ui.interact(rect, id, Sense::click());
    let text = shown(field, value);
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &field.name);
        info.current_text_value = Some(text.to_owned());
        info
    });
    if changed {
        ui.painter().rect_filled(rect.shrink(view.scale()), 0.0, color_of(BACKGROUND));
        paint_text(ui.painter(), view, field, text);
    }
    // An arrow at the right end.
    let side = (4.0 * view.scale()).min(rect.height() / 4.0);
    let tip =
        Pos2::new(rect.right() - 2.0 * side, rect.top() + rect.height().min(6.0 * side) / 2.0);
    let arrow = [vec2(-side, -side / 2.0), vec2(side, -side / 2.0), vec2(0.0, side / 2.0)];
    let arrow = arrow.map(|corner| tip + corner).to_vec();
    ui.painter().add(Shape::convex_polygon(arrow, INK.gamma_multiply(0.6), Stroke::NONE));
    show_place(ui, rect, &response);

    let mut chosen = None;
    Popup::menu(&response).show(|ui| {
        ui.set_min_width(rect.width());
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            // Nothing can be chosen too, even if the list doesn't have it.
            if !options.iter().any(|(kept, _)| kept.is_empty())
                && ui.selectable_label(value.is_empty(), "–").clicked()
            {
                chosen = Some(String::new());
            }
            for (kept, shown) in options {
                if ui.selectable_label(kept == value, shown).clicked() {
                    chosen = Some(kept.clone());
                }
            }
        });
    });
    if let Some(chosen) = chosen {
        *value = chosen;
    }
}
