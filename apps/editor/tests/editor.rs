use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use editor::{Editor, Tool};
use eframe::egui::{Event, Key, Modifiers, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use updates::Updates;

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
        language::force("es");
        let files: Vec<PathBuf> = files.iter().map(|name| sample(name)).collect();
        Self(Harness::builder().with_size([1200.0, 700.0]).build_ui_state(
            move |ui, editor: &mut Option<Editor>| {
                // The fonts are ready in the frame after this one.
                let Some(editor) = editor else {
                    editor
                        .insert(Editor::new(ui.ctx(), Updates::default()))
                        .receive_files(files.clone());
                    return;
                };
                editor.show(ui);
            },
            None,
        ))
    }

    /// Files are read and written on another thread, so results can take a few frames to show.
    fn wait_for(&mut self, label: &str) {
        let start = Instant::now();
        while self.0.query_all_by_label_contains(label).next().is_none() {
            assert!(start.elapsed() < Duration::from_secs(20), "\"{label}\" never appeared");
            std::thread::sleep(Duration::from_millis(5));
            self.0.step();
        }
        self.0.run_steps(3);
    }

    fn wait_for_no(&mut self, label: &str) {
        let start = Instant::now();
        while self.0.query_all_by_label_contains(label).next().is_some() {
            assert!(start.elapsed() < Duration::from_secs(20), "\"{label}\" never went away");
            std::thread::sleep(Duration::from_millis(5));
            self.0.step();
        }
    }

    fn type_password(&mut self, password: &str) {
        self.0.run_steps(2);
        self.0.event(Event::Text(password.to_owned()));
        self.0.run_steps(2);
        self.0.key_press(Key::Enter);
        self.0.run_steps(3);
    }

    fn click(&mut self, label: &str) {
        self.0.get_by_label(label).click();
        self.0.run_steps(3);
    }

    /// Chooses an option of a menu.
    fn choose(&mut self, menu: &str, option: &str) {
        self.click(menu);
        // The menu comes before the buttons that have the same name.
        self.0.get_all_by_label(option).next().unwrap().click();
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
fn attaches_files_and_merges_them() {
    let folder = folder("merge");
    let mut test = Test::new(&[FIRST, FIRST]);
    test.wait_for("Páginas: 3, en uso: 0");
    test.wait_for("Páginas: 3, seleccionadas: 0");
    let sources = test.0.get_all_by_label("Añadir todas").count();
    assert_eq!(sources, 2);
    test.0.get_all_by_label("Añadir todas").last().unwrap().click();
    test.wait_for("Páginas: 6, seleccionadas: 3");
    let path = folder.join("unido.pdf");
    test.editor().export(path.clone());
    test.wait_for("PDF creado:");
    assert_eq!(titles(&path), ["uno", "dos", "tres", "uno", "dos", "tres"]);
    assert_eq!(names(&folder), ["unido.pdf"]);
}

#[test]
fn reorders_removes_and_saves_the_selection() {
    let folder = folder("edit");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.click("three-pages.pdf, página 3");
    test.click("Mover antes");
    test.click("Mover antes");
    test.click("three-pages.pdf, página 2");
    test.click("Quitar");
    test.wait_for("Páginas: 2, seleccionadas: 0");
    let all = folder.join("todo.pdf");
    test.editor().export(all.clone());
    test.wait_for("PDF creado:");
    assert_eq!(titles(&all), ["tres", "uno"]);

    test.click("three-pages.pdf, página 1");
    let one = folder.join("una.pdf");
    test.editor().export_selected(one.clone());
    test.wait_for("una.pdf");
    assert_eq!(titles(&one), ["uno"]);
}

#[test]
fn drags_pages_to_another_place() {
    let folder = folder("drag");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    let start = test.0.get_by_label("three-pages.pdf, página 1").rect().center();
    let end = test.0.get_by_label("three-pages.pdf, página 3").rect().center();
    test.0.drag_at(start);
    test.0.run_steps(2);
    test.0.hover_at(end - (end - start) * 0.3);
    test.0.run_steps(2);
    test.0.drop_at(end - (end - start) * 0.2);
    test.0.run_steps(3);
    let path = folder.join("orden.pdf");
    test.editor().export(path.clone());
    test.wait_for("PDF creado:");
    assert_eq!(titles(&path), ["dos", "uno", "tres"]);
}

#[test]
fn splits_the_selection_without_replacing_files() {
    let folder = folder("split");
    fs::write(folder.join("three-pages - página 1.pdf"), "otro archivo").unwrap();
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.click("three-pages.pdf, página 1");
    test.click_with(Modifiers::COMMAND, "three-pages.pdf, página 3");
    test.wait_for("Páginas: 3, seleccionadas: 2");
    test.editor().split(folder.clone());
    test.wait_for("PDF creados: 2");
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
    test.wait_for("Páginas: 0");
    test.editor().open(copy.clone());
    test.wait_for("Páginas: 3");
    test.click("Seleccionar todo");
    test.click("Girar");
    test.editor().export(copy.clone());
    test.wait_for("Elige otro nombre");
    assert!(fs::read(&copy).unwrap() == fs::read(sample(FIRST)).unwrap());
}

#[test]
fn asks_for_passwords_and_goes_on_after_errors() {
    let mut test = Test::new(&["no-existe.pdf", "password-secreto.pdf", FIRST]);
    test.wait_for("PDF protegido");
    test.wait_for("three-pages.pdf");
    test.type_password("secreto");
    test.wait_for("password-secreto.pdf");
    test.wait_for("Páginas: 0, seleccionadas: 0");
    test.wait_for("No se pudo leer «no-existe.pdf»");
}

#[test]
fn adds_single_pages_with_the_button_and_by_dragging() {
    let folder = folder("pages");
    let mut test = Test::new(&[]);
    test.editor().attach(sample(FIRST));
    test.wait_for("Páginas: 3, en uso: 0");
    test.wait_for("Páginas: 0, seleccionadas: 0");
    test.click("Añadir three-pages.pdf, página 3");
    test.wait_for("Páginas: 1, seleccionadas: 1");

    // The button is at the bottom right of its page, so the page itself is above it.
    let button = test.0.get_by_label("Añadir three-pages.pdf, página 1").rect().center();
    let first = test.0.get_all_by_label("three-pages.pdf, página 3").last().unwrap().rect();
    test.0.drag_at(button - vec2(30.0, 50.0));
    test.0.run_steps(2);
    test.0.hover_at(first.left_center() + vec2(60.0, 0.0));
    test.0.run_steps(2);
    test.0.hover_at(first.left_center() + vec2(30.0, 0.0));
    test.0.run_steps(2);
    test.0.drop_at(first.left_center() + vec2(30.0, 0.0));
    test.wait_for("Páginas: 2, seleccionadas: 1");

    let path = folder.join("dos.pdf");
    test.editor().export(path.clone());
    test.wait_for("PDF creado:");
    assert_eq!(titles(&path), ["uno", "tres"]);
}

#[test]
fn detaches_only_documents_without_pages_in_use() {
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, en uso: 3");
    test.click("Quitar del proyecto");
    test.wait_for("Páginas: 3, en uso: 3");
    test.click("Seleccionar todo");
    test.click("Quitar");
    test.click("Quitar del proyecto");
    test.wait_for("Páginas: 0, seleccionadas: 0");
    test.wait_for_no("en uso:");
}

#[test]
fn projects_keep_the_work_editable_without_the_originals() {
    let folder = folder("project");
    let (first, protected) = (folder.join("uno.pdf"), folder.join("dos.pdf"));
    fs::copy(sample(FIRST), &first).unwrap();
    fs::copy(sample("password-secreto.pdf"), &protected).unwrap();
    let mut test = Test::new(&[]);
    test.editor().open(first.clone());
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.editor().attach(protected.clone());
    test.wait_for("PDF protegido");
    test.type_password("secreto");
    test.wait_for("en uso: 0");
    test.click("Añadir dos.pdf, página 2");
    test.click("Mover antes");
    test.click("uno.pdf, página 1");
    test.click("Quitar");
    test.wait_for("Hay cambios sin guardar");
    let project = folder.join("trabajo.fpdfproj");
    test.editor().save_project(project.clone());
    test.wait_for("Proyecto guardado:");
    fs::remove_file(first).unwrap();
    fs::remove_file(protected).unwrap();

    let mut test = Test::new(&[]);
    test.editor().open(project.clone());
    test.wait_for("PDF protegido");
    test.type_password("nada");
    test.wait_for("La contraseña no es correcta");
    test.type_password("secreto");
    test.wait_for("Páginas: 3, seleccionadas: 0");
    let path = folder.join("final.pdf");
    test.editor().export(path.clone());
    test.wait_for("PDF creado:");
    assert_eq!(titles(&path), ["dos", "dos", "tres"]);
}

#[test]
fn asks_before_losing_changes() {
    let folder = folder("leaving");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.click("three-pages.pdf, página 1");
    test.click("Quitar");
    test.editor().open(sample("chapters.pdf"));
    test.wait_for("Hay cambios sin guardar");
    test.click("Cancelar");
    test.wait_for("Páginas: 2, seleccionadas: 0");

    // Once the final document is a file, there is nothing to lose.
    test.editor().export(folder.join("final.pdf"));
    test.wait_for("PDF creado:");
    test.editor().open(sample("chapters.pdf"));
    test.wait_for("chapters.pdf");

    test.click("Seleccionar todo");
    test.click("Girar");
    test.editor().open(sample(FIRST));
    test.wait_for("Descartar los cambios");
    test.click("Descartar los cambios");
    test.wait_for("three-pages.pdf");
}

#[test]
fn reports_files_that_are_not_projects() {
    let folder = folder("not-a-project");
    let path = folder.join("roto.fpdfproj");
    fs::copy(sample(FIRST), &path).unwrap();
    let mut test = Test::new(&[]);
    test.editor().open(path);
    test.wait_for("no es un proyecto o está dañado");
}

#[test]
fn starts_an_empty_project() {
    let folder = folder("new");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.click("Seleccionar todo");
    test.click("Girar");
    test.choose("Archivo", "Proyecto nuevo");
    test.wait_for("Guardar y seguir");
    test.click("Cancelar");
    test.wait_for("Páginas: 3, seleccionadas: 3");
    let project = folder.join("uno.fpdfproj");
    test.editor().save_project(project.clone());
    test.wait_for("Proyecto guardado:");
    let saved = fs::read(&project).unwrap();

    // Nothing is lost now, so there is no question.
    test.choose("Archivo", "Proyecto nuevo");
    test.wait_for("Páginas: 0, seleccionadas: 0");
    test.wait_for_no("en uso:");
    test.editor().attach(sample("chapters.pdf"));
    test.wait_for("Páginas: 3, en uso: 0");
    test.wait_for("Páginas: 0, seleccionadas: 0");
    assert!(fs::read(&project).unwrap() == saved);
}

#[test]
fn reads_the_final_document_from_top_to_bottom() {
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.click("Documento");
    let number = |test: &Test| {
        test.0.get_by_role_and_label(eframe::egui::Role::TextInput, "Página").value().unwrap()
    };
    assert_eq!(number(&test), "1");
    // Each page is among the thumbnails at the side, and the first one also in the middle.
    let first = "three-pages.pdf, página 1";
    let widths = |test: &Test| -> Vec<f32> {
        let mut widths: Vec<f32> =
            test.0.get_all_by_label(first).map(|page| page.rect().width()).collect();
        widths.sort_by(f32::total_cmp);
        widths
    };
    let before = widths(&test);
    assert_eq!(before.len(), 2);
    test.click("Alejar");
    let after = widths(&test);
    assert_eq!(after[0], before[0]);
    assert!(after[1] < before[1]);

    test.click("Última página");
    test.0.run_steps(3);
    assert_eq!(number(&test), "3");
    let thumbnail = |test: &Test, label: &str| {
        let pages = test.0.get_all_by_label(label).map(|page| page.rect());
        pages.max_by(|a, b| a.left().total_cmp(&b.left())).unwrap().center()
    };
    let second = thumbnail(&test, "three-pages.pdf, página 2");
    test.0.drag_at(second);
    test.0.drop_at(second);
    test.0.run_steps(4);
    assert_eq!(number(&test), "2");
    test.wait_for("Páginas: 3, seleccionadas: 1");

    test.click("Quitar");
    test.wait_for("Páginas: 2, seleccionadas: 0");
    test.click("Seleccionar todo");
    test.click("Quitar");
    test.wait_for("Páginas: 0, seleccionadas: 0");
    test.click("Mosaico");
}

#[test]
fn typing_a_page_number_leaves_the_pages_alone() {
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.click("Documento");
    test.click("Seleccionar todo");
    test.0.key_press_modifiers(Modifiers::COMMAND, Key::G);
    test.0.run_steps(2);
    test.0.key_press(Key::Delete);
    test.0.run_steps(2);
    test.wait_for("Páginas: 3, seleccionadas: 3");
}

#[test]
fn has_the_options_in_menus() {
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    let enabled = |test: &Test, option| !test.0.get_by_label(option).accesskit_node().is_disabled();
    test.click("Archivo");
    assert!(enabled(&test, "Abrir proyecto"));
    assert!(!enabled(&test, "Exportar selección"));
    // With a menu open, the pointer is enough to see another one.
    test.0.get_by_label("Editar").hover();
    test.0.run_steps(4);
    assert!(test.0.query_by_label("Exportar selección").is_none());
    test.0.get_all_by_label("Seleccionar todo").next().unwrap().click();
    test.wait_for("Páginas: 3, seleccionadas: 3");
    test.click("Archivo");
    assert!(enabled(&test, "Exportar selección"));
    test.0.key_press(Key::Escape);
    test.0.run_steps(3);

    test.choose("Ver", "Documento");
    test.choose("Ver", "Tamaño real");
    test.0.get_by_label("100 %");
    test.choose("Ver", "Ir a la página");
    test.0.event(Event::Text("3".to_owned()));
    test.0.run_steps(2);
    test.0.key_press(Key::Enter);
    test.0.run_steps(4);
    let page = test.0.get_by_role_and_label(eframe::egui::Role::TextInput, "Página");
    assert_eq!(page.value().unwrap(), "3");

    test.click("Girar");
    test.choose("Archivo", "Salir");
    test.wait_for("Descartar los cambios");
}

/// The first page of the document, not its thumbnail.
fn big_page(test: &Test) -> Rect {
    let pages = test.0.get_all_by_label("three-pages.pdf, página 1").map(|page| page.rect());
    pages.max_by(|a, b| a.width().total_cmp(&b.width())).unwrap()
}

fn drag(test: &mut Test, points: &[Pos2]) {
    test.0.drag_at(points[0]);
    test.0.run_steps(2);
    for point in points {
        test.0.hover_at(*point);
        test.0.run_steps(2);
    }
    test.0.drop_at(points[points.len() - 1]);
    test.0.run_steps(3);
}

fn click_at(test: &mut Test, point: Pos2) {
    test.0.drag_at(point);
    test.0.drop_at(point);
    // More than what a double click takes, so that the next one is another click.
    test.0.run_steps(4);
}

fn text_on_first_page(path: &Path, text: &str) -> usize {
    let document = engine::open(fs::read(path).unwrap(), "").unwrap();
    document.text(0).find(text).len()
}

#[test]
fn writes_text_on_a_page() {
    let folder = folder("write");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.choose("Herramientas", "Añadir texto");
    let page = big_page(&test);
    let start = page.min + vec2(80.0, 200.0);
    click_at(&mut test, start);
    test.0.event(Event::Text("Hola mundo".to_owned()));
    test.0.run_steps(3);
    let place = test.0.get_all_by_label("Hola mundo").next().unwrap().rect();
    assert!((place.left() - start.x).abs() < 5.0, "{place:?} {start:?}");

    // Out of the text, it can be moved.
    click_at(&mut test, page.min + vec2(300.0, 60.0));
    drag(&mut test, &[place.center(), place.center() + vec2(60.0, 40.0)]);
    let moved = test.0.get_all_by_label("Hola mundo").next().unwrap().rect();
    assert!((moved.min - place.min - vec2(60.0, 40.0)).length() < 8.0, "{place:?} {moved:?}");

    // The corner makes it bigger.
    let corner = test.0.get_by_label("Cambiar el tamaño").rect().center();
    drag(&mut test, &[corner, corner + (corner - moved.min)]);
    let bigger = test.0.get_all_by_label("Hola mundo").next().unwrap().rect();
    assert!(bigger.width() > moved.width() * 1.7, "{moved:?} {bigger:?}");
    assert!((bigger.min - moved.min).length() < 1.0);

    let path = folder.join("texto.pdf");
    test.editor().export(path.clone());
    test.wait_for("PDF creado:");
    assert_eq!(text_on_first_page(&path, "Hola mundo"), 1);

    // Undo goes back one change at a time.
    let place_of = |test: &Test| test.0.query_all_by_label("Hola mundo").next().map(|m| m.rect());
    test.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    test.0.run_steps(3);
    assert_eq!(place_of(&test).unwrap().width(), moved.width());
    test.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    test.0.run_steps(3);
    assert!((place_of(&test).unwrap().min - place.min).length() < 1.0);
    test.0.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    test.0.run_steps(3);
    assert!((place_of(&test).unwrap().min - moved.min).length() < 1.0);

    // Delete takes away the text, not the page.
    click_at(&mut test, moved.center());
    test.0.key_press(Key::Delete);
    test.0.run_steps(3);
    assert!(place_of(&test).is_none());
    test.wait_for("Páginas: 3, seleccionadas: 0");
}

#[test]
fn texts_without_letters_go_away() {
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.choose("Herramientas", "Añadir nota");
    let page = big_page(&test);
    click_at(&mut test, page.min + vec2(80.0, 100.0));
    assert_eq!(test.0.query_all_by_label("Nota: ").count(), 1);
    click_at(&mut test, page.min + vec2(300.0, 60.0));
    assert_eq!(test.0.query_all_by_label("Nota: ").count(), 0);
    // This click was only to leave the note.
    test.wait_for("Páginas: 3, seleccionadas: 0");
    click_at(&mut test, page.min + vec2(300.0, 60.0));
    test.wait_for("Páginas: 3, seleccionadas: 1");
}

#[test]
fn signs_by_hand_and_keeps_it_in_the_project() {
    let folder = folder("sign");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.choose("Herramientas", "Firmar");
    test.0.run_steps(3);
    let pad = test.0.get_by_role(eframe::egui::Role::Canvas).rect();
    drag(&mut test, &[pad.left_center() + vec2(50.0, 0.0), pad.center(), pad.center_bottom()]);
    test.click("Usar firma");
    let page = big_page(&test);
    let place = page.min + vec2(200.0, 200.0);
    click_at(&mut test, place);
    let signature = test.0.get_by_label("Dibujo").rect();
    assert!((signature.center() - place).length() < 2.0, "{signature:?} {place:?}");
    let project = folder.join("firmado.fpdfproj");
    test.editor().save_project(project.clone());
    test.wait_for("Proyecto guardado");

    let mut test = Test::new(&[]);
    test.0.run_steps(3);
    test.editor().open(project);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.click("Documento");
    assert_eq!(test.0.query_all_by_label("Dibujo").count(), 1);
}

#[test]
fn draws_on_a_page_and_places_images() {
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.choose("Herramientas", "Dibujar a mano");
    let page = big_page(&test);
    let corner = page.min + vec2(80.0, 120.0);
    drag(&mut test, &[corner, corner + vec2(40.0, 30.0)]);
    drag(&mut test, &[corner + vec2(0.0, 30.0), corner + vec2(40.0, 0.0)]);
    test.click("Listo");
    // Both lines are one drawing.
    let drawing = test.0.get_by_label("Dibujo").rect();
    assert!((drawing.center() - corner - vec2(20.0, 15.0)).length() < 3.0, "{drawing:?}");

    let image: PathBuf =
        [env!("CARGO_MANIFEST_DIR"), "tests/samples/signature.png"].iter().collect();
    test.editor().place_image(&image, true);
    test.0.run_steps(2);
    click_at(&mut test, page.min + vec2(250.0, 250.0));
    test.0.get_by_label("Imagen");
    test.click("Quitar el fondo blanco");
    test.0.get_by_label("Imagen");
    // Escape puts a tool away without using it.
    test.editor().choose_tool(Tool::Text);
    test.0.run_steps(2);
    test.0.key_press(Key::Escape);
    test.0.run_steps(3);
    click_at(&mut test, page.min + vec2(300.0, 60.0));
    test.wait_for("Páginas: 3, seleccionadas: 1");

    test.editor().place_image(&sample(FIRST), false);
    test.wait_for("no es una imagen PNG o JPEG");
}

#[test]
fn makes_a_document_out_of_nothing() {
    let folder = folder("blank");
    let mut test = Test::new(&[]);
    test.0.run_steps(3);
    test.choose("Editar", "Página en blanco");
    test.wait_for("Páginas: 1, seleccionadas: 1");
    test.click("Añadir texto");
    let page = test.0.get_all_by_label("Página en blanco").map(|page| page.rect());
    let page = page.max_by(|a, b| a.width().total_cmp(&b.width())).unwrap();
    click_at(&mut test, page.min + vec2(80.0, 100.0));
    test.0.event(Event::Text("Desde cero".to_owned()));
    test.0.run_steps(3);
    let path = folder.join("nuevo.pdf");
    test.editor().export(path.clone());
    test.wait_for("PDF creado:");
    assert_eq!(text_on_first_page(&path, "Desde cero"), 1);
    test.editor().split(folder.clone());
    test.wait_for("PDF creados: 1");
    assert_eq!(names(&folder), ["documento - página 1.pdf", "nuevo.pdf"]);

    let project = folder.join("nuevo.fpdfproj");
    test.editor().save_project(project.clone());
    test.wait_for("Proyecto guardado");
    test.choose("Editar", "Deshacer");
    test.choose("Editar", "Deshacer");
    test.wait_for("Páginas: 0, seleccionadas: 0");
    let mut test = Test::new(&[]);
    test.0.run_steps(3);
    test.editor().open(project);
    test.wait_for("Páginas: 1, seleccionadas: 0");
    // A PDF that comes now is one more, and does not take the place of this work.
    test.editor().receive_files(vec![sample(FIRST)]);
    test.wait_for("Páginas: 3, en uso: 0");
    test.wait_for("Páginas: 1, seleccionadas: 0");
}

#[test]
fn puts_watermarks_on_all_pages_or_some() {
    let folder = folder("watermark");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.choose("Herramientas", "Marca de agua");
    test.0.run_steps(3);
    test.0.event(Event::Text("BORRADOR".to_owned()));
    test.0.run_steps(3);
    // Straight, because the reader only finds text in one direction.
    let angle = test.0.get_by_role_and_label(eframe::egui::Role::SpinButton, "Ángulo");
    angle.click();
    test.0.run_steps(2);
    test.0.key_press_modifiers(Modifiers::COMMAND, Key::A);
    test.0.event(Event::Text("0".to_owned()));
    test.0.run_steps(2);
    test.0.key_press(Key::Enter);
    test.0.run_steps(2);
    test.click("Aplicar");
    let count = |test: &mut Test, name: &str| -> Vec<usize> {
        let path = folder.join(name);
        test.editor().export(path.clone());
        test.wait_for(name);
        let document = engine::open(fs::read(path).unwrap(), "").unwrap();
        (0..3).map(|page| document.text(page).find("BORRADOR").len()).collect()
    };
    assert_eq!(count(&mut test, "todas.pdf"), [1, 1, 1]);

    test.click("three-pages.pdf, página 2");
    test.choose("Herramientas", "Marca de agua");
    test.0.run_steps(3);
    test.click("Solo las páginas seleccionadas");
    test.click("Quitar la marca de agua");
    assert_eq!(count(&mut test, "dos.pdf"), [1, 0, 1]);
    test.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    test.0.run_steps(3);
    assert_eq!(count(&mut test, "otra.pdf"), [1, 1, 1]);
}

#[test]
fn highlights_text() {
    let folder = folder("highlight");
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    let title = engine::open(fs::read(sample(FIRST)).unwrap(), "").unwrap();
    let size = title.page_sizes()[0];
    let title = title.text(0).find("Página uno")[0][0];

    test.choose("Herramientas", "Resaltar texto");
    test.wait_for("Arrastra sobre el texto");
    let page = big_page(&test);
    let scale = page.width() / size.width;
    let point = |x: f32| page.min + vec2(x, (title.top + title.bottom) / 2.0) * scale;
    // The text of the page is read in the meantime.
    std::thread::sleep(Duration::from_millis(300));
    test.0.run_steps(3);
    drag(&mut test, &[point(title.left - 5.0), point(title.right + 5.0)]);
    let highlights = |test: &Test| {
        let marks = test.0.query_all_by_label("Resaltar texto").map(|mark| mark.rect());
        // The button of the toolbar has the same name.
        marks.filter(|rect| rect.top() > page.top()).collect::<Vec<_>>()
    };
    // The tool is for more than one.
    assert!(highlights(&test).is_empty());
    test.click("Listo");
    let found = highlights(&test);
    assert_eq!(found.len(), 1);
    assert!((found[0].width() / scale - (title.right - title.left)).abs() < 12.0, "{found:?}");

    // It has the color of the last choice, and is in the new file.
    click_at(&mut test, found[0].center());
    test.click("Color #a0f082");
    let path = folder.join("resaltado.pdf");
    test.editor().export(path.clone());
    test.wait_for("PDF creado:");
    let result = engine::open(fs::read(&path).unwrap(), "").unwrap().render(0, 1.0, 10_000);
    let count = result.rgba.chunks(4).filter(|pixel| pixel[..3] == [160, 240, 130]).count();
    assert!(count > 200, "{count}");
    test.0.key_press(Key::Delete);
    test.0.run_steps(3);
    assert!(highlights(&test).is_empty());
}

#[test]
fn fills_in_a_form() {
    use eframe::egui::Role;

    let folder = folder("form");
    let mut test = Test::new(&["form.pdf"]);
    test.wait_for("Páginas: 2, seleccionadas: 0");
    test.choose("Herramientas", "Rellenar formulario");
    test.wait_for("Haz clic en los campos");
    // Small enough to have the whole form in the window.
    test.choose("Ver", "Tamaño real");
    (0..3).for_each(|_| test.click("Alejar"));
    let value = |test: &Test, role, name| {
        test.0.get_by_role_and_label(role, name).value().unwrap_or_default().to_owned()
    };
    assert_eq!(value(&test, Role::TextInput, "Name"), "Ana");
    // Only what can be changed is there.
    assert!(test.0.query_by_label("Number").is_none());

    test.0.get_by_role_and_label(Role::TextInput, "Name").click();
    test.0.run_steps(3);
    test.0.key_press_modifiers(Modifiers::COMMAND, Key::A);
    test.0.event(Event::Text("Dani Ñ".to_owned()));
    test.0.run_steps(3);
    test.0.get_by_role_and_label(Role::TextInput, "Postal code").click();
    test.0.run_steps(3);
    // There is only room for five.
    test.0.event(Event::Text("280013".to_owned()));
    test.0.run_steps(3);
    test.click("Newsletter");
    test.0.get_all_by_label("Size").last().unwrap().click();
    test.0.run_steps(3);
    test.0.get_by_role_and_label(Role::ComboBox, "Country").click();
    test.0.run_steps(3);
    test.click("Italy");

    // The project keeps it.
    let project = folder.join("form.fpdfproj");
    test.editor().save_project(project.clone());
    test.wait_for("Proyecto guardado");
    let mut test = Test::new(&[]);
    test.wait_for("Páginas: 0");
    test.editor().open(project);
    test.wait_for("Páginas: 2, seleccionadas: 0");
    let path = folder.join("relleno.pdf");
    test.editor().export(path.clone());
    test.wait_for("PDF creado:");
    let source = assembler::Source::read(&fs::read(&path).unwrap(), "").unwrap();
    let values: Vec<_> = source.fields()[0]
        .iter()
        .map(|field| match &field.value {
            assembler::FieldValue::Text(value) | assembler::FieldValue::State(value) => {
                value.clone()
            }
        })
        .collect();
    assert_eq!(values, ["Dani Ñ", "28001", "", "Yes", "L", "L", "L", "Italy", "Red"]);

    // Undo goes back one change at a time.
    test.choose("Herramientas", "Rellenar formulario");
    // Small enough to have the whole form in the window.
    test.choose("Ver", "Tamaño real");
    (0..3).for_each(|_| test.click("Alejar"));
    let is_on = |test: &Test| {
        let toggled = test.0.get_by_label("Newsletter").accesskit_node().toggled();
        toggled == Some(eframe::egui::accesskit::Toggled::True)
    };
    assert!(is_on(&test));
    test.click("Newsletter");
    assert!(!is_on(&test));
    test.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    test.0.run_steps(3);
    assert!(is_on(&test));
}

#[test]
fn exports_smaller_files() {
    let folder = folder("smaller");
    let image = folder.join("foto.png");
    let pixels = image::RgbImage::from_fn(800, 800, |x, y| {
        image::Rgb([(x / 4) as u8, (y / 4) as u8, ((x * y) % 61) as u8])
    });
    pixels.save(&image).unwrap();
    let mut test = Test::new(&[FIRST]);
    test.wait_for("Páginas: 3, seleccionadas: 0");
    test.editor().place_image(&image, true);
    test.0.run_steps(3);
    let page = big_page(&test);
    click_at(&mut test, page.min + vec2(300.0, 300.0));

    test.choose("Archivo", "Exportar PDF reducido");
    test.0.run_steps(3);
    test.0.get_by_label("Calidad media, para leer en pantalla");
    test.click("Cancelar");
    assert!(test.0.query_by_label("Calidad media, para leer en pantalla").is_none());

    let (normal, smaller) = (folder.join("normal.pdf"), folder.join("reducido.pdf"));
    test.editor().export(normal.clone());
    test.wait_for("normal.pdf");
    test.editor().export_smaller(smaller.clone(), editor::Quality::Medium);
    test.wait_for("en lugar de");
    let size = |path: &Path| fs::metadata(path).unwrap().len();
    assert!(size(&smaller) * 3 < size(&normal), "{} {}", size(&smaller), size(&normal));
    assert_eq!(titles(&smaller), ["uno", "dos", "tres"]);
}
