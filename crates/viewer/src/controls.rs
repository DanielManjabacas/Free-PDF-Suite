//! Controls to move through a column of pages, which the reader and the editor share.

use std::ops::RangeInclusive;

use egui::{Button, Key, KeyboardShortcut, Modifiers, Ui, Vec2, vec2};
use language::{texts, with_ctrl};

use crate::icons::{Icon, ToolButton, icon_button};
use crate::layout::MARGIN;
use crate::menu::{ctrl, item, toggle};

const ZOOM_RANGE: RangeInclusive<f32> = 0.1..=8.0;
const ZOOM_STEP: f32 = 1.25;
/// At 100 %, a page has its real size on a screen with 96 points per inch.
const POINTS_PER_PAGE_POINT: f32 = 96.0 / 72.0;

const ZOOM_IN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Plus);
const ZOOM_IN_ALTERNATIVE: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Equals);
const ZOOM_OUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Minus);
const ZOOM_RESET: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0);
const GO_TO_PAGE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::G);

/// How big the pages are.
pub struct Zoom {
    level: f32,
    fit_width: bool,
}

impl Default for Zoom {
    fn default() -> Self {
        Self { level: 1.0, fit_width: true }
    }
}

impl Zoom {
    pub fn show(&mut self, ui: &mut Ui) {
        let mut factor = ui.input(egui::InputState::zoom_delta);
        let zoom_out = ToolButton::icon(Icon::ZoomOut, &texts().zoom_out)
            .show(ui)
            .on_hover_text(with_ctrl(&texts().zoom_out, "-"))
            .clicked();
        if zoom_out || ui.input_mut(|input| input.consume_shortcut(&ZOOM_OUT)) {
            factor /= ZOOM_STEP;
        }
        let percent = format!("{:.0} %", self.level * 100.0);
        let reset = ui
            .add(Button::new(percent).frame_when_inactive(false).min_size(vec2(60.0, 32.0)))
            .on_hover_text(with_ctrl(&texts().actual_size, "0"))
            .clicked();
        let zoom_in = ToolButton::icon(Icon::ZoomIn, &texts().zoom_in)
            .show(ui)
            .on_hover_text(with_ctrl(&texts().zoom_in, "+"))
            .clicked();
        let zoom_in_keys = ui.input_mut(|input| {
            input.consume_shortcut(&ZOOM_IN) || input.consume_shortcut(&ZOOM_IN_ALTERNATIVE)
        });
        if zoom_in || zoom_in_keys {
            factor *= ZOOM_STEP;
        }
        if factor != 1.0 {
            self.change(factor);
        }
        if reset || ui.input_mut(|input| input.consume_shortcut(&ZOOM_RESET)) {
            self.reset();
        }
        let fit = ToolButton::icon(Icon::FitWidth, &texts().fit_width).on(self.fit_width);
        if fit.show(ui).on_hover_text(&texts().fit_width).clicked() {
            self.fit_width ^= true;
        }
    }

    /// Shows the same options in a menu. Call `show` too, which has the keys.
    pub fn menu(&mut self, ui: &mut Ui, enabled: bool) {
        if item(ui, enabled, &texts().zoom_in, &ctrl("+")).clicked() {
            self.change(ZOOM_STEP);
        }
        if item(ui, enabled, &texts().zoom_out, &ctrl("-")).clicked() {
            self.change(1.0 / ZOOM_STEP);
        }
        if item(ui, enabled, &texts().actual_size, &ctrl("0")).clicked() {
            self.reset();
        }
        if toggle(ui, enabled, self.fit_width, &texts().fit_width, "").clicked() {
            self.fit_width ^= true;
        }
    }

    fn change(&mut self, factor: f32) {
        self.level = (self.level * factor).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        self.fit_width = false;
    }

    fn reset(&mut self) {
        self.level = 1.0;
        self.fit_width = false;
    }

    /// The screen points per page point, for a view of this width and pages up to that wide.
    pub fn scale(&mut self, view_width: f32, widest_page: f32) -> f32 {
        if self.fit_width {
            let width = view_width - 2.0 * MARGIN;
            self.level = (width / widest_page / POINTS_PER_PAGE_POINT)
                .clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        }
        self.level * POINTS_PER_PAGE_POINT
    }
}

