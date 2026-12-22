// Don't open a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use editor::Editor;
use eframe::egui;
use updates::Updates;

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/editor.png"))
        .expect("the icon is a valid PNG");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1330.0, 800.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    let updates = Updates::of_system();
    let started = updates.clone();
    let result = eframe::run_native(
        "Free PDF Editor",
        options,
        Box::new(move |creation| {
            let ctx = creation.egui_ctx.clone();
            let mut editor = Editor::new(&ctx, started.clone());
            started.start(move || ctx.request_repaint());
            editor.receive_files(std::env::args_os().skip(1).map(Into::into).collect());
            Ok(Box::new(App(editor)))
        }),
    );
    updates.finish();
    result
}

struct App(Editor);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.0.show(ui);
    }
}
