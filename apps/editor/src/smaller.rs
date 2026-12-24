//! Asks how small a PDF has to be.

use assembler::Quality;
use eframe::egui::{Context, Id, Modal};
use language::texts;

use crate::Editor;
use crate::menus::Action;

impl Editor {
    /// Asks for the quality, and then for the file.
    pub(crate) fn ask_quality(&mut self, ctx: &Context) {
        let Some(quality) = &mut self.quality else { return };
        let (mut accept, mut cancel) = (false, false);
        let modal = Modal::new(Id::unique("quality")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(&texts().export_smaller);
            ui.label(&texts().export_smaller_hint);
            ui.add_space(4.0);
            for (option, name) in [
                (Quality::High, &texts().quality_high),
                (Quality::Medium, &texts().quality_medium),
                (Quality::Low, &texts().quality_low),
            ] {
                ui.radio_value(quality, option, name);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                accept = ui.button(&texts().export_pdf).clicked();
                cancel = ui.button(&texts().cancel).clicked();
            });
        });
        if accept {
            // The dialog of the system comes when the question is gone from the screen.
            self.chosen.set(Action::ExportSmallerFile(*quality));
            self.quality = None;
        } else if cancel || modal.should_close() {
            self.quality = None;
        }
    }
}

/// How big a file is, for people.
pub fn describe_size(bytes: usize) -> String {
    let kilobytes = bytes.div_ceil(1000);
    // Without decimals, because languages write them in different ways.
    if kilobytes < 10_000 {
        format!("{kilobytes} KB")
    } else {
        format!("{} MB", (kilobytes + 500) / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_sizes() {
        let sizes = [1, 999_001, 9_999_000, 10_499_000, 25_600_000];
        assert_eq!(sizes.map(describe_size), ["1 KB", "1000 KB", "9999 KB", "10 MB", "26 MB"]);
    }
}
