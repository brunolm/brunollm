use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    Align, Button, CentralPanel, Color32, ComboBox, Frame, Id, Label, Layout, Margin, Panel,
    ProgressBar, RichText, ScrollArea, Slider, Spinner, Stroke, Ui, ViewportCommand, WindowLevel,
};

use crate::assistant::{Assistant, Microphone, State};
use crate::audio::Source;
use crate::caption_panel;
use crate::computer::Computer;
use crate::conversation::{Conversation, Exchange, Progress};
use crate::copy_button::copy_button;
use crate::focus::Focus;
use crate::help;
use crate::icon_button::{Icon, icon_button};
use crate::listener;
use crate::process::data_folder;
use crate::screen::Screen;
use crate::screen_panel;
use crate::settings::{Provider, SPEEDS, Settings};
use crate::space_between::space_between;
use crate::theme::{
    self, ACCENT, ACCENT_TEXT, BACKGROUND, BORDER, CARD, CARD_BORDER, ERROR, MUTED, RADIUS, SURFACE,
};
use crate::toggle::toggle;
use crate::voice;
use crate::voices::{self, Sample};

const LEFT_WIDTH: f32 = 320.0;
const HELP_WIDTH: f32 = 240.0;
const FLOATING_BUTTONS_WIDTH: f32 = 62.0;

pub struct App {
    assistant: Arc<Assistant>,
    computer: Arc<Computer>,
    screen: Arc<Screen>,
    focus: Arc<Focus>,
    voices: Vec<Sample>,
    saved_settings: Settings,
    settings_error: Option<String>,
    panel_open: bool,
    help_open: bool,
    is_on_top: bool,
}

enum Click {
    SetActive(bool),
    Stop,
    Reset,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, source: Source) -> Self {
        theme::apply(&cc.egui_ctx);
        let voices = voices::installed();
        let mut settings = Settings::load();
        if let Some(first) = voices.first()
            && !voices.iter().any(|voice| voice.name == settings.voice)
        {
            settings.voice = first.name.clone();
        }
        let focus = Focus::start(saved_file(&source, "volumes.json"));
        let computer = Arc::new(Computer::new(Arc::clone(&focus)));
        let screen = Screen::start();
        let assistant = Assistant::new(
            cc.egui_ctx.clone(),
            open_conversation(&source),
            settings.clone(),
            voices.clone(),
            Arc::clone(&computer),
            Arc::clone(&screen),
            Arc::clone(&focus),
        );
        listener::spawn(
            Arc::clone(&assistant),
            Arc::clone(&computer),
            source,
            cc.egui_ctx.clone(),
        );
        Self {
            assistant,
            computer,
            screen,
            focus,
            voices,
            saved_settings: settings,
            settings_error: None,
            panel_open: true,
            help_open: true,
            is_on_top: false,
        }
    }
}

impl App {
    /// Saves changes from the controls and from voice commands, once a slider drag has ended.
    fn save_settings(&mut self, ui: &Ui, settings: Settings) {
        let dragging = ui.input(|input| input.pointer.any_down());
        if settings == self.saved_settings || dragging {
            return;
        }
        self.settings_error = settings.save().err().map(|error| format!("{error:#}"));
        self.saved_settings = settings;
    }

