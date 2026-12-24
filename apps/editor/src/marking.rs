//! Puts text, notes, images and drawings on the pages, and changes them.

use std::sync::Arc;

use assembler::{Color, Content, Ink, Mark, PageOrigin, Picture};
use eframe::egui::{
    self, Align2, Area, Color32, Context, CursorIcon, Id, Key, Modal, Order, PointerButton, Pos2,
    Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use language::{fill, texts};

use viewer::icons::{Icon, icon_button};

use crate::files::PageId;
use crate::form;
use crate::menus::Action;
use crate::page_view::{MarkPainter, PageView, color_of, paint_ink, put_corner};
use crate::{Editor, Message, View};

pub const COLORS: [Color; 5] =
    [[0, 0, 0], [20, 50, 160], [190, 20, 20], [0, 110, 50], [120, 120, 120]];
/// Light, because the text is seen through them.
const PEN_COLORS: [Color; 5] =
    [[255, 236, 64], [160, 240, 130], [140, 214, 255], [255, 170, 210], [255, 200, 110]];
const TEXT_SIZES: std::ops::RangeInclusive<f32> = 4.0..=200.0;
const WIDTHS: std::ops::RangeInclusive<f32> = 5.0..=5000.0;
/// The width of the area to sign, on the screen and on the page.
const PAD: Vec2 = vec2(480.0, 180.0);
const PAD_ON_PAGE: f32 = 200.0;

/// What a click on a page does.
#[derive(Default, Clone, PartialEq)]
pub enum Tool {
    /// Selects pages and marks.
    #[default]
    Select,
    Text,
    Note,
    Draw,
    /// Colors text, or any area where there is none.
    Highlight,
    /// Puts something that is ready: a signature or an image.
    Place(Content),
}

pub struct Marking {
    pub painter: MarkPainter,
    tool: Tool,
    /// The page and the mark on it.
    selected: Option<(usize, usize)>,
    /// The text of the selected mark should get the keyboard.
    focus: bool,
    /// What is being drawn, in points of its page.
    drawn: Option<(usize, Vec<Vec<[f32; 2]>>)>,
    /// Where a highlight started, in points of its page.
    pen: Option<(usize, [f32; 2])>,
    pad: Option<Pad>,
    text_size: f32,
    color: Color,
    ink_color: Color,
    thickness: f32,
    pen_color: Color,
}

impl Default for Marking {
    fn default() -> Self {
        Self {
            painter: MarkPainter::default(),
            tool: Tool::Select,
            selected: None,
            focus: false,
            drawn: None,
            pen: None,
            pad: None,
            text_size: 14.0,
            color: COLORS[0],
            ink_color: COLORS[1],
            thickness: 2.0,
            pen_color: PEN_COLORS[0],
        }
    }
}

/// The question for a signature.
#[derive(Default)]
struct Pad {
    strokes: Vec<Vec<[f32; 2]>>,
}

impl Marking {
    pub fn selected(&self) -> bool {
        self.selected.is_some()
    }

    /// Whether the next click on a page is for this action.
    pub fn uses(&self, action: Action) -> bool {
        match self.tool {
            Tool::Select => false,
            Tool::Text => action == Action::AddText,
            Tool::Note => action == Action::AddNote,
            Tool::Draw => action == Action::Draw,
            Tool::Highlight => action == Action::Highlight,
            Tool::Place(Content::Image { .. }) => action == Action::AddImage,
            Tool::Place(_) => action == Action::Sign,
        }
    }

    pub fn asking(&self) -> bool {
        self.pad.is_some()
    }

    /// Whether a change is still going on, so that it should not be undone in parts.
    pub fn busy(&self) -> bool {
        self.drawn.is_some()
    }

    /// Forgets the document, but not the colors and sizes that the user likes.
    pub fn reset(&mut self) {
        self.painter = MarkPainter::default();
        self.tool = Tool::Select;
        self.selected = None;
        self.drawn = None;
        self.pen = None;
        self.pad = None;
    }
}

impl Editor {
    /// Chooses what clicks do. What was being drawn is kept.
    pub fn choose_tool(&mut self, tool: Tool) {
        self.finish_drawing();
        self.leave_mark();
        self.message = match tool {
            Tool::Select => None,
            Tool::Draw => Some(Message::Done(texts().draw_hint.clone())),
            Tool::Highlight => Some(Message::Done(texts().highlight_hint.clone())),
            _ => Some(Message::Done(texts().place_hint.clone())),
        };
        if tool != Tool::Select {
            self.view = View::Column;
        }
        self.marking.pen = None;
        self.marking.tool = tool;
    }

    pub(crate) fn ask_signature(&mut self) {
        self.choose_tool(Tool::Select);
        self.marking.pad = Some(Pad::default());
    }

    /// Reads an image to put it on a page with the next click.
    pub fn place_image(&mut self, path: &std::path::Path, signature: bool) {
        if let Some(picture) = self.read_image(path) {
            let pixels = picture.dimensions().0 as f32;
            let width = if signature { PAD_ON_PAGE } else { (pixels * 0.75).min(300.0) };
            self.choose_tool(Tool::Place(Content::Image { picture, width }));
        }
    }

    /// Reads an image, or says why it can't be read.
    pub(crate) fn read_image(&mut self, path: &std::path::Path) -> Option<Arc<Picture>> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let text = match std::fs::read(path).map(Picture::read) {
            Ok(Some(picture)) => return Some(Arc::new(picture)),
            Ok(None) => fill(&texts().invalid_image, &[("name", &name)]),
            Err(error) => fill(&texts().cannot_read, &[("name", &name), ("error", &error)]),
        };
        self.message = Some(Message::Failed(text));
        None
    }

    pub(crate) fn choose_image(&mut self, signature: bool) {
        if let Some(path) = ask_for_image() {
            self.place_image(&path, signature);
        }
    }

    /// The page as it is on the screen, to put marks on it.
    pub(crate) fn page_view(&self, index: usize, rect: Rect) -> PageView {
        let choice = &self.pages.items()[index].choice;
        let (width, height) = self.files.size(choice.origin, 0);
        PageView { rect, size: vec2(width, height), quarter_turns: choice.quarter_turns }
    }

    /// Shows the marks of a page and lets the user change them. `page` is the response of the page
    /// itself. Returns whether a click on it is still for the page.
    pub(crate) fn marks(&mut self, ui: &mut Ui, index: usize, rect: Rect, page: Id) -> bool {
        let view = self.page_view(index, rect);
        let marks = self.pages.items()[index].choice.marks.clone();
        let origin = self.pages.items()[index].choice.origin;
        self.files.paint_highlights(ui.painter(), origin, view, &marks);
        let select = self.marking.tool == Tool::Select;
        let is_highlight = |mark: &Mark| matches!(mark.content, Content::Highlight { .. });
        if select {
            // First, because clicks are for what comes last.
            for (number, mark) in marks.iter().enumerate().filter(|(_, mark)| is_highlight(mark)) {
                self.mark(ui, view, (index, number), mark);
            }
            self.fields(ui, view, index);
        } else {
            form::paint(ui.painter(), view, &self.files, &self.pages.items()[index].choice);
        }
        self.marking.painter.paint(ui.painter(), view, &self.pages.items()[index].choice);
        if select {
            for (number, mark) in marks.iter().enumerate().filter(|(_, mark)| !is_highlight(mark)) {
                self.mark(ui, view, (index, number), mark);
            }
            return true;
        }
        // Over the page and its marks, so that clicks are only for the tool.
        let response = ui.interact(rect, page.with("tool"), Sense::click_and_drag());
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if self.marking.tool == Tool::Draw {
            self.draw(ui, view, index, &response);
            return false;
        }
        if self.marking.tool == Tool::Highlight {
            self.highlight(ui, view, index, &response);
            return false;
        }
        let content = match &self.marking.tool {
            Tool::Text => Content::Text {
                text: String::new(),
                size: self.marking.text_size,
                color: self.marking.color,
            },
            Tool::Note => Content::Note(String::new()),
            Tool::Place(content) => content.clone(),
            Tool::Select | Tool::Draw | Tool::Highlight => return false,
        };
        // A finger is already gone when its touch becomes a click.
        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        let Some(pointer) = pointer else { return false };
        let mut mark = view.place(content, pointer);
        let size = view.mark(&mark).size();
        // Images go with their middle at the pointer, and lines of text next to it.
        let offset = match self.marking.tool {
            Tool::Text => vec2(0.0, size.y / 2.0),
            _ => size / 2.0,
        };
        mark = view.place(mark.content, pointer - offset);
        if response.clicked() {
            self.marking.focus = matches!(self.marking.tool, Tool::Text | Tool::Note);
            self.marking.tool = Tool::Select;
            self.message = None;
            let marks = self.pages.marks_mut(index);
            marks.push(mark);
            let number = marks.len() - 1;
            self.pages.select_none();
            self.marking.selected = Some((index, number));
        } else if matches!(self.marking.tool, Tool::Place(_)) {
            self.marking.painter.paint_mark(ui.painter(), view, &mark, 0.6);
        }
        false
    }

    /// Selects, moves and resizes a mark.
    fn mark(&mut self, ui: &mut Ui, view: PageView, place: (usize, usize), mark: &Mark) {
        const HANDLE: f32 = 10.0;

        let id = ui.scope_id().with(("mark", place));
        // Thin things would be hard to hit.
        let rect = view.mark(mark).expand(3.0);
        // Highlights stay on their text.
        let fixed = matches!(mark.content, Content::Highlight { .. });
        let sense = if fixed { Sense::click() } else { Sense::click_and_drag() };
        let response = ui.interact(rect, id, sense);
        let name = describe(mark);
        let selected = self.marking.selected == Some(place);
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name));
        if response.hovered() {
            let icon = if fixed { CursorIcon::PointingHand } else { CursorIcon::Move };
            ui.ctx().set_cursor_icon(icon);
        }
        if (response.clicked() || response.drag_started()) && !selected {
            self.leave_mark();
            self.pages.select_none();
            // Leaving an empty text takes it away, which can change the number of this one.
            let marks = &self.pages.items()[place.0].choice.marks;
            let number = marks.iter().position(|other| other == mark);
            self.marking.selected = number.map(|number| (place.0, number));
        }
        if response.double_clicked() {
            self.marking.focus = true;
        }
        if response.dragged() && self.marking.selected == Some(place) {
            let start = view.to_page(rect.min);
            let end = view.to_page(rect.min + response.drag_delta());
            let mark = &mut self.pages.marks_mut(place.0)[place.1];
            mark.x += end[0] - start[0];
            mark.y += end[1] - start[1];
        }
        if let Content::Note(text) = &mark.content
            && !selected
            && !text.is_empty()
        {
            response.on_hover_text(text);
        }
        if !selected {
            return;
        }

        let stroke = Stroke::new(1.5, ui.visuals().selection.bg_fill);
        ui.painter().rect_stroke(rect, 0.0, stroke, StrokeKind::Outside);
        let (width, height) = mark.content_size();
        if fixed || matches!(mark.content, Content::Note(_)) || width <= 0.0 {
            return;
        }
        let corner = view.to_screen(mark.to_page([width, height]));
        let handle = Rect::from_center_size(corner, Vec2::splat(HANDLE));
        let response = ui.interact(handle.expand(3.0), id.with("handle"), Sense::drag());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &texts().resize));
        ui.painter().rect(handle, 2.0, Color32::WHITE, stroke, StrokeKind::Middle);
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
        }
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let mark = &mut self.pages.marks_mut(place.0)[place.1];
            resize(mark, view.to_page(pointer));
        }
    }

    /// Draws a line while the button is pressed.
    fn draw(&mut self, ui: &Ui, view: PageView, index: usize, response: &egui::Response) {
        let pressed = response.is_pointer_button_down_on()
            && ui.input(|input| input.pointer.button_down(PointerButton::Primary));
        if pressed && let Some(pointer) = response.interact_pointer_pos() {
            if self.marking.drawn.as_ref().is_some_and(|(page, _)| *page != index) {
                // Each page has its own drawing.
                self.finish_drawing();
            }
            let (_, strokes) = self.marking.drawn.get_or_insert_with(|| (index, Vec::new()));
            let started = ui.input(|input| input.pointer.primary_pressed());
            add_point(strokes, started, view.to_page(pointer), 0.5 / view.scale());
        }
        if let Some((page, strokes)) = &self.marking.drawn
            && *page == index
        {
            let thickness = self.marking.thickness * view.scale();
            let stroke = Stroke::new(thickness, color_of(self.marking.ink_color));
            for points in strokes {
                let points = points.iter().map(|point| view.to_screen(*point)).collect();
                paint_ink(ui.painter(), points, stroke);
            }
        }
    }

    /// Highlights from where the button was pressed to where it is.
    fn highlight(&mut self, ui: &Ui, view: PageView, index: usize, response: &egui::Response) {
        let page = self.pages.items()[index].choice.origin;
        let color = self.marking.pen_color;
        // Ask for it now, so that it is there when it is needed.
        let text = self.files.text(page);
        if response.hovered() && text.is_some_and(|text| text.glyph_count() > 0) {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        let pointer = response.interact_pointer_pos();
        if response.double_clicked()
            && let Some([x, y]) = pointer.map(|pointer| view.to_page(pointer))
            && let Some(text) = self.files.text(page)
            && let Some(glyph) = text.glyph_at(x, y)
        {
            let areas = text.rects(text.word_at(glyph)).into_iter().map(area_of).collect();
            self.pages.marks_mut(index).extend(Mark::highlight(areas, color));
        }
        if response.drag_started()
            && let Some(start) = ui.input(|input| input.pointer.press_origin()).or(pointer)
        {
            self.marking.pen = Some((index, view.to_page(start)));
        }
        let Some((_, start)) = self.marking.pen.filter(|(page, _)| *page == index) else { return };
        let mark = pointer.and_then(|pointer| {
            let end = view.to_page(view.rect.clamp(pointer));
            Mark::highlight(self.highlighted(page, start, end), color)
        });
        if response.drag_stopped() {
            self.marking.pen = None;
            self.pages.marks_mut(index).extend(mark);
        } else if let Some(mark) = mark {
            self.files.paint_highlights(ui.painter(), page, view, &[mark]);
        }
    }

    /// The text from one point to another, or all that is between them if there is none near.
    fn highlighted(&mut self, page: PageId, start: [f32; 2], end: [f32; 2]) -> Vec<[f32; 4]> {
        // How far from the text one can start, across and down.
        const NEAR: [f32; 2] = [40.0, 8.0];

        if let PageOrigin::Source { .. } = page {
            let Some(text) = self.files.text(page) else { return Vec::new() };
            let is_near = |line: engine::Rect| {
                (line.left - NEAR[0]..line.right + NEAR[0]).contains(&start[0])
                    && (line.top - NEAR[1]..line.bottom + NEAR[1]).contains(&start[1])
            };
            if text.rects(0..text.glyph_count()).into_iter().any(is_near) {
                let [a, b] = [start, end].map(|[x, y]| text.boundary_at(x, y));
                return text.rects(a.min(b)..a.max(b)).into_iter().map(area_of).collect();
            }
        }
        vec![[
            start[0].min(end[0]),
            start[1].min(end[1]),
            start[0].max(end[0]),
            start[1].max(end[1]),
        ]]
    }

    /// Makes a mark of the lines that have been drawn.
    fn finish_drawing(&mut self) {
        let Some((page, strokes)) = self.marking.drawn.take() else { return };
        let Some((ink, [x, y], width)) = Ink::new(strokes, self.marking.thickness) else { return };
        let content = Content::Drawing { ink: Arc::new(ink), width, color: self.marking.ink_color };
        self.pages.marks_mut(page).push(Mark { x, y, quarter_turns: 0, content });
    }

    /// Ends the changes to a mark. Texts without letters are of no use, so they go away.
    pub(crate) fn leave_mark(&mut self) {
        let Some((page, number)) = self.marking.selected.take() else { return };
        let is_empty = |mark: &Mark| match &mark.content {
            Content::Text { text, .. } | Content::Note(text) => text.trim().is_empty(),
            _ => false,
        };
        let marks = self.pages.items().get(page).map(|item| &item.choice.marks);
        if marks.and_then(|marks| marks.get(number)).is_some_and(is_empty) {
            self.pages.marks_mut(page).remove(number);
        }
    }

    pub(crate) fn remove_mark(&mut self) {
        if let Some((page, number)) = self.marking.selected.take() {
            self.pages.marks_mut(page).remove(number);
        }
    }

    /// Shows what floats over the pages: the options of the selected mark, of the drawing, and the
    /// question for a signature.
    pub(crate) fn mark_options(&mut self, ui: &Ui, place: Rect, selected: Option<Rect>) {
        if matches!(self.marking.tool, Tool::Draw | Tool::Highlight) {
            self.drawing_options(ui.ctx(), place);
        }
        if let Some(rect) = selected {
            self.selection_options(ui, place, rect);
        }
        // Escape in a text only leaves the text.
        let escape = !ui.ctx().text_edit_focused() && !self.asking();
        if escape && ui.input(|input| input.key_pressed(Key::Escape)) {
            self.choose_tool(Tool::Select);
        }
    }

    fn selection_options(&mut self, ui: &Ui, place: Rect, rect: Rect) {
        let Some((page, number)) = self.marking.selected else { return };
        let Some(mark) = self.pages.items()[page].choice.marks.get(number) else { return };
        let mut changed = mark.clone();
        let mut remove = false;
        let focus = std::mem::take(&mut self.marking.focus);
        // Below the mark, or above if there is no room.
        let (at, pivot) = if rect.bottom() + 150.0 < place.bottom() {
            (rect.left_bottom() + vec2(0.0, 10.0), Align2::LEFT_TOP)
        } else {
            (rect.left_top() - vec2(0.0, 10.0), Align2::LEFT_BOTTOM)
        };
        Area::new(Id::unique("mark options"))
            .order(Order::Middle)
            .fixed_pos(at)
            .pivot(pivot)
            .constrain_to(place)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    if let Content::Text { text, .. } | Content::Note(text) = &mut changed.content {
                        let edit = egui::TextEdit::multiline(text)
                            .hint_text(&texts().write_here)
                            .desired_rows(2)
                            .desired_width(280.0);
                        let edit = ui.add(edit);
                        if focus {
                            edit.request_focus();
                        }
                    }
                    ui.horizontal(|ui| {
                        match &mut changed.content {
                            Content::Text { size, color, .. } => {
                                let drag = egui::DragValue::new(size)
                                    .range(TEXT_SIZES)
                                    .speed(0.2)
                                    .max_decimals(1);
                                ui.add(drag).on_hover_text(&texts().text_size);
                                colors(ui, &COLORS, color);
                                self.marking.text_size = *size;
                                self.marking.color = *color;
                            }
                            Content::Drawing { color, .. } => {
                                colors(ui, &COLORS, color);
                                self.marking.ink_color = *color;
                            }
                            Content::Highlight { color, .. } => {
                                colors(ui, &PEN_COLORS, color);
                                self.marking.pen_color = *color;
                            }
                            Content::Image { picture, .. } => {
                                let button = ui.button(&texts().remove_paper);
                                if button.on_hover_text(&texts().remove_paper_hint).clicked() {
                                    *picture = Arc::new(picture.without_paper());
                                }
                            }
                            Content::Note(_) => {}
                        }
                        remove = icon_button(ui, true, Icon::Remove, &texts().remove).clicked();
                    });
                });
            });
        if remove {
            self.remove_mark();
        } else if changed != *mark {
            // The first line stays where it is when the size of a turned mark changes.
            let corner = mark.to_page([0.0, 0.0]);
            put_corner(&mut changed, corner);
            self.pages.marks_mut(page)[number] = changed;
        }
    }

    fn drawing_options(&mut self, ctx: &Context, place: Rect) {
        let mut done = false;
        Area::new(Id::unique("drawing options"))
            .order(Order::Middle)
            .fixed_pos(place.center_top() + vec2(0.0, 12.0))
            .pivot(Align2::CENTER_TOP)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if self.marking.tool == Tool::Highlight {
                            colors(ui, &PEN_COLORS, &mut self.marking.pen_color);
                            done = ui.button(&texts().done).clicked();
                            return;
                        }
                        colors(ui, &COLORS, &mut self.marking.ink_color);
                        let drag = egui::DragValue::new(&mut self.marking.thickness)
                            .range(0.5..=30.0)
                            .speed(0.1)
                            .max_decimals(1);
                        ui.add(drag).on_hover_text(&texts().thickness);
                        if let Some((_, strokes)) = &mut self.marking.drawn
                            && ui.button(&texts().clear).clicked()
                        {
                            strokes.clear();
                        }
                        done = ui.button(&texts().done).clicked();
                    });
                });
            });
        if done || ctx.input(|input| input.key_pressed(Key::Enter)) {
            self.choose_tool(Tool::Select);
        }
    }

    /// Asks for a signature, drawn by hand or as an image.
    pub(crate) fn signature(&mut self, ctx: &Context) {
        let Some(pad) = &mut self.marking.pad else { return };
        let (mut accept, mut cancel, mut image) = (false, false, false);
        let color = &mut self.marking.ink_color;
        let modal = Modal::new(Id::unique("signature")).show(ctx, |ui| {
            ui.heading(&texts().signature);
            ui.label(&texts().signature_hint);
            let (response, painter) = ui.allocate_painter(PAD, Sense::click_and_drag());
            let rect = response.rect;
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Canvas, true, &texts().signature_hint)
            });
            painter.rect_filled(rect, 4.0, Color32::WHITE);
            let line = rect.bottom() - 40.0;
            let gray = Stroke::new(1.0, Color32::LIGHT_GRAY);
            painter.hline(rect.left() + 24.0..=rect.right() - 24.0, line, gray);
            if response.is_pointer_button_down_on()
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let started = ui.input(|input| input.pointer.primary_pressed());
                let point = rect.clamp(pointer) - rect.min;
                add_point(&mut pad.strokes, started, point.into(), 0.5);
            }
            for points in &pad.strokes {
                let points = points.iter().map(|point| rect.min + Vec2::from(*point)).collect();
                paint_ink(&painter, points, Stroke::new(PAD_THICKNESS, color_of(*color)));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let any = !pad.strokes.is_empty();
                accept = ui.add_enabled(any, egui::Button::new(&texts().use_signature)).clicked();
                if ui.add_enabled(any, egui::Button::new(&texts().clear)).clicked() {
                    pad.strokes.clear();
                }
                image = ui.button(&texts().use_image).clicked();
                cancel = ui.button(&texts().cancel).clicked();
                colors(ui, &COLORS, color);
            });
        });
        let color = *color;
        if accept {
            let strokes = std::mem::take(&mut pad.strokes);
            self.marking.pad = None;
            if let Some((ink, _, width)) = Ink::new(strokes, PAD_THICKNESS) {
                let width = width * PAD_ON_PAGE / PAD.x;
                let content = Content::Drawing { ink: Arc::new(ink), width, color };
                self.choose_tool(Tool::Place(content));
            }
        } else if image {
            self.marking.pad = None;
            self.chosen.set(Action::SignatureImage);
        } else if cancel || modal.should_close() {
            self.marking.pad = None;
        }
    }

    /// Where the selected mark is on the screen, if its page is this one.
    pub(crate) fn selected_mark(&self, index: usize, rect: Rect) -> Option<Rect> {
        let (page, number) = self.marking.selected.filter(|(page, _)| *page == index)?;
        let mark = self.pages.items()[page].choice.marks.get(number)?;
        Some(self.page_view(index, rect).mark(mark))
    }
}

