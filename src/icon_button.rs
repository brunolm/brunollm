use eframe::egui::{
    Align2, Color32, CursorIcon, Response, Role, Sense, Stroke, Ui, WidgetInfo, vec2,
};

use crate::theme::{ACCENT, BORDER, SURFACE, SURFACE_HOVERED, TEXT, heading_font};

const DIAMETER: f32 = 44.0;

/// A round button that shows whether the panel it toggles is open.
pub fn icon_button(ui: &mut Ui, symbol: &str, open: bool, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(DIAMETER, DIAMETER), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), open, label));

    let highlighted = response.hovered() || response.has_focus();
    let (fill, border) = match (open, highlighted) {
        (true, false) => (ACCENT, ACCENT),
        (true, true) => (ACCENT, TEXT),
        (false, false) => (SURFACE, BORDER),
        (false, true) => (SURFACE_HOVERED, TEXT),
    };
    let color = if open { Color32::WHITE } else { TEXT };
    let painter = ui.painter();
    painter.circle(
        rect.center(),
        DIAMETER / 2.0 - 1.0,
        fill,
        Stroke::new(1.0, border),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        symbol,
        heading_font(18.0),
        color,
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}
