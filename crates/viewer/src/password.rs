use egui::{Context, Key};

/// Asks for the password of a protected PDF.
pub struct PasswordPrompt {
    name: String,
    input: String,
    wrong: bool,
}

pub enum PasswordAnswer {
    Password(String),
    Cancelled,
}

impl PasswordPrompt {
    /// `name` is what the user knows the file by, and `wrong` says that a password was already
    /// tried.
    pub fn new(name: String, wrong: bool) -> Self {
        Self { name, input: String::new(), wrong }
    }

    /// Shows the prompt, and returns the answer once there is one.
    pub fn show(&mut self, ctx: &Context) -> Option<PasswordAnswer> {
        let (mut accepted, mut cancelled) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("password")).show(ctx, |ui| {
            ui.heading("PDF protegido");
            ui.label(&self.name);
            let label = ui.label("Escribe la contraseña para abrirlo:");
            let input = ui
                .add(egui::TextEdit::singleline(&mut self.input).password(true))
                .labelled_by(label.id);
            if input.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                accepted = true;
            } else if !input.has_focus() && self.input.is_empty() {
                input.request_focus();
            }
            if self.wrong {
                ui.colored_label(ui.visuals().error_fg_color, "La contraseña no es correcta.");
            }
            ui.horizontal(|ui| {
                accepted |= ui.button("Aceptar").clicked();
                cancelled = ui.button("Cancelar").clicked();
            });
        });
        if accepted {
            Some(PasswordAnswer::Password(std::mem::take(&mut self.input)))
        } else if cancelled || modal.should_close() {
            Some(PasswordAnswer::Cancelled)
        } else {
            None
        }
    }
}
