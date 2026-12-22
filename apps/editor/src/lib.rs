//! The editor: joins, reorders, turns and splits the pages of PDFs.

mod pages;
mod worker;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

use eframe::egui::{
    self, Color32, ColorImage, Context, CursorIcon, Key, KeyboardShortcut, Mesh, Modifiers, Pos2,
    Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions,
    Ui, Vec2, pos2, vec2,
};
use engine::PageSize;
use viewer::{PasswordAnswer, PasswordPrompt};

use pages::{Item, Pages};
use worker::{Command, Event, THUMBNAIL_SIDE};

const CELL: Vec2 = vec2(THUMBNAIL_SIDE + 20.0, THUMBNAIL_SIDE + 44.0);
/// How many rows of thumbnails to keep ready above and below the visible ones.
const ROWS_AHEAD: usize = 2;

const ADD: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SELECT_ALL: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::A);

pub struct Editor {
    commands: Sender<Command>,
    events: Receiver<Event>,
    files: Vec<File>,
    pages: Pages,
    /// Missing textures are of pages that could not be drawn.
    thumbnails: HashMap<(usize, usize), Option<TextureHandle>>,
    requested: Vec<(usize, usize)>,
    /// Protected files that wait for their password.
    prompts: VecDeque<PasswordPrompt>,
    /// How many files are being read or written.
    busy: usize,
    message: Option<Message>,
}

struct File {
    name: String,
    sizes: Vec<PageSize>,
}

enum Message {
    Done(String),
    Failed(String),
}

impl Editor {
    pub fn new(ctx: &Context) -> Self {
        let ctx = ctx.clone();
        let (commands, events) = worker::start(move || ctx.request_repaint());
        Self {
            commands,
            events,
            files: Vec::new(),
            pages: Pages::default(),
            thumbnails: HashMap::new(),
            requested: Vec::new(),
            prompts: VecDeque::new(),
            busy: 0,
            message: None,
        }
    }

    /// Adds the pages of a file at the end.
    pub fn add(&mut self, path: PathBuf) {
        self.start(Command::Add { path, password: String::new() });
    }

    /// Writes all the pages to one file.
    pub fn save(&mut self, path: PathBuf) {
        self.start(Command::Save { path, pages: self.pages.all() });
    }

    /// Writes the selected pages to one file.
    pub fn save_selected(&mut self, path: PathBuf) {
        self.start(Command::Save { path, pages: self.pages.selected() });
    }

