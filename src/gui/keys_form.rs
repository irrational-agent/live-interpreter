//! Entering the API keys in the window: shown in the middle of an empty window until both keys are
//! saved, and at the end of the settings after that.

use crate::gui::{theme, widgets};
use crate::keys::{self, Service};
use eframe::egui::{self, Align, Layout, RichText, vec2};
use std::sync::mpsc;

const BUTTON_WIDTH: f32 = 96.0;
/// The clipboard answers within a frame or two; after this long it holds no text.
const PASTE_SECONDS: f64 = 1.0;

enum State {
    Idle,
    Checking,
    Saved,
    Failed(String),
}

struct Field {
    service: Service,
    text: String,
    state: State,
    /// There is a saved key.
    saved: bool,
    /// "Paste" was pressed at this time, and the clipboard has not answered yet.
    pasting: Option<f64>,
}

pub struct KeysForm {
    fields: [Field; 2],
    tx: mpsc::Sender<(Service, Result<(), String>)>,
    rx: mpsc::Receiver<(Service, Result<(), String>)>,
}

impl KeysForm {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let field = |service| Field { service, text: String::new(), state: State::Idle, saved: keys::get(service).is_some(), pasting: None };
        Self { fields: Service::ALL.map(field), tx, rx }
    }

    /// Both keys are saved, so the program can work.
    pub fn complete(&self) -> bool {
        self.fields.iter().all(|f| f.saved)
    }

    /// Takes in finished checks. Returns the services whose keys have just been saved.
    pub fn receive(&mut self) -> Vec<Service> {
        let mut saved = Vec::new();
        while let Ok((service, result)) = self.rx.try_recv() {
            let Some(field) = self.fields.iter_mut().find(|f| f.service == service) else { continue };
            field.state = match result {
                Ok(()) => {
                    field.text.clear();
                    field.saved = true;
                    saved.push(service);
                    State::Saved
                }
                Err(message) => State::Failed(message),
            };
        }
        saved
    }

    /// Checks the text with the service and saves it if the service accepts it.
    pub fn submit(&mut self, service: Service, text: String, ctx: &egui::Context) {
        let Some(field) = self.fields.iter_mut().find(|f| f.service == service) else { return };
        let key = match keys::clean(service, &text) {
            Ok(key) => key,
            Err(e) => {
                field.state = State::Failed(e.to_string());
                return;
            }
        };
        field.text = text;
        field.state = State::Checking;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
                .and_then(|rt| rt.block_on(keys::check_and_save(service, &key)).map_err(|e| format!("{e:#}")));
            let _ = tx.send((service, result));
            ctx.request_repaint();
        });
    }

    /// What the "Paste" button does.
    pub fn paste(&mut self, service: Service, ctx: &egui::Context) {
        if let Some(field) = self.fields.iter_mut().find(|f| f.service == service) {
            field.request_paste(ctx);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let mut submitted = None;
        for (index, field) in self.fields.iter_mut().enumerate() {
            if index > 0 {
                ui.add_space(10.0);
            }
            if let Some(text) = field.row(ui, now) {
                submitted = Some((field.service, text));
            }
        }
        if let Some((service, text)) = submitted {
            self.submit(service, text, ui.ctx());
        }
    }
}

