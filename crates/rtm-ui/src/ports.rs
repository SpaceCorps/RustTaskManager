//! Open ports and connections, and the processes that own them.

use crate::{
    theme::palette,
    widgets::{
        Heading, PAD, adjustable, cell, heading, narrow, needed, number, sideways, underline,
    },
};
use egui::{Align, Label, Layout, Ui, Vec2, vec2};
use egui_extras::{Column, TableBuilder};
use rtm_model::{Connection, Pid, Process, ProcessKey, Snapshot};
use rtm_simd::Needle;
use rtm_source::Source;
use rustc_hash::FxHashMap;

pub struct Ports {
    listening: bool,
}

impl Default for Ports {
    fn default() -> Self {
        Self { listening: true }
    }
}

impl Ports {
    /// Returns the process that the person wants to see.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        search: &str,
        snapshot: &Snapshot,
        source: &dyn Source,
    ) -> Option<ProcessKey> {
        let mut wanted = None;
        let sockets = source.sockets();
        if let Some(error) = &sockets.error {
            ui.colored_label(palette(ui).bad, format!("Can't list ports: {error}"));
        }
        let Some(list) = &sockets.list else {
            if sockets.error.is_none() {
                ui.weak("Reading ports…");
            }
            return None;
        };
        let names: FxHashMap<Pid, &Process> = snapshot
            .processes
            .iter()
            .map(|process| (process.key.pid, process))
            .collect();
        let owner = |connection: &Connection| {
            let pid = connection.pid?;
            names.get(&pid).copied()
        };
        let needle = Needle::new(search);
        let mut shown: Vec<&Connection> = list
            .iter()
            .filter(|connection| {
                // A UDP socket has no state. Without a peer, anyone can send
                // to it, which is what "open" means here.
                let open = connection.state == "Listening"
                    || (connection.state.is_empty() && connection.remote.is_none());
                (open || !self.listening)
                    && (needle.is_empty()
                        || needle.is_in(&connection.local.to_string())
                        || connection
                            .remote
                            .is_some_and(|remote| needle.is_in(&remote.to_string()))
                        || owner(connection)
                            .is_some_and(|process| needle.is_in(process.text.title())))
            })
            .collect();
        shown.sort_unstable_by_key(|connection| {
            (connection.local.port(), connection.local, connection.remote)
        });
        if shown.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(if search.is_empty() {
                    "No open ports."
                } else {
                    "Nothing matches the search."
                });
            });
            return None;
        }
        let row_height = palette(ui).row;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let height = 34.0;
        // The narrow columns keep their own widths.
        let (id, port, address, state, width) = if narrow(ui) {
            ("ports-narrow", 70.0, 150.0, 90.0, 778.0)
        } else {
            ("ports", 84.0, 200.0, 120.0, 876.0)
        };
        sideways(ui, id, width, |ui| {
            underline(ui, ui.cursor().top() + height);
            let mut widths = 0.0;
            TableBuilder::new(ui)
                .cell_margin(vec2(PAD, 0.0))
                .auto_shrink(false)
                .id_salt(id)
                .striped(false)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(adjustable(port, 40.0))
                .column(adjustable(port, 40.0))
                .column(adjustable(address, 40.0))
                .column(adjustable(address, 40.0))
                .column(adjustable(state, 40.0))
                .column(Column::remainder().clip(true))
                .header(height, |mut header| {
                    for name in [
                        "Port",
                        "Protocol",
                        "Address",
                        "Connected to",
                        "State",
                        "Process",
                    ] {
                        heading(
                            &mut header,
                            &Heading {
                                name,
                                total: None,
                                right: name == "Port",
                                sorted: (name == "Port").then_some(false),
                                sortable: false,
                                resizable: name != "Process",
                            },
                        );
                    }
                })
                .body(|body| {
                    widths = needed(body.widths(), 120.0);
                    body.rows(row_height, shown.len(), |mut ui| {
                        let connection = shown[ui.index()];
                        let address = connection.local.ip();
                        number(&mut ui, Some(&connection.local.port().to_string()), None);
                        cell(&mut ui, true, |ui| {
                            ui.weak(connection.protocol.label());
                        });
                        cell(&mut ui, true, |ui| {
                            let text = address.to_string();
                            let response = ui.add(Label::new(text).truncate());
                            if address.is_unspecified() {
                                response.on_hover_text("Every address of this computer");
                            }
                        });
                        cell(&mut ui, true, |ui| {
                            if let Some(remote) = connection.remote {
                                ui.add(Label::new(remote.to_string()).truncate());
                            }
                        });
                        cell(&mut ui, true, |ui| {
                            ui.weak(connection.state);
                        });
                        ui.col(|ui| match (owner(connection), connection.pid) {
                            (Some(process), _) => {
                                if ui.link(process.text.title()).clicked() {
                                    wanted = Some(process.key);
                                }
                                ui.add_space(8.0);
                                ui.weak(process.key.pid.to_string());
                            }
                            (None, Some(pid)) => {
                                ui.weak(pid.to_string());
                            }
                            (None, None) => {
                                ui.weak("Not shown without more rights");
                            }
                        });
                    });
                });
            widths
        });
        wanted
    }

    pub fn view_menu(&mut self, ui: &mut Ui) {
        ui.radio_value(&mut self.listening, true, "Only open ports");
        ui.radio_value(&mut self.listening, false, "All connections");
    }
}
