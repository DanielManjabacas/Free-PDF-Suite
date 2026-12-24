//! What the user can do from the menus, the buttons and the keyboard.

use assembler::Quality;
use eframe::egui::{Key, KeyboardShortcut, Modifiers, Response, Ui};
use language::texts;
use viewer::menu::{bar, ctrl, item, toggle};
use viewer::print;

use crate::{Editor, View};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    New,
    OpenPdf,
    OpenProject,
    Attach,
    Save,
    SaveAs,
    Export,
    ExportSelected,
    /// Asks for the quality first.
    ExportSmaller,
    /// An export with the quality that the user chose.
    ExportSmallerFile(Quality),
    Split,
    Print,
    Quit,
    SelectAll,
    MoveBack,
    MoveForward,
    Turn,
    Remove,
    Undo,
    Redo,
    AddText,
    AddNote,
    Highlight,
    FillForm,
    Draw,
    Sign,
    AddImage,
    BlankPage,
    Watermark,
    /// An image for the watermark, from its options.
    WatermarkImage,
    /// An image as a signature, from the question for one.
    SignatureImage,
}

/// The actions with keys. Those of the second list are for the text while the user types it.
const KEYS: [(Action, Key); 6] = [
    (Action::New, Key::N),
    (Action::OpenPdf, Key::O),
    (Action::Attach, Key::D),
    (Action::Save, Key::S),
    (Action::Export, Key::E),
    (Action::Print, Key::P),
];
const PAGE_KEYS: [(Action, Modifiers, Key); 5] = [
    (Action::SelectAll, Modifiers::COMMAND, Key::A),
    (Action::Remove, Modifiers::NONE, Key::Delete),
    // First, because without it Ctrl Z would take the keys.
    (Action::Redo, Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z),
    (Action::Undo, Modifiers::COMMAND, Key::Z),
    (Action::Redo, Modifiers::COMMAND, Key::Y),
];

impl Action {
    pub fn name(self) -> &'static str {
        let texts = texts();
        match self {
            Self::New => &texts.new_project,
            Self::OpenPdf => &texts.open_pdf,
            Self::OpenProject => &texts.open_project,
            Self::Attach => &texts.attach_pdf,
            Self::Save => &texts.save_project,
            Self::SaveAs => &texts.save_project_as,
            Self::Export => &texts.export_pdf,
            Self::ExportSelected => &texts.export_selected,
            Self::ExportSmaller | Self::ExportSmallerFile(_) => &texts.export_smaller,
            Self::Split => &texts.split,
            Self::Print => &texts.print,
            Self::Quit => &texts.quit,
            Self::SelectAll => &texts.select_all,
            Self::MoveBack => &texts.move_back,
            Self::MoveForward => &texts.move_forward,
            Self::Turn => &texts.rotate,
            Self::Remove => &texts.remove,
            Self::Undo => &texts.undo,
            Self::Redo => &texts.redo,
            Self::AddText => &texts.add_text,
            Self::AddNote => &texts.add_note,
            Self::Highlight => &texts.highlight,
            Self::FillForm => &texts.fill_form,
            Self::Draw => &texts.draw,
            Self::Sign => &texts.sign,
            Self::AddImage | Self::SignatureImage | Self::WatermarkImage => &texts.add_image,
            Self::BlankPage => &texts.blank_page,
            Self::Watermark => &texts.watermark,
        }
    }

    /// More about what it does, if the name is not enough.
    fn hint(self) -> Option<&'static str> {
        let texts = texts();
        Some(match self {
            Self::New => &texts.new_project_hint,
            Self::OpenPdf => &texts.open_pdf_hint,
            Self::OpenProject => &texts.open_project_hint,
            Self::Attach => &texts.attach_pdf_hint,
            Self::Save => &texts.save_project_hint,
            Self::Export => &texts.export_pdf_hint,
            Self::ExportSelected => &texts.export_selected_hint,
            Self::ExportSmaller => &texts.export_smaller_hint,
            Self::Split => &texts.split_hint,
            Self::Turn => &texts.rotate_hint,
            Self::Remove => &texts.remove_hint,
            Self::AddNote => &texts.add_note_hint,
            Self::Highlight => &texts.highlight_hint,
            Self::FillForm => &texts.fill_form_hint,
            Self::Sign => &texts.sign_hint,
            Self::BlankPage => &texts.blank_page_hint,
            Self::Watermark => &texts.watermark_hint,
            _ => return None,
        })
    }

    fn keys(self) -> String {
        match self {
            Self::New => ctrl("N"),
            Self::OpenPdf => ctrl("O"),
            Self::Attach => ctrl("D"),
            Self::Save => ctrl("S"),
            Self::Export => ctrl("E"),
            Self::Print => ctrl("P"),
            Self::SelectAll => ctrl("A"),
            Self::Remove => texts().delete.clone(),
            Self::Undo => ctrl("Z"),
            Self::Redo => ctrl("Y"),
            Self::Quit => "Alt+F4".to_owned(),
            _ => String::new(),
        }
    }

    /// Adds the hint and the keys to a button.
    pub fn explain(self, button: Response) -> Response {
        let (hint, keys) = (self.hint().unwrap_or(self.name()), self.keys());
        let keys = if keys.is_empty() { keys } else { format!(" ({keys})") };
        button.on_hover_text(format!("{hint}{keys}"))
    }
}

