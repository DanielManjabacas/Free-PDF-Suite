// Don't open a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use language::{texts, with_ctrl};
use viewer::Viewer;

const APP_NAME: &str = "Free PDF Reader";
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 800.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|creation| {
            let mut viewer = Viewer::new(&creation.egui_ctx);
            // Windows passes the file here when the user opens a PDF with the app.
            if let Some(path) = std::env::args_os().nth(1) {
                viewer.open(path.into());
            }
            Ok(Box::new(Reader { viewer, title: String::new() }))
        }),
    )
}

struct Reader {
    viewer: Viewer,
    title: String,
}

impl eframe::App for Reader {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let dropped =
            ui.input(|input| input.raw.dropped_files.first().map(|file| file.path().to_owned()));
        if let Some(path) = dropped {
            self.viewer.open(path);
        }

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let clicked = ui
                    .button(&texts().open)
                    .on_hover_text(with_ctrl(&texts().open_hint, "O"))
                    .clicked();
                if clicked || ui.input_mut(|input| input.consume_shortcut(&OPEN)) {
                    let dialog = rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
                    if let Some(path) = dialog.pick_file() {
                        self.viewer.open(path);
                    }
                }
                self.viewer.toolbar(ui);
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.viewer.show(ui));

        self.update_title(ui.ctx());
    }
}

impl Reader {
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
