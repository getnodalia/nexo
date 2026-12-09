// SPDX-License-Identifier: MIT OR Apache-2.0
//! Small pieces drawn with the NDL palette: icons, icon buttons and the text buttons of dialogs.

use egui::{vec2, Align2, Color32, CornerRadius, Response, RichText, Sense, Stroke, Ui};
use nodalia_theme::engineering::{self as eng, Look};
use nodalia_theme::for_egui::color;
use nodalia_theme::icons;

/// The creator suite's look for the same palette: About and dialog headings are drawn by it.
pub fn creator(look: &Look) -> nodalia_theme::creator::Look {
    use nodalia_theme::engineering::{BOLD, MEDIUM, SEMIBOLD};
    let _ = BOLD;
    nodalia_theme::creator::Look::new(look.palette)
        .strong_family(egui::FontFamily::Name(SEMIBOLD.into()))
        .medium_family(egui::FontFamily::Name(MEDIUM.into()))
}

/// Paint an NDL icon in a square of `size` points.
pub fn icon(ui: &mut Ui, name: &str, size: f32, ink: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if let Some(i) = icons::get(name) {
        icons::paint(ui.painter(), rect, i, icons::Style::bold(ink));
    }
    response
}

/// A borderless icon button with an accessible label and a tooltip.
pub fn icon_button(
    ui: &mut Ui,
    look: &Look,
    name: &str,
    label: &str,
    size: f32,
    active: bool,
) -> Response {
    let p = &look.palette;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let enabled = ui.is_enabled();
    let fill = if active {
        color(p.accent_subtle)
    } else if response.hovered() && enabled {
        color(p.control_bg_hover)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(8),
            Stroke::new(2.0, color(p.border_focus)),
            egui::StrokeKind::Outside,
        );
    }
    let ink = if !enabled {
        color(p.text_disabled)
    } else if active {
        color(p.accent_text)
    } else {
        color(p.text_secondary)
    };
    if let Some(i) = icons::get(name) {
        let inset = (rect.width() * 0.24).round();
        icons::paint(ui.painter(), rect.shrink(inset), i, icons::Style::bold(ink));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    response.on_hover_text(label)
}

/// The frame of a text field: the field colour, a hairline and rounded corners.
pub fn field(look: &Look) -> egui::Frame {
    let p = &look.palette;
    egui::Frame::NONE
        .fill(color(p.control_field_bg))
        .stroke(Stroke::new(1.0, color(p.border_default)))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(egui::Margin::symmetric(8, 4))
}

// --- Tables -------------------------------------------------------------------------------------

/// A column of a table: its heading, its share of the width, and whether its text is right-aligned
/// (numbers).
#[derive(Clone, Copy)]
pub struct Column {
    pub title: &'static str,
    pub weight: f32,
    pub right: bool,
}

impl Column {
    pub const fn new(title: &'static str, weight: f32) -> Column {
        Column {
            title,
            weight,
            right: false,
        }
    }

    pub const fn number(title: &'static str, weight: f32) -> Column {
        Column {
            title,
            weight,
            right: true,
        }
    }
}

/// What a table cell shows.
#[derive(Clone, Default)]
pub struct Cell {
    pub text: String,
    pub ink: Option<Color32>,
    pub mono: bool,
    /// Room left of the text, in points (the depth of a tree).
    pub indent: f32,
}

impl Cell {
    pub fn new(text: impl Into<String>) -> Cell {
        Cell {
            text: text.into(),
            ..Cell::default()
        }
    }

    pub fn mono(text: impl Into<String>) -> Cell {
        Cell {
            mono: true,
            ..Cell::new(text)
        }
    }

    pub fn ink(mut self, ink: Color32) -> Cell {
        self.ink = Some(ink);
        self
    }

    pub fn indent(mut self, points: f32) -> Cell {
        self.indent = points;
        self
    }
}

/// Height of a table row.
pub const ROW: f32 = 30.0;

