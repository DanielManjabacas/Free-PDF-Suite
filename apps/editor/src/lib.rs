//! The editor: makes a new PDF out of the pages of others, and keeps the work in project files.

mod column;
mod files;
mod form;
mod grid;
mod history;
mod marking;
mod menus;
mod page_view;
mod pages;
mod project;
mod smaller;
mod sources;
mod watermarking;
mod worker;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

pub use assembler::Quality;
use assembler::{PageChoice, PageOrigin};
use eframe::egui::{
    self, Align, Align2, Context, CursorIcon, FontId, Frame, Id, Layout, Pos2, Rect, RichText,
    Sense, Stroke, Ui, Vec2, ViewportCommand, vec2,
};
use language::{fill, texts};
use updates::Updates;
use viewer::help_menu::HelpMenu;
use viewer::icons::{Icon, ToolButton, main_button};
use viewer::language_menu::LanguageMenu;
use viewer::menu::Chosen;
use viewer::print::{self, Print};
use viewer::{PasswordAnswer, PasswordPrompt, style};

use column::Column;
use files::{File, Files, PageId};
use history::History;
use marking::Marking;
pub use marking::Tool;
use menus::Action;
use pages::Pages;
use watermarking::WatermarkOptions;
use worker::{Command, Event, Load, THUMBNAIL_SIDE, Work};

/// The size of the thumbnails next to the column of pages.
const NAVIGATOR_SIDE: f32 = 110.0;

pub struct Editor {
    commands: Sender<Command>,
    events: Receiver<Event>,
    files: Files,
    /// The final document.
    pages: Pages,
    history: History,
    marking: Marking,
    /// The options of the watermark, while they are open.
    watermark: Option<WatermarkOptions>,
    /// The quality of a smaller PDF, while the app asks for it.
    quality: Option<Quality>,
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
    /// What the user chose in a menu.
    chosen: Chosen<Action>,
    language: LanguageMenu,
    help: HelpMenu,
    print: Print,
    /// A page of a source on its way to the final document.
    carried: Option<PageId>,
    view: View,
    column: Column,
    /// A page to scroll to in the thumbnails.
    reveal: Option<usize>,
    /// How many files are being read or written.
    busy: usize,
    message: Option<Message>,
    title: String,
}

