//! Shows what the notes of a page say when the pointer is on them.

use egui::text::LayoutJob;
use egui::{Color32, FontSelection, Id, Label, Pos2, RichText, Role, Sense, Ui, WidgetInfo};
use engine::Note;
use language::texts;

use crate::icons::Icon;
use crate::{style, to_screen};

const WIDTH: f32 = 320.0;
/// The rest of a longer note would not fit in the window.
const MAX_LINES: usize = 25;

/// `corner` is where the top left of the page is on the screen.
pub fn show(ui: &Ui, notes: &[Note], page: usize, corner: Pos2, scale: f32) {
    let pointer = ui.input(|input| input.pointer.hover_pos());
    let pointed = |note: &&Note| {
        let place = pointer.map(|pointer| (pointer - corner) / scale);
        place.is_some_and(|place| note.rect.contains(place.x, place.y))
    };
    // Answers are often in the same place as the note, so one box shows them all.
    let mut together = Some(notes.iter().filter(pointed));

    for (index, note) in notes.iter().enumerate() {
        let place = to_screen(note.rect, corner, scale);
        if note.invisible {
            let side = place.width().min(place.height());
            ui.painter().rect(
                place,
                side / 8.0,
                style::AMBER,
                egui::Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
            Icon::Note.paint(ui.painter(), place.center(), side * 0.7, Color32::BLACK);
        }
        let response = ui.interact(place, Id::unique(("note", page, index)), Sense::hover());
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Label, true, format!("{}: {}", texts().note, note.text))
        });
        if pointed(&note)
            && let Some(together) = together.take()
        {
            response.on_hover_ui(|ui| {
                ui.set_max_width(WIDTH);
                for (index, note) in together.enumerate() {
                    if index > 0 {
                        ui.separator();
                    }
                    text(ui, note);
                }
            });
        }
    }
}

fn text(ui: &mut Ui, note: &Note) {
    if !note.author.is_empty() {
        ui.label(RichText::new(&note.author).family(style::family("semibold")));
    }
    let mut job = LayoutJob::default();
    RichText::new(&note.text).append_to(
        &mut job,
        ui.style(),
        FontSelection::Default,
        egui::Align::Center,
    );
    job.wrap.max_rows = MAX_LINES;
    job.wrap.max_width = WIDTH;
    ui.add(Label::new(job));
}
