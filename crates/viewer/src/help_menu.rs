//! The help menu with the updates, which both apps have.

use egui::{Align, Context, Id, Layout, Modal, OpenUrl, Ui};
use language::{fill, texts};
use updates::{State, Updates, Version};

use crate::menu::{item, toggle};

#[derive(Default)]
pub struct HelpMenu {
    updates: Updates,
    /// The user wants to know how the updates are.
    asking: bool,
    /// Why the choice of the user could not be saved.
    error: Option<String>,
}

impl HelpMenu {
    pub fn new(updates: Updates) -> Self {
        Self { updates, ..Self::default() }
    }

    /// Shows the menu in a bar, and at the end of it whether there is a new version.
    pub fn show(&mut self, ui: &mut Ui) {
        ui.menu_button(&texts().menu_help, |ui| {
            if item(ui, true, &texts().check_updates, "").clicked() {
                let ctx = ui.ctx().clone();
                self.updates.check(move || ctx.request_repaint());
                self.asking = true;
            }
            if self.updates.can_install() {
                let on = self.updates.automatic();
                if toggle(ui, true, on, &texts().auto_update, "").clicked()
                    && let Err(error) = self.updates.set_automatic(!on)
                {
                    let values: [(&str, &dyn std::fmt::Display); 2] =
                        [("name", &texts().auto_update), ("error", &error)];
                    self.error = Some(fill(&texts().cannot_save, &values));
                }
            }
            ui.separator();
            let version = fill(&texts().app_version, &[("version", &Version::current())]);
            item(ui, false, &version, "");
        });
        if let State::Ready(version) = self.updates.state() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = fill(&texts().new_version, &[("version", &version)]);
                if ui.button(text).on_hover_text(ready(version)).clicked() {
                    self.asking = true;
                }
            });
        }
    }

    /// Shows the answers. Call it in each frame.
    pub fn update(&mut self, ctx: &Context) {
        if !self.asking() {
            return;
        }
        let state = self.updates.state();
        let text = match (&self.error, &state) {
            (Some(error), _) => error.clone(),
            (None, State::Quiet) => {
                self.asking = false;
                return;
            }
            (None, State::Checking) => texts().searching.clone(),
            (None, State::Downloading(version)) => {
                fill(&texts().downloading_update, &[("version", version)])
            }
            (None, State::Ready(version)) => ready(*version),
            (None, State::Available(version)) => {
                fill(&texts().update_available, &[("version", version)])
            }
            (None, State::Newest) => texts().newest_version.clone(),
            (None, State::Failed(error)) => fill(&texts().update_failed, &[("error", error)]),
        };
        let modal = Modal::new(Id::unique("updates")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.horizontal(|ui| {
                if matches!(state, State::Checking | State::Downloading(_)) {
                    ui.spinner();
                }
                ui.label(text);
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let page = self.error.is_none() && matches!(state, State::Available(_));
                if page && ui.button(&texts().update_page).clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(updates::PAGE));
                    return true;
                }
                ui.button(&texts().accept).clicked()
            })
            .inner
        });
        if modal.inner || modal.should_close() {
            self.asking = false;
            self.error = None;
        }
    }

    /// Whether a message is open, so that keys are not for what is behind it.
    pub fn asking(&self) -> bool {
        self.asking || self.error.is_some()
    }
}

fn ready(version: Version) -> String {
    fill(&texts().update_ready, &[("version", &version)])
}
