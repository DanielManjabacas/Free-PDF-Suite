// Don't open a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod default_app;
mod to_editor;

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use language::{texts, with_ctrl};
use to_editor::ToEditor;
use updates::Updates;
use viewer::Viewer;
use viewer::help_menu::HelpMenu;
use viewer::icons::{Icon, ToolButton};
use viewer::language_menu::LanguageMenu;
use viewer::menu::{self, Chosen, ctrl, item};
use viewer::print::{self, PRINT, Print};

const APP_NAME: &str = "Free PDF Reader";
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const EDIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::E);

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/reader.png"))
        .expect("the icon is a valid PNG");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    let updates = Updates::of_system();
    let help = HelpMenu::new(updates.clone());
    let started = updates.clone();
    let result = eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |creation| {
            let ctx = creation.egui_ctx.clone();
            started.start(move || ctx.request_repaint());
            let mut viewer = Viewer::new(&creation.egui_ctx);
            // Windows passes the file here when the user opens a PDF with the app.
            if let Some(path) = std::env::args_os().nth(1) {
                viewer.open(path.into());
            }
            Ok(Box::new(Reader {
                viewer,
                title: String::new(),
                chosen: Chosen::default(),
                print: Print::default(),
                to_editor: ToEditor::default(),
                language: LanguageMenu::default(),
                help,
            }))
        }),
    );
    updates.finish();
    result
}

struct Reader {
    viewer: Viewer,
    title: String,
    /// What the user chose in a menu or with a button.
    chosen: Chosen<Action>,
    print: Print,
    to_editor: ToEditor,
    language: LanguageMenu,
    help: HelpMenu,
}

/// What opens a dialog of Windows or another app.
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Open,
    Print,
    Edit,
}

impl eframe::App for Reader {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let dropped =
            ui.input(|input| input.raw.dropped_files.first().map(|file| file.path().to_owned()));
        if let Some(path) = dropped {
            self.viewer.open(path);
        }

        let mut action = self.chosen.take(ui.ctx());
        for (keys, other) in [(OPEN, Action::Open), (PRINT, Action::Print), (EDIT, Action::Edit)] {
            if ui.input_mut(|input| input.consume_shortcut(&keys)) {
                action = Some(other);
            }
        }
        if action == Some(Action::Print) && !self.print.asking() {
            self.viewer.print(&mut self.print);
        }
        if action == Some(Action::Edit)
            && let Some(path) = self.viewer.path()
        {
            self.to_editor.open(path);
        }
        if action == Some(Action::Open) {
            let dialog = rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
            if let Some(path) = dialog.pick_file() {
                self.viewer.open(path);
            }
        }
        self.menus(ui);
        self.language.update(ui.ctx());
        self.help.update(ui.ctx());
        self.print.show(ui.ctx());
        self.to_editor.show(ui.ctx());
        self.viewer.receive(ui.ctx());
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let open = ToolButton::new(Icon::OpenFile, &texts().open_pdf).show(ui);
                if open.on_hover_text(with_ctrl(&texts().open_pdf, "O")).clicked() {
                    self.chosen.set(Action::Open);
                }
                if print::AVAILABLE && self.viewer.has_document() {
                    let print = ToolButton::new(Icon::Print, &texts().print).show(ui);
                    if print.on_hover_text(with_ctrl(&texts().print, "P")).clicked() {
                        self.chosen.set(Action::Print);
                    }
                }
                if self.viewer.has_document() {
                    let edit = ToolButton::new(Icon::Draw, &texts().menu_edit).show(ui);
                    if edit.on_hover_text(with_ctrl(&texts().edit_document, "E")).clicked() {
                        self.chosen.set(Action::Edit);
                    }
                }
                self.viewer.toolbar(ui);
            });
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.viewer.show(ui));

        self.update_title(ui.ctx());
    }
}

impl Reader {
    fn menus(&mut self, ui: &mut egui::Ui) {
        menu::bar(ui, |ui| {
            ui.menu_button(&texts().menu_file, |ui| {
                if item(ui, true, &texts().open_pdf, &ctrl("O")).clicked() {
                    self.chosen.set(Action::Open);
                }
                let any = self.viewer.has_document();
                if item(ui, any, &texts().edit_document, &ctrl("E")).clicked() {
                    self.chosen.set(Action::Edit);
                }
                if print::AVAILABLE {
                    ui.separator();
                    if item(ui, any, &texts().print, &ctrl("P")).clicked() {
                        self.chosen.set(Action::Print);
                    }
                }
                #[cfg(windows)]
                {
                    ui.separator();
                    if item(ui, true, &texts().make_default, "").clicked()
                        && let Err(error) = default_app::choose()
                    {
                        rfd::MessageDialog::new()
                            .set_level(rfd::MessageLevel::Error)
                            .set_title(APP_NAME)
                            .set_description(error.to_string())
                            .show();
                    }
                }
                ui.separator();
                if item(ui, true, &texts().quit, "Alt+F4").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button(&texts().menu_edit, |ui| self.viewer.edit_menu(ui));
            ui.menu_button(&texts().menu_view, |ui| self.viewer.view_menu(ui));
            self.language.show(ui);
            self.help.show(ui);
        });
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match self.viewer.path().and_then(|path| path.file_name()) {
            Some(name) => format!("{} - {APP_NAME}", name.to_string_lossy()),
            None => APP_NAME.to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}
