//! Opens the document of the reader in the editor.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use eframe::egui::{Context, Id, Modal, OpenUrl};
use language::{fill, texts};

const EDITOR: &str = if cfg!(windows) { "free-pdf-editor.exe" } else { "free-pdf-editor" };
/// The folder of the installer, for one user and for all of them.
const FOLDERS: [(&str, &str); 2] =
    [("LOCALAPPDATA", r"Programs\Free PDF Suite"), ("ProgramFiles", "Free PDF Suite")];

#[derive(Default)]
pub struct ToEditor {
    problem: Option<Problem>,
}

enum Problem {
    /// The editor is not on this computer, or not where it can be found.
    Missing,
    Failed(io::Error),
}

impl ToEditor {
    pub fn open(&mut self, document: &Path) {
        self.problem = open(&folders(), document).err();
    }

    /// Shows why the editor did not open, if so. Call it in each frame.
    pub fn show(&mut self, ctx: &Context) {
        let Some(problem) = &self.problem else { return };
        let missing = matches!(problem, Problem::Missing);
        let modal = Modal::new(Id::unique("to editor")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(match problem {
                Problem::Missing => texts().editor_missing.clone(),
                Problem::Failed(error) => fill(&texts().editor_failed, &[("error", error)]),
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let page = missing && ui.button(&texts().update_page).clicked();
                if page {
                    ui.ctx().open_url(OpenUrl::new_tab(updates::PAGE));
                }
                ui.button(&texts().accept).clicked() || page
            })
            .inner
        });
        if modal.inner || modal.should_close() {
            self.problem = None;
        }
    }
}

/// Where the editor can be. The one next to this app has the same version, so it is first.
fn folders() -> Vec<PathBuf> {
    let app = std::env::current_exe().ok();
    let own = app.as_deref().and_then(Path::parent).map(Path::to_owned);
    let installed = FOLDERS.iter().filter_map(|(variable, folder)| {
        Some(Path::new(&std::env::var_os(variable)?).join(folder))
    });
    own.into_iter().chain(installed).collect()
}

fn open(folders: &[PathBuf], document: &Path) -> Result<(), Problem> {
    let editors = folders.iter().map(|folder| folder.join(EDITOR));
    let editor = editors.into_iter().find(|editor| editor.is_file()).ok_or(Problem::Missing)?;
    let document = std::path::absolute(document).map_err(Problem::Failed)?;
    // The editor goes on by itself, also when the reader closes.
    Command::new(editor).arg(document).spawn().map(drop).map_err(Problem::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_a_missing_editor_from_a_broken_one() {
        let folder = std::env::temp_dir().join(format!("free-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let folders = [folder.join("other"), folder.clone()];
        let open = || open(&folders, Path::new("a.pdf"));
        assert!(matches!(open(), Err(Problem::Missing)));
        // It is found in the second folder, but it is not a program.
        std::fs::write(folder.join(EDITOR), "").unwrap();
        assert!(matches!(open(), Err(Problem::Failed(_))));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
