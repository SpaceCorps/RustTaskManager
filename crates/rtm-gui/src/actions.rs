//! Ends, suspends and reprioritizes processes, after a question where the
//! action can lose data.

use crate::theme::palette;
use eframe::egui::{Button, Frame, Id, Key, Modal, RichText, Ui};
use rtm_engine::Monitor;
use rtm_model::{Action, Priority, Process, ProcessKey, ProcessState, Snapshot};
use rtm_view::descendants;

/// Windows can't ask a process to exit, so it has one way to end it.
const CAN_ASK: bool = cfg!(unix);

struct Question {
    /// The name that the person clicked on.
    name: String,
    keys: Vec<ProcessKey>,
    action: Action,
}

struct Notice {
    text: String,
    failed: bool,
}

#[derive(Default)]
pub struct Actions {
    question: Option<Question>,
    notice: Option<Notice>,
}

/// The row that an action is for.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub process: &'a Process,
    /// All processes with this name, when the row is an app.
    pub group: bool,
}

impl Target<'_> {
    fn keys(&self, snapshot: &Snapshot) -> Vec<ProcessKey> {
        if self.group {
            let name = &self.process.text.name;
            let members = snapshot.processes.iter();
            let members = members.filter(|process| process.text.name == *name);
            members.map(|process| process.key).collect()
        } else {
            vec![self.process.key]
        }
    }

    pub fn is_protected(&self) -> bool {
        let process = self.process;
        rtm_platform::is_protected(process.key.pid, &process.text.name, process.kernel)
    }
}

impl Actions {
    pub fn is_open(&self) -> bool {
        self.question.is_some()
    }

    /// Asks before ending a process.
    pub fn end(&mut self, snapshot: &Snapshot, target: Target<'_>, action: Action, tree: bool) {
        if target.is_protected() {
            self.notice = Some(Notice {
                text: rtm_model::ActionError::Protected.to_string(),
                failed: true,
            });
            return;
        }
        let keys = if tree {
            descendants(snapshot, target.process.key)
        } else {
            target.keys(snapshot)
        };
        self.question = Some(Question {
            name: target.process.text.name.clone(),
            keys,
            action,
        });
    }

    /// The menu of a row, also used by the bar below the list.
    pub fn menu(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        target: Target<'_>,
        monitor: &Monitor,
    ) {
        ui.add_enabled_ui(!target.is_protected(), |ui| {
            let end = if CAN_ASK { Action::End } else { Action::Kill };
            if ui.button("End").clicked() {
                self.end(snapshot, target, end, false);
            }
            if CAN_ASK && ui.button("End at once").clicked() {
                self.end(snapshot, target, Action::Kill, false);
            }
            if !target.group && ui.button("End with its children").clicked() {
                self.end(snapshot, target, end, true);
            }
            let suspended = target.process.state == ProcessState::Stopped;
            let (name, action) = if suspended {
                ("Resume", Action::Resume)
            } else {
                ("Suspend", Action::Suspend)
            };
            if ui.button(name).clicked() {
                self.run(
                    snapshot,
                    &target.process.text.name,
                    &target.keys(snapshot),
                    action,
                );
                monitor.refresh();
            }
            ui.menu_button("Priority", |ui| {
                for priority in Priority::ALL.into_iter().rev() {
                    let current = !target.group && target.process.priority == Some(priority);
                    if ui.selectable_label(current, priority.label()).clicked() {
                        self.run(
                            snapshot,
                            &target.process.text.name,
                            &target.keys(snapshot),
                            Action::SetPriority(priority),
                        );
                        monitor.refresh();
                    }
                }
            });
        });
    }

    pub fn notice(&mut self, ui: &mut Ui) {
        if let Some(notice) = &self.notice {
            let palette = palette(ui);
            let color = if notice.failed {
                palette.bad
            } else {
                palette.good
            };
            let text = RichText::new(&notice.text).color(color);
            if ui.selectable_label(false, text).clicked() {
                self.notice = None;
            }
        }
    }

    /// Shows the open question, if there is one.
    pub fn confirm(&mut self, ui: &Ui, snapshot: &Snapshot, monitor: &Monitor) {
        let Some(question) = &self.question else {
            return;
        };
        let (count, name) = (question.keys.len(), &question.name);
        let mut answer = None;
        let frame = Frame::window(ui.style()).inner_margin(16);
        let modal = Modal::new(Id::unique("confirm"))
            .frame(frame)
            .show(ui.ctx(), |ui| {
                ui.set_width(380.0);
                if count == 1 {
                    ui.heading(format!("End {name}?"));
                } else {
                    ui.heading(format!("End {name} and all of its {count} processes?"));
                }
                ui.add_space(4.0);
                ui.label(if question.action == Action::End {
                    "It is asked to exit, and may save its work first."
                } else {
                    "It ends at once. Work that is not saved is lost."
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let color = palette(ui).bad;
                    let label = if count == 1 {
                        "End process".to_owned()
                    } else {
                        format!("End {count} processes")
                    };
                    let end = ui.add(Button::new(RichText::new(label).color(color)));
                    // Enter confirms, as in the dialogs of the system.
                    if !ui.memory(|memory| memory.has_focus(end.id)) {
                        end.request_focus();
                    }
                    if end.clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        answer = Some(false);
                    }
                });
            });
        if modal.should_close() || ui.input(|input| input.key_pressed(Key::Escape)) {
            answer = answer.or(Some(false));
        }
        if let Some(confirmed) = answer
            && let Some(question) = self.question.take()
            && confirmed
        {
            self.run(snapshot, &question.name, &question.keys, question.action);
            monitor.refresh();
        }
    }

    fn run(&mut self, snapshot: &Snapshot, name: &str, keys: &[ProcessKey], action: Action) {
        let mut done = 0;
        let mut failure = None;
        for process in keys.iter().filter_map(|&key| snapshot.find(key)) {
            match rtm_platform::act(process.key, &process.text.name, process.kernel, action) {
                Ok(()) => done += 1,
                // Ending a parent often ends its children too, which is fine.
                Err(rtm_model::ActionError::Gone) if done > 0 => {}
                Err(error) => failure = Some(error.to_string()),
            }
        }
        let what = match action {
            Action::End => "Asked to exit",
            Action::Kill => "Ended",
            Action::Suspend => "Suspended",
            Action::Resume => "Resumed",
            Action::SetPriority(priority) => priority.label(),
        };
        self.notice = Some(match failure {
            Some(error) => Notice {
                text: format!("{name}: {error}"),
                failed: true,
            },
            None => Notice {
                text: match action {
                    Action::SetPriority(_) => format!("Priority of {name} is now {what}"),
                    _ if done == 1 => format!("{what}: {name}"),
                    _ => format!("{what}: {name}, {done} processes"),
                },
                failed: false,
            },
        });
    }
}
