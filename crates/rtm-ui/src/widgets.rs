//! Parts that several pages use.

use crate::{
    fonts,
    glyph::{Glyph, chevron},
    theme::palette,
};
use egui::{
    Align2, CornerRadius, FontId, Frame, Id, Margin, Rect, Response, Role, ScrollArea, Sense,
    Stroke, StrokeKind, TextEdit, TextStyle, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use egui_extras::{Column, TableRow};

/// The height of the bar with the title and the commands of a page.
pub const HEADER: f32 = 52.0;
/// Free space on both sides of a cell.
pub const PAD: f32 = 9.0;

/// Whether the window is narrower than the desktop app can be made, as a frame
/// in a web page or a phone can be. Only then are things laid out differently.
pub fn narrow(ui: &Ui) -> bool {
    ui.ctx().content_rect().width() < 760.0
}

/// The width of a dialog that should be `wanted` wide, with room for its frame.
pub fn dialog_width(ui: &Ui, wanted: f32) -> f32 {
    wanted.min(ui.ctx().content_rect().width() - 56.0)
}

/// A column that the person can make wider or narrower.
pub fn adjustable(width: f32, narrowest: f32) -> Column {
    Column::initial(width)
        .at_least(narrowest)
        .clip(true)
        .resizable(true)
}

/// The width that a table needs for columns of these widths, where the last one
/// takes what is left and needs `rest` at least.
pub fn needed(widths: &[f32], rest: f32) -> f32 {
    let fixed = &widths[..widths.len().saturating_sub(1)];
    fixed.iter().sum::<f32>() + rest + 2.0 * PAD * widths.len() as f32
}

/// A table whose columns need `width` keeps that width where there is less
/// room, and scrolls sideways in its own area. `add` returns what the columns
/// need now, which is more after the person made one wider.
pub fn sideways(ui: &mut Ui, id: &str, width: f32, add: impl FnOnce(&mut Ui) -> f32) {
    let memory = ui.scope_id().with((id, "needed"));
    let before: f32 = ui.data(|data| data.get_temp(memory)).unwrap_or(0.0);
    let width = width.max(before);
    // Also where all fits, so that a column keeps its width when the window is
    // resized past that point.
    ScrollArea::horizontal()
        .id_salt((id, "sideways"))
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.set_width(ui.available_width().max(width));
            let needed = add(ui);
            if (needed - before).abs() > 0.5 {
                ui.data_mut(|data| data.insert_temp(memory, needed));
                ui.request_repaint();
            }
        });
}

/// A flat button with a symbol, and a name if there is room for it.
pub fn command(ui: &mut Ui, glyph: Glyph, name: &str, enabled: bool, wide: bool) -> Response {
    let font = TextStyle::Body.resolve(ui.style());
    let color = ui.visuals().text_color();
    let color = if enabled {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    let text = ui.painter().layout_no_wrap(name.to_owned(), font, color);
    let width = if wide { 44.0 + text.size().x } else { 36.0 };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    if enabled && (response.hovered() || response.has_focus()) {
        let colors = palette(ui);
        ui.painter().rect_filled(rect, colors.control, colors.hover);
    }
    let symbol = Rect::from_min_size(rect.min, vec2(36.0, 32.0));
    glyph.draw(ui.painter(), symbol, 17.0, color);
    if wide {
        let position = pos2(rect.left() + 34.0, rect.center().y - text.size().y / 2.0);
        ui.painter().galley(position, text, color);
        response
    } else {
        response.on_hover_text(name)
    }
}

/// A short vertical line between commands.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 28.0), Sense::hover());
    let stroke = Stroke::new(1.0, palette(ui).line);
    ui.painter().vline(rect.center().x, rect.y_range(), stroke);
}

