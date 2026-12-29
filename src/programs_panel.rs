use eframe::egui::{
    Align, Atom, Button, CursorIcon, Label, Layout, Response, RichText, Role, ScrollArea, Ui,
    WidgetInfo,
};

use crate::button_icon::ButtonIcon;
use crate::programs::{Programs, Running};
use crate::theme::{ERROR, MUTED, heading};

pub fn show(ui: &mut Ui, programs: &Programs) {
    heading(ui, "Running");
    let running = programs.running();
    if running.is_empty() {
        let text = "Apps and servers that the AI starts for you appear here";
        ui.label(RichText::new(text).size(12.0).color(MUTED));
        return;
    }
    ScrollArea::vertical()
        .id_salt("running programs")
        .max_height(140.0)
        .show(ui, |ui| {
            for program in running {
                program_row(ui, programs, &program);
            }
        });
    ui.label(
        RichText::new("Closing BrunoLLM closes these too")
            .size(12.0)
            .color(MUTED),
    );
}

fn program_row(ui: &mut Ui, programs: &Programs, program: &Running) {
    ui.horizontal(|ui| {
        // From the right, so that the name gets the width that the buttons leave.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let icon = ButtonIcon::Power.colored_atom(ERROR);
            let force = small_button(ui, true, icon, "Force close")
                .on_hover_text("Force close: end it at once. Unsaved work in it is lost.");
            if force.clicked() {
                programs.force_close(program.id);
            }
            let close = small_button(ui, program.has_window, ButtonIcon::Close.atom(), "Close")
                .on_hover_text("Close it normally. It may ask you to save first.")
                .on_disabled_hover_text("It has no window to close. Use Force close, in red.");
            if close.clicked() {
                programs.close(program.id);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(RichText::new(&program.name).size(14.0)).truncate())
                    .on_hover_text(format!("{} (process {})", program.name, program.id));
            });
        });
    });
}

/// `label` is what screen readers announce.
fn small_button(ui: &mut Ui, enabled: bool, icon: Atom<'static>, label: &str) -> Response {
    let response = ui.add_enabled(enabled, Button::new(icon));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}
