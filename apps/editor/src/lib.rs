//! The editor: makes a new PDF out of the pages of others, and keeps the work in project files.

mod files;
mod pages;
mod project;
mod sources;
mod worker;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

use eframe::egui::{
    self, Align2, Button, Context, CursorIcon, FontId, Frame, Id, Key, KeyboardShortcut, Modifiers,
    Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2, ViewportCommand, vec2,
};
use language::{fill, texts, with_ctrl};
use viewer::icons::{Icon, icon_button};
use viewer::{PasswordAnswer, PasswordPrompt, style};

use files::{File, Files, PageId};
use pages::Pages;
use worker::{Command, Event, Load, THUMBNAIL_SIDE, Work};

const CELL: Vec2 = vec2(THUMBNAIL_SIDE + 24.0, THUMBNAIL_SIDE + 44.0);
/// How many rows of thumbnails to keep ready above and below the visible ones.
const ROWS_AHEAD: usize = 2;

const NEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const ATTACH: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::D);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const EXPORT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::E);
const SELECT_ALL: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::A);

pub struct Editor {
    commands: Sender<Command>,
    events: Receiver<Event>,
    files: Files,
    /// The final document.
    pages: Pages,
    /// The project file, once there is one.
    project: Option<PathBuf>,
    /// The name of the PDF that was opened, if this did not start with a project.
    opened: Option<String>,
    /// The work as it was when it was last safe in a file.
    saved: Work,
    /// Protected files that wait for their password.
    prompts: VecDeque<Protected>,
    /// PDFs to attach when the one before them is open.
    later: Vec<PathBuf>,
    leaving: Option<Leaving>,
    /// A page of a source on its way to the final document.
    carried: Option<PageId>,
    /// A page to scroll to.
    reveal: Option<usize>,
    /// How many files are being read or written.
    busy: usize,
    message: Option<Message>,
    title: String,
}

struct Protected {
    load: Load,
    path: PathBuf,
    passwords: Vec<String>,
    prompt: PasswordPrompt,
}

/// Something that would lose work that is not saved.
struct Leaving {
    next: Next,
    /// The user chose to save first, and it has not ended yet.
    saving: bool,
}