/// A text field with a line below it that lights up while the person types.
pub fn field(ui: &mut Ui, id: Id, text: &mut String, hint: &str, width: f32) -> Response {
    let search = id == Id::unique("search");
    let (rect, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    let colors = palette(ui);
    let stroke = Stroke::new(1.0, colors.line);
    ui.painter().rect(
        rect,
        colors.control,
        colors.field,
        stroke,
        StrokeKind::Inside,
    );
    let left = if search { 36.0 } else { 10.0 };
    if search {
        let symbol = Rect::from_min_size(rect.min, vec2(36.0, 32.0));
        let color = ui.visuals().weak_text_color();
        Glyph::Search.draw(ui.painter(), symbol, 15.0, color);
    }
    let inner = Rect::from_min_max(rect.min + vec2(left, 7.0), rect.max - vec2(8.0, 3.0));
    let edit = TextEdit::singleline(text)
        .id(id)
        .hint_text(hint)
        .frame(Frame::NONE)
        .margin(Margin::symmetric(0, 2));
    let response = ui.put(inner, edit);
    let (width, color) = if response.has_focus() {
        (2.0, colors.accent)
    } else {
        (1.0, ui.visuals().weak_text_color())
    };
    ui.painter().hline(
        rect.x_range().shrink(f32::from(colors.control).max(3.0)),
        rect.bottom() - width / 2.0,
        Stroke::new(width, color),
    );
    response
}

/// A cell with a line at its right edge. The table draws that line itself for a
/// column that the person can resize.
pub fn cell(ui: &mut TableRow<'_, '_>, resizable: bool, add: impl FnOnce(&mut Ui)) {
    ui.col(|ui| {
        let rect = whole(ui);
        add(ui);
        if !resizable {
            edge(ui, rect);
        }
    });
}

/// The cell with the space on its sides.
fn whole(ui: &Ui) -> Rect {
    ui.max_rect().expand2(vec2(PAD, 0.0))
}

fn edge(ui: &Ui, rect: Rect) {
    let stroke = Stroke::new(1.0, palette(ui).line);
    ui.painter()
        .vline(rect.right() - 0.5, rect.y_range(), stroke);
}

/// Text at the right side of a cell. With a share, the background shows how
/// much it is.
pub fn number(ui: &mut TableRow<'_, '_>, text: Option<&str>, share: Option<f32>) {
    ui.col(|ui| {
        let rect = whole(ui);
        if let Some(share) = share {
            // Lets a little of a selected or hovered row through.
            let fill = palette(ui).heat(share).gamma_multiply(0.9);
            ui.painter().rect_filled(rect, 0.0, fill);
        }
        let color = if text.is_some() {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        let written = ui.painter().text(
            ui.max_rect().right_center(),
            Align2::RIGHT_CENTER,
            text.unwrap_or("–"),
            TextStyle::Body.resolve(ui.style()),
            color,
        );
        // The table fits a column to the room that its cells take.
        ui.allocate_space(vec2(written.width(), 0.0));
        if text.is_none() {
            let id = ui.scope_id().with("unknown");
            ui.interact(rect, id, Sense::hover())
                .on_hover_text("The system does not show this without more rights");
        }
        edge(ui, rect);
    });
}

pub struct Heading<'a> {
    pub name: &'a str,
    /// A large number above the name.
    pub total: Option<String>,
    pub right: bool,
    /// Whether the list is sorted by it, and whether the largest is first.
    pub sorted: Option<bool>,
    pub sortable: bool,
    pub resizable: bool,
}

/// The top of a column. Returns whether the person clicked on it.
pub fn heading(header: &mut TableRow<'_, '_>, heading: &Heading<'_>) -> bool {
    let mut clicked = false;
    header.col(|ui| {
        let rect = whole(ui);
        let sense = if heading.sortable {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, ui.scope_id().with(heading.name), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, heading.name));
        if heading.sortable && response.hovered() {
            ui.painter().rect_filled(rect, 0.0, palette(ui).hover);
        }
        clicked = response.clicked();
        let inner = ui.max_rect();
        let (x, align) = if heading.right {
            (inner.right(), Align2::RIGHT_BOTTOM)
        } else {
            (inner.left(), Align2::LEFT_BOTTOM)
        };
        let weak = ui.visuals().weak_text_color();
        let label = ui.painter().text(
            pos2(x, rect.bottom() - 6.0),
            align,
            heading.name,
            FontId::proportional(12.5),
            weak,
        );
        let mut written = label.width();
        if let Some(total) = &heading.total {
            let total = ui.painter().text(
                pos2(x, label.top() - 1.0),
                align,
                total,
                FontId::proportional(17.0),
                ui.visuals().text_color(),
            );
            written = written.max(total.width());
        }
        ui.allocate_space(vec2(written, 0.0));
        if let Some(down) = heading.sorted {
            let direction = if down { Vec2::DOWN } else { Vec2::UP };
            let center = pos2(rect.center().x, rect.top() + 6.0);
            chevron(ui.painter(), center, direction, weak);
        }
        if !heading.resizable {
            edge(ui, rect);
        }
    });
    clicked
}

/// The line below the headings of a list, over the whole width.
pub fn underline(ui: &Ui, y: f32) {
    let stroke = Stroke::new(1.0, palette(ui).line);
    ui.painter().hline(ui.max_rect().x_range(), y, stroke);
}

/// A group of settings or facts on a slightly raised card.
pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let colors = palette(ui);
    Frame::NONE
        .fill(colors.frame)
        .stroke(Stroke::new(1.0, colors.line))
        .corner_radius(CornerRadius::same(colors.card))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// A large value below its name.
pub fn fact(ui: &mut Ui, name: &str, value: &str, size: f32) {
    let weak = ui.visuals().weak_text_color();
    let measure = |text: &str, size: f32| {
        let font = egui::FontId::proportional(size);
        ui.painter().layout_no_wrap(text.into(), font, weak).size()
    };
    let (above, below) = (measure(name, 12.5), measure(value, size));
    // The whole size is asked for at once, so that a wrapping row moves the
    // fact to its next line instead of breaking its words.
    let whole = egui::vec2(above.x.max(below.x), above.y + 1.0 + below.y);
    ui.allocate_ui(whole, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let name = egui::RichText::new(name).size(12.5).color(weak);
            ui.add(egui::Label::new(name).extend());
            ui.add(egui::Label::new(egui::RichText::new(value).size(size)).extend());
        });
    });
}

/// A title at the start of a part of a page.
pub fn title(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(fonts::strong(14.0)));
}
