use crate::{
    actions::Actions,
    fonts,
    glyph::Glyph,
    history::Timeline,
    icons::Icons,
    list::{Context, Kind, List},
    performance::Performance,
    ports::Ports,
    settings,
    start::Start,
    theme::{Appearance, palette},
    widgets::{HEADER, command, divider, field, narrow},
};
use egui::{
    self, Align, CentralPanel, CornerRadius, FontId, Frame, Id, Key, Layout, Margin, Modifiers,
    Panel, Popup, Rect, RichText, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use rtm_model::Snapshot;
use rtm_source::{Settings, Source};

pub const NAME: &str = "Rust Task Manager";
/// The height of each further line of the top of a page, in a narrow window.
const LINE: f32 = 40.0;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Processes,
    Performance,
    History,
    Ports,
    Users,
    Details,
    Settings,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::Processes,
        Self::Performance,
        Self::History,
        Self::Ports,
        Self::Users,
        Self::Details,
        Self::Settings,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Processes => "Processes",
            Self::Performance => "Performance",
            Self::History => "History",
            Self::Ports => "Ports",
            Self::Users => "Users",
            Self::Details => "Details",
            Self::Settings => "Settings",
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Self::Processes => Glyph::Processes,
            Self::Performance => Glyph::Performance,
            Self::History => Glyph::History,
            Self::Ports => Glyph::Ports,
            Self::Users => Glyph::Users,
            Self::Details => Glyph::Details,
            Self::Settings => Glyph::Settings,
        }
    }

    /// What the search field asks for, on the pages that have one.
    fn search(self) -> Option<&'static str> {
        match self {
            Self::Processes | Self::Users | Self::Details => {
                Some("Type a name, user or PID to search")
            }
            Self::Ports => Some("Type a port, address or name to search"),
            Self::Performance | Self::History | Self::Settings => None,
        }
    }
}

const KEYS: [Key; 7] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
];

pub struct App {
    source: Box<dyn Source>,
    page: Page,
    /// Shows the names of the pages beside their symbols.
    names: bool,
    search: String,
    processes: List,
    users: List,
    details: List,
    performance: Performance,
    history: Timeline,
    ports: Ports,
    actions: Actions,
    start: Start,
    icons: Box<dyn Icons>,
    appearance: Appearance,
}

impl App {
    /// Call [`crate::fonts::install`] and [`crate::theme::install`] first.
    /// `saved` returns what [`App::save`] kept under a name.
    pub fn new(
        context: &egui::Context,
        source: Box<dyn Source>,
        icons: Box<dyn Icons>,
        saved: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        settings::load(saved, &*source);
        let appearance = Appearance::load(saved);
        appearance.apply(context);
        let names = saved("names").as_deref() == Some("true");
        Self {
            page: Page::Processes,
            source,
            names,
            search: String::new(),
            processes: List::new(Kind::Processes),
            users: List::new(Kind::Users),
            details: List::new(Kind::Details),
            performance: Performance::default(),
            history: Timeline::default(),
            ports: Ports::default(),
            actions: Actions::default(),
            start: Start::default(),
            icons,
            appearance,
        }
    }

    /// Start with the system charts when process enumeration is restricted.
    pub fn show_performance(mut self) -> Self {
        self.page = Page::Performance;
        self
    }

    /// Hands what should be kept until the next start to `keep`.
    pub fn save(&self, keep: &mut dyn FnMut(&str, String)) {
        self.appearance.save(keep);
        settings::save(keep, &*self.source);
        keep("names", self.names.to_string());
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.ui_with_about(ui, &mut |_| {});
    }

