//! The lists of processes: by app, by user, and with every detail.

use crate::{
    actions::{Actions, Target},
    glyph::{chevron, program},
    icons::Icons,
    theme::palette,
    widgets::{
        Heading, PAD, adjustable, cell, heading, narrow, needed, number, sideways, underline,
    },
};
use egui::{
    self, Align, Image, Key, Label, Modifiers, RichText, Sense, TextWrapMode, Ui, Vec2, vec2,
};
use egui_extras::{Column, TableBuilder, TableRow};
use rtm_model::{Memory, Process, ProcessKey, ProcessState, Snapshot, total};
use rtm_simd::Needle;
use rtm_source::Source;
use rtm_view::{Layout, Query, Row, SortKey, format, rows};
use rustc_hash::FxHashSet;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Processes,
    Users,
    Details,
}

/// A process, or the app or user that it stands for.
#[derive(Clone, Copy, PartialEq)]
struct Selected {
    key: ProcessKey,
    group: bool,
}

/// What a list needs from the rest of the app.
pub struct Context<'a> {
    pub snapshot: &'a Snapshot,
    pub source: &'a dyn Source,
    pub actions: &'a mut Actions,
    pub icons: &'a mut dyn Icons,
}

pub struct List {
    kind: Kind,
    query: Query,
    search: String,
    toggled: FxHashSet<ProcessKey>,
    selected: Option<Selected>,
    /// Scroll to the selected row in the next frame.
    reveal: bool,
    rows: Vec<Row>,
    /// The snapshot that `rows` belongs to. `None` after the query changed.
    rows_of: Option<u64>,
    /// A process that the person wants to see among all details.
    wanted: Option<ProcessKey>,
}

struct Shown {
    name: &'static str,
    key: Option<SortKey>,
    right: bool,
    column: Column,
    resizable: bool,
}

fn shown(name: &'static str, key: Option<SortKey>, right: bool, column: Column) -> Shown {
    Shown {
        name,
        key,
        right,
        column,
        resizable: true,
    }
}

impl List {
    pub fn new(kind: Kind) -> Self {
        let layout = match kind {
            Kind::Processes => Layout::Apps,
            Kind::Users => Layout::Users,
            Kind::Details => Layout::List,
        };
        Self {
            kind,
            query: Query {
                show_kernel: kind == Kind::Details,
                ..Query::new(layout, SortKey::Cpu)
            },
            search: String::new(),
            toggled: FxHashSet::default(),
            selected: None,
            reveal: false,
            rows: Vec::new(),
            rows_of: None,
            wanted: None,
        }
    }

    pub fn select(&mut self, key: ProcessKey) {
        self.selected = Some(Selected { key, group: false });
        self.reveal = true;
    }

    /// The process that the person asked to see on the page with all details.
    pub fn take_wanted(&mut self) -> Option<ProcessKey> {
        self.wanted.take()
    }

