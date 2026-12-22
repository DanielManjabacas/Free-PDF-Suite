//! Buttons with drawn icons, because the font of the apps has no arrows.

use egui::{
    Button, Color32, Painter, Pos2, Rect, Response, Role, Shape, Stroke, Ui, WidgetInfo, vec2,
};

#[derive(Clone, Copy)]
pub enum Icon {
    First,
    Previous,
    Next,
    Last,
    Closed,
    Open,
}

/// Shows a button with an icon. The label is for its hint and for screen readers.
pub fn icon_button(ui: &mut Ui, enabled: bool, icon: Icon, label: &str) -> Response {
    let framed = !matches!(icon, Icon::Closed | Icon::Open);
    let button = Button::new("").frame(framed).min_size(vec2(22.0, 18.0));
    let response = ui.add_enabled(enabled, button);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let color = if enabled {
        ui.style().interact(&response).fg_stroke.color
    } else {
        ui.visuals().weak_text_color()
    };
    paint(ui.painter(), response.rect, icon, color);
    response.on_hover_text(label)
}

fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    const SIDE: f32 = 4.5;

    let center = rect.center();
    // A triangle that points to the right, or a mirrored or turned one.
    let triangle = |place: &dyn Fn(f32, f32) -> Pos2| {
        let points =
            vec![place(-0.7 * SIDE, -SIDE), place(0.9 * SIDE, 0.0), place(-0.7 * SIDE, SIDE)];
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    let right = |x: f32, y: f32| center + vec2(x, y);
    let left = |x: f32, y: f32| center + vec2(-x, y);
    let down = |x: f32, y: f32| center + vec2(y, x);
    let bar = |x: f32| {
        painter.vline(center.x + x, center.y - SIDE..=center.y + SIDE, Stroke::new(1.5, color));
    };
    match icon {
        Icon::Previous => triangle(&left),
        Icon::Next | Icon::Closed => triangle(&right),
        Icon::Open => triangle(&down),
        Icon::First => {
            triangle(&left);
            bar(-1.3 * SIDE);
        }
        Icon::Last => {
            triangle(&right);
            bar(1.3 * SIDE);
        }
    }
}
