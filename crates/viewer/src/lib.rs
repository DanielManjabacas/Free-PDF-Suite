//! The document view that the apps of the suite share.

pub mod icons;
mod layout;
mod outline;
mod password;
pub mod style;
mod worker;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use egui::{
    Align, Color32, ColorImage, Context, Key, KeyboardShortcut, Modifiers, Pos2, Rect, RichText,
    ScrollArea, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, pos2, vec2,
};
use engine::{PageImage, PageSize, PageText, Place};
use language::{texts, with_ctrl};

pub use password::{PasswordAnswer, PasswordPrompt};

use icons::{Icon, icon_button};
use layout::{Anchor, Layout, MARGIN};
use outline::Outline;
use worker::{Command, Event, TextPosition, glyphs_between};

const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.1..=8.0;
const ZOOM_STEP: f32 = 1.25;
/// At 100 %, a page has its real size on a screen with 96 points per inch.
const POINTS_PER_PAGE_POINT: f32 = 96.0 / 72.0;
/// How many pages to keep ready before and after the visible ones.
const PAGES_AHEAD: usize = 1;

const FIND: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
const ZOOM_IN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Plus);
const ZOOM_IN_ALTERNATIVE: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Equals);
const ZOOM_OUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Minus);
const SELECT_ALL: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::A);
const GO_TO_PAGE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::G);
const OUTLINE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::B);
const ZOOM_RESET: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0);

/// Shows a PDF: its pages, and the controls to move through it, zoom and search.
pub struct Viewer {
    commands: Sender<Command>,
    events: Receiver<Event>,
    document: Option<DocumentView>,
    opening: bool,
    error: Option<String>,
    /// The protected file and the question for its password.
    password: Option<(PathBuf, PasswordPrompt)>,
    last_search_id: u64,
}

struct DocumentView {
    path: PathBuf,
    sizes: Vec<PageSize>,
    zoom: f32,
    fit_width: bool,
    images: HashMap<usize, DrawnPage>,
    texts: HashMap<usize, Arc<PageText>>,
    selection: Option<Selection>,
    /// The last list of pages sent to the worker, and their scale.
    requested: (Vec<usize>, f32),
    /// The layout scale and the visible area of the last frame.
    shown_scale: f32,
    center: Option<Anchor>,
    current_page: usize,
    /// What the user types to go to a page, while they do.
    page_input: Option<String>,
    /// The place at the top of the window.
    position: Place,
    outline: Outline,
    show_outline: bool,
    go_to: Option<Target>,
    search: Search,
}

/// Selected text. The end can be before the start.
#[derive(Clone, Copy)]
struct Selection {
    start: TextPosition,
    end: TextPosition,
}

impl Selection {
    /// Both places in the order of the document, or nothing if they are the same.
    fn ordered(self) -> Option<(TextPosition, TextPosition)> {
        let (start, end) = (self.start.min(self.end), self.start.max(self.end));
        (start != end).then_some((start, end))
    }
}

struct DrawnPage {
    scale: f32,
    /// Missing if the page could not be drawn.
    texture: Option<TextureHandle>,
}

#[derive(Clone, Copy)]
enum Target {
    /// Put this place at the top of the window.
    Top(Place),
    /// Put this part of a page in the middle of the window.
    Middle { page: usize, rect: engine::Rect },
}

impl Target {
    fn page(page: usize) -> Self {
        Self::Top(Place { page, top: 0.0 })
    }
}

#[derive(Default)]
struct Search {
    query: String,
    id: u64,
    pages_done: usize,
    matches: Vec<Match>,
    current: Option<usize>,
}

struct Match {
    page: usize,
    rects: Vec<engine::Rect>,
}

impl Viewer {
    pub fn new(ctx: &Context) -> Self {
        // Ctrl with + and - changes the size of the pages, not of the controls.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        let ctx = ctx.clone();
        let (commands, events) = worker::start(move || ctx.request_repaint());
        Self {
            commands,
            events,
            document: None,
            opening: false,
            error: None,
            password: None,
            last_search_id: 0,
        }
    }

    pub fn open(&mut self, path: PathBuf) {
        self.open_with_password(path, String::new());
    }

    fn open_with_password(&mut self, path: PathBuf, password: String) {
        self.opening = true;
        self.error = None;
        self.password = None;
        self.send(Command::Open { path, password });
    }