    /// Writes each of the selected pages, or of all pages if none is, to a file of its own.
    pub fn split(&mut self, folder: PathBuf) {
        let selected = self.pages.selected();
        let pages = if selected.is_empty() { self.pages.all() } else { selected };
        self.start(Command::Split { folder, pages });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.receive(ui.ctx());
        let dropped: Vec<PathBuf> = ui.input(|input| {
            input.raw.dropped_files.iter().map(|file| file.path().to_owned()).collect()
        });
        dropped.into_iter().for_each(|path| self.add(path));

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                self.page_controls(ui);
                ui.separator();
                self.save_controls(ui);
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            if self.pages.items().is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("Añade uno o varios PDF o arrástralos aquí").heading());
                });
            } else {
                self.grid(ui);
            }
        });

        match self.prompts.front_mut().and_then(|prompt| prompt.show(ui.ctx())) {
            Some(PasswordAnswer::Password { path, password }) => {
                self.prompts.pop_front();
                self.start(Command::Add { path, password });
            }
            Some(PasswordAnswer::Cancelled) => {
                self.prompts.pop_front();
            }
            None => {}
        }
    }

    fn start(&mut self, command: Command) {
        self.busy += 1;
        self.message = None;
        self.send(command);
    }

    fn send(&self, command: Command) {
        self.commands.send(command).expect("the file thread runs as long as the editor");
    }

    fn receive(&mut self, ctx: &Context) {
        while let Ok(event) = self.events.try_recv() {
            if !matches!(event, Event::Drawn { .. }) {
                self.busy -= 1;
            }
            match event {
                Event::Added { path, sizes } => {
                    self.pages.add_source(self.files.len(), sizes.len());
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    self.files.push(File { name, sizes });
                }
                Event::PasswordNeeded { path, wrong } => {
                    self.prompts.push_front(PasswordPrompt::new(path, wrong));
                }
                Event::Drawn { page, image } => {
                    let texture = image.map(|image| {
                        let size = [image.width, image.height];
                        let image = ColorImage::from_rgba_premultiplied(size, &image.rgba);
                        ctx.load_texture(format!("page {page:?}"), image, TextureOptions::LINEAR)
                    });
                    self.thumbnails.insert(page, texture);
                }
                Event::Saved(text) => self.message = Some(Message::Done(text)),
                Event::Failed(text) => self.message = Some(Message::Failed(text)),
            }
        }
    }

    fn page_controls(&mut self, ui: &mut Ui) {
        let shortcut = |ui: &Ui, shortcut| ui.input_mut(|input| input.consume_shortcut(shortcut));
        let asking = !self.prompts.is_empty();

        let add = ui.button("Añadir PDF").on_hover_text("Añadir archivos al final (Ctrl O)");
        if add.clicked() || shortcut(ui, &ADD) {
            let dialog = rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
            dialog.pick_files().into_iter().flatten().for_each(|path| self.add(path));
        }
        let any = !self.pages.items().is_empty();
        let select_all = ui.add_enabled(any, egui::Button::new("Seleccionar todo"));
        if select_all.on_hover_text("Ctrl A").clicked() || (!asking && shortcut(ui, &SELECT_ALL)) {
            self.pages.select_all();
        }
        let selected = !self.pages.selected().is_empty();
        ui.add_enabled_ui(selected, |ui| {
            if ui.button("<").on_hover_text("Mover antes").clicked() {
                self.pages.move_selected_back();
            }
            if ui.button(">").on_hover_text("Mover después").clicked() {
                self.pages.move_selected_forward();
            }
            if ui.button("Girar").on_hover_text("Girar a la derecha").clicked() {
                self.pages.turn_selected();
            }
            let remove = ui.button("Quitar").on_hover_text("Quitar del documento nuevo (Supr)");
            let delete = !asking && ui.input(|input| input.key_pressed(Key::Delete));
            if remove.clicked() || delete {
                self.pages.remove_selected();
            }
        });
    }

    fn save_controls(&mut self, ui: &mut Ui) {
        let any = !self.pages.items().is_empty();
        let count = self.pages.selected().len();
        let dialog = || rfd::FileDialog::new().add_filter("PDF", &["pdf"]);

        let save = ui
            .add_enabled(any, egui::Button::new("Guardar todo"))
            .on_hover_text("Unir todas las páginas en un PDF nuevo (Ctrl S)");
        let save_keys = any && ui.input_mut(|input| input.consume_shortcut(&SAVE));
        if (save.clicked() || save_keys)
            && let Some(path) = dialog().set_file_name("documento.pdf").save_file()
        {
            self.save(path);
        }
        let save_selected = ui
            .add_enabled(count > 0, egui::Button::new("Guardar selección"))
            .on_hover_text("Guardar las páginas seleccionadas en un PDF aparte");
        if save_selected.clicked()
            && let Some(path) = dialog().set_file_name("páginas.pdf").save_file()
        {
            self.save_selected(path);
        }
        let split = ui
            .add_enabled(any, egui::Button::new("Separar páginas"))
            .on_hover_text("Guardar cada página en su propio PDF: las seleccionadas, o todas");
        if split.clicked()
            && let Some(folder) = rfd::FileDialog::new().pick_folder()
        {
            self.split(folder);
        }
    }

    fn status(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if self.busy > 0 {
                ui.spinner();
            }
            match &self.message {
                Some(Message::Done(text)) => ui.label(text),
                Some(Message::Failed(text)) => ui.colored_label(ui.visuals().error_fg_color, text),
                None => {
                    let selected = self.pages.selected().len();
                    ui.label(format!(
                        "{} páginas, {selected} seleccionadas",
                        self.pages.items().len()
                    ))
                }
            };
        });
    }

    fn grid(&mut self, ui: &mut Ui) {
        let count = self.pages.items().len();
        let bar = ui.spacing().scroll.allocated_width();
        let columns = ((ui.available_width() - bar) / CELL.x).max(1.0) as usize;
        let rows = count.div_ceil(columns);
        let output = ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, viewport| {
            let size = vec2(ui.available_width(), rows as f32 * CELL.y);
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            let first = (viewport.top() / CELL.y).max(0.0) as usize;
            let last = ((viewport.bottom() / CELL.y).ceil().max(0.0) as usize).min(rows);
            let grid = Grid { origin: area.min, columns, count };
            for index in first * columns..(last * columns).min(count) {
                self.cell(ui, index, &grid);
            }
            first..last
        });

        let rows = output.inner;
        let near = rows.start.saturating_sub(ROWS_AHEAD) * columns
            ..((rows.end + ROWS_AHEAD) * columns).min(self.pages.items().len());
        // Removing pages can leave the rows of this frame past the end.
        let near = near.start.min(near.end)..near.end;
        self.draw_thumbnails(ui.ctx(), near);
    }

    fn cell(&mut self, ui: &mut Ui, index: usize, grid: &Grid) {
        // A click on an earlier cell can't change how many pages there are, so the index is valid.
        let item = self.pages.items()[index];
        let rect = grid.cell(index);
        let id = ui.scope_id().with(("page", index));
        let response = ui.interact(rect.shrink(4.0), id, Sense::click_and_drag());
        let file = &self.files[item.choice.source];
        let description = format!("{}, página {}", file.name, item.choice.page + 1);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::CheckBox, true, item.selected, &description)
        });

        if item.selected {
            ui.painter().rect_filled(rect.shrink(4.0), 4.0, ui.visuals().selection.bg_fill);
        }
        self.thumbnail(ui, item, rect);
        ui.painter().text(
            rect.center_bottom() - vec2(0.0, 8.0),
            egui::Align2::CENTER_BOTTOM,
            index + 1,
            egui::FontId::proportional(14.0),
            ui.visuals().text_color(),
        );

        if response.clicked() {
            let modifiers = ui.input(|input| input.modifiers);
            if modifiers.shift {
                self.pages.select_to(index);
            } else if modifiers.command {
                self.pages.toggle(index);
            } else {
                self.pages.select_only(index);
            }
        }
        if response.drag_started() && !item.selected {
            self.pages.select_only(index);
        }
        if let Some(pointer) = response.interact_pointer_pos()
            && (response.dragged() || response.drag_stopped())
        {
            let target = grid.gap_at(pointer);
            if response.drag_stopped() {
                self.pages.move_selected(target);
            } else {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                ui.scroll_to_rect(Rect::from_center_size(pointer, vec2(1.0, 60.0)), None);
                let stroke = Stroke::new(3.0, ui.visuals().selection.stroke.color);
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    ui.scope_id().with("drop"),
                ));
                painter.line_segment(grid.gap(target, pointer), stroke);
            }
        }
        response.on_hover_text(description);
    }

    fn thumbnail(&self, ui: &Ui, item: Item, cell: Rect) {
        let size = self.files[item.choice.source].sizes[item.choice.page];
        let turned = item.choice.quarter_turns % 2 == 1;
        let (width, height) =
            if turned { (size.height, size.width) } else { (size.width, size.height) };
        let size = vec2(width, height) * (THUMBNAIL_SIDE / width.max(height));
        let center = cell.center_top() + vec2(0.0, 10.0 + THUMBNAIL_SIDE / 2.0);
        let rect = Rect::from_center_size(center, size);

        ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
        match self.thumbnails.get(&(item.choice.source, item.choice.page)) {
            Some(Some(texture)) => {
                ui.painter().add(turned_image(texture, rect, item.choice.quarter_turns));
            }
            Some(None) => {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Sin vista previa",
                    egui::FontId::proportional(14.0),
                    Color32::DARK_RED,
                );
            }
            None => {}
        }
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter().rect_stroke(rect, 0.0, stroke, StrokeKind::Outside);
    }

    fn draw_thumbnails(&mut self, ctx: &Context, near: std::ops::Range<usize>) {
        let near: Vec<(usize, usize)> = self.pages.items()[near]
            .iter()
            .map(|item| (item.choice.source, item.choice.page))
            .collect();
        self.thumbnails.retain(|page, _| near.contains(page));
        let missing: Vec<_> =
            near.into_iter().filter(|page| !self.thumbnails.contains_key(page)).collect();
        // Thumbnails that arrive only shorten the list, and the worker already knows the rest.
        let known = missing.iter().all(|page| self.requested.contains(page));
        self.requested.clone_from(&missing);
        if !known {
            let pixels_per_point = ctx.pixels_per_point();
            self.send(Command::Draw { pages: missing, pixels_per_point });
        }
    }
}