/// The page counter, with buttons and a box to go to other pages.
#[derive(Default)]
pub struct PageBar {
    /// What the user types to go to a page, while they do.
    input: Option<String>,
    /// Whether to put the cursor in the box.
    focus: bool,
}

impl PageBar {
    /// Shows an option of a menu to type a page in the bar.
    pub fn menu(&mut self, ui: &mut Ui, enabled: bool) {
        self.focus |= item(ui, enabled, &texts().go_to_page, &ctrl("G")).clicked();
    }

    /// Shows the controls in the middle of a panel. Returns the page to go to. There must be at
    /// least one page.
    pub fn show(&mut self, ui: &mut Ui, current: usize, count: usize) -> Option<usize> {
        // The width is only known once the controls have been laid out, so use the last one.
        let id = ui.scope_id().with("width");
        let width = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(330.0);
        let mut page = None;
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            let controls = ui.scope(|ui| page = self.controls(ui, current, count));
            let width = controls.response.rect.width();
            ui.data_mut(|data| data.insert_temp(id, width));
        });
        page
    }

    /// Shows the controls one after the other, for a toolbar. Returns the page to go to.
    pub fn controls(&mut self, ui: &mut Ui, current: usize, count: usize) -> Option<usize> {
        let last = count - 1;
        let mut page = None;
        let mut button = |ui: &mut Ui, enabled, icon, label, target| {
            if icon_button(ui, enabled, icon, label).clicked() {
                page = Some(target);
            }
        };
        let previous = current.saturating_sub(1);
        button(ui, current > 0, Icon::First, &texts().first_page, 0);
        button(ui, current > 0, Icon::Previous, &texts().previous_page, previous);
        let typed = self.page_box(ui, current, count);
        button(ui, current < last, Icon::Next, &texts().next_page, current + 1);
        button(ui, current < last, Icon::Last, &texts().last_page, last);
        page.or(typed)
    }

    /// Shows the number of the page in a box, and returns the page that the user types there.
    fn page_box(&mut self, ui: &mut Ui, current: usize, count: usize) -> Option<usize> {
        let label = ui.label(&texts().page);
        let mut text = self.input.clone().unwrap_or_else(|| (current + 1).to_string());
        let input = egui::TextEdit::singleline(&mut text)
            .desired_width(44.0)
            .align(egui::Align2::CENTER_CENTER)
            .show(ui);
        let mut state = input.state;
        let input = input.response.response.labelled_by(label.id);
        ui.label(format!("/ {count}"));

        let keys = ui.input_mut(|input| input.consume_shortcut(&GO_TO_PAGE));
        if std::mem::take(&mut self.focus) || keys {
            input.request_focus();
        }
        if input.gained_focus() {
            // Select the number, so that typing replaces it.
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(text.chars().count()),
            );
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), input.id);
        }
        let mut page = None;
        if input.lost_focus() {
            if ui.input(|input| input.key_pressed(Key::Enter)) {
                page = text.trim().parse::<usize>().ok().map(|page| page.clamp(1, count) - 1);
            }
            self.input = None;
        } else if input.has_focus() {
            self.input = Some(text);
        }
        input.on_hover_text(with_ctrl(&texts().go_to_page_hint, "G"));
        page
    }
}

/// Moves a scroll area with the keyboard, unless something else has it. Call it inside the area.
pub fn scroll_with_keys(ui: &Ui, view: Vec2) {
    const LINE: f32 = 60.0;

    if ui.ctx().memory(|memory| memory.focused().is_some()) {
        return;
    }
    let distance = ui.input(|input| {
        [
            (Key::ArrowDown, LINE),
            (Key::ArrowUp, -LINE),
            (Key::PageDown, 0.9 * view.y),
            (Key::Space, 0.9 * view.y),
            (Key::PageUp, -0.9 * view.y),
            (Key::End, f32::MAX),
            (Key::Home, f32::MIN),
        ]
        .into_iter()
        .find_map(|(key, distance)| input.key_pressed(key).then_some(distance))
    });
    if let Some(distance) = distance {
        ui.scroll_with_delta(vec2(0.0, -distance));
    }
}
