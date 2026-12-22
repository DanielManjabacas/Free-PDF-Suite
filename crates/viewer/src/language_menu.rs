//! The menu to choose the language and to add others, which both apps have.

use std::path::Path;

use egui::{Context, Id, Modal, ScrollArea, Ui};
use language::{Language, PackError, fill, texts};

use crate::menu::{Chosen, item, toggle};

#[derive(Default)]
pub struct LanguageMenu {
    /// The languages to choose from, once the menu has been open.
    languages: Option<Vec<Language>>,
    chosen: Chosen<Action>,
    message: Option<String>,
}

#[derive(Clone, Copy)]
enum Action {
    AddPack,
    CreatePack,
}

impl LanguageMenu {
    /// Shows the menu in a bar.
    pub fn show(&mut self, ui: &mut Ui) {
        ui.menu_button(&texts().menu_language, |ui| {
            // The end of a long list should not be out of the window.
            let height = (ui.ctx().content_rect().height() - 170.0).max(80.0);
            let current = language::choice();
            let mut choice = None;
            if toggle(ui, true, current.is_none(), &texts().system_language, "").clicked() {
                choice = Some(None);
            }
            ui.separator();
            let languages = self.languages.get_or_insert_with(language::languages);
            ScrollArea::vertical().max_height(height).show(ui, |ui| {
                for language in languages {
                    let on = current.as_ref() == Some(&language.code);
                    if toggle(ui, true, on, &language.name, "").clicked() {
                        choice = Some(Some(language.code.clone()));
                    }
                }
            });
            ui.separator();
            if item(ui, true, &texts().add_pack, "").clicked() {
                self.chosen.set(Action::AddPack);
            }
            let create = item(ui, true, &texts().create_pack, "");
            if create.on_hover_text(&texts().create_pack_hint).clicked() {
                self.chosen.set(Action::CreatePack);
            }
            if let Some(choice) = choice {
                self.choose(choice);
            }
        });
    }

    /// Opens the dialogs of the options, and shows messages. Call it in each frame.
    pub fn update(&mut self, ctx: &Context) {
        let dialog = || rfd::FileDialog::new().add_filter(&texts().language_pack, &["lang"]);
        match self.chosen.take(ctx) {
            Some(Action::AddPack) => {
                dialog().pick_file().into_iter().for_each(|path| self.add_pack(&path));
            }
            Some(Action::CreatePack) => {
                let dialog = dialog().set_file_name("xx.lang");
                dialog.save_file().into_iter().for_each(|path| self.create_pack(&path));
            }
            None => {}
        }
        let Some(message) = &self.message else { return };
        let modal = Modal::new(Id::unique("language")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(message);
            ui.add_space(8.0);
            ui.button(&texts().accept).clicked()
        });
        if modal.inner || modal.should_close() {
            self.message = None;
        }
    }

    /// Whether a message is open, so that keys are not for what is behind it.
    pub fn asking(&self) -> bool {
        self.message.is_some()
    }

    /// Adds a language pack, and changes to it.
    pub fn add_pack(&mut self, path: &Path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match language::add_pack(path) {
            Ok(code) => {
                self.languages = None;
                self.choose(Some(code));
            }
            Err(PackError::Invalid) => {
                self.message = Some(fill(&texts().invalid_pack, &[("name", &name)]));
            }
            Err(PackError::Io(error)) => {
                let values: [(&str, &dyn std::fmt::Display); 2] =
                    [("name", &name), ("error", &error)];
                self.message = Some(fill(&texts().cannot_read, &values));
            }
        }
    }

    /// Writes the texts of the current language to a file, to translate them.
    pub fn create_pack(&mut self, path: &Path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.message = Some(match std::fs::write(path, language::pack()) {
            Ok(()) => fill(&texts().pack_created, &[("name", &name)]),
            Err(error) => fill(&texts().cannot_save, &[("name", &name), ("error", &error)]),
        });
    }

    fn choose(&mut self, code: Option<String>) {
        if let Err(error) = language::choose(code) {
            let values: [(&str, &dyn std::fmt::Display); 2] =
                [("name", &texts().menu_language), ("error", &error)];
            self.message = Some(fill(&texts().cannot_save, &values));
        }
    }
}