const PAD_THICKNESS: f32 = 3.5;

/// Adds a point to the last line, or starts another one. Points too near to the last are left out.
fn add_point(strokes: &mut Vec<Vec<[f32; 2]>>, start: bool, point: [f32; 2], distance: f32) {
    if start || strokes.is_empty() {
        strokes.push(vec![point]);
        return;
    }
    let stroke = strokes.last_mut().expect("there is one");
    let is_far =
        stroke.last().is_none_or(|last| Pos2::from(*last).distance(point.into()) > distance);
    if is_far {
        stroke.push(point);
    }
}

/// Makes a mark as big as it takes to reach a point of the page. Its first corner stays.
fn resize(mark: &mut Mark, point: [f32; 2]) {
    let corner = mark.to_page([0.0, 0.0]);
    let reach = |axis: [f32; 2]| {
        let end = mark.to_page(axis);
        let along = pos2(end[0], end[1]) - Pos2::from(corner);
        along.dot(Pos2::from(point) - Pos2::from(corner))
    };
    let (width, height) = mark.content_size();
    let factor = (reach([1.0, 0.0]) / width).max(reach([0.0, 1.0]) / height).max(0.0);
    match &mut mark.content {
        Content::Text { size, .. } => {
            let new = (*size * factor).clamp(*TEXT_SIZES.start(), *TEXT_SIZES.end());
            *size = (new * 2.0).round() / 2.0;
        }
        Content::Image { width, .. } | Content::Drawing { width, .. } => {
            *width = (*width * factor).clamp(*WIDTHS.start(), *WIDTHS.end());
        }
        Content::Note(_) | Content::Highlight { .. } => {}
    }
    put_corner(mark, corner);
}

