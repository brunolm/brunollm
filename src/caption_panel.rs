use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, Button, Color32, FontId, Frame, Label, Layout, Margin, RichText, ScrollArea, Slider, Ui,
    vec2,
};

use crate::computer::{Caption, Captions, MAX_CONTEXT_LINES};
use crate::theme::{ACCENT, ERROR, MUTED, TEXT};
use crate::toggle::titled_toggle;

const TEXT_SIZE: f32 = 14.0;

/// Marks the latest lines, up to `included`, that would accompany a question.
pub fn show(ui: &mut Ui, captions: &mut Captions, included: &mut usize) {
    titled_toggle(
        ui,
        "Computer audio",
        &mut captions.enabled,
        "Transcribe what the computer plays, such as a video",
        |_| {},
    );
    let sent = captions.lines.len() - captions.context_start(*included);
    status(ui, captions, sent);
    included_slider(ui, included);
    ui.add_space(8.0);

    if captions.lines.is_empty() {
        let hint = if captions.enabled {
            "Play something, and what is said in it appears here."
        } else {
            "Turn this on while watching a video, then ask questions about it."
        };
        ui.label(RichText::new(hint).size(14.0).color(MUTED));
        return;
    }
    let sent_from = captions.context_start(*included);
    ScrollArea::vertical()
        .id_salt("captions")
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (index, caption) in captions.lines.iter().enumerate() {
                caption_row(ui, caption, index >= sent_from);
            }
        });
}

fn status(ui: &mut Ui, captions: &mut Captions, sent: usize) {
    if let Some(error) = &captions.error {
        ui.label(RichText::new(error).size(12.0).color(ERROR));
        return;
    }
    ui.horizontal(|ui| {
        let status = match (captions.enabled, sent) {
            (false, _) => "Off, and not included in prompts".to_owned(),
            (true, 0) => "Not included in prompts".to_owned(),
            (true, 1) => "1 line included in prompts".to_owned(),
            (true, sent) => format!("{sent} lines included in prompts"),
        };
        ui.label(RichText::new(status).size(12.0).color(MUTED));
        if captions.lines.is_empty() {
            return;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clear = ui.add(Button::new(RichText::new("Clear").size(12.0)));
            if clear.clicked() {
                captions.lines.clear();
            }
        });
    });
}

fn included_slider(ui: &mut Ui, included: &mut usize) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Include last").size(14.0));
        ui.spacing_mut().slider_width = 90.0;
        ui.add(
            Slider::new(included, 0..=MAX_CONTEXT_LINES)
                .suffix(" lines")
                .trailing_fill(true),
        )
        .on_hover_text("How many of the latest lines to send along with each question");
    });
}

/// Shows a caption beside a gutter, which has a dot in it when `sent` with questions.
fn caption_row(ui: &mut Ui, caption: &Caption, sent: bool) {
    const GUTTER: i8 = 12;
    const DOT_RADIUS: f32 = 3.0;
    let row = Frame::new()
        .inner_margin(Margin {
            left: GUTTER,
            ..Margin::ZERO
        })
        .show(ui, |ui| ui.add(Label::new(caption_text(caption)).wrap()));
    if sent {
        let first_line = row.response.rect.left_top() + vec2(DOT_RADIUS, TEXT_SIZE * 0.6);
        ui.painter().circle_filled(first_line, DOT_RADIUS, ACCENT);
    }
}

fn caption_text(caption: &Caption) -> LayoutJob {
    let mut job = LayoutJob::default();
    let time = caption.at.format("%H:%M:%S  ").to_string();
    append(&mut job, &time, 12.0, MUTED);
    append(&mut job, &caption.text, TEXT_SIZE, TEXT);
    job
}

fn append(job: &mut LayoutJob, text: &str, size: f32, color: Color32) {
    job.append(
        text,
        0.0,
        TextFormat::simple(FontId::proportional(size), color),
    );
}
