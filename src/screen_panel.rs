use std::fs;
use std::process::Command;

use anyhow::Result;
use eframe::egui::{Button, RichText, Slider, SliderClamping, Ui};

use crate::process::{pictures_folder, spawn_detached};
use crate::screen::Recording;
use crate::theme::{ERROR, MUTED};
use crate::toggle::titled_toggle;

pub fn show(ui: &mut Ui, recording: &mut Recording, included: &mut usize) {
    titled_toggle(
        ui,
        "Screen",
        &mut recording.enabled,
        "See your screens, so that you can ask about them",
        folder_button,
    );
    if let Some(error) = &recording.error {
        ui.label(RichText::new(error).size(12.0).color(ERROR));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Pictures").size(14.0));
        ui.spacing_mut().slider_width = 150.0;
        // Unplugging a monitor lowers the limit, which must not change what the user picked.
        ui.add(
            Slider::new(included, 0..=recording.max_kept())
                .clamping(SliderClamping::Edits)
                .trailing_fill(true),
        )
        .on_hover_text(
            "How many pictures to send along with each question. More show better what happened, \
             but use more of your plan and take longer.",
        );
    });
    ui.label(
        RichText::new(coverage(recording, *included))
            .size(12.0)
            .color(MUTED),
    )
    .on_hover_text("Fewer seconds when several screens change at once, more when little changes");
}

fn folder_button(ui: &mut Ui) {
    let button = ui
        .add(Button::new(RichText::new("Folder").size(12.0)))
        .on_hover_text(
            "Open the folder for pictures on disk. It should be empty: pictures stay in memory, except \
             while ChatGPT is answering, because it can only read files.",
        );
    if button.clicked() {
        let _ = open_folder();
    }
}

fn open_folder() -> Result<()> {
    let folder = pictures_folder()?;
    fs::create_dir_all(&folder)?;
    spawn_detached(Command::new("explorer").arg(folder))?;
    Ok(())
}

fn coverage(recording: &Recording, included: usize) -> String {
    if included == 0 {
        return "No pictures".to_owned();
    }
    match recording.covers(included).as_secs_f32().round() {
        0.0 => "Only how it looks now".to_owned(),
        1.0 => "Last second".to_owned(),
        seconds => format!("Last {seconds} seconds"),
    }
}
