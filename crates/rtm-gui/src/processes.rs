//! The process list, and what was running at a past moment.

use crate::{
    actions::{Actions, Target},
    theme::palette,
    timeline::{Pinned, Timeline, when},
};
use eframe::egui::{
    self, Align, CentralPanel, Color32, Key, Label, Modifiers, Panel, Rect, RichText, Sense,
    TextEdit, TextWrapMode, Ui, vec2,
};
use egui_extras::{Column, TableBuilder, TableRow};
use rtm_engine::Monitor;
use rtm_model::{Action, Process, ProcessKey, ProcessState, Snapshot};
use rtm_simd::Needle;
use rtm_view::{Layout, Query, Row, SortKey, format, rows};
use rustc_hash::FxHashSet;

const ROW: f32 = 24.0;
/// Between a column of numbers and a column of text.
const GAP: f32 = 10.0;

/// A process, or the app that it stands for.
#[derive(Clone, Copy, PartialEq)]
struct Selected {
    key: ProcessKey,
    group: bool,
}

pub struct Processes {
    search: String,
    query: Query,
    toggled: FxHashSet<ProcessKey>,
    selected: Option<Selected>,
    /// Scroll to the selected row in the next frame.
    reveal: bool,
    rows: Vec<Row>,
    /// The snapshot that `rows` belongs to. `None` after the query changed.
    rows_of: Option<u64>,
}

impl Default for Processes {
    fn default() -> Self {
        Self {
            search: String::new(),
            query: Query {
                show_kernel: false,
                ..Query::new(Layout::Apps, SortKey::Cpu)
            },
            toggled: FxHashSet::default(),
            selected: None,
            reveal: false,
            rows: Vec::new(),
            rows_of: None,
        }
    }
}