/// How to show the final document.
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    /// Thumbnails, to see and move many pages.
    Grid,
    /// One page below the other, as in the reader.
    Column,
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
    pub fn new(ctx: &Context, updates: Updates) -> Self {
        style::install(ctx);
        // Ctrl with + and - changes the size of the pages, not of the controls.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        page_view::add_font(ctx);
        let ctx = ctx.clone();
        let (commands, events) = worker::start(move || ctx.request_repaint());
        Self {
            commands,
            events,
            files: Files::default(),
            pages: Pages::default(),
            history: History::default(),
            marking: Marking::default(),
            watermark: None,
            quality: None,
            project: None,
            opened: None,
            saved: Work::default(),
            prompts: VecDeque::new(),
            later: Vec::new(),
            leaving: None,
            chosen: Chosen::default(),
            language: LanguageMenu::default(),
            help: HelpMenu::new(updates),
            print: Print::default(),
            carried: None,
            view: View::Grid,
            column: Column::default(),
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
        let nothing = self.files.list.is_empty() && self.pages.items().is_empty();
        let empty = nothing && self.busy == 0 && !paths.is_empty();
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
        let pages = work.pages.clone();
        self.start(Command::Export { path, pages, quality: None, work: Some(work) });
    }

    /// Writes the final document with less detail in its photos.
    pub fn export_smaller(&mut self, path: PathBuf, quality: Quality) {
        // This is not all of the work, so it does not count as saved.
        let pages = self.pages.all();
        self.start(Command::Export { path, pages, quality: Some(quality), work: None });
    }

    /// Writes the selected pages to one file.
    pub fn export_selected(&mut self, path: PathBuf) {
        self.start(Command::Export {
            path,
            pages: self.pages.selected(),
            quality: None,
            work: None,
        });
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

        if let Some(action) = self.chosen.take(ui.ctx()) {
            self.act(ui.ctx(), action);
        }
        self.shortcuts(ui);
        self.menus(ui);
        self.language.update(ui.ctx());
        self.help.update(ui.ctx());
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        let bar = Frame::side_top_panel(ui.style()).fill(style::bar_background(ui.visuals()));
        egui::Panel::bottom("status").frame(bar).show(ui, |ui| self.status(ui));
        let width = sources::WIDTH;
        let action = egui::Panel::left("sources")
            .default_size(width)
            .min_size(width)
            .show(ui, |ui| sources::show(ui, &mut self.files, &self.pages))
            .inner;
        self.source_action(ui, action);
        egui::Panel::top("final").frame(bar).show(ui, |ui| {
            ui.add_space(2.0);
            self.final_controls(ui);
            ui.add_space(2.0);
        });
        self.final_view(ui);
        self.carried_page(ui);
        self.signature(ui.ctx());
        self.ask_watermark(ui.ctx());
        self.ask_quality(ui.ctx());
        self.record(ui.ctx());

        self.files.request(ui.ctx(), &self.commands);
        self.print.show(ui.ctx());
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
        !self.prompts.is_empty()
            || self.leaving.is_some()
            || self.language.asking()
            || self.help.asking()
            || self.print.asking()
            || self.marking.asking()
            || self.watermark.is_some()
            || self.quality.is_some()
    }

    fn clear(&mut self) {
        let old = std::mem::take(&mut self.files);
        self.send(Command::Detach(old.list.into_keys().collect()));
        self.pages = Pages::default();
        self.history = History::default();
        self.marking.reset();
        self.watermark = None;
        self.quality = None;
        self.column.go_to(0);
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
            if !matches!(event, Event::Drawn { .. } | Event::TextRead { .. }) {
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
                        let file = File {
                            name: source.name,
                            sizes: source.sizes,
                            fields: source.fields,
                            open,
                        };
                        self.files.list.insert(source.number, file);
                    }
                    if load != Load::Attach {
                        self.saved = self.work();
                        self.history = History::new(self.pages.all());
                    }
                }
                Event::PasswordNeeded { load, path, passwords, name, wrong } => {
                    let prompt = PasswordPrompt::new(name, wrong);
                    self.prompts.push_front(Protected { load, path, passwords, prompt });
                }
                Event::Drawn { drawing, image } => self.files.drawn(ctx, drawing, image),
                Event::TextRead { page, text } => self.files.text_read(page, text),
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
                Event::ToPrint(Ok(data)) => {
                    self.print.start(std::sync::Arc::new(data), String::new());
                }
                Event::ToPrint(Err(error)) => self.print.fail(&error),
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

    /// Whether there is something to do it with.
    fn can(&self, action: Action) -> bool {
        let any = !self.files.list.is_empty() || !self.pages.items().is_empty();
        match action {
            Action::OpenPdf | Action::OpenProject | Action::Attach | Action::Quit => true,
            Action::BlankPage => true,
            Action::New => any || self.project.is_some(),
            Action::Save => any,
            Action::SaveAs => any && self.project.is_some(),
            Action::Print => print::AVAILABLE && !self.pages.items().is_empty(),
            Action::Export
            | Action::ExportSmaller
            | Action::ExportSmallerFile(_)
            | Action::Split
            | Action::SelectAll => !self.pages.items().is_empty(),
            Action::ExportSelected | Action::MoveBack | Action::MoveForward | Action::Turn => {
                self.pages.any_selected()
            }
            Action::Remove => self.pages.any_selected() || self.marking.selected(),
            Action::FillForm => self.first_form().is_some(),
            Action::Undo => self.history.can_undo(),
            Action::Redo => self.history.can_redo(),
            Action::AddText
            | Action::AddNote
            | Action::Highlight
            | Action::Draw
            | Action::Sign
            | Action::AddImage
            | Action::SignatureImage
            | Action::Watermark
            | Action::WatermarkImage => !self.pages.items().is_empty(),
        }
    }

    /// Does something, after asking for the files that it needs.
    fn act(&mut self, ctx: &Context, action: Action) {
        let dialog = rfd::FileDialog::new;
        let pdf = || dialog().add_filter("PDF", &["pdf"]);
        let name = |editor: &Self, end: &str| {
            format!("{} - {end}.pdf", editor.stem(&texts().file_document))
        };
        match action {
            Action::New => self.new_project(),
            Action::OpenPdf => pdf().pick_file().into_iter().for_each(|path| self.open(path)),
            Action::OpenProject => {
                let dialog = dialog().add_filter(&texts().project_type, &[project::EXTENSION]);
                dialog.pick_file().into_iter().for_each(|path| self.open(path));
            }
            Action::Attach => {
                pdf().pick_files().into_iter().flatten().for_each(|path| self.attach(path));
            }
            Action::Save => {
                self.choose_and_save_project(false);
            }
            Action::SaveAs => {
                self.choose_and_save_project(true);
            }
            Action::Export => {
                let dialog = pdf().set_file_name(name(self, &texts().file_edited));
                dialog.save_file().into_iter().for_each(|path| self.export(path));
            }
            Action::ExportSmaller => {
                self.leave_mark();
                self.quality = Some(Quality::Medium);
            }
            Action::ExportSmallerFile(quality) => {
                let dialog = pdf().set_file_name(name(self, &texts().file_smaller));
                dialog.save_file().into_iter().for_each(|path| self.export_smaller(path, quality));
            }
            Action::ExportSelected => {
                let dialog = pdf().set_file_name(name(self, &texts().file_pages));
                dialog.save_file().into_iter().for_each(|path| self.export_selected(path));
            }
            Action::Split => {
                dialog().pick_folder().into_iter().for_each(|folder| self.split(folder));
            }
            Action::Print => {
                let pages = self.pages.all();
                let name = self.stem(&texts().new_document);
                if self.print.choose(&name, pages.len()) {
                    self.start(Command::Print(pages));
                }
            }
            Action::Quit if self.needs_saving() => {
                self.leaving = Some(Leaving { next: Next::Close, saving: false });
            }
            Action::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Action::Remove if self.marking.selected() => self.remove_mark(),
            Action::Undo => self.go_back(ctx, History::undo),
            Action::Redo => self.go_back(ctx, History::redo),
            Action::AddText => self.choose_tool(Tool::Text),
            Action::AddNote => self.choose_tool(Tool::Note),
            Action::Highlight => self.choose_tool(Tool::Highlight),
            Action::FillForm => self.fill_form(),
            Action::Draw => self.choose_tool(Tool::Draw),
            Action::Sign => self.ask_signature(),
            Action::AddImage => self.choose_image(false),
            Action::SignatureImage => self.choose_image(true),
            Action::BlankPage => self.insert_blank_page(),
            Action::Watermark => self.open_watermark(),
            Action::WatermarkImage => self.choose_watermark_image(),
            Action::SelectAll => {
                self.leave_mark();
                self.pages.select_all();
            }
            Action::MoveBack => self.pages.move_selected_back(),
            Action::MoveForward => self.pages.move_selected_forward(),
            Action::Turn => self.pages.turn_selected(),
            Action::Remove => self.pages.remove_selected(),
        }
    }

    /// Takes note of the changes, once each of them is complete.
    fn record(&mut self, ctx: &Context) {
        let changing = ctx.input(|input| input.pointer.any_down()) || ctx.text_edit_focused();
        if !changing && !self.marking.busy() {
            self.history.record(self.pages.all());
        }
    }

    fn go_back(&mut self, ctx: &Context, step: impl Fn(&mut History) -> Option<Vec<PageChoice>>) {
        self.choose_tool(Tool::Select);
        // The last change may not be there yet.
        self.record(ctx);
        if let Some(pages) = step(&mut self.history) {
            self.pages = Pages::new(pages);
        }
    }

    fn source_action(&mut self, ui: &Ui, action: Option<sources::Action>) {
        match action {
            Some(sources::Action::Add(pages)) => self.insert(self.pages.items().len(), &pages),
            Some(sources::Action::Carry(page)) => self.carried = Some(page),
            Some(sources::Action::Detach(source)) => {
                self.files.list.remove(&source);
                self.history.forget(source);
                self.send(Command::Detach(vec![source]));
                ui.ctx().request_repaint();
            }
            None => {}
        }
    }

    /// Puts an empty page after the selected ones, or else after the current one. It is as big as the
    /// page before it.
    fn insert_blank_page(&mut self) {
        const A4: PageOrigin = PageOrigin::Blank { width: 595, height: 842 };

        let items = self.pages.items();
        let selected = items.iter().rposition(|item| item.selected);
        let last = items.len().checked_sub(1);
        let current = (self.view == View::Column).then_some(self.column.current);
        let before =
            selected.or(current).or(last).and_then(|index| Some((index, items.get(index)?)));
        let (index, page) = before.map_or((0, A4), |(index, item)| {
            let choice = &item.choice;
            let (width, height) = self.files.size(choice.origin, choice.quarter_turns);
            let [width, height] = [width, height].map(|side| side.round().max(1.0) as u32);
            (index + 1, PageOrigin::Blank { width, height })
        });
        self.insert(index, &[page]);
    }

    fn insert(&mut self, index: usize, pages: &[PageId]) {
        self.leave_mark();
        self.pages.insert(index, pages);
        self.reveal = Some(index);
        self.column.go_to(index);
    }

    /// Shows the actions, with the main one at the end.
    fn toolbar(&mut self, ui: &mut Ui) {
        let end = |ui: &mut Ui, editor: &mut Self| {
            let enabled = editor.can(Action::Export);
            let button = main_button(ui, enabled, Icon::Export, Action::Export.name());
            if Action::Export.explain(button).clicked() {
                editor.act(ui.ctx(), Action::Export);
            }
        };
        with_end(ui, self, end, |ui, editor| {
            editor.button(ui, Action::OpenPdf, Icon::OpenFile, true);
            editor.button(ui, Action::Attach, Icon::Attach, true);
            editor.button(ui, Action::BlankPage, Icon::Blank, false);
            editor.button(ui, Action::Save, Icon::Save, false);
            if print::AVAILABLE {
                editor.button(ui, Action::Print, Icon::Print, false);
            }
            ui.separator();
            editor.button(ui, Action::Undo, Icon::Undo, false);
            editor.button(ui, Action::Redo, Icon::Redo, false);
            ui.separator();
            editor.button(ui, Action::AddText, Icon::Text, true);
            editor.button(ui, Action::AddNote, Icon::Note, false);
            editor.button(ui, Action::Highlight, Icon::Highlight, false);
            editor.button(ui, Action::FillForm, Icon::Form, false);
            editor.button(ui, Action::Sign, Icon::Sign, true);
            editor.button(ui, Action::Draw, Icon::Draw, false);
            editor.button(ui, Action::AddImage, Icon::Image, false);
            editor.button(ui, Action::Watermark, Icon::Watermark, false);
            ui.separator();
            editor.button(ui, Action::SelectAll, Icon::SelectAll, false);
            editor.button(ui, Action::MoveBack, Icon::Back, false);
            editor.button(ui, Action::MoveForward, Icon::Forward, false);
            editor.button(ui, Action::Turn, Icon::Turn, false);
            editor.button(ui, Action::Remove, Icon::Remove, false);
            ui.separator();
            editor.button(ui, Action::Split, Icon::Split, false);
            editor.button(ui, Action::ExportSmaller, Icon::Smaller, false);
        });
    }

    fn button(&mut self, ui: &mut Ui, action: Action, icon: Icon, named: bool) {
        let button = if named { ToolButton::new } else { ToolButton::icon };
        let button = button(icon, action.name()).enabled(self.can(action));
        let button = button.on(self.marking.uses(action)).show(ui);
        if action.explain(button).clicked() {
            self.act(ui.ctx(), action);
        }
    }

    /// Shows what the final document has, and how to see it.
    fn final_controls(&mut self, ui: &mut Ui) {
        let count = self.pages.items().len();
        let selected = self.pages.selected().len();
        let views = |ui: &mut Ui, editor: &mut Self| {
            // This side goes from right to left.
            for (view, icon, name) in [
                (View::Column, Icon::Column, &texts().view_column),
                (View::Grid, Icon::Grid, &texts().view_grid),
            ] {
                if ToolButton::new(icon, name).on(editor.view == view).show(ui).clicked() {
                    editor.view = view;
                }
            }
        };
        with_end(ui, self, views, |ui, editor| {
            ui.heading(&texts().final_document);
            let text = fill(&texts().final_pages, &[("count", &count), ("selected", &selected)]);
            ui.label(RichText::new(text).small().weak());
            if editor.view == View::Column && count > 0 {
                ui.separator();
                editor.column.zoom.show(ui);
            }
        });
    }

    fn status(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if self.busy > 0 {
                ui.spinner();
            }
            match &self.message {
                Some(Message::Done(text)) => ui.label(text),
                Some(Message::Failed(text)) => ui.colored_label(ui.visuals().error_fg_color, text),
                None if self.needs_saving() => {
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, style::AMBER);
                    ui.label(&texts().unsaved)
                }
                None => ui.label(""),
            };
        });
    }

    /// The final document, in the way that the user chose.
    fn final_view(&mut self, ui: &mut Ui) {
        let count = self.pages.items().len();
        let background = Frame::new().fill(style::page_background(ui.visuals()));
        if self.view == View::Column && count > 0 {
            let width = NAVIGATOR_SIDE + 24.0 + ui.spacing().scroll.allocated_width() + 4.0;
            egui::Panel::right("navigator")
                .resizable(false)
                .exact_size(width)
                .frame(background)
                .show(ui, |ui| self.grid(ui, NAVIGATOR_SIDE, Some(self.column.current)));
            // The thumbnails can only move pages, so there are still as many.
            egui::Panel::bottom("pages").show(ui, |ui| {
                if let Some(page) = self.column.bar.show(ui, self.column.current, count) {
                    self.column.go_to(page);
                }
            });
        }
        egui::CentralPanel::default().frame(background).show(ui, |ui| {
            // A page may have been dropped on the thumbnails, but none can have gone.
            if self.view == View::Column && count > 0 {
                self.column(ui);
                return;
            }
            let place = ui.max_rect();
            self.grid(ui, THUMBNAIL_SIDE, None);
            if count == 0 {
                if self.files.list.is_empty() {
                    style::paint_welcome(ui.painter(), place, &texts().drop_here);
                    return;
                }
                ui.painter().text(
                    place.center(),
                    Align2::CENTER_CENTER,
                    &texts().empty_final,
                    FontId::proportional(18.0),
                    style::page_caption(ui.visuals()),
                );
            }
        });
    }

    /// Selects a page, or several with Ctrl and Shift.
    fn click(&mut self, ui: &Ui, index: usize) {
        let modifiers = ui.input(|input| input.modifiers);
        if modifiers.shift {
            self.pages.select_to(index);
        } else if modifiers.command {
            self.pages.toggle(index);
        } else {
            self.pages.select_only(index);
        }
    }

    /// Shows where a page that is dragged from the sources would go, and puts it there when it is
    /// dropped on this place.
    fn carry(&mut self, ui: &Ui, place: Rect, places: &impl Places) {
        let Some(page) = self.carried else { return };
        let (pointer, down) =
            ui.input(|input| (input.pointer.latest_pos(), input.pointer.primary_down()));
        let Some(pointer) = pointer.filter(|pointer| place.contains(*pointer)) else { return };
        let index = places.gap_at(pointer);
        if down {
            show_target(ui, places, index, pointer);
        } else {
            self.carried = None;
            self.insert(index, &[page]);
        }
    }

    /// Paints the dragged page at the pointer, until it is dropped anywhere.
    fn carried_page(&mut self, ui: &Ui) {
        let Some(page) = self.carried else { return };
        let (pointer, down) =
            ui.input(|input| (input.pointer.latest_pos(), input.pointer.primary_down()));
        if !down {
            self.carried = None;
        } else if let Some(pointer) = pointer {
            let square = Rect::from_center_size(pointer, Vec2::splat(70.0));
            self.files.paint(&foreground(ui), page, 0, square);
        }
    }
}

