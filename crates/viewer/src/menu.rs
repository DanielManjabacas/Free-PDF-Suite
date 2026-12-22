//! The menu bar at the top of the apps.

use egui::containers::menu::{MenuBar, MenuConfig, menu_style};
use egui::{Button, Context, Frame, Response, Role, Style, Ui, WidgetInfo, vec2};
use language::texts;

use crate::style::bar_background;

/// Shows a bar for menus at the top of the window.
pub fn bar(ui: &mut Ui, menus: impl FnOnce(&mut Ui)) {
    let style = |style: &mut Style| {
        menu_style(style);
        style.spacing.button_padding = vec2(8.0, 3.0);
    };
    let frame = Frame::side_top_panel(ui.style()).fill(bar_background(ui.visuals()));
    egui::Panel::top("menus").frame(frame).show_separator_line(false).show(ui, |ui| {
        MenuBar::new().style(style).config(MenuConfig::new().style(style)).ui(ui, menus);
    });
}

/// Shows an option of a menu, with the keys that do the same, if any.
pub fn item(ui: &mut Ui, enabled: bool, text: &str, keys: &str) -> Response {
    let button = Button::new(text).shortcut_text(keys);
    named(ui.add_enabled(enabled, button), enabled, text)
}

/// Shows an option that can be on or off.
pub fn toggle(ui: &mut Ui, enabled: bool, on: bool, text: &str, keys: &str) -> Response {
    let button = Button::new(text).shortcut_text(keys).selected(on);
    named(ui.add_enabled(enabled, button), enabled, text)
}

/// The name of a key that is pressed with Ctrl.
pub fn ctrl(key: &str) -> String {
    format!("{}+{key}", texts().ctrl)
}

/// Leaves the keys out of the name for screen readers.
fn named(response: Response, enabled: bool, text: &str) -> Response {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    response
}

/// Something chosen in a menu that can open a dialog of the system. While one is open the app
/// does not paint, so this waits until the menu is gone from the screen.
pub struct Chosen<T> {
    new: Option<T>,
    ready: Option<T>,
}

impl<T> Default for Chosen<T> {
    fn default() -> Self {
        Self { new: None, ready: None }
    }
}

impl<T> Chosen<T> {
    pub fn set(&mut self, choice: T) {
        self.new = Some(choice);
    }

    /// Returns what there is to do now. Call it once at the start of each frame.
    pub fn take(&mut self, ctx: &Context) -> Option<T> {
        let ready = std::mem::replace(&mut self.ready, self.new.take());
        if self.ready.is_some() {
            ctx.request_repaint();
        }
        ready
    }
}
