//! Icons from Lucide, and the buttons that have them.

use egui::{
    Align2, Button, Color32, FontId, Painter, Pos2, Response, RichText, Role, Stroke, Ui,
    WidgetInfo, vec2,
};

use crate::style;

/// The font family of the icons. Its file has only the ones below: see `fonts/icons.py`.
pub const FAMILY: &str = "icons";

const SIZE: f32 = 18.0;
/// The height of the buttons of toolbars.
const HEIGHT: f32 = 32.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Add,
    AddAll,
    Attach,
    Back,
    Blank,
    Check,
    Closed,
    Column,
    Down,
    Draw,
    Export,
    First,
    FitWidth,
    Form,
    Forward,
    Grid,
    Highlight,
    Image,
    Last,
    Next,
    Note,
    Open,
    OpenFile,
    Outline,
    Previous,
    Print,
    Redo,
    Remove,
    Save,
    Search,
    SelectAll,
    Sign,
    Smaller,
    Split,
    Text,
    Turn,
    Undo,
    Up,
    Watermark,
    ZoomIn,
    ZoomOut,
}

impl Icon {
    pub const fn letter(self) -> char {
        match self {
            Self::Add => '\u{e13d}',
            Self::AddAll => '\u{e23f}',
            Self::Attach => '\u{e0ca}',
            Self::Back => '\u{e048}',
            Self::Blank => '\u{e0c0}',
            Self::Check => '\u{e06c}',
            Self::Closed | Self::Next => '\u{e06f}',
            Self::Column => '\u{e0cc}',
            Self::Open | Self::Down => '\u{e06d}',
            Self::Draw => '\u{e1f9}',
            Self::Export => '\u{e0b2}',
            Self::First => '\u{e072}',
            Self::FitWidth => '\u{e1c6}',
            Self::Form => '\u{e265}',
            Self::Forward => '\u{e049}',
            Self::Grid => '\u{e0ff}',
            Self::Highlight => '\u{e0f4}',
            Self::Image => '\u{e1f7}',
            Self::Last => '\u{e073}',
            Self::Note => '\u{e303}',
            Self::OpenFile => '\u{e247}',
            Self::Outline => '\u{e408}',
            Self::Previous => '\u{e06e}',
            Self::Print => '\u{e141}',
            Self::Redo => '\u{e2a0}',
            Self::Remove => '\u{e18e}',
            Self::Save => '\u{e14d}',
            Self::Search => '\u{e151}',
            Self::SelectAll => '\u{e1d0}',
            Self::Sign => '\u{e5f2}',
            Self::Smaller => '\u{e220}',
            Self::Split => '\u{e14e}',
            Self::Text => '\u{e198}',
            Self::Turn => '\u{e149}',
            Self::Undo => '\u{e2a1}',
            Self::Up => '\u{e070}',
            Self::Watermark => '\u{e3bb}',
            Self::ZoomIn => '\u{e1b6}',
            Self::ZoomOut => '\u{e1b7}',
        }
    }

    fn text(self) -> RichText {
        RichText::new(self.letter()).font(font(SIZE))
    }

    /// Paints the icon alone, around a point.
    pub fn paint(self, painter: &Painter, center: Pos2, size: f32, color: Color32) {
        painter.text(center, Align2::CENTER_CENTER, self.letter(), font(size), color);
    }
}

fn font(size: f32) -> FontId {
    FontId::new(size, style::family(FAMILY))
}

/// A button of a toolbar.
pub struct ToolButton<'a> {
    icon: Icon,
    label: &'a str,
    named: bool,
    enabled: bool,
    on: bool,
}

impl<'a> ToolButton<'a> {
    /// With the icon and its name.
    pub fn new(icon: Icon, label: &'a str) -> Self {
        Self { icon, label, named: true, enabled: true, on: false }
    }

    /// With the icon alone. The label is for screen readers, and for the hint of the caller.
    pub fn icon(icon: Icon, label: &'a str) -> Self {
        Self { named: false, ..Self::new(icon, label) }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Whether what it stands for is on.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let button = if self.named {
            Button::new((self.icon.text(), self.label)).min_size(vec2(0.0, HEIGHT))
        } else {
            Button::new(self.icon.text()).min_size(vec2(HEIGHT, HEIGHT))
        };
        with_look(
            ui,
            |ui| {
                if !self.named {
                    ui.spacing_mut().button_padding.x = (HEIGHT - SIZE) / 2.0;
                }
            },
            |ui| {
                let button = button.selected(self.on).frame_when_inactive(self.on);
                name(ui.add_enabled(self.enabled, button), self.enabled, self.label)
            },
        )
    }
}

/// Shows the button for what most users come to do.
pub fn main_button(ui: &mut Ui, enabled: bool, icon: Icon, label: &str) -> Response {
    let (fill, color) = style::accent(ui.visuals());
    let text = (icon.text().color(color), RichText::new(label).color(color));
    let button = Button::new(text).fill(fill).min_size(vec2(0.0, HEIGHT));
    with_look(ui, |_| {}, |ui| name(ui.add_enabled(enabled, button), enabled, label))
}

/// Shows a button without a border, and with other changes to its style. A scope would do the same,
/// but the buttons in it would not go to the next row when there is no room.
fn with_look(
    ui: &mut Ui,
    change: impl FnOnce(&mut Ui),
    show: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let style = ui.style().clone();
    let widgets = &mut ui.visuals_mut().widgets;
    for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
        state.bg_stroke = Stroke::NONE;
    }
    change(ui);
    let response = show(ui);
    ui.set_style(style);
    response
}

/// Shows a small button with an icon. The label is for its hint and for screen readers.
pub fn icon_button(ui: &mut Ui, enabled: bool, icon: Icon, label: &str) -> Response {
    ToolButton::icon(icon, label).enabled(enabled).show(ui).on_hover_text(label)
}

/// Leaves the letter of the icon out of the name for screen readers.
fn name(response: Response, enabled: bool, label: &str) -> Response {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    response
}
