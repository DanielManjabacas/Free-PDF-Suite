//! The document view that the apps of the suite share.

mod layout;
mod worker;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

use egui::{
    Align, Color32, ColorImage, Context, Key, KeyboardShortcut, Modifiers, Pos2, Rect, RichText,
    ScrollArea, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, pos2, vec2,
};
use engine::{PageImage, PageSize};

use layout::{Anchor, Layout, MARGIN};
use worker::{Command, Event};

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
const ZOOM_RESET: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0);

/// Shows a PDF: its pages, and the controls to move through it, zoom and search.
pub struct Viewer {
    commands: Sender<Command>,
    events: Receiver<Event>,
    document: Option<DocumentView>,
    opening: bool,
    error: Option<String>,
    password: Option<PasswordPrompt>,
    last_search_id: u64,
}

struct PasswordPrompt {
    path: PathBuf,
    input: String,
    wrong: bool,
}

struct DocumentView {
    path: PathBuf,
    sizes: Vec<PageSize>,
    zoom: f32,
    fit_width: bool,
    images: HashMap<usize, DrawnPage>,
    /// The last list of pages sent to the worker, and their scale.
    requested: (Vec<usize>, f32),
    /// The layout scale and the visible area of the last frame.
    shown_scale: f32,
    center: Option<Anchor>,
    current_page: usize,
    go_to: Option<Target>,
    search: Search,
}

struct DrawnPage {
    scale: f32,
    /// Missing if the page could not be drawn.
    texture: Option<TextureHandle>,
}

