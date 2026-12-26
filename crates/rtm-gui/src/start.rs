//! The question for a command to start.

use crate::widgets::field;
use eframe::egui::{Button, Frame, Id, Key, Modal, RichText, Ui};

#[derive(Default)]
pub struct Start {
    open: bool,
    /// Put the cursor into the field in the next frame.
    focus: bool,
    command: String,
    elevated: bool,
    error: Option<String>,
}

impl Start {
    pub fn open(&mut self) {
        self.open = true;
        self.focus = true;
        self.error = None;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns whether a program was started.
    pub fn show(&mut self, ui: &Ui) -> bool {
        if !self.open {
            return false;
        }
        let mut started = false;
        let frame = Frame::window(ui.style()).inner_margin(20);
        let modal = Modal::new(Id::unique("start"))
            .frame(frame)
            .show(ui.ctx(), |ui| {
                ui.set_width(400.0);
                ui.heading("Run new task");
                ui.weak(if cfg!(windows) {
                    "Type the name of a program, folder or document to open."
                } else {
                    "Type a command, as in a terminal."
                });
                ui.add_space(6.0);
                let hint = if cfg!(windows) {
                    "notepad"
                } else if cfg!(target_os = "macos") {
                    "open -a TextEdit"
                } else {
                    "firefox"
                };
                let id = Id::unique("command");
                let typed = field(ui, id, &mut self.command, hint, 400.0);
                let enter = typed.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                if self.focus {
                    // The first frame only measures the window, and a field in it
                    // can't keep the cursor.
                    self.focus = ui.is_sizing_pass() || !typed.has_focus();
                    typed.request_focus();
                }
                if cfg!(windows) {
                    ui.checkbox(&mut self.elevated, "Run as administrator");
                }
                if let Some(error) = &self.error {
                    ui.colored_label(crate::theme::palette(ui).bad, error);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let command = self.command.trim();
                    let run = Button::new(RichText::new("Run").strong());
                    let run = ui.add_enabled(!command.is_empty(), run).clicked();
                    if (run || enter) && !command.is_empty() {
                        match rtm_platform::start(command, self.elevated) {
                            Ok(()) => started = true,
                            Err(error) => {
                                self.error = Some(error.to_string());
                                self.focus = true;
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.open = false;
                    }
                });
            });
        if started || modal.should_close() || ui.input(|input| input.key_pressed(Key::Escape)) {
            self.open = false;
        }
        if started {
            self.command.clear();
        }
        started
    }
}