    fn keep_on_top(&mut self, ui: &Ui, on_top: bool) {
        if on_top == self.is_on_top {
            return;
        }
        let level = if on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        ui.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        self.is_on_top = on_top;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let speaking = self.assistant.is_speaking();
        let mut state = self.assistant.state();
        let panel = Frame::new().fill(BACKGROUND).inner_margin(Margin::same(18));

        let mut clicked = Panel::top("header")
            .frame(panel)
            .show(ui, |ui| {
                header(ui, &mut state, &self.focus, &self.voices, speaking)
            })
            .inner;
        Panel::top("settings")
            .frame(panel.inner_margin(Margin::symmetric(18, 10)))
            .show(ui, |ui| {
                let error = self.settings_error.clone().or_else(|| self.focus.error());
                settings_row(ui, &mut state.settings, error.as_deref());
            });
        Panel::bottom("microphone")
            .frame(panel)
            .show(ui, |ui| microphone_bar(ui, &state));
        if self.panel_open {
            Panel::left("abilities")
                .frame(panel)
                .default_size(LEFT_WIDTH)
                .show(ui, |ui| {
                    let had_control = state.control;
                    ui.horizontal(|ui| permissions(ui, &mut state));
                    if had_control && !state.control {
                        clicked = Some(Click::Stop);
                    }
                    ui.add_space(18.0);
                    let mut recording = self.screen.recording();
                    let saves_pictures = state.settings.provider.saves_pictures();
                    let included = &mut state.settings.screen_pictures;
                    screen_panel::show(ui, &mut recording, included, saves_pictures);
                    drop(recording);
                    ui.add_space(24.0);
                    let mut captions = self.computer.captions();
                    caption_panel::show(ui, &mut captions, &mut state.settings.caption_lines);
                });
        }
        // Kept in a strip of their own, so that they never cover any text.
        Panel::right("floating buttons")
            .frame(panel.inner_margin(Margin {
                left: 0,
                ..Margin::same(18)
            }))
            .resizable(false)
            .show_separator_line(false)
            .exact_size(FLOATING_BUTTONS_WIDTH)
            .show(ui, |ui| {
                floating_buttons(ui, &mut self.panel_open, &mut self.help_open);
            });
        if self.help_open {
            Panel::right("help")
                .frame(panel)
                .resizable(false)
                .exact_size(HELP_WIDTH)
                .show(ui, help::show);
        }
        CentralPanel::default()
            .frame(panel)
            .show(ui, |ui| conversation(ui, state.conversation.exchanges()));
        let settings = state.settings.clone();
        drop(state);
        self.assistant.set_voice_speed(settings.voice_speed);
        self.keep_on_top(ui, settings.always_on_top);
        self.save_settings(ui, settings);

        match clicked {
            Some(Click::SetActive(active)) => self.assistant.set_active(active),
            Some(Click::Stop) => self.assistant.stop(),
            Some(Click::Reset) => self.assistant.reset(),
            None => {}
        }
    }

    fn on_exit(&mut self) {
        self.focus.close();
    }
}

fn open_conversation(source: &Source) -> Conversation {
    match saved_file(source, "conversation.json") {
        Some(file) => Conversation::open(file),
        None => Conversation::unsaved(),
    }
}

/// Replayed test audio must not change what the user's own copy of the app has saved.
fn saved_file(source: &Source, name: &str) -> Option<PathBuf> {
    match source {
        Source::Microphone => Some(data_folder().ok()?.join(name)),
        Source::Files(_) => None,
    }
}

/// Returns the clicked button instead of acting on it, because acting needs the lock that `state` holds.
fn header(
    ui: &mut Ui,
    state: &mut State,
    focus: &Focus,
    voices: &[Sample],
    speaking: bool,
) -> Option<Click> {
    let mut clicked = None;
    let active = state.session.is_active();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("BrunoLLM").font(theme::heading_font(24.0)));
            let (status, color) = status(state);
            ui.label(RichText::new(status).size(14.0).color(color));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (label, hint) = if active {
                ("Awake", "Click to stop listening")
            } else {
                ("Sleeping", "Click to start listening")
            };
            let switch = toggle(ui, active, "Awake", ACCENT, BORDER).on_hover_text(hint);
            if switch.clicked() {
                clicked = Some(Click::SetActive(!active));
            }
            // A fixed width keeps the other buttons still when the text changes.
            ui.add_sized([70.0, 40.0], Label::new(RichText::new(label).size(15.0)));

            let has_conversation = !state.conversation.exchanges().is_empty();
            let reset = ui
                .add_enabled(has_conversation, secondary_button("Reset"))
                .on_hover_text("Forget this conversation and start a new one");
            if reset.clicked() {
                clicked = Some(Click::Reset);
            }
            let busy = speaking || state.conversation.is_answering();
            let stop = ui
                .add_enabled(busy, secondary_button("Stop"))
                .on_hover_text("Stop answering and talking");
            if stop.clicked() {
                clicked = Some(Click::Stop);
            }
            let on_top = &mut state.settings.always_on_top;
            let pin = ui
                .add(switch_button("Pin", *on_top))
                .on_hover_text("Always on top: keep this window above all others");
            if pin.clicked() {
                *on_top = !*on_top;
            }
            let focused = focus.is_on();
            let focus_button = ui
                .add(switch_button("Focus", focused))
                .on_hover_text("Turn every other app down to 20% of its volume until you unfocus");
            if focus_button.clicked() {
                focus.set(!focused);
            }
            if !voices.is_empty() {
                ui.add_space(8.0);
                voice_picker(ui, &mut state.settings.voice, voices);
            }
        });
    });
    clicked
}

