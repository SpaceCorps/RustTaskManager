//! Ends, suspends and reprioritizes processes, after a question where the
//! action can lose data.

use crate::{
    theme::palette,
    widgets::{dialog_width, narrow},
};
use egui::{Align2, Area, Button, Frame, Id, Key, Modal, Order, RichText, Sense, Ui, vec2};
use rtm_model::{Action, Priority, Process, ProcessKey, ProcessState, Snapshot};
use rtm_source::{Control, Member, Os, Source, Tally};
use rtm_view::descendants;
use std::time::Duration;

/// Why the commands are grey when the computer can only be looked at.
pub const READ_ONLY: &str = "This view of the computer is read only";
/// How long a result stays on the screen.
const NOTICE: Duration = Duration::from_secs(6);

struct Question {
    /// The name that the person clicked on.
    name: String,
    keys: Vec<ProcessKey>,
    action: Action,
}

struct Notice {
    text: String,
    failed: bool,
    /// When it was first shown, by the clock of `egui`. The clock of `std`
    /// panics in a web page.
    since: Option<f64>,
}

impl Notice {
    fn new(text: String, failed: bool) -> Self {
        Self {
            text,
            failed,
            since: None,
        }
    }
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

    pub fn is_protected(&self, control: &dyn Control) -> bool {
        let process = self.process;
        control.is_protected(process.key.pid, &process.text.name, process.kernel)
    }
}

impl Actions {
    /// Windows can't ask a process to exit, so it has one way to end it.
    pub fn usual_end(os: Os) -> Action {
        if os == Os::Windows {
            Action::Kill
        } else {
            Action::End
        }
    }

    pub fn is_open(&self) -> bool {
        self.question.is_some()
    }

    /// Asks before ending a process.
    pub fn end(
        &mut self,
        snapshot: &Snapshot,
        source: &dyn Source,
        target: Target<'_>,
        action: Action,
        tree: bool,
    ) {
        let Some(control) = source.control() else {
            return;
        };
        if target.is_protected(control) {
            self.notice = Some(Notice::new(
                rtm_model::ActionError::Protected.to_string(),
                true,
            ));
            return;
        }
        let keys = if tree {
            descendants(snapshot, target.process.key)
        } else {
            target.keys(snapshot)
        };
        self.question = Some(Question {
            name: target.process.text.title().to_owned(),
            keys,
            action,
        });
    }

    /// The menu of a row, also used by the commands of the page.
    pub fn menu(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        target: Target<'_>,
        source: &dyn Source,
    ) {
        let enabled = source
            .control()
            .is_some_and(|control| !target.is_protected(control));
        let usual = Self::usual_end(source.os());
        let menu = ui.add_enabled_ui(enabled, |ui| {
            if ui.button("End task").clicked() {
                self.end(snapshot, source, target, usual, false);
            }
            if source.os() != Os::Windows && ui.button("End task at once").clicked() {
                self.end(snapshot, source, target, Action::Kill, false);
            }
            if !target.group && ui.button("End process tree").clicked() {
                self.end(snapshot, source, target, usual, true);
            }
            if source.control().is_some_and(|control| control.only_ends()) {
                return;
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
                    source,
                    target.process.text.title(),
                    &target.keys(snapshot),
                    action,
                );
                source.refresh();
            }
            ui.menu_button("Priority", |ui| {
                for priority in Priority::ALL.into_iter().rev() {
                    let current = !target.group && target.process.priority == Some(priority);
                    if ui.selectable_label(current, priority.label()).clicked() {
                        self.run(
                            snapshot,
                            source,
                            target.process.text.title(),
                            &target.keys(snapshot),
                            Action::SetPriority(priority),
                        );
                        source.refresh();
                    }
                }
            });
        });
        if source.control().is_none() {
            menu.response.on_hover_text(READ_ONLY);
        }
    }

    /// Shows the result of the last action at the bottom for a moment.
    pub fn notice(&mut self, ui: &Ui) {
        let Some(notice) = &mut self.notice else {
            return;
        };
        let now = ui.input(|input| input.time);
        let age = Duration::from_secs_f64((now - *notice.since.get_or_insert(now)).max(0.0));
        if age >= NOTICE {
            self.notice = None;
            return;
        }
        ui.ctx().request_repaint_after(NOTICE - age);
        let colors = palette(ui);
        let color = if notice.failed {
            colors.bad
        } else {
            colors.good
        };
        let area = Area::new(Id::unique("notice"))
            .order(Order::Foreground)
            .sense(Sense::click())
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -20.0))
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).inner_margin(12).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                        if narrow(ui) {
                            // A long answer wraps, beside the dot and not under it.
                            ui.vertical(|ui| {
                                ui.set_max_width(dialog_width(ui, 360.0));
                                ui.add(egui::Label::new(&notice.text).wrap());
                            });
                        } else {
                            ui.label(&notice.text);
                        }
                    });
                });
            });
        if area.response.clicked() {
            self.notice = None;
        }
    }

    /// Shows the open question, if there is one.
    pub fn confirm(&mut self, ui: &Ui, snapshot: &Snapshot, source: &dyn Source) {
        let Some(question) = &self.question else {
            return;
        };
        let (count, name) = (question.keys.len(), &question.name);
        let mut answer = None;
        let frame = Frame::window(ui.style()).inner_margin(16);
        let modal = Modal::new(Id::unique("confirm"))
            .frame(frame)
            .show(ui.ctx(), |ui| {
                ui.set_width(dialog_width(ui, 380.0));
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
            self.run(
                snapshot,
                source,
                &question.name,
                &question.keys,
                question.action,
            );
            source.refresh();
        }
    }

    fn run(
        &mut self,
        snapshot: &Snapshot,
        source: &dyn Source,
        name: &str,
        keys: &[ProcessKey],
        action: Action,
    ) {
        let Some(control) = source.control() else {
            return;
        };
        let members: Vec<Member<'_>> = keys
            .iter()
            .filter_map(|&key| snapshot.find(key))
            .map(|process| Member {
                key: process.key,
                name: &process.text.name,
                kernel: process.kernel,
            })
            .collect();
        if let Some(tally) = control.act_all(name, &members, action) {
            self.done(name, action, tally);
        }
    }

    /// Takes over the answers that came after the action.
    pub fn answers(&mut self, source: &dyn Source) {
        let Some(control) = source.control() else {
            return;
        };
        while let Some(report) = control.report() {
            self.done(&report.name, report.action, report.tally);
        }
    }

    fn done(&mut self, name: &str, action: Action, tally: Tally) {
        let Tally { done, failure } = tally;
        let what = match action {
            Action::End => "Asked to exit",
            Action::Kill => "Ended",
            Action::Suspend => "Suspended",
            Action::Resume => "Resumed",
            Action::SetPriority(priority) => priority.label(),
        };
        self.notice = Some(match failure {
            Some(error) => Notice::new(format!("{name}: {error}"), true),
            None => Notice::new(
                match action {
                    Action::SetPriority(_) => format!("Priority of {name} is now {what}"),
                    _ if done == 1 => format!("{what}: {name}"),
                    _ => format!("{what}: {name}, {done} processes"),
                },
                false,
            ),
        });
    }
}
