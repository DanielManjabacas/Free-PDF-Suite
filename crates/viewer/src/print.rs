//! Printing, as the user sees it in both apps.

use std::sync::Arc;
use std::time::Duration;

use egui::{Context, Id, Key, KeyboardShortcut, Modal, Modifiers, ProgressBar};
use language::{fill, texts};
use printing::{Job, Printing};

use crate::style;

pub use printing::AVAILABLE;

pub const PRINT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::P);

/// Asks for a printer, and shows how the printing goes.
#[derive(Default)]
pub struct Print {
    state: State,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// The user chose a printer, and it waits for the PDF.
    Chosen(Job),
    Printing(Printing),
    Failed(String),
}

impl Print {
    /// Asks the user for a printer. Returns whether to call `start` or `fail` next.
    pub fn choose(&mut self, name: &str, pages: usize) -> bool {
        match printing::choose(name, pages) {
            Ok(None) => return false,
            Ok(Some(job)) => {
                self.state = State::Chosen(job);
                return true;
            }
            Err(error) => self.fail(&error),
        }
        false
    }

    /// Prints a PDF on the printer that the user chose.
    pub fn start(&mut self, data: Arc<Vec<u8>>, password: String) {
        match std::mem::take(&mut self.state) {
            State::Chosen(job) => self.state = State::Printing(job.start(data, password)),
            other => self.state = other,
        }
    }

    pub fn fail(&mut self, error: &str) {
        self.state = State::Failed(fill(&texts().print_failed, &[("error", &error)]));
    }

    /// Whether there is something of this on the screen, or about to be.
    pub fn asking(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    /// Shows the progress, or what went wrong. Call it in each frame.
    pub fn show(&mut self, ctx: &Context) {
        if let State::Printing(printing) = &mut self.state
            && let Some(result) = printing.result()
        {
            match result {
                Ok(()) => self.state = State::Idle,
                Err(error) => self.fail(&error),
            }
        }
        match &self.state {
            State::Idle | State::Chosen(_) => {}
            State::Printing(printing) => {
                let (done, count) = printing.progress();
                Modal::new(Id::unique("printing")).show(ctx, |ui| {
                    ui.set_width(300.0);
                    ui.heading(&texts().printing);
                    let page = (done + 1).min(count);
                    ui.label(fill(
                        &texts().print_progress,
                        &[("number", &page), ("total", &count)],
                    ));
                    let track = style::page_background(ui.visuals());
                    ui.visuals_mut().extreme_bg_color = track;
                    let color = style::accent(ui.visuals()).0;
                    let bar = ProgressBar::new(done as f32 / count.max(1) as f32);
                    ui.add(bar.fill(color).desired_height(8.0));
                    ui.add_space(8.0);
                    if ui.button(&texts().cancel).clicked() {
                        printing.cancel();
                    }
                });
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            State::Failed(error) => {
                let modal = Modal::new(Id::unique("printing")).show(ctx, |ui| {
                    ui.set_max_width(400.0);
                    ui.colored_label(ui.visuals().error_fg_color, error);
                    ui.add_space(8.0);
                    ui.button(&texts().accept).clicked()
                });
                if modal.inner || modal.should_close() {
                    self.state = State::Idle;
                }
            }
        }
    }
}