/// Added from right to left, like everything beside it.
fn voice_picker(ui: &mut Ui, selected: &mut String, voices: &[Sample]) {
    ComboBox::from_id_salt("voice")
        .width(130.0)
        .height(480.0)
        .selected_text(selected.as_str())
        .show_ui(ui, |ui| {
            for group in voices.chunk_by(|one, next| one.category == next.category) {
                ui.label(RichText::new(&group[0].category).size(12.0).color(MUTED));
                for voice in group {
                    ui.selectable_value(selected, voice.name.clone(), &voice.name);
                }
                ui.add_space(6.0);
            }
        });
    ui.label(RichText::new("Voice").size(14.0));
}

fn settings_row(ui: &mut Ui, settings: &mut Settings, error: Option<&str>) {
    const ROW_HEIGHT: f32 = 32.0;
    let mut provider = settings.provider;
    let mut speed = settings.voice_speed;
    let providers = Provider::ALL.map(|provider| (provider, provider.label()));
    let choice = settings.choice();
    let model = choice.make_valid(provider);
    let models: Vec<_> = provider
        .models()
        .iter()
        .map(|model| (model.id.to_owned(), model.label))
        .collect();
    let efforts: Vec<_> = model
        .efforts
        .iter()
        .map(|effort| (*effort, effort.label()))
        .collect();

    space_between(
        ui,
        ROW_HEIGHT,
        [
            &mut |ui| picker(ui, "AI", 110.0, &mut provider, &providers),
            &mut |ui| {
                picker(ui, "Model", 230.0, &mut choice.model, &models);
                ui.add_space(12.0);
                picker(ui, "Effort", 130.0, &mut choice.effort, &efforts);
            },
            &mut |ui| speed_slider(ui, &mut speed),
        ],
    );
    settings.provider = provider;
    settings.voice_speed = speed;
    if let Some(error) = error {
        ui.label(RichText::new(error).color(ERROR));
    }
}

fn speed_slider(ui: &mut Ui, speed: &mut f32) {
    ui.label(RichText::new("Voice speed").size(14.0));
    ui.spacing_mut().slider_width = 90.0;
    let slider = Slider::new(speed, SPEEDS)
        .step_by(0.05)
        .fixed_decimals(2)
        .suffix("×")
        .trailing_fill(true);
    ui.add(slider).on_hover_text(
        "How fast answers are read out. 1.00× is normal. Works while it is talking.",
    );
}

fn picker<T: Clone + PartialEq>(
    ui: &mut Ui,
    name: &str,
    width: f32,
    selected: &mut T,
    options: &[(T, &str)],
) {
    let current = options.iter().find(|(option, _)| option == selected);
    ui.label(RichText::new(name).size(14.0));
    ComboBox::from_id_salt(name)
        .width(width)
        .selected_text(current.map_or("", |(_, label)| label))
        .show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(selected, option.clone(), *label);
            }
        });
}

/// A button that stays highlighted while it is on.
fn switch_button(label: &str, on: bool) -> Button<'_> {
    let fill = if on { ACCENT } else { SURFACE };
    secondary_button(label).fill(fill)
}

fn secondary_button(label: &str) -> Button<'_> {
    Button::new(RichText::new(label).size(14.0))
        .fill(SURFACE)
        .corner_radius(RADIUS)
        .min_size([64.0, 40.0].into())
}