impl Editor {
    pub fn menus(&mut self, ui: &mut Ui) {
        bar(ui, |ui| {
            ui.menu_button(&texts().menu_file, |ui| {
                self.options(ui, &[Action::New, Action::OpenProject]);
                self.options(ui, &[Action::Save, Action::SaveAs]);
                ui.separator();
                self.options(ui, &[Action::OpenPdf, Action::Attach]);
                ui.separator();
                self.options(ui, &[Action::Export, Action::ExportSmaller, Action::ExportSelected]);
                ui.separator();
                if print::AVAILABLE {
                    self.options(ui, &[Action::Print]);
                    ui.separator();
                }
                self.options(ui, &[Action::Quit]);
            });
            ui.menu_button(&texts().menu_edit, |ui| {
                self.options(ui, &[Action::Undo, Action::Redo]);
                ui.separator();
                self.options(ui, &[Action::BlankPage, Action::SelectAll]);
                ui.separator();
                self.options(ui, &[Action::MoveBack, Action::MoveForward]);
                self.options(ui, &[Action::Turn, Action::Remove]);
            });
            ui.menu_button(&texts().menu_view, |ui| {
                for (view, name) in
                    [(View::Grid, &texts().view_grid), (View::Column, &texts().view_column)]
                {
                    if toggle(ui, true, self.view == view, name, "").clicked() {
                        self.view = view;
                    }
                }
                ui.separator();
                let column = self.view == View::Column && !self.pages.items().is_empty();
                self.column.zoom.menu(ui, column);
                ui.separator();
                self.column.bar.menu(ui, column);
            });
            ui.menu_button(&texts().menu_tools, |ui| {
                self.options(ui, &[Action::AddText, Action::AddNote, Action::Highlight]);
                self.options(ui, &[Action::FillForm]);
                ui.separator();
                self.options(
                    ui,
                    &[Action::Sign, Action::Draw, Action::AddImage, Action::Watermark],
                );
                ui.separator();
                self.options(ui, &[Action::Split]);
            });
            self.language.show(ui);
            self.help.show(ui);
        });
    }

    fn options(&mut self, ui: &mut Ui, actions: &[Action]) {
        for &action in actions {
            let option = item(ui, self.can(action), action.name(), &action.keys());
            let option = match action.hint() {
                Some(hint) => option.on_hover_text(hint),
                None => option,
            };
            if option.clicked() {
                self.chosen.set(action);
            }
        }
    }

    /// Does what the user asks for with the keyboard.
    pub fn shortcuts(&mut self, ui: &Ui) {
        if self.asking() {
            return;
        }
        let typing = ui.ctx().text_edit_focused();
        let actions = KEYS.map(|(action, key)| (action, Modifiers::COMMAND, key));
        let page_actions = PAGE_KEYS.into_iter().filter(|_| !typing);
        for (action, modifiers, key) in actions.into_iter().chain(page_actions) {
            let shortcut = KeyboardShortcut::new(modifiers, key);
            if self.can(action) && ui.input_mut(|input| input.consume_shortcut(&shortcut)) {
                self.act(ui.ctx(), action);
            }
        }
    }
}