    /// The host can add its distribution-specific controls to Settings.
    pub fn ui_with_about(&mut self, ui: &mut Ui, about: &mut dyn FnMut(&mut Ui)) {
        self.icons.update(ui.ctx());
        let colors = palette(ui);
        if !self.actions.is_open() && !self.start.is_open() {
            self.keys(ui);
        }
        let outside = Frame::NONE.fill(colors.frame);
        Panel::left("rail")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(if self.names && !narrow(ui) {
                190.0
            } else {
                48.0
            })
            .frame(outside.inner_margin(Margin::symmetric(4, 0)))
            .show(ui, |ui| self.rail(ui));
        // Listing sockets is slow, so it only runs while they are shown.
        self.source.set(Settings {
            sockets: self.page == Page::Ports,
            ..self.source.settings()
        });
        let snapshot = self.source.snapshot();
        CentralPanel::default().frame(outside).show(ui, |ui| {
            // The page is a sheet with one round corner, which lies on the frame.
            let sheet = ui.max_rect();
            let corner = CornerRadius {
                nw: colors.card,
                ..CornerRadius::ZERO
            };
            let line = Stroke::new(1.0, colors.line);
            let whole = Rect::from_min_max(sheet.min, sheet.max + vec2(2.0, 2.0));
            ui.painter()
                .rect(whole, corner, colors.page, line, StrokeKind::Inside);
            let Some(snapshot) = &snapshot else {
                ui.centered_and_justified(|ui| match self.source.error() {
                    Some(error) => ui.label(format!("Can't read the system: {error}")),
                    None => ui.weak("Reading the system…"),
                });
                return;
            };
            // In a narrow window, what does not fit beside the name of the page
            // and the commands goes on further lines.
            let narrow = narrow(ui);
            let error = self.source.error().is_some();
            let search = self.page.search();
            // Without this much, there is no room for the button that ends a
            // pause beside the name, the commands and the search field.
            let room = if search.is_some() { 580.0 } else { 452.0 };
            let paused = self.source.settings().paused;
            let state_below = narrow && (error || (paused && sheet.width() < room));
            let find_below = search.filter(|_| narrow && sheet.width() < 452.0);
            // An error takes a whole line, so the search field goes below it.
            let lines = match (state_below, find_below.is_some()) {
                (false, false) => 0.0,
                (true, true) if error => 2.0,
                _ => 1.0,
            };
            let height = HEADER + lines * LINE;
            let head = Rect::from_min_size(sheet.min, vec2(sheet.width(), height));
            let inside = Rect::from_min_size(sheet.min, vec2(sheet.width(), HEADER))
                .shrink2(vec2(16.0, 0.0));
            let mut header = ui.new_child(egui::UiBuilder::new().max_rect(inside));
            self.header(&mut header, snapshot, state_below, find_below.is_some());
            let line_at = |number: f32| {
                let top = inside.bottom() - 4.0 + number * LINE;
                Rect::from_x_y_ranges(inside.x_range(), top..=top + LINE - 2.0)
            };
            if state_below {
                let mut below = ui.new_child(egui::UiBuilder::new().max_rect(line_at(0.0)));
                below.horizontal_centered(|ui| {
                    self.state(ui);
                    if let Some(hint) = find_below.filter(|_| !error) {
                        let width = ui.available_width();
                        self.find(ui, hint, width);
                    }
                });
            }
            if let Some(hint) = find_below.filter(|_| error || !state_below) {
                let number = if state_below { 1.0 } else { 0.0 };
                let mut below = ui.new_child(egui::UiBuilder::new().max_rect(line_at(number)));
                below.horizontal_centered(|ui| {
                    let width = ui.available_width();
                    self.find(ui, hint, width);
                });
            }
            ui.painter()
                .hline(sheet.x_range(), head.bottom() - 0.5, line);
            let table = matches!(
                self.page,
                Page::Processes | Page::Users | Page::Details | Page::Ports
            );
            // Lists go to the edges, and everything else has some air.
            let margin = if table {
                vec2(1.0, 0.0)
            } else {
                vec2(14.0, 12.0)
            };
            let body = Rect::from_min_max(pos2(sheet.left(), head.bottom()), sheet.max);
            let right = vec2(margin.x, 0.0);
            let body = Rect::from_min_max(body.min + margin, body.max - right);
            let builder = egui::UiBuilder::new().id_salt("page").max_rect(body);
            let mut body = ui.new_child(builder);
            self.page(&mut body, snapshot, about);
        });
        if let Some(snapshot) = &snapshot {
            self.actions.confirm(ui, snapshot, &*self.source);
        }
        if self.start.show(ui, &*self.source) {
            self.source.refresh();
        }
        self.actions.answers(&*self.source);
        self.actions.notice(ui);
    }