    pub fn target<'a>(&self, snapshot: &'a Snapshot) -> Option<Target<'a>> {
        let selected = self.selected?;
        // Ending everything of a user would end the whole session.
        if self.kind == Kind::Users && selected.group {
            return None;
        }
        Some(Target {
            process: snapshot.find(selected.key)?,
            group: selected.group,
        })
    }

    pub fn view_menu(&mut self, ui: &mut Ui) {
        let before = (self.query.layout, self.query.show_kernel);
        if self.kind == Kind::Processes {
            for (layout, name) in [
                (Layout::Apps, "Group by app"),
                (Layout::Tree, "Show what started what"),
            ] {
                ui.radio_value(&mut self.query.layout, layout, name);
            }
            ui.separator();
        }
        ui.checkbox(&mut self.query.show_kernel, "Show parts of the kernel");
        if before.0 != self.query.layout {
            // "Open" means something else in each layout.
            self.toggled.clear();
        }
        if before != (self.query.layout, self.query.show_kernel) {
            self.rows_of = None;
            self.reveal = true;
        }
    }

    pub fn show(&mut self, ui: &mut Ui, search: &str, mut context: Context<'_>) {
        if self.search != search {
            search.clone_into(&mut self.search);
            self.query.needle = Needle::new(search);
            self.rows_of = None;
        }
        // Sorting again is only needed for new data or a new question.
        if self.rows_of != Some(context.snapshot.number) {
            self.rows = rows(context.snapshot, &self.query, &self.toggled);
            self.rows_of = Some(context.snapshot.number);
        }
        self.keys(ui, &mut context);
        if self.rows.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(format!("No process matches “{search}”."));
            });
            return;
        }
        self.table(ui, &mut context);
    }

    fn keys(&mut self, ui: &Ui, context: &mut Context<'_>) {
        // While the person types, the keys belong to the text field, and while a
        // menu or a question is open, they belong to that.
        if context.actions.is_open()
            || egui::Popup::is_any_open(ui.ctx())
            || ui
                .ctx()
                .memory(|memory| memory.focused().is_some() || memory.top_modal_layer().is_some())
        {
            return;
        }
        let snapshot = context.snapshot;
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
                let action = Actions::usual_end(context.source.os());
                context
                    .actions
                    .end(snapshot, context.source, target, action, false);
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

    fn columns(&self, narrow: bool) -> Vec<Shown> {
        let name = match self.kind {
            Kind::Processes => "Name",
            Kind::Users => "User",
            Kind::Details => "Name",
        };
        let wide = |name, key, width| shown(name, Some(key), false, adjustable(width, 80.0));
        // The smallest width still shows that there is a column to pull open.
        let fixed = |width| adjustable(width, 40.0);
        // It takes what the other columns leave.
        let command = Shown {
            resizable: false,
            ..shown(
                "Command line",
                None,
                false,
                Column::remainder().at_least(80.0).clip(true),
            )
        };
        // The first keys sort a list of users by their names.
        let name_key = if self.kind == Kind::Users {
            SortKey::User
        } else {
            SortKey::Name
        };
        if self.kind == Kind::Details {
            vec![
                wide(name, name_key, if narrow { 140.0 } else { 200.0 }),
                shown("PID", Some(SortKey::Pid), true, fixed(56.0)),
                shown("Status", None, false, fixed(92.0)),
                wide("User name", SortKey::User, 96.0),
                shown("CPU", Some(SortKey::Cpu), true, fixed(52.0)),
                shown("Memory", Some(SortKey::Memory), true, fixed(74.0)),
                shown("Read", Some(SortKey::Io), true, fixed(76.0)),
                shown("Write", Some(SortKey::Io), true, fixed(76.0)),
                shown("Threads", Some(SortKey::Threads), true, fixed(54.0)),
                command,
            ]
        } else {
            vec![
                wide(name, name_key, if narrow { 140.0 } else { 330.0 }),
                shown(
                    "Status",
                    None,
                    false,
                    fixed(if narrow { 72.0 } else { 110.0 }),
                ),
                shown(
                    "CPU",
                    Some(SortKey::Cpu),
                    true,
                    fixed(if narrow { 52.0 } else { 92.0 }),
                ),
                shown(
                    "Memory",
                    Some(SortKey::Memory),
                    true,
                    fixed(if narrow { 80.0 } else { 100.0 }),
                ),
                shown(
                    "Disk",
                    Some(SortKey::Io),
                    true,
                    fixed(if narrow { 90.0 } else { 104.0 }),
                ),
                command,
            ]
        }
    }

    fn table(&mut self, ui: &mut Ui, context: &mut Context<'_>) {
        let snapshot = context.snapshot;
        let reveal = std::mem::take(&mut self.reveal)
            .then_some(self.selected)
            .flatten()
            .and_then(|selected| self.rows.iter().position(|row| is(snapshot, row, selected)));
        let details = self.kind == Kind::Details;
        let height = if details { 34.0 } else { 56.0 };
        let row_height = palette(ui).row;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let narrow = narrow(ui);
        let columns = self.columns(narrow);
        // The narrow columns keep their own widths. The width of a table is
        // that of its columns and the space on both sides of each.
        let (id, width) = match (self.kind, narrow) {
            (Kind::Processes, false) => ("processes", 924.0),
            (Kind::Users, false) => ("users", 924.0),
            (Kind::Details, false) => ("details", 1036.0),
            (Kind::Processes, true) => ("processes-narrow", 626.0),
            (Kind::Users, true) => ("users-narrow", 626.0),
            (Kind::Details, true) => ("details-narrow", 976.0),
        };
        let mut toggle = None;
        sideways(ui, id, width, |ui| {
            underline(ui, ui.cursor().top() + height);
            let mut table = TableBuilder::new(ui)
                .id_salt(id)
                .striped(false)
                .sense(Sense::click())
                .cell_margin(vec2(PAD, 0.0))
                .auto_shrink(false)
                .cell_layout(egui::Layout::left_to_right(Align::Center));
            for column in &columns {
                table = table.column(column.column);
            }
            if let Some(row) = reveal {
                table = table.scroll_to_row(row, None);
            }
            let mut widths = 0.0;
            table
                .header(height, |mut header| {
                    for column in &columns {
                        let sorted = column.key == Some(self.query.sort) && column.name != "Write";
                        let clicked = heading(
                            &mut header,
                            &Heading {
                                name: column.name,
                                total: (!details).then(|| sum(column.name, snapshot)).flatten(),
                                right: column.right,
                                sorted: sorted.then_some(self.query.descending),
                                sortable: column.key.is_some(),
                                resizable: column.resizable,
                            },
                        );
                        if let Some(key) = column.key.filter(|_| clicked) {
                            self.query.descending = if key == self.query.sort {
                                !self.query.descending
                            } else {
                                key.starts_descending()
                            };
                            self.query.sort = key;
                            self.rows_of = None;
                        }
                    }
                })
                .body(|body| {
                    widths = needed(body.widths(), 80.0);
                    body.rows(row_height, self.rows.len(), |mut ui| {
                        let row = self.rows[ui.index()];
                        let process = &snapshot.processes[row.index];
                        let this = selection(snapshot, &row);
                        ui.set_selected(self.selected == Some(this));
                        let title = match self.kind {
                            Kind::Details => &process.text.name,
                            Kind::Users if row.group && process.text.user.is_empty() => {
                                "The system or another user"
                            }
                            Kind::Users if row.group => &process.text.user,
                            _ => process.text.title(),
                        };
                        let clicked = name(&mut ui, process, &row, title, &mut *context.icons);
                        if details {
                            detail_cells(&mut ui, process);
                        } else {
                            heat_cells(&mut ui, process, &row, snapshot.memory);
                        }
                        command(&mut ui, process, &row);
                        if clicked {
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
                        response.context_menu(|ui| {
                            self.menu(ui, snapshot, context.source, context.actions);
                        });
                    });
                });
            widths
        });
        if let Some(key) = toggle {
            self.toggle(key);
        }
    }

    /// The commands for the selected process.
    pub fn menu(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        source: &dyn Source,
        actions: &mut Actions,
    ) {
        let Some(target) = self.target(snapshot) else {
            ui.weak(match self.selected {
                Some(selected) if snapshot.find(selected.key).is_none() => {
                    "This process has exited"
                }
                Some(_) => "Open the user to see the processes",
                None => "Select a process first",
            });
            return;
        };
        actions.menu(ui, snapshot, target, source);
        ui.separator();
        if self.kind != Kind::Details && ui.button("Go to details").clicked() {
            self.wanted = Some(target.process.key);
        }
        let command = &target.process.text.command;
        if !command.is_empty() && ui.button("Copy command line").clicked() {
            ui.ctx().copy_text(command.clone());
        }
    }
}

/// How much of the whole computer is in use, for the top of a column.
fn sum(name: &str, snapshot: &Snapshot) -> Option<String> {
    let whole = |value: f32| format!("{value:.0}%");
    match name {
        "CPU" => Some(whole(snapshot.cpu)),
        "Memory" => Some(whole(snapshot.memory_percent())),
        "Disk" => {
            // The busiest disk is the one that slows things down.
            let active = snapshot.disks.iter().filter_map(|disk| disk.active);
            Some(active.reduce(f32::max).map_or_else(
                || {
                    let (read, write) = total(&snapshot.disks);
                    format::rate(read + write)
                },
                whole,
            ))
        }
        _ => None,
    }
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

/// The first cell. Returns whether the person clicked on its arrow.
fn name(
    ui: &mut TableRow<'_, '_>,
    process: &Process,
    row: &Row,
    title: &str,
    icons: &mut dyn Icons,
) -> bool {
    let mut toggled = false;
    cell(ui, true, |ui| {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        ui.add_space(f32::from(row.depth.min(12)) * 18.0);
        let (rect, response) =
            ui.allocate_exact_size(vec2(20.0, ui.max_rect().height()), Sense::click());
        if let Some(open) = row.open {
            let direction = if open { Vec2::DOWN } else { Vec2::RIGHT };
            let color = ui.visuals().text_color();
            let center = rect.center() - vec2(3.0, 0.0);
            chevron(ui.painter(), center, direction, color);
            toggled = response.clicked();
        }
        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        // A user is not a program, so the row shows no icon of one.
        if row.group && title == process.text.user {
            let color = ui.visuals().text_color();
            crate::glyph::Glyph::Users.draw(ui.painter(), rect, 18.0, color);
        } else if let Some(texture) = icons.get(&process.text.path) {
            Image::from_texture(texture).paint_at(ui, rect);
        } else {
            let colors = palette(ui);
            let line = ui.visuals().weak_text_color();
            program(ui.painter(), rect.shrink(1.0), line, colors.heat(0.5));
        }
        ui.add_space(8.0);
        if row.count > 1 {
            ui.label(format!("{title} ({})", row.count));
        } else {
            ui.label(title);
        }
    });
    toggled
}

fn heat_cells(ui: &mut TableRow<'_, '_>, process: &Process, row: &Row, whole: Memory) {
    cell(ui, true, |ui| {
        // Being idle or running is normal, and not worth a word here.
        if !row.group && matches!(process.state, ProcessState::Stopped | ProcessState::Zombie) {
            ui.weak(process.state.label());
        }
    });
    let totals = row.totals;
    // Small shares matter too, so the shade grows fast at first.
    let shade = |share: f32| share.clamp(0.0, 1.0).sqrt();
    let cpu = totals.cpu.map(format::percent);
    number(
        ui,
        cpu.as_deref(),
        Some(shade(totals.cpu.unwrap_or(0.0) / 60.0)),
    );
    let memory = totals.memory.map(format::bytes);
    let share = totals.memory.unwrap_or(0) as f32 / whole.total.max(1) as f32;
    number(ui, memory.as_deref(), Some(shade(share * 3.0)));
    let disk = totals.io.map(|(read, write)| read + write);
    // A shade for each power of ten from 100 KB/s up, because rates differ that
    // much.
    let share = (disk.unwrap_or(0) as f32 / 1e5).max(1.0).log10() / 4.0;
    number(ui, disk.map(format::rate).as_deref(), Some(share));
}

fn detail_cells(ui: &mut TableRow<'_, '_>, process: &Process) {
    number(ui, Some(&process.key.pid.to_string()), None);
    cell(ui, true, |ui| {
        ui.label(process.state.label());
    });
    cell(ui, true, |ui| {
        ui.add(Label::new(&process.text.user).truncate());
    });
    number(ui, process.cpu.map(format::percent).as_deref(), None);
    number(ui, process.memory.map(format::bytes).as_deref(), None);
    let (read, write) = process.io.unzip();
    number(ui, read.map(format::rate).as_deref(), None);
    number(ui, write.map(format::rate).as_deref(), None);
    number(ui, Some(&process.threads.to_string()), None);
}

fn command(ui: &mut TableRow<'_, '_>, process: &Process, row: &Row) {
    ui.col(|ui| {
        let command = if row.group { "" } else { &process.text.command };
        // Only the start is visible, and laying out a long text takes time.
        let end = command
            .char_indices()
            .nth(300)
            .map_or(command.len(), |(at, _)| at);
        ui.add(Label::new(RichText::new(&command[..end]).weak()).truncate());
    });
}