    /// The file on display.
    pub fn path(&self) -> Option<&Path> {
        self.document.as_ref().map(|document| document.path.as_path())
    }

    /// Shows the controls. Call it before `show`, also if there is no document.
    pub fn toolbar(&mut self, ui: &mut Ui) {
        self.receive(ui.ctx());
        let Some(document) = &mut self.document else {
            return;
        };
        document.outline_control(ui);
        ui.separator();
        document.zoom_controls(ui);
        ui.separator();
        if document.search_controls(ui) {
            self.last_search_id += 1;
            document.search.restart(self.last_search_id);
            let search = &document.search;
            let command = Command::Search { id: search.id, query: search.query.clone() };
            self.send(command);
        }
    }

    /// Shows the pages in the remaining space.
    pub fn show(&mut self, ui: &mut Ui) {
        if let Some(error) = &self.error {
            ui.vertical_centered(|ui| {
                ui.add_space(MARGIN);
                ui.colored_label(ui.visuals().error_fg_color, error);
                ui.add_space(MARGIN);
            });
        }
        if let Some(document) = &mut self.document {
            document.panels(ui);
            let (draw, copy) = document.show_pages(ui);
            draw.into_iter().chain(copy).for_each(|command| self.send(command));
        } else if self.opening {
            ui.centered_and_justified(|ui| ui.spinner());
        } else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(&texts().drop_here).heading());
            });
        }
        self.password_prompt(ui.ctx());
    }

    fn send(&self, command: Command) {
        self.commands.send(command).expect("the document thread runs as long as the viewer");
    }

    fn receive(&mut self, ctx: &Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Opened { path, sizes } => {
                    self.opening = false;
                    self.document = Some(DocumentView::new(path, sizes));
                }
                Event::Outline(items) => {
                    if let Some(document) = &mut self.document {
                        document.outline = Outline::new(items);
                        document.show_outline = !document.outline.is_empty();
                    }
                }
                Event::PasswordNeeded { path, wrong } => {
                    self.opening = false;
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let prompt = PasswordPrompt::new(name.into_owned(), wrong);
                    self.password = Some((path, prompt));
                }
                Event::OpenFailed(error) => {
                    self.opening = false;
                    self.error = Some(error);
                }
                Event::Drawn { page, scale, image } => {
                    if let Some(document) = &mut self.document {
                        let texture = image.map(|image| load_texture(ctx, page, &image));
                        document.images.insert(page, DrawnPage { scale, texture });
                    }
                }
                Event::Text { page, text } => {
                    if let Some(document) = &mut self.document {
                        document.texts.insert(page, text);
                    }
                }
                Event::Copied(text) => ctx.copy_text(text),
                Event::Searched { id, page, matches } => {
                    if let Some(document) = &mut self.document
                        && document.search.id == id
                    {
                        document.add_matches(page, matches);
                    }
                }
            }
        }
    }

    fn password_prompt(&mut self, ctx: &Context) {
        let Some((path, prompt)) = &mut self.password else { return };
        match prompt.show(ctx) {
            Some(PasswordAnswer::Password(password)) => {
                let path = std::mem::take(path);
                self.open_with_password(path, password);
            }
            Some(PasswordAnswer::Cancelled) => self.password = None,
            None => {}
        }
    }
}

fn load_texture(ctx: &Context, page: usize, image: &PageImage) -> TextureHandle {
    let size = [image.width, image.height];
    let image = ColorImage::from_rgba_premultiplied(size, &image.rgba);
    ctx.load_texture(format!("page {page}"), image, TextureOptions::LINEAR)
}

impl DocumentView {
    fn new(path: PathBuf, sizes: Vec<PageSize>) -> Self {
        Self {
            path,
            sizes,
            zoom: 1.0,
            fit_width: true,
            images: HashMap::new(),
            texts: HashMap::new(),
            selection: None,
            requested: (Vec::new(), 0.0),
            shown_scale: 0.0,
            center: None,
            current_page: 0,
            page_input: None,
            position: Place { page: 0, top: 0.0 },
            outline: Outline::default(),
            show_outline: false,
            go_to: Some(Target::page(0)),
            search: Search::default(),
        }
    }