impl Processes {
    /// Shows one process, also when a filter or a closed app hides it now.
    pub fn select(&mut self, key: ProcessKey) {
        self.search.clear();
        self.query.needle = Needle::new("");
        self.query.layout = Layout::List;
        self.query.show_kernel = true;
        self.selected = Some(Selected { key, group: false });
        self.reveal = true;
        self.rows_of = None;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        timeline: &mut Timeline,
        monitor: &Monitor,
        actions: &mut Actions,
    ) {
        if let Some(pinned) = timeline.pinned().cloned() {
            CentralPanel::default().show(ui, |ui| {
                if past(ui, snapshot, &pinned) {
                    timeline.unpin();
                }
            });
            return;
        }
        if !actions.is_open() {
            self.keys(ui, snapshot, actions);
        }
        Panel::bottom("details").resizable(false).show(ui, |ui| {
            ui.add_space(4.0);
            self.details(ui, snapshot, monitor, actions);
            ui.add_space(2.0);
        });
        CentralPanel::default().show(ui, |ui| {
            self.tools(ui);
            // Sorting again is only needed for new data or a new question.
            if self.rows_of != Some(snapshot.number) {
                self.rows = rows(snapshot, &self.query, &self.toggled);
                self.rows_of = Some(snapshot.number);
            }
            ui.add_space(2.0);
            if self.rows.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(format!("No process matches “{}”.", self.search));
                    if ui.button("Clear the search").clicked() {
                        self.search.clear();
                        self.query.needle = Needle::new("");
                        self.rows_of = None;
                    }
                });
                return;
            }
            self.table(ui, snapshot, monitor, actions);
        });
    }

    fn tools(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let search = TextEdit::singleline(&mut self.search)
                .hint_text("Search name, command, user or PID")
                .desired_width(280.0);
            let search = ui.add(search);
            if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::F)) {
                search.request_focus();
            }
            if search.changed() {
                self.query.needle = Needle::new(self.search.trim());
                self.rows_of = None;
            }
            ui.separator();
            let before = (self.query.layout, self.query.show_kernel);
            for (layout, name) in [
                (Layout::Apps, "Apps"),
                (Layout::List, "List"),
                (Layout::Tree, "Tree"),
            ] {
                ui.selectable_value(&mut self.query.layout, layout, name);
            }
            ui.separator();
            ui.checkbox(&mut self.query.show_kernel, "Kernel");
            if before.0 != self.query.layout {
                // "Open" means something else in each layout.
                self.toggled.clear();
            }
            if before != (self.query.layout, self.query.show_kernel) {
                self.rows_of = None;
                self.reveal = true;
            }
        });
    }

    fn keys(&mut self, ui: &Ui, snapshot: &Snapshot, actions: &mut Actions) {
        // While the person types, the keys belong to the text field, and while a
        // menu is open, they belong to the menu.
        let menu = egui::Popup::is_any_open(ui.ctx());
        if menu || ui.memory(|memory| memory.focused().is_some()) {
            return;
        }
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let position = self
            .selected
            .and_then(|selected| self.rows.iter().position(|row| is(snapshot, row, selected)));
        let last = self.rows.len().saturating_sub(1);
        let target = if pressed(Key::ArrowDown) {
            Some(position.map_or(0, |at| (at + 1).min(last)))
        } else if pressed(Key::ArrowUp) {
            Some(position.map_or(0, |at| at.saturating_sub(1)))
        } else if pressed(Key::Home) {
            Some(0)
        } else if pressed(Key::End) {
            Some(last)
        } else {
            None
        };
        if let Some(row) = target.and_then(|target| self.rows.get(target)) {
            self.selected = Some(selection(snapshot, row));
            self.reveal = true;
        }
        if let Some(row) = position.and_then(|at| self.rows.get(at)) {
            let key = snapshot.processes[row.index].key;
            let toggle = (row.open == Some(false) && pressed(Key::ArrowRight))
                || (row.open == Some(true) && pressed(Key::ArrowLeft));
            if toggle {
                self.toggle(key);
            } else if pressed(Key::Delete)
                && let Some(target) = self.target(snapshot)
            {
                let end = if cfg!(unix) {
                    Action::End
                } else {
                    Action::Kill
                };
                actions.end(snapshot, target, end, false);
            }
        }
        if pressed(Key::Escape) {
            self.selected = None;
        }
    }

    fn toggle(&mut self, key: ProcessKey) {
        if !self.toggled.remove(&key) {
            self.toggled.insert(key);
        }
        self.rows_of = None;
    }

    fn target<'a>(&self, snapshot: &'a Snapshot) -> Option<Target<'a>> {
        let selected = self.selected?;
        Some(Target {
            process: snapshot.find(selected.key)?,
            group: selected.group,
        })
    }

    fn details(&self, ui: &mut Ui, snapshot: &Snapshot, monitor: &Monitor, actions: &mut Actions) {
        let Some(target) = self.target(snapshot) else {
            ui.horizontal(|ui| {
                let threads: u32 = snapshot.processes.iter().map(|one| one.threads).sum();
                ui.weak(format!(
                    "{} processes, {threads} threads",
                    snapshot.processes.len()
                ));
                actions.notice(ui);
            });
            return;
        };
        let process = target.process;
        ui.horizontal(|ui| {
            ui.label(RichText::new(&process.text.name).size(17.0));
            if !target.group {
                let mut facts = vec![format!("PID {}", process.key.pid)];
                let parent = snapshot
                    .processes
                    .iter()
                    .find(|other| other.key.pid == process.parent);
                if let Some(parent) = parent.filter(|parent| parent.key.start <= process.key.start)
                {
                    facts.push(format!("started by {}", parent.text.name));
                }
                facts.push(process.state.label().to_lowercase());
                if let Some(priority) = process.priority {
                    facts.push(format!("{} priority", priority.label().to_lowercase()));
                }
                ui.weak(facts.join(", "));
            }
            actions.notice(ui);
        });
        let command = if process.text.command.is_empty() {
            "The system does not show the command of this process."
        } else {
            &process.text.command
        };
        let command = RichText::new(command).monospace().size(12.0).weak();
        ui.add(Label::new(command).truncate().selectable(true));
        ui.horizontal(|ui| {
            actions.menu(ui, snapshot, target, monitor);
            if target.is_protected() {
                ui.weak("Protected, because the system or this app needs it.");
            }
        });
    }

    fn table(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        monitor: &Monitor,
        actions: &mut Actions,
    ) {
        let reveal = std::mem::take(&mut self.reveal)
            .then_some(self.selected)
            .flatten()
            .and_then(|selected| self.rows.iter().position(|row| is(snapshot, row, selected)));
        let mut table = TableBuilder::new(ui)
            .id_salt("processes")
            .striped(false)
            .sense(Sense::click())
            .cell_layout(egui::Layout::left_to_right(Align::Center))
            .column(
                Column::initial(240.0)
                    .at_least(120.0)
                    .clip(true)
                    .resizable(true),
            )
            .column(Column::exact(68.0))
            .column(Column::exact(76.0))
            .column(Column::exact(84.0))
            .column(Column::exact(92.0))
            .column(Column::exact(92.0))
            .column(Column::exact(68.0))
            .column(
                Column::initial(90.0)
                    .at_least(50.0)
                    .clip(true)
                    .resizable(true),
            )
            .column(Column::remainder().at_least(80.0).clip(true));
        if let Some(row) = reveal {
            table = table.scroll_to_row(row, None);
        }
        let mut toggle = None;
        table
            .header(ROW, |mut header| {
                for (name, key, right) in [
                    ("Name", Some(SortKey::Name), false),
                    ("PID", Some(SortKey::Pid), true),
                    ("CPU", Some(SortKey::Cpu), true),
                    ("Memory", Some(SortKey::Memory), true),
                    ("Read", Some(SortKey::Io), true),
                    ("Write", Some(SortKey::Io), true),
                    ("Threads", Some(SortKey::Threads), true),
                    ("User", Some(SortKey::User), false),
                    ("Command", None, false),
                ] {
                    self.heading(&mut header, name, key, right);
                }
            })
            .body(|body| {
                body.rows(ROW, self.rows.len(), |mut ui| {
                    let row = self.rows[ui.index()];
                    let process = &snapshot.processes[row.index];
                    let this = selection(snapshot, &row);
                    ui.set_selected(self.selected == Some(this));
                    if cells(&mut ui, process, &row) {
                        toggle = Some(process.key);
                    }
                    let response = ui.response();
                    if response.clicked() || response.secondary_clicked() {
                        self.selected = Some(this);
                    }
                    if response.double_clicked() && row.open.is_some() {
                        toggle = Some(process.key);
                    }
                    // The rows can move while the menu is open, so it acts on what
                    // was selected when it opened, and not on this row.
                    response.context_menu(|ui| match self.target(snapshot) {
                        Some(target) => {
                            ui.weak(&target.process.text.name);
                            actions.menu(ui, snapshot, target, monitor);
                        }
                        None => {
                            ui.weak("This process has exited");
                        }
                    });
                });
            });
        if let Some(key) = toggle {
            self.toggle(key);
        }
    }

    fn heading(
        &mut self,
        header: &mut TableRow<'_, '_>,
        name: &str,
        key: Option<SortKey>,
        right: bool,
    ) {
        header.col(|ui| {
            if key == Some(SortKey::User) {
                ui.add_space(GAP);
            }
            let active = key == Some(self.query.sort);
            let mut text = RichText::new(name).small();
            if !active {
                text = text.weak();
            }
            let layout = if right {
                egui::Layout::right_to_left(Align::Center)
            } else {
                egui::Layout::left_to_right(Align::Center)
            };
            ui.with_layout(layout, |ui| {
                let label = ui.add(Label::new(text).sense(Sense::click()));
                if active {
                    arrow(ui, label.rect, right, self.query.descending);
                }
                if let Some(key) = key
                    && label.on_hover_text("Click to sort").clicked()
                {
                    self.query.descending = if active {
                        !self.query.descending
                    } else {
                        key.starts_descending()
                    };
                    self.query.sort = key;
                    self.rows_of = None;
                }
            });
        });
    }
}

