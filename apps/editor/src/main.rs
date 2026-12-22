// Don't open a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use editor::Editor;
use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 800.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Free PDF Editor",
        options,
        Box::new(|creation| {
            let mut editor = Editor::new(&creation.egui_ctx);
            for path in std::env::args_os().skip(1) {
                editor.add(path.into());
            }
            Ok(Box::new(App(editor)))
        }),
    )
}

struct App(Editor);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.0.show(ui);
    }
}