enum Next {
    New,
    Open(PathBuf),
    Close,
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
            files: Files::default(),
            pages: Pages::default(),
            project: None,
            opened: None,
            saved: Work::default(),
            prompts: VecDeque::new(),
            later: Vec::new(),
            leaving: None,
            carried: None,
            reveal: None,
            busy: 0,
            message: None,
            title: String::new(),
        }
    }

    /// Starts again with a PDF or a project. Asks first if that would lose work.
    pub fn open(&mut self, path: PathBuf) {
        if self.needs_saving() {
            self.leaving = Some(Leaving { next: Next::Open(path), saving: false });
        } else {
            self.open_now(path);
        }
    }

    /// Starts again with nothing. Asks first if that would lose work.
    pub fn new_project(&mut self) {
        if self.needs_saving() {
            self.leaving = Some(Leaving { next: Next::New, saving: false });
        } else {
            self.clear();
        }
    }

    /// Adds a PDF to the sources. The final document stays as it is.
    pub fn attach(&mut self, path: PathBuf) {
        self.start(Command::Load { load: Load::Attach, path, passwords: Vec::new() });
    }

    /// Takes files from outside the app. Projects are opened, and so is the first PDF if there is
    /// nothing yet. The others are attached.
    pub fn receive_files(&mut self, mut paths: Vec<PathBuf>) {
        let project = paths.iter().position(|path| is_project(path));
        let empty = self.files.list.is_empty() && self.busy == 0 && !paths.is_empty();
        if let Some(index) = project.or(empty.then_some(0)) {
            let path = paths.remove(index);
            self.open(path);
        }
        paths.retain(|path| !is_project(path));
        self.later.extend(paths);
    }

    pub fn save_project(&mut self, path: PathBuf) {
        self.start(Command::SaveProject { path, work: self.work() });
    }

    /// Writes the final document.
    pub fn export(&mut self, path: PathBuf) {
        let work = self.work();
        self.start(Command::Export { path, pages: work.pages.clone(), work: Some(work) });
    }

    /// Writes the selected pages to one file.
    pub fn export_selected(&mut self, path: PathBuf) {
        self.start(Command::Export { path, pages: self.pages.selected(), work: None });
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
        self.receive_files(dropped);
        if self.busy == 0 && self.prompts.is_empty() && self.leaving.is_none() {
            std::mem::take(&mut self.later).into_iter().for_each(|path| self.attach(path));
        }
        self.window(ui.ctx());

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| self.project_controls(ui));
        });
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        let width = 2.0 * (THUMBNAIL_SIDE / 2.0 + 16.0) + 24.0;
        let action = egui::Panel::left("sources")
            .default_size(width)
            .min_size(width)
            .show(ui, |ui| sources::show(ui, &mut self.files, &self.pages))
            .inner;
        self.source_action(ui, action);
        egui::Panel::top("final").show(ui, |ui| self.final_controls(ui));
        let background = Frame::new().fill(style::page_background(ui.visuals()));
        egui::CentralPanel::default().frame(background).show(ui, |ui| self.grid(ui));

        self.files.request(ui.ctx(), &self.commands);
        self.ask_password(ui.ctx());
        self.ask_to_save(ui.ctx());
    }

    fn work(&self) -> Work {
        Work { sources: self.files.list.keys().copied().collect(), pages: self.pages.all() }
    }

    fn needs_saving(&self) -> bool {
        self.work() != self.saved
    }

    /// Whether a question is open, so that keys are not for the pages behind it.
    fn asking(&self) -> bool {
        !self.prompts.is_empty() || self.leaving.is_some()
    }

    fn clear(&mut self) {
        let old = std::mem::take(&mut self.files);
        self.send(Command::Detach(old.list.into_keys().collect()));
        self.pages = Pages::default();
        self.project = None;
        self.opened = None;
        self.saved = Work::default();
        self.carried = None;
        self.message = None;
    }

    fn open_now(&mut self, path: PathBuf) {
        let load = if is_project(&path) { Load::Project } else { Load::Open };
        self.start(Command::Load { load, path, passwords: Vec::new() });
    }

    fn start(&mut self, command: Command) {
        self.busy += 1;
        if !matches!(command, Command::Load { load: Load::Attach, .. }) {
            self.message = None;
        }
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
                Event::Loaded { load, path, sources, pages } => {
                    if load != Load::Attach {
                        self.clear();
                        self.pages = Pages::new(pages);
                        self.opened = Some(file_name(&path));
                        self.project = (load == Load::Project).then_some(path);
                    }
                    for source in sources {
                        let open = load == Load::Attach;
                        let file = File { name: source.name, sizes: source.sizes, open };
                        self.files.list.insert(source.number, file);
                    }
                    if load != Load::Attach {
                        self.saved = self.work();
                    }
                }
                Event::PasswordNeeded { load, path, passwords, name, wrong } => {
                    let prompt = PasswordPrompt::new(name, wrong);
                    self.prompts.push_front(Protected { load, path, passwords, prompt });
                }
                Event::Drawn { page, image } => self.files.drawn(ctx, page, image),
                Event::ProjectSaved { path, work } => {
                    self.message = Some(Message::Done(fill(
                        &texts().project_saved,
                        &[("path", &path.display())],
                    )));
                    self.project = Some(path);
                    self.saved = work;
                    if let Some(leaving) = self.leaving.take_if(|leaving| leaving.saving) {
                        self.leave(ctx, leaving.next);
                    }
                }
                Event::Exported { text, work } => {
                    self.message = Some(Message::Done(text));
                    // Those who don't use projects have what they wanted.
                    if self.project.is_none()
                        && let Some(work) = work
                    {
                        self.saved = work;
                    }
                }
                Event::Failed(text) => {
                    self.message = Some(Message::Failed(text));
                    self.leaving.take_if(|leaving| leaving.saving);
                }
            }
        }
    }

    /// Keeps the title up to date, and doesn't let the window close while work would be lost.
    fn window(&mut self, ctx: &Context) {
        let changed = self.needs_saving();
        let name = self.project.as_deref().map(file_name).or_else(|| self.opened.clone());
        let title = format!(
            "{}{} - Free PDF Editor",
            if changed { "* " } else { "" },
            name.as_deref().unwrap_or(&texts().new_document)
        );
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if changed && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.leaving = Some(Leaving { next: Next::Close, saving: false });
        }
    }

    fn leave(&mut self, ctx: &Context, next: Next) {
        match next {
            Next::New => self.clear(),
            Next::Open(path) => self.open_now(path),
            Next::Close => {
                self.saved = self.work();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn ask_password(&mut self, ctx: &Context) {
        let Some(protected) = self.prompts.front_mut() else { return };
        let answer = protected.prompt.show(ctx);
        if answer.is_none() {
            return;
        }
        let Some(Protected { load, path, mut passwords, .. }) = self.prompts.pop_front() else {
            return;
        };
        if let Some(PasswordAnswer::Password(password)) = answer {
            passwords.push(password);
            self.start(Command::Load { load, path, passwords });
        }
    }

    fn ask_to_save(&mut self, ctx: &Context) {
        if self.leaving.as_ref().is_none_or(|leaving| leaving.saving) {
            return;
        }
        let (mut save, mut discard, mut cancel) = (false, false, false);
        let modal = egui::Modal::new(Id::unique("leaving")).show(ctx, |ui| {
            ui.heading(&texts().unsaved);
            ui.label(&texts().unsaved_question);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                save = ui.button(&texts().save_and_continue).clicked();
                discard = ui.button(&texts().discard).clicked();
                cancel = ui.button(&texts().cancel).clicked();
            });
        });
        if save {
            if self.choose_and_save_project(false)
                && let Some(leaving) = &mut self.leaving
            {
                leaving.saving = true;
            }
        } else if discard {
            if let Some(leaving) = self.leaving.take() {
                self.leave(ctx, leaving.next);
            }
        } else if cancel || modal.should_close() {
            self.leaving = None;
            self.later.clear();
        }
    }

    /// Saves the project, and asks where if it has no file yet or `elsewhere` is set. Returns
    /// false if the user cancels.
    fn choose_and_save_project(&mut self, elsewhere: bool) -> bool {
        let path = self.project.clone().filter(|_| !elsewhere).or_else(|| {
            rfd::FileDialog::new()
                .add_filter(&texts().project_type, &[project::EXTENSION])
                .set_file_name(format!(
                    "{}.{}",
                    self.stem(&texts().file_project),
                    project::EXTENSION
                ))
                .save_file()
        });
        let chosen = path.is_some();
        path.into_iter().for_each(|path| self.save_project(path));
        chosen
    }

    /// The name of the project or the opened PDF, to suggest names for new files.
    fn stem(&self, default: &str) -> String {
        let path = self.project.clone().or_else(|| self.opened.clone().map(PathBuf::from));
        let stem = path.as_deref().and_then(Path::file_stem);
        stem.map_or(default.to_owned(), |stem| stem.to_string_lossy().into_owned())
    }

    fn project_controls(&mut self, ui: &mut Ui) {
        let keys = !self.asking();
        let pressed =
            |ui: &Ui, shortcut| keys && ui.input_mut(|input| input.consume_shortcut(shortcut));
        let pdf = || rfd::FileDialog::new().add_filter("PDF", &["pdf"]);

        let open =
            ui.button(&texts().open_pdf).on_hover_text(with_ctrl(&texts().open_pdf_hint, "O"));
        if (open.clicked() || pressed(ui, &OPEN))
            && let Some(path) = pdf().pick_file()
        {
            self.open(path);
        }
        if pressed(ui, &ATTACH) {
            self.choose_and_attach();
        }
        ui.separator();
        let any = !self.files.list.is_empty();
        let new_project = ui
            .add_enabled(any || self.project.is_some(), Button::new(&texts().new_project))
            .on_hover_text(with_ctrl(&texts().new_project_hint, "N"));
        if new_project.clicked() || pressed(ui, &NEW) {
            self.new_project();
        }
        let open_project =
            ui.button(&texts().open_project).on_hover_text(&texts().open_project_hint);
        if open_project.clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter(&texts().project_type, &[project::EXTENSION])
                .pick_file()
        {
            self.open(path);
        }
        let save = ui
            .add_enabled(any, Button::new(&texts().save_project))
            .on_hover_text(with_ctrl(&texts().save_project_hint, "S"));
        if save.clicked() || (any && pressed(ui, &SAVE)) {
            self.choose_and_save_project(false);
        }
        let save_as =
            ui.add_enabled(any && self.project.is_some(), Button::new(&texts().save_project_as));
        if save_as.clicked() {
            self.choose_and_save_project(true);
        }
    }

    fn choose_and_attach(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
        dialog.pick_files().into_iter().flatten().for_each(|path| self.attach(path));
    }

    fn source_action(&mut self, ui: &Ui, action: Option<sources::Action>) {
        match action {
            Some(sources::Action::Attach) => self.choose_and_attach(),
            Some(sources::Action::Add(pages)) => self.insert(self.pages.items().len(), &pages),
            Some(sources::Action::Carry(page)) => self.carried = Some(page),
            Some(sources::Action::Detach(source)) => {
                self.files.list.remove(&source);
                self.send(Command::Detach(vec![source]));
                ui.ctx().request_repaint();
            }
            None => {}
        }
    }

    fn insert(&mut self, index: usize, pages: &[PageId]) {
        self.pages.insert(index, pages);
        self.reveal = Some(index);
    }

    fn final_controls(&mut self, ui: &mut Ui) {
        let keys = !self.asking();
        let count = self.pages.items().len();
        let selected = self.pages.selected().len();
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.heading(&texts().final_document);
            ui.label(fill(&texts().final_pages, &[("count", &count), ("selected", &selected)]));
        });
        ui.horizontal_wrapped(|ui| {
            self.page_controls(ui, keys, count > 0, selected > 0);
            ui.separator();
            self.export_controls(ui, keys, count > 0, selected > 0);
        });
        ui.add_space(4.0);
    }

    fn page_controls(&mut self, ui: &mut Ui, keys: bool, any: bool, selected: bool) {
        let select_all = ui.add_enabled(any, Button::new(&texts().select_all));
        let select_all_keys = keys && ui.input_mut(|input| input.consume_shortcut(&SELECT_ALL));
        if select_all.on_hover_text(format!("{} A", texts().ctrl)).clicked() || select_all_keys {
            self.pages.select_all();
        }
        if icon_button(ui, selected, Icon::Previous, &texts().move_back).clicked() {
            self.pages.move_selected_back();
        }
        if icon_button(ui, selected, Icon::Next, &texts().move_forward).clicked() {
            self.pages.move_selected_forward();
        }
        let turn = ui.add_enabled(selected, Button::new(&texts().rotate));
        if turn.on_hover_text(&texts().rotate_hint).clicked() {
            self.pages.turn_selected();
        }
        let remove = ui.add_enabled(selected, Button::new(&texts().remove));
        let delete = keys && ui.input(|input| input.key_pressed(Key::Delete));
        if remove.on_hover_text(format!("{} ({})", texts().remove_hint, texts().delete)).clicked()
            || delete
        {
            self.pages.remove_selected();
        }
    }

    fn export_controls(&mut self, ui: &mut Ui, keys: bool, any: bool, selected: bool) {
        let dialog = || rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
        let export = ui
            .add_enabled(any, Button::new(&texts().export_pdf))
            .on_hover_text(with_ctrl(&texts().export_pdf_hint, "E"));
        let export_keys = keys && any && ui.input_mut(|input| input.consume_shortcut(&EXPORT));
        let name = |editor: &Self, end: &str| {
            format!("{} - {end}.pdf", editor.stem(&texts().file_document))
        };
        if (export.clicked() || export_keys)
            && let Some(path) = dialog().set_file_name(name(self, &texts().file_edited)).save_file()
        {
            self.export(path);
        }
        let export_selected = ui
            .add_enabled(selected, Button::new(&texts().export_selected))
            .on_hover_text(&texts().export_selected_hint);
        if export_selected.clicked()
            && let Some(path) = dialog().set_file_name(name(self, &texts().file_pages)).save_file()
        {
            self.export_selected(path);
        }
        let split =
            ui.add_enabled(any, Button::new(&texts().split)).on_hover_text(&texts().split_hint);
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
                None if self.needs_saving() => ui.label(&texts().unsaved),
                None => ui.label(""),
            };
        });
    }

    fn grid(&mut self, ui: &mut Ui) {
        let count = self.pages.items().len();
        let place = ui.max_rect();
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
            if let Some(index) = self.reveal.take() {
                ui.scroll_to_rect(grid.cell(index), None);
            }
            self.carry(ui, place, &grid);
            first..last
        });
        if count == 0 {
            let text =
                if self.files.list.is_empty() { &texts().drop_here } else { &texts().empty_final };
            ui.painter().text(
                place.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(18.0),
                style::page_caption(ui.visuals()),
            );
        }

        let rows = output.inner;
        let near = rows.start.saturating_sub(ROWS_AHEAD) * columns
            ..((rows.end + ROWS_AHEAD) * columns).min(self.pages.items().len());
        // Removing pages can leave the rows of this frame past the end.
        let near = near.start.min(near.end)..near.end;
        for item in &self.pages.items()[near] {
            self.files.want((item.choice.source, item.choice.page));
        }
    }

    fn cell(&mut self, ui: &mut Ui, index: usize, grid: &Grid) {
        // A click on an earlier cell can't change how many pages there are, so the index is valid.
        let item = self.pages.items()[index];
        let rect = grid.cell(index);
        let id = ui.scope_id().with(("page", index));
        let response = ui.interact(rect.shrink(4.0), id, Sense::click_and_drag());
        let page = (item.choice.source, item.choice.page);
        let description = self.files.describe(page);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::CheckBox, true, item.selected, &description)
        });

        if item.selected {
            ui.painter().rect_filled(rect.shrink(4.0), 4.0, ui.visuals().selection.bg_fill);
        }
        let square = Rect::from_center_size(
            rect.center_top() + vec2(0.0, 12.0 + THUMBNAIL_SIDE / 2.0),
            Vec2::splat(THUMBNAIL_SIDE),
        );
        self.files.paint(ui.painter(), page, item.choice.quarter_turns, square);
        ui.painter().text(
            rect.center_bottom() - vec2(0.0, 8.0),
            Align2::CENTER_BOTTOM,
            index + 1,
            FontId::proportional(14.0),
            style::page_caption(ui.visuals()),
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
                show_target(ui, grid, target, pointer);
            }
        }
        response.on_hover_text(description);
    }

    /// Follows a page that is dragged from the sources, and puts it where it is dropped.
    fn carry(&mut self, ui: &Ui, place: Rect, grid: &Grid) {
        let Some(page) = self.carried else { return };
        let (pointer, down) =
            ui.input(|input| (input.pointer.latest_pos(), input.pointer.primary_down()));
        let target = pointer
            .filter(|pointer| place.contains(*pointer))
            .map(|pointer| (grid.gap_at(pointer), pointer));
        if !down {
            self.carried = None;
            if let Some((index, _)) = target {
                self.insert(index, &[page]);
            }
            return;
        }
        if let Some((index, pointer)) = target {
            show_target(ui, grid, index, pointer);
        }
        if let Some(pointer) = pointer {
            let square = Rect::from_center_size(pointer, Vec2::splat(70.0));
            self.files.paint(&foreground(ui), page, 0, square);
        }
    }
}

fn is_project(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case(project::EXTENSION))
}

fn file_name(path: impl AsRef<Path>) -> String {
    path.as_ref().file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn foreground(ui: &Ui) -> egui::Painter {
    let layer = egui::LayerId::new(egui::Order::Foreground, Id::unique("dragged"));
    ui.ctx().layer_painter(layer)
}

/// Marks where dragged pages would go, and scrolls near the edges.
fn show_target(ui: &Ui, grid: &Grid, index: usize, pointer: Pos2) {
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    ui.scroll_to_rect(Rect::from_center_size(pointer, vec2(1.0, 60.0)), None);
    let stroke = Stroke::new(3.0, style::page_caption(ui.visuals()));
    foreground(ui).line_segment(grid.gap(index, pointer), stroke);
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