/// A small triangle beside the heading that the list is sorted by.
fn arrow(ui: &Ui, label: Rect, before: bool, down: bool) {
    let x = if before {
        label.left() - 8.0
    } else {
        label.right() + 8.0
    };
    triangle(
        ui,
        egui::pos2(x, label.center().y),
        if down { 1.0 } else { -1.0 },
        false,
    );
}

/// `direction` is 1 for down or right, and -1 for up or left.
fn triangle(ui: &Ui, center: egui::Pos2, direction: f32, sideways: bool) {
    let points = [(-3.5, -2.0), (3.5, -2.0), (0.0, 2.5)].map(|(across, along)| {
        let along = along * direction;
        center
            + if sideways {
                vec2(along, across)
            } else {
                vec2(across, along)
            }
    });
    ui.painter().add(egui::Shape::convex_polygon(
        points.to_vec(),
        ui.visuals().text_color(),
        egui::Stroke::NONE,
    ));
}

fn selection(snapshot: &Snapshot, row: &Row) -> Selected {
    Selected {
        key: snapshot.processes[row.index].key,
        group: row.group,
    }
}

fn is(snapshot: &Snapshot, row: &Row, selected: Selected) -> bool {
    selection(snapshot, row) == selected
}

/// Fills one row. Returns whether the person clicked on its triangle.
fn cells(ui: &mut TableRow<'_, '_>, process: &Process, row: &Row) -> bool {
    let mut toggled = false;
    ui.col(|ui| {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        ui.add_space(f32::from(row.depth.min(12)) * 16.0);
        let (rect, response) = ui.allocate_exact_size(vec2(14.0, ROW), Sense::click());
        if let Some(open) = row.open {
            triangle(ui, rect.center(), 1.0, !open);
            toggled = response.clicked();
        }
        ui.label(&process.text.name);
        if row.count > 1 {
            ui.weak(row.count.to_string());
        }
        if process.state == ProcessState::Stopped && !row.group {
            ui.colored_label(palette(ui).cpu, "suspended");
        }
    });
    number(ui, |ui| {
        if !row.group {
            ui.weak(process.key.pid.to_string());
        }
    });
    let totals = row.totals;
    heat(
        ui,
        totals.cpu.map(|cpu| (cpu / 50.0, format::percent(cpu))),
        |ui| palette(ui).cpu,
    );
    // One tenth of the shade for each GiB.
    let memory = totals.memory.map(|memory| {
        let share = memory as f32 / (10u64 << 30) as f32;
        (share, format::bytes(memory))
    });
    heat(ui, memory, |ui| palette(ui).memory);
    for rate in [totals.io.map(|io| io.0), totals.io.map(|io| io.1)] {
        // A shade for each power of ten from 100 KiB/s up, because rates differ
        // that much.
        let rate = rate.map(|rate| {
            let share = (rate as f32 / 1e5).max(1.0).log10() / 4.0;
            (share, format::rate(rate))
        });
        heat(ui, rate, |ui| palette(ui).disk);
    }
    number(ui, |ui| {
        ui.label(totals.threads.to_string());
    });
    ui.col(|ui| {
        ui.add_space(GAP);
        ui.add(Label::new(&process.text.user).truncate());
    });
    ui.col(|ui| {
        let command = if row.group { "" } else { &process.text.command };
        // Only the start is visible, and laying out a long text takes time.
        let end = command
            .char_indices()
            .nth(300)
            .map_or(command.len(), |(at, _)| at);
        ui.add(Label::new(RichText::new(&command[..end]).weak()).truncate());
    });
    toggled
}

