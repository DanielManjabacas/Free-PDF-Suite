use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use viewer::Viewer;

fn sample(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "../engine/tests/samples", name].iter().collect()
}

fn harness(file: PathBuf) -> Harness<'static, Option<Viewer>> {
    language::force("es");
    Harness::builder().with_size([1200.0, 600.0]).build_ui_state(
        move |ui, viewer: &mut Option<Viewer>| {
            // The fonts are ready in the frame after this one.
            let Some(viewer) = viewer else {
                viewer.insert(Viewer::new(ui.ctx())).open(file.clone());
                return;
            };
            viewer.receive(ui.ctx());
            viewer::menu::bar(ui, |ui| {
                ui.menu_button("Editar", |ui| viewer.edit_menu(ui));
                ui.menu_button("Ver", |ui| viewer.view_menu(ui));
            });
            ui.horizontal(|ui| viewer.toolbar(ui));
            viewer.show(ui);
        },
        None,
    )
}

/// The document is read on another thread, so its results can take a few frames to show.
fn wait_for(harness: &mut Harness<'_, Option<Viewer>>, label: &str) {
    let start = Instant::now();
    while harness.query_by_label(label).is_none() {
        assert!(start.elapsed() < Duration::from_secs(20), "\"{label}\" never appeared");
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    harness.run_steps(3);
}

/// The number in the box for the page.
fn page_number(harness: &Harness<'_, Option<Viewer>>) -> String {
    harness.get_by_role_and_label(egui::Role::TextInput, "Página").value().unwrap()
}

fn search(harness: &mut Harness<'_, Option<Viewer>>, text: &str) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_steps(2);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run_steps(2);
}

#[test]
fn moves_between_pages() {
    let mut harness = harness(sample("three-pages.pdf"));
    wait_for(&mut harness, "/ 3");
    assert_eq!(page_number(&harness), "1");
    harness.get_by_label("Página siguiente").click();
    harness.run_steps(3);
    assert_eq!(page_number(&harness), "2");
}

#[test]
fn goes_to_the_page_that_is_typed() {
    let mut harness = harness(sample("three-pages.pdf"));
    wait_for(&mut harness, "/ 3");
    for (typed, page) in [("3", "3"), ("1", "1"), ("99", "3"), ("x", "3")] {
        harness.key_press_modifiers(Modifiers::COMMAND, Key::G);
        harness.run_steps(3);
        harness.event(egui::Event::Text(typed.to_owned()));
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(4);
        assert_eq!(page_number(&harness), page, "typing {typed} should lead to {page}");
    }
}

#[test]
fn goes_to_chapters() {
    let mut harness = harness(sample("chapters.pdf"));
    wait_for(&mut harness, "Capítulo dos");
    // The sections of the chapter that is on display can be seen, and lead to their pages.
    harness.get_by_label("Sección B").click();
    harness.run_steps(4);
    assert_eq!(page_number(&harness), "2");
    harness.get_by_label("Capítulo dos").click();
    harness.run_steps(4);
    assert_eq!(page_number(&harness), "3");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::B);
    harness.run_steps(4);
    assert!(harness.query_by_label("Capítulo dos").is_none());
}

#[test]
fn zooms() {
    let mut harness = harness(sample("three-pages.pdf"));
    wait_for(&mut harness, "/ 3");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    harness.run_steps(3);
    harness.get_by_label("100 %");
    harness.get_by_label("Acercar").click();
    harness.run_steps(3);
    harness.get_by_label("125 %");
}

#[test]
fn searches_and_goes_to_the_matches() {
    let mut harness = harness(sample("three-pages.pdf"));
    wait_for(&mut harness, "/ 3");
    search(&mut harness, "camion");
    // One match on the first page and two on the last one.
    wait_for(&mut harness, "1 / 3");
    harness.key_press(Key::Enter);
    wait_for(&mut harness, "2 / 3");
    assert_eq!(page_number(&harness), "3", "the match on page 3 should be on display");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F3);
    wait_for(&mut harness, "1 / 3");
}

/// Copies the selection and waits for the text to reach the clipboard.
fn copy(harness: &mut Harness<'_, Option<Viewer>>) -> String {
    harness.event(egui::Event::Copy);
    let start = Instant::now();
    loop {
        harness.step();
        let commands = &harness.output().platform_output.commands;
        if let Some(text) = commands.iter().find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        }) {
            return text;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "nothing was copied");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn copies_all_the_text() {
    let mut harness = harness(sample("three-pages.pdf"));
    wait_for(&mut harness, "/ 3");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run_steps(2);
    assert_eq!(
        copy(&mut harness),
        "Página uno\nEl camión rojo cruzó la montaña.\n\
         Página dos\nOtro texto sin la palabra buscada.\n\
         Página tres\nUn CAMION azul y otro camión verde."
    );
}

