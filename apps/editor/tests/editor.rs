use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use editor::Editor;
use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const FIRST: &str = "three-pages.pdf";

fn sample(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "../../crates/engine/tests/samples", name].iter().collect()
}

/// An empty folder for the files of one test.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

struct Test(Harness<'static, Option<Editor>>);

impl Test {
    fn new(files: &[&str]) -> Self {
        let files: Vec<PathBuf> = files.iter().map(|name| sample(name)).collect();
        Self(Harness::builder().with_size([1000.0, 700.0]).build_ui_state(
            move |ui, editor: &mut Option<Editor>| {
                let editor = editor.get_or_insert_with(|| {
                    let mut editor = Editor::new(ui.ctx());
                    files.iter().for_each(|path| editor.add(path.clone()));
                    editor
                });
                editor.show(ui);
            },
            None,
        ))
    }

    /// Files are read and written on another thread, so results can take a few frames to show.
    fn wait_for(&mut self, label: &str) {
        let start = Instant::now();
        while self.0.query_by_label_contains(label).is_none() {
            assert!(start.elapsed() < Duration::from_secs(20), "\"{label}\" never appeared");
            std::thread::sleep(Duration::from_millis(5));
            self.0.step();
        }
        self.0.run_steps(3);
    }

    fn click(&mut self, label: &str) {
        self.0.get_by_label(label).click();
        self.0.run_steps(3);
    }

    fn click_with(&mut self, modifiers: Modifiers, label: &str) {
        self.0.get_by_label(label).click_modifiers(modifiers);
        self.0.run_steps(3);
    }

    fn editor(&mut self) -> &mut Editor {
        self.0.state_mut().as_mut().unwrap()
    }
}

/// The titles of the pages of a file. Each sample page starts with one of these.
fn titles(path: &Path) -> Vec<&'static str> {
    let document = engine::open(fs::read(path).unwrap(), "").unwrap();
    (0..document.page_sizes().len())
        .map(|page| {
            let text = document.text(page);
            let title = ["uno", "dos", "tres"]
                .into_iter()
                .find(|title| !text.find(&format!("Página {title}")).is_empty());
            title.unwrap()
        })
        .collect()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn merges_files_in_the_order_on_display() {
    let folder = folder("merge");
    let mut test = Test::new(&[FIRST, FIRST]);
    test.wait_for("6 páginas, 0 seleccionadas");
    let path = folder.join("unido.pdf");
    test.editor().save(path.clone());
    test.wait_for("Guardado:");
    assert_eq!(titles(&path), ["uno", "dos", "tres", "uno", "dos", "tres"]);
    assert_eq!(names(&folder), ["unido.pdf"]);
}

#[test]
fn reorders_removes_and_saves_the_selection() {
    let folder = folder("edit");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("3 páginas, 0 seleccionadas");
    test.click("three-pages.pdf, página 3");
    test.click("<");
    test.click("<");
    test.click("three-pages.pdf, página 2");
    test.click("Quitar");
    test.wait_for("2 páginas, 0 seleccionadas");
    let all = folder.join("todo.pdf");
    test.editor().save(all.clone());
    test.wait_for("Guardado:");
    assert_eq!(titles(&all), ["tres", "uno"]);

    test.click("three-pages.pdf, página 1");
    let one = folder.join("una.pdf");
    test.editor().save_selected(one.clone());
    test.wait_for("una.pdf");
    assert_eq!(titles(&one), ["uno"]);
}

#[test]
fn drags_pages_to_another_place() {
    let folder = folder("drag");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("3 páginas, 0 seleccionadas");
    let start = test.0.get_by_label("three-pages.pdf, página 1").rect().center();
    let end = test.0.get_by_label("three-pages.pdf, página 3").rect().center();
    test.0.drag_at(start);
    test.0.run_steps(2);
    test.0.hover_at(end - (end - start) * 0.3);
    test.0.run_steps(2);
    test.0.drop_at(end - (end - start) * 0.2);
    test.0.run_steps(3);
    let path = folder.join("orden.pdf");
    test.editor().save(path.clone());
    test.wait_for("Guardado:");
    assert_eq!(titles(&path), ["dos", "uno", "tres"]);
}

#[test]
fn splits_the_selection_without_replacing_files() {
    let folder = folder("split");
    fs::write(folder.join("three-pages - página 1.pdf"), "otro archivo").unwrap();
    let mut test = Test::new(&[FIRST]);
    test.wait_for("3 páginas, 0 seleccionadas");
    test.click("three-pages.pdf, página 1");
    test.click_with(Modifiers::COMMAND, "three-pages.pdf, página 3");
    test.wait_for("3 páginas, 2 seleccionadas");
    test.editor().split(folder.clone());
    test.wait_for("Guardados 2 archivos");
    assert_eq!(
        names(&folder),
        [
            "three-pages - página 1 (2).pdf",
            "three-pages - página 1.pdf",
            "three-pages - página 3.pdf"
        ]
    );
    assert_eq!(titles(&folder.join("three-pages - página 1 (2).pdf")), ["uno"]);
    assert_eq!(titles(&folder.join("three-pages - página 3.pdf")), ["tres"]);
}

#[test]
fn never_changes_an_original() {
    let folder = folder("original");
    let copy = folder.join("original.pdf");
    fs::copy(sample(FIRST), &copy).unwrap();
    let mut test = Test::new(&[]);
    test.wait_for("0 páginas");
    test.editor().add(copy.clone());
    test.wait_for("3 páginas");
    test.click("Seleccionar todo");
    test.click("Girar");
    test.editor().save(copy.clone());
    test.wait_for("Elige otro nombre");
    assert!(fs::read(&copy).unwrap() == fs::read(sample(FIRST)).unwrap());
}

#[test]
fn asks_for_passwords_and_goes_on_after_errors() {
    let mut test = Test::new(&["no-existe.pdf", "password-secreto.pdf", FIRST]);
    test.wait_for("PDF protegido");
    test.0.event(eframe::egui::Event::Text("secreto".to_owned()));
    test.0.run_steps(2);
    test.0.key_press(Key::Enter);
    test.wait_for("6 páginas, 0 seleccionadas");
}