    fn open(&mut self, page: Page) {
        if page == Page::Ports && !self.source.has_ports() {
            return;
        }
        if self.page != page {
            self.page = page;
            self.search.clear();
        }
    }

    fn list(&mut self) -> Option<&mut List> {
        match self.page {
            Page::Processes => Some(&mut self.processes),
            Page::Users => Some(&mut self.users),
            Page::Details => Some(&mut self.details),
            _ => None,
        }
    }

    fn keys(&mut self, ui: &Ui) {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key));
        for (page, key) in Page::ALL.into_iter().zip(KEYS) {
            if pressed(key) {
                self.open(page);
            }
        }
        if pressed(Key::N) && self.can_start() {
            self.start.open();
        }
        if pressed(Key::F) && self.page.search().is_some() {
            ui.memory_mut(|memory| memory.request_focus(Id::unique("search")));
        }
    }

    /// Says that updates are paused, or why there are none.
    fn state(&mut self, ui: &mut Ui) {
        if self.source.settings().paused {
            ui.add_space(6.0);
            if ui.button("Paused. Continue").clicked() {
                self.pause(false);
            }
        }
        if let Some(error) = self.source.error() {
            let text = RichText::new(format!("Can't read the system: {error}"));
            let text = text.color(palette(ui).bad);
            if narrow(ui) {
                ui.add(egui::Label::new(text).truncate());
            } else {
                ui.label(text);
            }
        }
    }

    fn find(&mut self, ui: &mut Ui, hint: &str, width: f32) {
        let search = field(ui, Id::unique("search"), &mut self.search, hint, width);
        if search.has_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
            self.search.clear();
        }
    }

    /// The symbols at the left edge.
    fn rail(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add_space(6.0);
        // A narrow window has no room for the names beside the symbols.
        let names = self.names && !narrow(ui);
        if !narrow(ui) && entry(ui, Glyph::Menu, "Menu", false, false).clicked() {
            self.names = !self.names;
        }
        for page in Page::ALL {
            if page == Page::Ports && !self.source.has_ports() {
                continue;
            }
            if page == Page::Settings {
                let rest = ui.available_height() - 46.0;
                ui.add_space(rest.max(0.0));
            }
            let response = entry(ui, page.glyph(), page.name(), self.page == page, names);
            if response.clicked() {
                self.open(page);
            }
        }
    }

    /// The name of the page, the search field and the commands, without what
    /// is drawn on a line below.
    fn header(&mut self, ui: &mut Ui, snapshot: &Snapshot, state_below: bool, find_below: bool) {
        let wide = ui.available_width() > 860.0 || self.page.search().is_none();
        ui.horizontal_centered(|ui| {
            let title = RichText::new(self.page.name()).font(fonts::strong(16.0));
            ui.label(title);
            if !state_below {
                self.state(ui);
            }
            let taken = ui.min_rect().right();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                self.commands(ui, snapshot, wide);
                let Some(hint) = self.page.search().filter(|_| !find_below) else {
                    return;
                };
                let left = ui.min_rect().left();
                let free = left - taken - 40.0;
                let width = free.clamp(120.0, 340.0);
                ui.add_space(20.0 + (free - width) / 2.0);
                self.find(ui, hint, width);
            });
        });
    }

    fn pause(&self, paused: bool) {
        self.source.set(Settings {
            paused,
            ..self.source.settings()
        });
    }

    /// From right to left.
    fn commands(&mut self, ui: &mut Ui, snapshot: &Snapshot, wide: bool) {
        let more = command(ui, Glyph::More, "More", true, false);
        Popup::menu(&more).show(|ui| {
            ui.set_min_width(190.0);
            if matches!(self.page, Page::Processes | Page::Users | Page::Details) {
                let list = match self.page {
                    Page::Processes => &mut self.processes,
                    Page::Users => &mut self.users,
                    _ => &mut self.details,
                };
                list.menu(ui, snapshot, &*self.source, &mut self.actions);
                ui.separator();
            }
            let paused = self.source.settings().paused;
            let name = if paused {
                "Continue updates"
            } else {
                "Pause updates"
            };
            if ui.button(name).clicked() {
                self.pause(!paused);
            }
            if ui.button("Refresh now").clicked() {
                self.source.refresh();
            }
        });
        divider(ui);
        if matches!(
            self.page,
            Page::Processes | Page::Users | Page::Details | Page::Ports | Page::Performance
        ) {
            let view = command(ui, Glyph::View, "View", true, wide);
            Popup::menu(&view).show(|ui| {
                ui.set_min_width(190.0);
                // Menus hide the outline of buttons, but a choice needs it.
                ui.visuals_mut().widgets.inactive =
                    ui.ctx().global_style().visuals.widgets.inactive;
                match self.page {
                    Page::Ports => self.ports.view_menu(ui),
                    Page::Performance => self.performance.view_menu(ui),
                    _ => {
                        if let Some(list) = self.list() {
                            list.view_menu(ui);
                        }
                    }
                }
            });
        }
        if let Some(target) = self.list().map(|list| list.target(snapshot)) {
            let enabled = target.is_some_and(|target| {
                self.source
                    .control()
                    .is_some_and(|control| !target.is_protected(control))
            });
            let end = command(ui, Glyph::End, "End task", enabled, wide);
            let end = self.read_only(end);
            if let Some(target) = target.filter(|_| end.clicked()) {
                let action = Actions::usual_end(self.source.os());
                self.actions
                    .end(snapshot, &*self.source, target, action, false);
            }
            // Nothing stands left of the line when new tasks can't be run at all.
            if self.can_start() || self.source.control().is_none() {
                divider(ui);
            }
        }
        // Where only ending works, the command is not there at all.
        if self
            .source
            .control()
            .is_some_and(|control| control.only_ends())
        {
            return;
        }
        let can = self.can_start();
        let run = command(ui, Glyph::Run, "Run new task", can, wide);
        if self.read_only(run).clicked() {
            self.start.open();
        }
    }

    fn can_start(&self) -> bool {
        self.source
            .control()
            .is_some_and(|control| !control.only_ends())
    }

    /// Says why a command is grey when the computer can only be looked at.
    fn read_only(&self, response: egui::Response) -> egui::Response {
        if self.source.control().is_some() {
            response
        } else {
            response.on_hover_text(crate::actions::READ_ONLY)
        }
    }

    fn page(&mut self, ui: &mut Ui, snapshot: &Snapshot, about: &mut dyn FnMut(&mut Ui)) {
        let mut wanted = None;
        match self.page {
            Page::Processes | Page::Users | Page::Details => {
                let list = match self.page {
                    Page::Processes => &mut self.processes,
                    Page::Users => &mut self.users,
                    _ => &mut self.details,
                };
                let context = Context {
                    snapshot,
                    source: &*self.source,
                    actions: &mut self.actions,
                    icons: &mut *self.icons,
                };
                list.show(ui, self.search.trim(), context);
                wanted = list.take_wanted();
            }
            Page::Performance => self.performance.show(ui, snapshot, &*self.source),
            Page::History => {
                self.history
                    .show(ui, snapshot, &*self.source, &mut *self.icons);
            }
            Page::Ports => {
                wanted = self
                    .ports
                    .show(ui, self.search.trim(), snapshot, &*self.source);
            }
            Page::Settings => settings::show(ui, &mut self.appearance, &*self.source, about),
        }
        if let Some(key) = wanted {
            self.open(Page::Details);
            self.details.select(key);
        }
    }
}

/// One line of the rail.
fn entry(ui: &mut Ui, glyph: Glyph, name: &str, open: bool, names: bool) -> egui::Response {
    let size = vec2(ui.available_width(), 36.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, open, name));
    let colors = palette(ui);
    if open || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, colors.control, colors.hover);
    }
    if open {
        let bar = Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 16.0));
        ui.painter().rect_filled(bar, 1.5, colors.accent);
    }
    let color = if open {
        colors.accent
    } else {
        ui.visuals().text_color()
    };
    let symbol = Rect::from_min_size(rect.min, vec2(40.0, 36.0));
    glyph.draw(ui.painter(), symbol, 18.0, color);
    if names {
        ui.painter().text(
            pos2(rect.left() + 48.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            FontId::proportional(13.5),
            color,
        );
        response
    } else {
        response.on_hover_text(name)
    }
}
