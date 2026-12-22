//! Apart from the other tests, because it changes the language of all of them.

use std::path::Path;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use viewer::language_menu::LanguageMenu;

#[test]
fn changes_the_language_at_once() {
    language::force("es");
    let mut harness = Harness::builder().with_size([800.0, 600.0]).build_ui_state(
        |ui, menu: &mut LanguageMenu| {
            viewer::menu::bar(ui, |ui| menu.show(ui));
            menu.update(ui.ctx());
        },
        LanguageMenu::default(),
    );
    harness.get_by_label("Idioma").click();
    harness.run_steps(3);
    harness.get_by_label("Idioma de Windows");
    harness.get_by_label("Dansk").click();
    harness.run_steps(3);
    assert_eq!(language::choice().as_deref(), Some("da"));
    harness.get_by_label("Sprog");

    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let path = folder.join("da.lang");
    harness.state_mut().create_pack(&path);
    harness.run_steps(3);
    harness.get_by_label_contains("“da.lang” er klar");
    harness.get_by_label("OK").click();
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("er klar").is_none());
    let pack = std::fs::read_to_string(path).unwrap();
    assert!(pack.contains("menu_language = Sprog\r\n"));

    harness.state_mut().add_pack(Path::new("notes.txt"));
    harness.run_steps(3);
    harness.get_by_label_contains("“notes.txt” er ikke en sprogpakke");
}