pub fn ask_for_image() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().add_filter(&texts().images, &["png", "jpg", "jpeg"]).pick_file()
}

/// Buttons to choose a color.
pub fn colors(ui: &mut Ui, palette: &[Color], chosen: &mut Color) {
    for &color in palette {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
        let selected = *chosen == color;
        let [red, green, blue] = color;
        let name = format!("{} #{red:02x}{green:02x}{blue:02x}", texts().color);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, &name)
        });
        let ring = if selected { ui.visuals().strong_text_color() } else { Color32::GRAY };
        let stroke = Stroke::new(if selected { 2.5 } else { 1.0 }, ring);
        ui.painter().circle(rect.center(), 7.0, color_of(color), stroke);
        if response.clicked() {
            *chosen = color;
        }
    }
}

fn area_of(rect: engine::Rect) -> [f32; 4] {
    [rect.left, rect.top, rect.right, rect.bottom]
}

/// How a mark is called for screen readers.
fn describe(mark: &Mark) -> String {
    match &mark.content {
        Content::Text { text, .. } => text.clone(),
        Content::Note(text) => format!("{}: {text}", texts().note),
        Content::Image { .. } => texts().image.clone(),
        Content::Drawing { .. } => texts().drawing.clone(),
        Content::Highlight { .. } => texts().highlight.clone(),
    }
}