/// Where the cells are on the screen.
struct Grid {
    origin: Pos2,
    columns: usize,
    count: usize,
}

impl Grid {
    fn cell(&self, index: usize) -> Rect {
        let place = vec2((index % self.columns) as f32, (index / self.columns) as f32);
        Rect::from_min_size(self.origin + place * CELL, CELL)
    }

    /// The place between two pages that is nearest to a point, as the index of the second one.
    fn gap_at(&self, point: Pos2) -> usize {
        let place = (point - self.origin) / CELL;
        let row = place.y.max(0.0) as usize;
        let column = (place.x.max(0.0).round() as usize).min(self.columns);
        (row * self.columns + column).min(self.count)
    }

    /// A line for a gap. At the end of a row it can also be at the start of the next one, so this
    /// takes the side where the pointer is.
    fn gap(&self, index: usize, pointer: Pos2) -> [Pos2; 2] {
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

/// Paints a texture turned clockwise.
fn turned_image(texture: &TextureHandle, rect: Rect, quarter_turns: u8) -> Shape {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let texture_corners = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    let mut mesh = Mesh::with_texture(texture.id());
    for (index, pos) in corners.into_iter().enumerate() {
        let uv = texture_corners[(index + 4 - usize::from(quarter_turns % 4)) % 4];
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: Color32::WHITE });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    Shape::mesh(mesh)
}
