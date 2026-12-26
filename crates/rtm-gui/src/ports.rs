//! Open ports and connections, and the processes that own them.

use crate::theme::palette;
use eframe::egui::{Align, CentralPanel, Key, Label, Layout, Modifiers, RichText, TextEdit, Ui};
use egui_extras::{Column, TableBuilder};
use rtm_engine::Monitor;
use rtm_model::{Connection, Pid, Process, ProcessKey, Snapshot};
use rtm_simd::Needle;
use rustc_hash::FxHashMap;

const ROW: f32 = 24.0;

pub struct Ports {
    search: String,
    listening: bool,
}

impl Default for Ports {
    fn default() -> Self {
        Self {
            search: String::new(),
            listening: true,
        }
    }
}

impl Ports {
    /// Returns the process that the person wants to see.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        monitor: &Monitor,
    ) -> Option<ProcessKey> {
        let mut wanted = None;
        CentralPanel::default().show(ui, |ui| {
            let sockets = monitor.sockets();
            ui.horizontal(|ui| {
                let search = TextEdit::singleline(&mut self.search)
                    .hint_text("Search port, address or process")
                    .desired_width(280.0);
                let search = ui.add(search);
                if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::F)) {
                    search.request_focus();
                }
                ui.separator();
                ui.checkbox(&mut self.listening, "Only open ports");
                if let Some(error) = &sockets.error {
                    ui.colored_label(palette(ui).bad, format!("Can't list ports: {error}"));
                }
            });
            ui.add_space(2.0);
            let Some(list) = &sockets.list else {
                if sockets.error.is_none() {
                    ui.weak("Reading ports…");
                }
                return;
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
            let needle = Needle::new(self.search.trim());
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
                                .is_some_and(|process| needle.is_in(&process.text.name)))
                })
                .collect();
            shown.sort_unstable_by_key(|connection| {
                (connection.local.port(), connection.local, connection.remote)
            });
            if shown.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(if self.search.trim().is_empty() {
                        "No open ports."
                    } else {
                        "Nothing matches the search."
                    });
                });
                return;
            }
            TableBuilder::new(ui)
                .id_salt("ports")
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(70.0))
                .column(Column::exact(60.0))
                .column(Column::initial(200.0).clip(true).resizable(true))
                .column(Column::initial(200.0).clip(true).resizable(true))
                .column(Column::exact(100.0))
                .column(Column::remainder().clip(true))
                .header(ROW, |mut header| {
                    for name in [
                        "Port",
                        "Protocol",
                        "Address",
                        "Connected to",
                        "State",
                        "Process",
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(name).small().weak());
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW, shown.len(), |mut ui| {
                        let connection = shown[ui.index()];
                        let address = connection.local.ip();
                        ui.col(|ui| {
                            ui.label(connection.local.port().to_string());
                        });
                        ui.col(|ui| {
                            ui.weak(connection.protocol.label());
                        });
                        ui.col(|ui| {
                            let text = address.to_string();
                            let response = ui.add(Label::new(text).truncate());
                            if address.is_unspecified() {
                                response.on_hover_text("Every address of this computer");
                            }
                        });
                        ui.col(|ui| {
                            if let Some(remote) = connection.remote {
                                ui.add(Label::new(remote.to_string()).truncate());
                            }
                        });
                        ui.col(|ui| {
                            ui.weak(connection.state);
                        });
                        ui.col(|ui| match (owner(connection), connection.pid) {
                            (Some(process), _) => {
                                if ui.link(&process.text.name).clicked() {
                                    wanted = Some(process.key);
                                }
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
        });
        wanted
    }
}