impl Field {
    /// One key: its name with a link to create it, the field, a button, and what came of it.
    /// Returns the text to check once the person has pasted it or pressed "Save".
    fn row(&mut self, ui: &mut egui::Ui, now: f64) -> Option<String> {
        let mut submitted = self.pasted(ui, now);
        let width = ui.available_width();
        ui.allocate_ui_with_layout(vec2(width, 18.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(self.service.title()).size(12.5).color(theme::TEXT_MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.hyperlink_to(RichText::new("Створити ключ").size(12.5), self.service.page());
            });
        });
        ui.horizontal(|ui| {
            let hint = if self.saved { "Ключ збережено" } else { "Встав ключ сюди" };
            let free = !matches!(self.state, State::Checking);
            let edit = egui::TextEdit::singleline(&mut self.text)
                .id_salt(self.service.variable())
                .password(true)
                .hint_text(hint)
                .margin(egui::Margin::symmetric(10, 7))
                .desired_width(width - BUTTON_WIDTH - ui.spacing().item_spacing.x);
            let edit = ui.add_enabled(free, edit);
            if edit.changed() {
                self.state = State::Idle;
            }
            let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let empty = self.text.trim().is_empty();
            let label = if empty { "Вставити" } else { "Зберегти" };
            let clicked = ui.add_enabled(free, egui::Button::new(label).min_size(vec2(BUTTON_WIDTH, 30.0))).clicked();
            if clicked && empty {
                self.request_paste(ui.ctx());
            } else if (clicked || entered) && !empty {
                submitted = Some(self.text.clone());
            }
        });
        let (text, color) = match &self.state {
            State::Idle => return submitted,
            State::Checking => ("Перевіряю…", theme::TEXT_FAINT),
            State::Saved => ("Ключ працює, збережено.", theme::OK),
            State::Failed(message) => (message.as_str(), theme::ERROR),
        };
        ui.label(RichText::new(text).size(12.5).color(color));
        submitted
    }

    fn request_paste(&mut self, ctx: &egui::Context) {
        self.pasting = Some(ctx.input(|i| i.time));
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }

    /// The clipboard text after "Paste" was pressed. It is taken out of the events, so no text
    /// field that happens to have the focus gets the key as well.
    fn pasted(&mut self, ui: &mut egui::Ui, now: f64) -> Option<String> {
        let since = self.pasting?;
        let text = ui.input_mut(|input| {
            let at = input.events.iter().position(|e| matches!(e, egui::Event::Paste(_)))?;
            match input.events.remove(at) {
                egui::Event::Paste(text) => Some(text),
                _ => None,
            }
        });
        if text.is_some() {
            self.pasting = None;
        } else if now - since > PASTE_SECONDS {
            self.pasting = None;
            self.state = State::Failed("У буфері обміну немає тексту. Спершу скопіюй ключ".into());
        } else {
            ui.ctx().request_repaint();
        }
        text
    }
}

/// The first start: what is needed and why, in the middle of the empty window.
pub fn first_start(ui: &mut egui::Ui, form: &mut KeysForm) {
    ui.add_space((ui.available_height() - 330.0).max(0.0) / 2.0);
    let side = (ui.available_width() - 470.0).max(0.0) / 2.0;
    ui.horizontal_top(|ui| {
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width().min(470.0));
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Встав два ключі, щоб почати").font(theme::semibold(19.0)).color(theme::TEXT));
                widgets::hint(ui, "ElevenLabs розпізнає мовлення й озвучує переклад, а Claude перекладає.");
                ui.add_space(12.0);
                form.show(ui);
                ui.add_space(8.0);
                widgets::hint(ui, "На рахунку Claude API мають бути гроші або кредити.");
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(form: &KeysForm) -> &str {
        match &form.fields[0].state {
            State::Failed(message) => message,
            _ => "",
        }
    }

    fn frame(ctx: &egui::Context, form: &mut KeysForm, time: f64, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput { time: Some(time), events, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| form.show(ui));
        // Nothing is drawn here, and egui insists that the textures are dealt with.
        output.textures_delta.clear();
        output
    }

    #[test]
    fn paste_button_asks_for_the_clipboard_and_takes_its_text() {
        let (ctx, mut form) = (egui::Context::default(), KeysForm::new());
        frame(&ctx, &mut form, 1.0, vec![]);
        form.paste(Service::ElevenLabs, &ctx);
        let output = frame(&ctx, &mut form, 1.1, vec![]);
        let commands = output.viewport_output.values().flat_map(|v| &v.commands);
        assert_eq!(commands.filter(|c| **c == egui::ViewportCommand::RequestPaste).count(), 1);
        // Text that is no key, so nothing is sent to the service.
        frame(&ctx, &mut form, 1.2, vec![egui::Event::Paste("not a key".into())]);
        assert!(message(&form).contains("Це не схоже на ключ"), "{}", message(&form));
        assert!(form.fields.iter().all(|f| f.text.is_empty() && f.pasting.is_none()));
    }

    #[test]
    fn empty_clipboard_is_reported() {
        let (ctx, mut form) = (egui::Context::default(), KeysForm::new());
        frame(&ctx, &mut form, 1.0, vec![]);
        form.paste(Service::ElevenLabs, &ctx);
        frame(&ctx, &mut form, 1.5, vec![]);
        assert_eq!(message(&form), "");
        frame(&ctx, &mut form, 2.5, vec![]);
        assert!(message(&form).contains("немає тексту"));
    }
}