/// A table of `count` rows drawn by `cells`, scrolling when it is long. Returns the row clicked.
/// Only the rows in view are asked for, so a table of a hundred thousand rows costs what it shows.
pub fn table(
    ui: &mut Ui,
    look: &Look,
    id: &str,
    columns: &[Column],
    count: usize,
    selected: Option<usize>,
    cells: impl Fn(usize) -> Vec<Cell>,
) -> Option<usize> {
    let p = &look.palette;
    let total: f32 = columns.iter().map(|c| c.weight).sum::<f32>().max(0.1);
    // Room for the floating scroll bar on the right.
    let width = (ui.available_width() - 12.0).max(120.0);
    let widths: Vec<f32> = columns.iter().map(|c| width * c.weight / total).collect();
    let (head, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    let mut x = head.left();
    for (col, w) in columns.iter().zip(&widths) {
        let rect = egui::Rect::from_min_size(egui::pos2(x, head.top()), vec2(*w, head.height()));
        let (anchor, at) = if col.right {
            (Align2::RIGHT_CENTER, rect.right_center() - vec2(10.0, 0.0))
        } else {
            (Align2::LEFT_CENTER, rect.left_center() + vec2(10.0, 0.0))
        };
        ui.painter().with_clip_rect(rect).text(
            at,
            anchor,
            col.title,
            eng::caption(),
            color(p.text_secondary),
        );
        x += w;
    }
    ui.painter().hline(
        head.x_range(),
        head.bottom(),
        Stroke::new(1.0, color(p.border_subtle)),
    );
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show_rows(ui, ROW, count, |ui, range| {
            for i in range {
                let (rect, response) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
                if selected == Some(i) {
                    ui.painter().rect_filled(rect, 7.0, color(p.accent_subtle));
                } else if response.hovered() {
                    ui.painter()
                        .rect_filled(rect, 7.0, color(p.control_bg_hover));
                }
                let row = cells(i);
                let mut x = rect.left();
                for ((col, w), cell) in columns.iter().zip(&widths).zip(&row) {
                    let area = egui::Rect::from_min_size(
                        egui::pos2(x, rect.top()),
                        vec2(*w, rect.height()),
                    );
                    let ink = cell.ink.unwrap_or(if selected == Some(i) {
                        color(p.accent_text)
                    } else {
                        color(p.text_primary)
                    });
                    let font = if cell.mono {
                        eng::value_font()
                    } else {
                        eng::body()
                    };
                    let painter = ui.painter().with_clip_rect(area.shrink2(vec2(4.0, 0.0)));
                    if col.right {
                        painter.text(
                            area.right_center() - vec2(10.0, 0.0),
                            Align2::RIGHT_CENTER,
                            &cell.text,
                            font,
                            ink,
                        );
                    } else {
                        painter.text(
                            area.left_center() + vec2(10.0 + cell.indent, 0.0),
                            Align2::LEFT_CENTER,
                            &cell.text,
                            font,
                            ink,
                        );
                    }
                    x += w;
                }
                let label = row.first().map_or(String::new(), |c| c.text.clone());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone())
                });
                if response.clicked() {
                    clicked = Some(i);
                }
            }
        });
    clicked
}

/// A line of secondary text, wrapped.
pub fn note(ui: &mut Ui, look: &Look, text: impl Into<String>) {
    ui.add(
        egui::Label::new(
            RichText::new(text.into())
                .font(eng::caption())
                .color(color(look.palette.text_secondary)),
        )
        .wrap(),
    );
}

/// A message in the middle of what is left of the panel.
pub fn centred(ui: &mut Ui, look: &Look, text: &str) {
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, Sense::hover());
    let galley = ui.painter().layout(
        text.to_owned(),
        eng::body(),
        color(look.palette.text_secondary),
        (rect.width() - 40.0).max(80.0),
    );
    let at = rect.center() - galley.size() / 2.0;
    ui.painter()
        .galley(at, galley, color(look.palette.text_secondary));
}

/// A chip that can be on or off, drawn in the palette.
pub fn chip(ui: &mut Ui, look: &Look, text: &str, on: bool) -> Response {
    let p = &look.palette;
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        eng::caption(),
        if on {
            color(p.accent_text)
        } else {
            color(p.text_secondary)
        },
    );
    let size = galley.size() + vec2(20.0, 10.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if on {
        color(p.accent_subtle)
    } else if response.hovered() {
        color(p.control_bg_hover)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 99.0, fill);
    if !on {
        ui.painter().rect_stroke(
            rect,
            99.0,
            Stroke::new(1.0, color(p.border_subtle)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        if on {
            color(p.accent_text)
        } else {
            color(p.text_secondary)
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
