use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use updates::{State, Updates};
use viewer::help_menu::HelpMenu;

fn show(state: State) -> Harness<'static, HelpMenu> {
    language::force("es");
    let updates = Updates::in_state(state);
    let mut harness = Harness::builder().with_size([800.0, 600.0]).build_ui_state(
        |ui, menu: &mut HelpMenu| {
            viewer::menu::bar(ui, |ui| menu.show(ui));
            menu.update(ui.ctx());
        },
        HelpMenu::new(updates),
    );
    harness.run_steps(2);
    harness
}

fn check(harness: &mut Harness<HelpMenu>) {
    harness.get_by_label("Ayuda").click();
    harness.run_steps(3);
    harness.get_by_label("Buscar actualizaciones").click();
    harness.run_steps(3);
}

#[test]
fn tells_that_a_version_is_ready() {
    let mut harness = show(State::Ready("9.1.0".parse().unwrap()));
    harness.get_by_label("Versión nueva: 9.1.0").click();
    harness.run_steps(3);
    harness.get_by_label_contains("La versión 9.1.0 está lista");
    harness.get_by_label("Aceptar").click();
    harness.run_steps(3);
    assert!(!harness.state().asking());
}

#[test]
fn answers_when_the_user_asks() {
    let mut harness = show(State::Newest);
    assert!(harness.query_by_label_contains("última versión").is_none());
    check(&mut harness);
    harness.get_by_label_contains("última versión");
    assert!(harness.query_by_label("Abrir la página de descargas").is_none());

    let mut harness = show(State::Available("9.1.0".parse().unwrap()));
    check(&mut harness);
    harness.get_by_label("Abrir la página de descargas").click();
    harness.run_steps(3);
    assert!(!harness.state().asking());
}