#[derive(Clone, Copy)]
struct Target {
    page: usize,
    /// A place in the page to center, or its top if missing.
    rect: Option<engine::Rect>,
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
        document.page_controls(ui);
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
            if let Some(command) = document.show_pages(ui) {
                self.send(command);
            }
        } else if self.opening {
            ui.centered_and_justified(|ui| ui.spinner());
        } else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("Abre un PDF o arrástralo hasta aquí").heading());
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
                Event::PasswordNeeded { path, wrong } => {
                    self.opening = false;
                    self.password = Some(PasswordPrompt { path, input: String::new(), wrong });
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
        let Some(prompt) = &mut self.password else {
            return;
        };
        let (mut accepted, mut cancelled) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("password")).show(ctx, |ui| {
            ui.heading("PDF protegido");
            let label = ui.label("Escribe la contraseña para abrirlo:");
            let input = ui
                .add(egui::TextEdit::singleline(&mut prompt.input).password(true))
                .labelled_by(label.id);
            if input.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                accepted = true;
            } else if !input.has_focus() && prompt.input.is_empty() {
                input.request_focus();
            }
            if prompt.wrong {
                ui.colored_label(ui.visuals().error_fg_color, "La contraseña no es correcta.");
            }
            ui.horizontal(|ui| {
                accepted |= ui.button("Aceptar").clicked();
                cancelled = ui.button("Cancelar").clicked();
            });
        });
        if accepted {
            let (path, password) = (prompt.path.clone(), std::mem::take(&mut prompt.input));
            self.open_with_password(path, password);
        } else if cancelled || modal.should_close() {
            self.password = None;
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
            requested: (Vec::new(), 0.0),
            shown_scale: 0.0,
            center: None,
            current_page: 0,
            go_to: Some(Target { page: 0, rect: None }),
            search: Search::default(),
        }
    }

    fn page_controls(&mut self, ui: &mut Ui) {
        let count = self.sizes.len();
        let mut page = self.current_page + 1;
        let previous = ui.add_enabled(page > 1, egui::Button::new("<"));
        if previous.on_hover_text("Página anterior").clicked() {
            page -= 1;
        }
        ui.add(egui::DragValue::new(&mut page).range(1..=count).update_while_editing(false))
            .on_hover_text("Ir a la página");
        ui.label(format!("de {count}"));
        let next = ui.add_enabled(page < count, egui::Button::new(">"));
        if next.on_hover_text("Página siguiente").clicked() {
            page += 1;
        }
        if page != self.current_page + 1 {
            self.go_to = Some(Target { page: page - 1, rect: None });
        }
    }

    fn zoom_controls(&mut self, ui: &mut Ui) {
        let mut factor = ui.input(egui::InputState::zoom_delta);
        let zoom_out = ui.button("-").on_hover_text("Alejar (Ctrl -)").clicked();
        if zoom_out || ui.input_mut(|input| input.consume_shortcut(&ZOOM_OUT)) {
            factor /= ZOOM_STEP;
        }
        let percent = format!("{:.0} %", self.zoom * 100.0);
        let reset = ui.button(percent).on_hover_text("Tamaño real (Ctrl 0)").clicked();
        let zoom_in = ui.button("+").on_hover_text("Acercar (Ctrl +)").clicked();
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
        ui.toggle_value(&mut self.fit_width, "Ajustar al ancho");
    }

    /// Returns whether to start a new search.
    fn search_controls(&mut self, ui: &mut Ui) -> bool {
        let input = ui.add(
            egui::TextEdit::singleline(&mut self.search.query)
                .hint_text("Buscar (Ctrl F)")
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
            let previous = ui.add_enabled(enabled, egui::Button::new("Anterior")).clicked();
            let next = ui.add_enabled(enabled, egui::Button::new("Siguiente")).clicked();
            let (keys, shift) =
                ui.input(|input| (input.key_pressed(Key::F3) || entered, input.modifiers.shift));
            if previous || (keys && shift) {
                self.step_match(count.saturating_sub(1));
            } else if next || keys {
                self.step_match(1);
            }
            ui.label(match self.search.current {
                Some(current) => format!("{} de {count}", current + 1),
                None if self.search.pages_done < self.sizes.len() => "Buscando...".to_owned(),
                None => "Sin resultados".to_owned(),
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
        self.go_to = Some(Target { page: found.page, rect: found.rects.first().copied() });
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

    /// Returns a command if other pages have to be drawn.
    fn show_pages(&mut self, ui: &mut Ui) -> Option<Command> {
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
        ui.painter().rect_filled(ui.max_rect(), 0.0, ui.visuals().extreme_bg_color);
        let output = scroll_area.show_viewport(ui, |ui, viewport| {
            scroll_with_keys(ui, view);
            let (area, _) = ui.allocate_exact_size(layout.size(), egui::Sense::hover());
            let visible = layout.visible(viewport.top(), viewport.bottom());
            for page in visible.clone() {
                let rect = layout.page(page).translate(area.min.to_vec2());
                self.show_page(ui, page, rect, scale);
            }
            visible
        });

        let offset = output.state.clamped_offset();
        self.shown_scale = scale;
        self.center = Some(layout.anchor((offset + view / 2.0).to_pos2()));
        // The page that takes up the upper part of the window is the current one.
        self.current_page = layout.page_at(offset.y + view.y / 3.0);
        self.pages_to_draw(ui.ctx(), output.inner, scale)
    }

    /// Where to scroll to, if the view must move by itself.
    fn new_offset(&mut self, layout: &Layout, scale: f32, view: Vec2) -> Option<Vec2> {
        if let Some(target) = self.go_to.take() {
            let page = layout.page(target.page);
            let centered_x = (layout.size().x - view.x) / 2.0;
            return Some(match target.rect {
                None => vec2(centered_x, page.top() - MARGIN),
                Some(rect) => {
                    let center = to_screen(rect, page.min, scale).center();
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
        painter.rect_filled(rect, 0.0, Color32::WHITE);
        match self.images.get(&page) {
            Some(DrawnPage { texture: Some(texture), .. }) => {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                painter.image(texture.id(), rect, uv, Color32::WHITE);
            }
            Some(DrawnPage { texture: None, .. }) => {
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    ui.with_layout(egui::Layout::top_down(Align::Center), |ui| {
                        ui.add_space(rect.height() / 3.0);
                        ui.colored_label(Color32::DARK_RED, "No se pudo mostrar esta página");
                    });
                });
            }
            None => {}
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