fn status(state: &State) -> (&'static str, Color32) {
    match state.microphone {
        Microphone::Starting => return ("Loading speech recognition…", MUTED),
        Microphone::Unavailable(_) => return ("Not listening", ERROR),
        Microphone::Listening(_) => {}
    }
    if !state.session.is_active() {
        return ("Sleeping. Say “wake up” to start talking", MUTED);
    }
    (
        "Listening. Just talk, and say “sleep” when you are done",
        ACCENT_TEXT,
    )
}

/// What the AI may do besides answering.
fn permissions(ui: &mut Ui, state: &mut State) {
    const SIZE: [f32; 2] = [64.0, 30.0];
    let is_claude = state.settings.provider == Provider::Claude;
    let full_access = &mut state.settings.full_access;
    let control = &mut state.control;
    let access = ui
        .add_enabled(
            is_claude,
            switch_button("Full access", *full_access && is_claude).min_size(SIZE.into()),
        )
        .on_hover_text(
            "Give Claude the web, your MCP servers, files, commands, and CLAUDE.md, as in Claude \
             Code. Answers are faster when off.",
        )
        .on_disabled_hover_text("Only for Claude");
    if access.clicked() {
        *full_access = !*full_access;
    }
    let mouse = ui
        .add(switch_button("Control computer", *control).min_size(SIZE.into()))
        .on_hover_text("Let the AI use your mouse and keyboard when you ask it to do something");
    if mouse.clicked() {
        *control = !*control;
    }
}

fn floating_buttons(ui: &mut Ui, panel_open: &mut bool, help_open: &mut bool) {
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        if icon_button(ui, Icon::Question, *help_open, "Voice commands").clicked() {
            *help_open = !*help_open;
        }
        if icon_button(ui, Icon::Gear, *panel_open, "What it can do, see, and hear").clicked() {
            *panel_open = !*panel_open;
        }
    });
}

fn microphone_bar(ui: &mut Ui, state: &State) {
    if let Some(error) = &state.conversation.storage_error {
        ui.label(RichText::new(error).color(ERROR));
    }
    match &state.voice {
        voice::Status::Loading => caption(ui, "Loading voice…"),
        voice::Status::Failed(reason) => {
            ui.label(RichText::new(reason).color(ERROR));
        }
        voice::Status::Ready => {}
    }
    let device = match &state.microphone {
        Microphone::Starting => return,
        Microphone::Unavailable(reason) => {
            ui.label(RichText::new(reason).color(ERROR));
            return;
        }
        Microphone::Listening(device) => device,
    };

    let color = if state.speech_detected {
        ACCENT
    } else {
        BORDER
    };
    let level = (state.input_level.sqrt() * 2.0).min(1.0);
    ui.add(ProgressBar::new(level).desired_height(4.0).fill(color));
    caption(ui, &format!("Microphone: {device}"));
    if !state.last_heard.is_empty() {
        caption(ui, &format!("Heard: {}", state.last_heard));
    }
}

fn caption(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).size(12.0).color(MUTED)).truncate());
}

fn conversation(ui: &mut Ui, exchanges: &[Exchange]) {
    if exchanges.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Try “Wake up”, then ask me anything")
                    .size(18.0)
                    .color(MUTED),
            );
        });
        return;
    }
    ScrollArea::vertical()
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for exchange in exchanges {
                exchange_card(ui, exchange);
                ui.add_space(12.0);
            }
        });
}

fn exchange_card(ui: &mut Ui, exchange: &Exchange) {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, CARD_BORDER))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(&exchange.question)
                    .size(14.0)
                    .color(ACCENT_TEXT),
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new(&exchange.answered_by).size(12.0).color(MUTED));
                if exchange.answer.is_empty() {
                    return;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    copy_button(ui, Id::unique(("copy", exchange.id)), &exchange.answer);
                });
            });
            ui.add_space(6.0);
            if !exchange.answer.is_empty() {
                ui.label(RichText::new(&exchange.answer).size(18.0));
            }
            match &exchange.progress {
                Progress::Answering => {
                    ui.add(Spinner::new().color(MUTED));
                }
                Progress::Failed(reason) => {
                    ui.label(RichText::new(reason).color(ERROR));
                }
                Progress::Stopped => {
                    ui.label(RichText::new("Stopped").color(MUTED));
                }
                Progress::Done => {}
            }
        });
}