#[test]
fn copies_what_the_mouse_selects() {
    let mut harness = harness(sample("three-pages.pdf"));
    wait_for(&mut harness, "/ 3");
    // At 100 %, a page point is 4/3 of a screen point, and the page starts at a known place.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    // The text of a page arrives after its image, without a sign on the screen.
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    let data = std::fs::read(sample("three-pages.pdf")).unwrap();
    let document = engine::open(data, "").unwrap();
    let (size, word) = (document.page_sizes()[0], document.text(0).find("rojo")[0][0]);
    let controls = harness.get_by_label("Índice").rect();
    let scale = 4.0 / 3.0;
    let window = harness.ctx.content_rect();
    let left = (window.width() - size.width * scale) / 2.0;
    let y = controls.bottom() + 20.0 + (word.top + word.bottom) / 2.0 * scale;

    harness.drag_at(egui::pos2(left + word.left * scale, y));
    harness.run_steps(2);
    harness.hover_at(egui::pos2(left + word.right * scale - 9.0, y));
    harness.run_steps(2);
    harness.drop_at(egui::pos2(left + word.right * scale - 1.0, y));
    harness.run_steps(2);
    assert_eq!(copy(&mut harness), "rojo");
}

#[test]
fn shows_what_the_notes_say() {
    let mut harness = harness(sample("notes.pdf"));
    wait_for(&mut harness, "Nota: Muy bien");
    assert!(harness.query_by_label("Lucía").is_none());
    let note = harness.get_by_label_contains("Falta la fecha").rect();
    harness.hover_at(note.center());
    wait_for(&mut harness, "Lucía");
    harness.get_by_label("Falta la fecha.\n¿La añades?");
}

#[test]
fn says_when_there_are_no_matches() {
    let mut harness = harness(sample("three-pages.pdf"));
    wait_for(&mut harness, "/ 3");
    search(&mut harness, "avión");
    wait_for(&mut harness, "Sin resultados");
}

#[test]
fn opens_protected_files_with_their_password() {
    let mut harness = harness(sample("password-secreto.pdf"));
    wait_for(&mut harness, "PDF protegido");
    harness.event(egui::Event::Text("mala".to_owned()));
    harness.run_steps(2);
    harness.get_by_label("Aceptar").click();
    wait_for(&mut harness, "La contraseña no es correcta.");
    harness.event(egui::Event::Text("secreto".to_owned()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    wait_for(&mut harness, "/ 3");
}

#[test]
fn explains_why_a_file_cannot_be_opened() {
    let not_a_pdf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let mut harness = harness(not_a_pdf);
    wait_for(&mut harness, "«Cargo.toml» no es un PDF válido o está dañado.");
}

#[test]
fn the_font_has_the_letters_of_every_language() {
    let folder: PathBuf = [env!("CARGO_MANIFEST_DIR"), "../language/languages"].iter().collect();
    let mut harness = Harness::new_ui(|_| {});
    viewer::style::install(&harness.ctx);
    harness.run_steps(2);
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let texts = std::fs::read_to_string(&path).unwrap().replace('\n', " ");
        for family in ["medium", "semibold"].map(viewer::style::family) {
            let font = egui::FontId::new(14.0, family);
            let missing: String = texts
                .chars()
                .filter(|letter| !harness.ctx.fonts_mut(|fonts| fonts.has_glyph(&font, *letter)))
                .collect();
            assert_eq!(missing, "", "{}", path.display());
        }
    }
}

#[test]
fn has_the_options_in_menus() {
    let mut harness = harness(sample("chapters.pdf"));
    wait_for(&mut harness, "Sección B");
    let choose = |harness: &mut Harness<'_, Option<Viewer>>, menu: &str, option: &str| {
        harness.get_by_label(menu).click();
        harness.run_steps(3);
        // The menu comes before the controls that have the same name.
        harness.get_all_by_label(option).next().unwrap().click();
        harness.run_steps(3);
    };
    choose(&mut harness, "Ver", "Índice");
    assert!(harness.query_by_label("Sección B").is_none());
    choose(&mut harness, "Ver", "Tamaño real");
    harness.get_by_label("100 %");
    choose(&mut harness, "Editar", "Buscar");
    harness.event(egui::Event::Text("zzz".to_owned()));
    wait_for(&mut harness, "Sin resultados");
    choose(&mut harness, "Editar", "Seleccionar todo");
    harness.get_by_label("Editar").click();
    harness.run_steps(3);
    harness.get_by_label("Copiar").click();
    let mut copied = None;
    for _ in 0..1000 {
        harness.step();
        copied = harness.output().platform_output.commands.iter().find_map(|command| {
            let egui::OutputCommand::CopyText(text) = command else { return None };
            Some(text.clone())
        });
        if copied.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(copied.unwrap().contains("Capítulo uno"));
}