fn number(ui: &mut TableRow<'_, '_>, add: impl FnOnce(&mut Ui)) {
    ui.col(|ui| {
        ui.with_layout(egui::Layout::right_to_left(Align::Center), add);
    });
}

/// A number on a background that gets stronger with `share`, from 0 to 1.
fn heat(
    ui: &mut TableRow<'_, '_>,
    value: Option<(f32, String)>,
    color: impl FnOnce(&Ui) -> Color32,
) {
    number(ui, |ui| match value {
        Some((share, text)) => {
            if share > 0.004 {
                let strength = 0.08 + share.clamp(0.0, 1.0) * 0.42;
                let rect = ui.max_rect().expand2(vec2(3.0, -1.0));
                let fill = color(ui).gamma_multiply(strength);
                ui.painter().rect_filled(rect, 3.0, fill);
                ui.label(text);
            } else {
                ui.weak(text);
            }
        }
        None => {
            ui.weak("–")
                .on_hover_text("The system does not show this without more rights");
        }
    });
}

/// What was running at a past moment. Returns whether to go back to now.
fn past(ui: &mut Ui, snapshot: &Snapshot, pinned: &Pinned) -> bool {
    let mut back = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    ui.horizontal(|ui| {
        ui.heading(when(pinned.moment.at));
        ui.colored_label(
            palette(ui).cpu,
            format!("CPU {}", format::percent(pinned.cpu)),
        );
        ui.colored_label(
            palette(ui).memory,
            format!("Memory {}", format::percent(pinned.memory)),
        );
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            back |= ui.button("Back to now").clicked();
        });
    });
    ui.weak("The busiest and the largest processes at that moment");
    ui.add_space(4.0);
    TableBuilder::new(ui)
        .id_salt("past")
        .cell_layout(egui::Layout::left_to_right(Align::Center))
        .column(Column::initial(260.0).clip(true))
        .column(Column::exact(68.0))
        .column(Column::exact(76.0))
        .column(Column::exact(84.0))
        .column(Column::exact(110.0))
        .column(Column::remainder().clip(true))
        .header(ROW, |mut header| {
            for name in ["Name", "PID", "CPU", "Memory", "Now", "Command"] {
                let right = matches!(name, "PID" | "CPU" | "Memory");
                let text = RichText::new(name).small().weak();
                if right {
                    number(&mut header, |ui| {
                        ui.label(text);
                    });
                } else {
                    header.col(|ui| {
                        if name == "Now" {
                            ui.add_space(GAP);
                        }
                        ui.label(text);
                    });
                }
            }
        })
        .body(|body| {
            let top = &pinned.moment.top;
            body.rows(ROW, top.len(), |mut ui| {
                let usage = &top[ui.index()];
                ui.col(|ui| {
                    ui.add(Label::new(&usage.text.name).truncate());
                });
                number(&mut ui, |ui| {
                    ui.weak(usage.key.pid.to_string());
                });
                let cpu = (usage.cpu / 50.0, format::percent(usage.cpu));
                heat(&mut ui, Some(cpu), |ui| palette(ui).cpu);
                let share = usage.memory as f32 / (10u64 << 30) as f32;
                let memory = (share, format::bytes(usage.memory));
                heat(&mut ui, Some(memory), |ui| palette(ui).memory);
                ui.col(|ui| {
                    ui.add_space(GAP);
                    let running = snapshot.find(usage.key).is_some();
                    ui.weak(if running { "Still running" } else { "Exited" });
                });
                ui.col(|ui| {
                    ui.add(Label::new(RichText::new(&usage.text.command).weak()).truncate());
                });
            });
        });
    back
}