    fn outline_control(&mut self, ui: &mut Ui) {
        let enabled = !self.outline.is_empty();
        let button = ui
            .add_enabled(enabled, egui::Button::selectable(self.show_outline, &texts().outline))
            .on_hover_text(with_ctrl(&texts().outline_hint, "B"))
            .on_disabled_hover_text(&texts().no_outline);
        let keys = ui.input_mut(|input| input.consume_shortcut(&OUTLINE));
        if button.clicked() || (keys && enabled) {
            self.show_outline ^= true;
        }
    }

    /// Shows the chapters at the side and the page counter below, and leaves the rest free.
    fn panels(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("pages").show(ui, |ui| self.page_controls(ui));
        if self.show_outline {
            let panel = egui::Panel::left("outline").default_size(240.0).size_range(140.0..=500.0);
            let clicked = panel.show(ui, |ui| {
                ui.add_space(4.0);
                ui.strong(&texts().outline);
                ui.separator();
                self.outline.show(ui, self.position)
            });
            if let Some(place) = clicked.inner {
                self.go_to = Some(Target::Top(place));
            }
        }
    }

    fn page_controls(&mut self, ui: &mut Ui) {
        // The width is only known once the controls have been laid out, so use the last one.
        let id = ui.scope_id().with("width");
        let width = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(330.0);
        let last = self.sizes.len() - 1;
        let mut page = None;
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            let controls = ui.scope(|ui| {
                let mut button = |ui: &mut Ui, enabled, icon, label, target| {
                    if icon_button(ui, enabled, icon, label).clicked() {
                        page = Some(target);
                    }
                };
                let current = self.current_page;
                button(ui, current > 0, Icon::First, &texts().first_page, 0);
                button(
                    ui,
                    current > 0,
                    Icon::Previous,
                    &texts().previous_page,
                    current.saturating_sub(1),
                );
                let typed = self.page_box(ui);
                button(ui, current < last, Icon::Next, &texts().next_page, current + 1);
                button(ui, current < last, Icon::Last, &texts().last_page, last);
                page = page.or(typed);
            });
            let width = controls.response.rect.width();
            ui.data_mut(|data| data.insert_temp(id, width));
        });
        ui.add_space(2.0);
        if let Some(page) = page {
            self.go_to = Some(Target::page(page));
        }
    }

    /// Shows the number of the page in a box, and returns the page that the user types there.
    fn page_box(&mut self, ui: &mut Ui) -> Option<usize> {
        let count = self.sizes.len();
        let label = ui.label(&texts().page);
        let mut text =
            self.page_input.clone().unwrap_or_else(|| (self.current_page + 1).to_string());
        let input = egui::TextEdit::singleline(&mut text)
            .desired_width(44.0)
            .align(egui::Align2::CENTER_CENTER)
            .show(ui);
        let mut state = input.state;
        let input = input.response.response.labelled_by(label.id);
        ui.label(format!("/ {count}"));

        if ui.input_mut(|input| input.consume_shortcut(&GO_TO_PAGE)) {
            input.request_focus();
        }
        if input.gained_focus() {
            // Select the number, so that typing replaces it.
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(text.chars().count()),
            );
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), input.id);
        }
        let mut page = None;
        if input.lost_focus() {
            if ui.input(|input| input.key_pressed(Key::Enter)) {
                page = text.trim().parse::<usize>().ok().map(|page| page.clamp(1, count) - 1);
            }
            self.page_input = None;
        } else if input.has_focus() {
            self.page_input = Some(text);
        }
        input.on_hover_text(with_ctrl(&texts().go_to_page_hint, "G"));
        page
    }

    fn zoom_controls(&mut self, ui: &mut Ui) {
        let mut factor = ui.input(egui::InputState::zoom_delta);
        let zoom_out = ui.button("-").on_hover_text(with_ctrl(&texts().zoom_out, "-")).clicked();
        if zoom_out || ui.input_mut(|input| input.consume_shortcut(&ZOOM_OUT)) {
            factor /= ZOOM_STEP;
        }
        let percent = format!("{:.0} %", self.zoom * 100.0);
        let reset =
            ui.button(percent).on_hover_text(with_ctrl(&texts().actual_size, "0")).clicked();
        let zoom_in = ui.button("+").on_hover_text(with_ctrl(&texts().zoom_in, "+")).clicked();
        let zoom_in_keys = ui.input_mut(|input| {
            input.consume_shortcut(&ZOOM_IN) || input.consume_shortcut(&ZOOM_IN_ALTERNATIVE)
        });
        if zoom_in || zoom_in_keys {
            factor *= ZOOM_STEP;
        }
        if factor != 1.0 {
            self.zoom = (self.zoom * factor).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
            self.fit_width = false;
        }
        if reset || ui.input_mut(|input| input.consume_shortcut(&ZOOM_RESET)) {
            self.zoom = 1.0;
            self.fit_width = false;
        }
        ui.toggle_value(&mut self.fit_width, &texts().fit_width);
    }

    /// Returns whether to start a new search.
    fn search_controls(&mut self, ui: &mut Ui) -> bool {
        let input = ui.add(
            egui::TextEdit::singleline(&mut self.search.query)
                .hint_text(with_ctrl(&texts().search, "F"))
                .desired_width(160.0),
        );
        if ui.input_mut(|input| input.consume_shortcut(&FIND)) {
            input.request_focus();
        }
        let entered = input.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if entered {
            // Keep the focus, so that Enter can be pressed again for the next match.
            input.request_focus();
        }
        if !self.search.query.trim().is_empty() {
            let count = self.search.matches.len();
            let enabled = count > 0;
            let previous = ui.add_enabled(enabled, egui::Button::new(&texts().previous)).clicked();
            let next = ui.add_enabled(enabled, egui::Button::new(&texts().next)).clicked();
            let (keys, shift) =
                ui.input(|input| (input.key_pressed(Key::F3) || entered, input.modifiers.shift));
            if previous || (keys && shift) {
                self.step_match(count.saturating_sub(1));
            } else if next || keys {
                self.step_match(1);
            }
            ui.label(match self.search.current {
                Some(current) => format!("{} / {count}", current + 1),
                None if self.search.pages_done < self.sizes.len() => texts().searching.clone(),
                None => texts().no_results.clone(),
            });
        }
        input.changed()
    }

    fn step_match(&mut self, step: usize) {
        if let Some(current) = self.search.current {
            self.select_match((current + step) % self.search.matches.len());
        }
    }

    fn select_match(&mut self, index: usize) {
        let found = &self.search.matches[index];
        self.go_to = Some(match found.rects.first() {
            Some(&rect) => Target::Middle { page: found.page, rect },
            None => Target::page(found.page),
        });
        self.search.current = Some(index);
    }

    fn add_matches(&mut self, page: usize, matches: Vec<Vec<engine::Rect>>) {
        let first_new = self.search.matches.len();
        self.search.pages_done = page + 1;
        self.search.matches.extend(matches.into_iter().map(|rects| Match { page, rects }));
        // Go to the first match from the page on display, or to the first one of all.
        if self.search.current.is_none() && !self.search.matches.is_empty() {
            if page >= self.current_page && first_new < self.search.matches.len() {
                self.select_match(first_new);
            } else if self.search.pages_done == self.sizes.len() {
                self.select_match(0);
            }
        }
    }

    /// Returns a command if other pages have to be drawn, and one if text has to be copied.
    fn show_pages(&mut self, ui: &mut Ui) -> (Option<Command>, Option<Command>) {
        let view = ui.available_size();
        if self.fit_width {
            let widest = self.sizes.iter().map(|size| size.width).fold(0.0, f32::max);
            let width = view.x - 2.0 * MARGIN - ui.spacing().scroll.allocated_width();
            self.zoom = (width / widest / POINTS_PER_PAGE_POINT)
                .clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        }
        let scale = self.zoom * POINTS_PER_PAGE_POINT;
        let min_width = view.x - ui.spacing().scroll.allocated_width();
        let layout = Layout::new(&self.sizes, scale, min_width);

        let mut scroll_area = ScrollArea::both().auto_shrink(false);
        if let Some(offset) = self.new_offset(&layout, scale, view) {
            scroll_area = scroll_area.scroll_offset(offset.max(Vec2::ZERO));
        }
        let background = style::page_background(ui.visuals());
        ui.painter().rect_filled(ui.available_rect_before_wrap(), 0.0, background);
        let output = scroll_area.show_viewport(ui, |ui, viewport| {
            scroll_with_keys(ui, view);
            let (area, response) =
                ui.allocate_exact_size(layout.size(), egui::Sense::click_and_drag());
            let copy = self.select_text(ui, &response, &layout, area.min.to_vec2(), scale);
            let visible = layout.visible(viewport.top(), viewport.bottom());
            for page in visible.clone() {
                let rect = layout.page(page).translate(area.min.to_vec2());
                self.show_page(ui, page, rect, scale);
            }
            (visible, copy)
        });

        let (visible, copy) = output.inner;
        let offset = output.state.clamped_offset();
        self.shown_scale = scale;
        self.center = Some(layout.anchor((offset + view / 2.0).to_pos2()));
        let top = layout.anchor(pos2(0.0, offset.y + 2.0 * MARGIN));
        let height = self.sizes[top.page].height;
        self.position = Place { page: top.page, top: (top.height() * height).max(0.0) };
        // The page that takes up the upper part of the window is the current one.
        self.current_page = layout.page_at(offset.y + view.y / 3.0);
        (self.pages_to_draw(ui.ctx(), visible, scale), copy)
    }

    /// Follows the pointer and the keyboard. Returns a command if text has to be copied.
    fn select_text(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        layout: &Layout,
        origin: Vec2,
        scale: f32,
    ) -> Option<Command> {
        // The page at a point, its text if it has been read, and the point in units of the page.
        let locate = |texts: &HashMap<usize, Arc<PageText>>, point: Pos2| {
            let point = point - origin;
            let page = layout.page_at(point.y);
            let place = (point - layout.page(page).min) / scale;
            texts.get(&page).cloned().map(|text| (page, text, place))
        };
        let boundary = |texts: &HashMap<usize, Arc<PageText>>, point: Pos2| {
            let (page, text, place) = locate(texts, point)?;
            Some(TextPosition { page, glyph: text.boundary_at(place.x, place.y) })
        };

        let over = response.hover_pos().and_then(|point| {
            let (page, text, place) = locate(&self.texts, point)?;
            let glyph = text.glyph_at(place.x, place.y)?;
            Some((page, text.word_at(glyph)))
        });
        if over.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }

        if response.double_clicked() {
            self.selection = over.map(|(page, word)| Selection {
                start: TextPosition { page, glyph: word.start },
                end: TextPosition { page, glyph: word.end },
            });
        } else if response.clicked() {
            self.selection = None;
        } else if response.drag_started_by(egui::PointerButton::Primary) {
            // The pointer has already moved a little when a drag is recognized.
            let origin = ui.input(|input| input.pointer.press_origin());
            self.selection = origin
                .and_then(|point| boundary(&self.texts, point))
                .map(|place| Selection { start: place, end: place });
        }
        // The pointer can still move in the frame in which the button is released.
        let dragged = response.dragged_by(egui::PointerButton::Primary)
            || response.drag_stopped_by(egui::PointerButton::Primary);
        if dragged
            && let Some(point) = response.interact_pointer_pos()
            && let Some(selection) = &mut self.selection
        {
            if let Some(place) = boundary(&self.texts, point) {
                selection.end = place;
            }
            // Scroll when the pointer gets to the edge of the window.
            ui.scroll_to_rect(Rect::from_center_size(point, Vec2::splat(1.0)), None);
        }

        let typing = ui.ctx().memory(|memory| memory.focused().is_some());
        if !typing && ui.input_mut(|input| input.consume_shortcut(&SELECT_ALL)) {
            self.select_all();
        }
        let is_copy = |event: &egui::Event| matches!(event, egui::Event::Copy);
        let mut copy = !typing && ui.input(|input| input.events.iter().any(is_copy));
        response.context_menu(|ui| {
            let selected = self.selection.and_then(Selection::ordered).is_some();
            if ui.add_enabled(selected, egui::Button::new(&texts().copy)).clicked() {
                copy = true;
                ui.close();
            }
            if ui.button(&texts().select_all).clicked() {
                self.select_all();
                ui.close();
            }
        });
        let (start, end) = self.selection.and_then(Selection::ordered).filter(|_| copy)?;
        Some(Command::Copy { start, end })
    }

    fn select_all(&mut self) {
        self.selection = Some(Selection {
            start: TextPosition { page: 0, glyph: 0 },
            end: TextPosition { page: self.sizes.len() - 1, glyph: usize::MAX },
        });
    }

    /// Where to scroll to, if the view must move by itself.
    fn new_offset(&mut self, layout: &Layout, scale: f32, view: Vec2) -> Option<Vec2> {
        if let Some(target) = self.go_to.take() {
            return Some(match target {
                Target::Top(place) => {
                    let top = layout.page(place.page).top() + place.top * scale;
                    vec2((layout.size().x - view.x) / 2.0, top - MARGIN)
                }
                Target::Middle { page, rect } => {
                    let center = to_screen(rect, layout.page(page).min, scale).center();
                    let x = if layout.size().x > view.x { center.x - view.x / 2.0 } else { 0.0 };
                    vec2(x, center.y - view.y / 2.0)
                }
            });
        }
        let center = self.center.filter(|_| self.shown_scale != scale)?;
        Some(layout.locate(center).to_vec2() - view / 2.0)
    }

    fn show_page(&self, ui: &mut Ui, page: usize, rect: Rect, scale: f32) {
        let painter = ui.painter();
        style::paint_page(painter, rect);
        match self.images.get(&page) {
            Some(DrawnPage { texture: Some(texture), .. }) => {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                painter.image(texture.id(), rect, uv, Color32::WHITE);
            }
            Some(DrawnPage { texture: None, .. }) => {
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    ui.with_layout(egui::Layout::top_down(Align::Center), |ui| {
                        ui.add_space(rect.height() / 3.0);
                        ui.colored_label(Color32::DARK_RED, &texts().page_failed);
                    });
                });
            }
            None => {}
        }
        style::paint_page_frame(ui.painter(), rect);

        if let Some((start, end)) = self.selection.and_then(Selection::ordered)
            && let Some(text) = self.texts.get(&page)
        {
            let color = Color32::from_rgba_unmultiplied(0, 110, 255, 80);
            for line in text.rects(glyphs_between(start, end, page, text.glyph_count())) {
                ui.painter().rect_filled(to_screen(line, rect.min, scale), 0.0, color);
            }
        }

        let first = self.search.matches.partition_point(|found| found.page < page);
        let on_page = self.search.matches[first..].iter().take_while(|found| found.page == page);
        for (index, found) in on_page.enumerate() {
            let color = if self.search.current == Some(first + index) {
                Color32::from_rgba_unmultiplied(255, 120, 0, 120)
            } else {
                Color32::from_rgba_unmultiplied(255, 220, 0, 90)
            };
            for found in &found.rects {
                ui.painter().rect_filled(to_screen(*found, rect.min, scale), 1.0, color);
            }
        }
    }

    fn pages_to_draw(
        &mut self,
        ctx: &Context,
        visible: std::ops::Range<usize>,
        scale: f32,
    ) -> Option<Command> {
        let near = visible.start.saturating_sub(PAGES_AHEAD)
            ..(visible.end + PAGES_AHEAD).min(self.sizes.len());
        self.images.retain(|page, _| near.contains(page));

        let scale = scale * ctx.pixels_per_point();
        let ahead = (visible.end..near.end).chain(near.start..visible.start);
        let missing = |page: &usize| self.images.get(page).is_none_or(|image| image.scale != scale);
        let pages: Vec<usize> = visible.chain(ahead).filter(missing).collect();
        // Pages that arrive only shorten the list, and the worker already knows the rest.
        let known =
            self.requested.1 == scale && pages.iter().all(|page| self.requested.0.contains(page));
        if known {
            self.requested.0 = pages;
            return None;
        }
        self.requested = (pages.clone(), scale);
        let max_side = ctx.input(|input| input.max_texture_side);
        Some(Command::Draw { pages, scale, max_side })
    }
}

impl Search {
    fn restart(&mut self, id: u64) {
        self.id = id;
        self.pages_done = 0;
        self.matches.clear();
        self.current = None;
    }
}

fn to_screen(rect: engine::Rect, page: Pos2, scale: f32) -> Rect {
    Rect::from_min_max(
        page + vec2(rect.left, rect.top) * scale,
        page + vec2(rect.right, rect.bottom) * scale,
    )
}

fn scroll_with_keys(ui: &Ui, view: Vec2) {
    const LINE: f32 = 60.0;

    if ui.ctx().memory(|memory| memory.focused().is_some()) {
        return;
    }
    let distance = ui.input(|input| {
        [
            (Key::ArrowDown, LINE),
            (Key::ArrowUp, -LINE),
            (Key::PageDown, 0.9 * view.y),
            (Key::Space, 0.9 * view.y),
            (Key::PageUp, -0.9 * view.y),
            (Key::End, f32::MAX),
            (Key::Home, f32::MIN),
        ]
        .into_iter()
        .find_map(|(key, distance)| input.key_pressed(key).then_some(distance))
    });
    if let Some(distance) = distance {
        ui.scroll_with_delta(vec2(0.0, -distance));
    }
}