/// Where pages are on the screen, to put others between them.
trait Places {
    /// The place between two pages that is nearest to a point, as the index of the second one.
    fn gap_at(&self, point: Pos2) -> usize;
    /// A line for a gap.
    fn gap(&self, index: usize, pointer: Pos2) -> [Pos2; 2];
}

/// Shows controls in a row that can wrap, and others that stay at its right end.
fn with_end<T>(
    ui: &mut Ui,
    state: &mut T,
    end: impl FnOnce(&mut Ui, &mut T),
    controls: impl FnOnce(&mut Ui, &mut T),
) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            end(ui, state);
            let wrapped = Layout::left_to_right(Align::Center).with_main_wrap(true);
            ui.with_layout(wrapped, |ui| controls(ui, state));
        });
    });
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
fn show_target(ui: &Ui, places: &impl Places, index: usize, pointer: Pos2) {
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    ui.scroll_to_rect(Rect::from_center_size(pointer, vec2(1.0, 60.0)), None);
    let stroke = Stroke::new(3.0, style::page_caption(ui.visuals()));
    // A gap out of view is marked at the edge that is nearest to it.
    let view = ui.clip_rect().shrink(2.0);
    let line = places.gap(index, pointer).map(|point| view.clamp(point));
    foreground(ui).line_segment(line, stroke);
}
