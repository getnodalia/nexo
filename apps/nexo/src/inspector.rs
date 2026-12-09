// SPDX-License-Identifier: MIT OR Apache-2.0
//! The properties panel: what the selected item is and the fields that change it. It collects
//! edits and commands; the app carries them out after the frame, so no widget holds a borrow of
//! the project it changes.

use egui::{Id, Key, RichText, Ui};
use nexo_app::commands::Cmd;
use nexo_app::i18n::{tr, trf};
use nexo_app::workspace::Open;
use nexo_core::item::Data;
use nexo_core::{
    Class, Error, Item, LinkKind, Method, Outcome, Priority, Project, Sourcing, State,
};
use nodalia_theme::engineering::{self as eng, Look};
use nodalia_theme::for_egui::color;

use crate::views::{number, state_ink};
use crate::widgets::{centred, chip, field, note};

/// A change to the project, run after the frame.
pub type Edit = Box<dyn FnOnce(&mut Project) -> Result<(), Error>>;

/// What the panel asks for.
#[derive(Default)]
pub struct Asked {
    /// Changes to the project, each with the key that makes consecutive edits of one field a
    /// single undo step.
    pub edits: Vec<(String, Edit)>,
    pub commands: Vec<Cmd>,
    /// The life-cycle state the person chose for the item.
    pub state: Option<State>,
    /// Open the dialog that links this item to another.
    pub link_from: Option<String>,
    /// Remove this link: from, kind, to.
    pub unlink: Option<(String, LinkKind, String)>,
    /// Select another item.
    pub goto: Option<String>,
    /// Something to tell the person: a typed value was refused.
    pub said: Option<String>,
}

fn caption(look: &Look, text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .font(eng::caption())
        .color(color(look.palette.text_secondary))
}

/// A text field that shows `current` until it is clicked into, and hands back what was typed
/// when it is left (Enter or a click elsewhere). Escape gives the edit up.
fn text(
    ui: &mut Ui,
    look: &Look,
    id: Id,
    current: &str,
    hint: &str,
    multiline: bool,
) -> Option<String> {
    let mut buffer = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| current.to_owned());
    if !ui.memory(|m| m.has_focus(id)) {
        buffer = current.to_owned();
    }
    let response = field(look)
        .show(ui, |ui| {
            let edit = if multiline {
                egui::TextEdit::multiline(&mut buffer).desired_rows(3)
            } else {
                egui::TextEdit::singleline(&mut buffer)
            };
            ui.add(
                edit.id(id)
                    .frame(egui::Frame::NONE)
                    .font(eng::value_font())
                    .hint_text(hint)
                    .desired_width(f32::INFINITY),
            )
        })
        .inner;
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(id, buffer.clone()));
    }
    if response.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        let gave_up = ui.input(|i| i.key_pressed(Key::Escape));
        if !gave_up && buffer != current {
            return Some(buffer);
        }
    }
    None
}

/// Chips for each of `all`; the one chosen when it differs from `current`.
fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    look: &Look,
    current: T,
    all: &[T],
    label: impl Fn(T) -> &'static str,
) -> Option<T> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for &value in all {
            if chip(ui, look, tr(label(value)), value == current).clicked() && value != current {
                picked = Some(value);
            }
        }
    });
    picked
}

/// An edit of the item `id`, followed by the limits every item keeps.
fn edit_item(id: &str, change: impl FnOnce(&mut Item) + 'static) -> Edit {
    let id = id.to_owned();
    Box::new(move |p: &mut Project| {
        if let Some(item) = p.item_mut(&id) {
            change(item);
            item.clamp();
        }
        Ok(())
    })
}

/// A number typed in a field: empty is "unknown"; anything else must be a finite number from 0.
fn parse_amount(text: &str) -> Result<Option<f64>, ()> {
    let t = text.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= 0.0 => Ok(Some(v)),
        _ => Err(()),
    }
}

pub fn show(ui: &mut Ui, look: &Look, doc: Option<&Open>) -> Asked {
    let mut asked = Asked::default();
    eng::panel_header(ui, look, tr("Properties"), |_| {});
    let Some(item) = doc.and_then(|d| d.selected().map(|i| (d, i))) else {
        centred(ui, look, tr("Select an item to see and edit it."));
        return asked;
    };
    let (doc, item) = item;
    egui::ScrollArea::vertical()
        .id_salt("properties-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let id = item.id.as_str().to_owned();
            let key =
                |name: &str| Id::NULL.with(("nexo-prop", doc.id, id.clone(), name.to_owned()));
            let edit_key = |name: &str| format!("{id}/{name}");
            ui.label(
                RichText::new(format!("{}  ·  {}", id, tr(item.kind().label())))
                    .font(eng::panel_title())
                    .color(color(look.palette.text_primary)),
            );
            ui.add_space(4.0);
            eng::properties(ui, "common-props", |ui| {
                eng::property(ui, look, tr("Title"), |ui| {
                    if let Some(v) = text(ui, look, key("title"), &item.title, "", false) {
                        asked
                            .edits
                            .push((edit_key("title"), edit_item(&id, move |i| i.title = v)));
                    }
                });
                eng::property(ui, look, tr("Owner"), |ui| {
                    if let Some(v) = text(ui, look, key("owner"), &item.owner, "", false) {
                        asked
                            .edits
                            .push((edit_key("owner"), edit_item(&id, move |i| i.owner = v)));
                    }
                });
                eng::property(ui, look, tr("Tags"), |ui| {
                    let current = item.tags.join(", ");
                    if let Some(v) = text(
                        ui,
                        look,
                        key("tags"),
                        &current,
                        tr("separated by commas"),
                        false,
                    ) {
                        let tags: Vec<String> = v
                            .split(',')
                            .map(|t| t.trim().to_owned())
                            .filter(|t| !t.is_empty())
                            .collect();
                        asked
                            .edits
                            .push((edit_key("tags"), edit_item(&id, move |i| i.tags = tags)));
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(caption(look, tr("Description")));
            if let Some(v) = text(ui, look, key("text"), &item.text, "", true) {
                asked
                    .edits
                    .push((edit_key("text"), edit_item(&id, move |i| i.text = v)));
            }
            ui.add_space(8.0);
            kind_fields(ui, look, item, &id, &key, &edit_key, &mut asked);
            lifecycle(ui, look, item, doc, &mut asked);
            links(ui, look, doc, item, &mut asked);
        });
    asked
}

fn kind_fields(
    ui: &mut Ui,
    look: &Look,
    item: &Item,
    id: &str,
    key: &dyn Fn(&str) -> Id,
    edit_key: &dyn Fn(&str) -> String,
    asked: &mut Asked,
) {
    match &item.data {
        Data::Requirement(r) => {
            eng::panel_header(ui, look, tr("Requirement"), |_| {});
            ui.label(caption(look, tr("Class")));
            if let Some(v) = choice(ui, look, r.class, &Class::ALL, Class::label) {
                asked.edits.push((
                    String::new(),
                    edit_item(id, move |i| {
                        if let Data::Requirement(r) = &mut i.data {
                            r.class = v;
                        }
                    }),
                ));
            }
            ui.label(caption(look, tr("Priority")));
            if let Some(v) = choice(ui, look, r.priority, &Priority::ALL, Priority::label) {
                asked.edits.push((
                    String::new(),
                    edit_item(id, move |i| {
                        if let Data::Requirement(r) = &mut i.data {
                            r.priority = v;
                        }
                    }),
                ));
            }
            ui.label(caption(look, tr("How it is verified")));
            if let Some(v) = choice(ui, look, r.method, &Method::ALL, Method::label) {
                asked.edits.push((
                    String::new(),
                    edit_item(id, move |i| {
                        if let Data::Requirement(r) = &mut i.data {
                            r.method = v;
                        }
                    }),
                ));
            }
            ui.label(caption(look, tr("Rationale")));
            if let Some(v) = text(ui, look, key("rationale"), &r.rationale, "", true) {
                asked.edits.push((
                    edit_key("rationale"),
                    edit_item(id, move |i| {
                        if let Data::Requirement(r) = &mut i.data {
                            r.rationale = v;
                        }
                    }),
                ));
            }
        }
        Data::Part(p) => {
            eng::panel_header(ui, look, tr("Part"), |_| {});
            eng::properties(ui, "part-props", |ui| {
                eng::property(ui, look, tr("Part number"), |ui| {
                    if let Some(v) = text(ui, look, key("number"), &p.number, "", false) {
                        asked.edits.push((
                            edit_key("number"),
                            edit_item(id, move |i| {
                                if let Data::Part(p) = &mut i.data {
                                    p.number = v;
                                }
                            }),
                        ));
                    }
                });
                eng::property(ui, look, tr("Revision"), |ui| {
                    if let Some(v) = text(ui, look, key("revision"), &p.revision, "", false) {
                        asked.edits.push((
                            edit_key("revision"),
                            edit_item(id, move |i| {
                                if let Data::Part(p) = &mut i.data {
                                    p.revision = v;
                                }
                            }),
                        ));
                    }
                });
                eng::property(ui, look, tr("Mass (kg)"), |ui| {
                    let current = p.mass_kg.map_or_else(String::new, number);
                    if let Some(v) = text(ui, look, key("mass"), &current, tr("unknown"), false) {
                        match parse_amount(&v) {
                            Ok(m) => asked.edits.push((
                                edit_key("mass"),
                                edit_item(id, move |i| {
                                    if let Data::Part(p) = &mut i.data {
                                        p.mass_kg = m;
                                    }
                                }),
                            )),
                            Err(()) => {
                                asked.said = Some(tr("That is not a number from 0.").to_owned())
                            }
                        }
                    }
                });
                eng::property(ui, look, tr("Unit cost"), |ui| {
                    let current = p.unit_cost.map_or_else(String::new, number);
                    if let Some(v) = text(ui, look, key("cost"), &current, tr("unknown"), false) {
                        match parse_amount(&v) {
                            Ok(c) => asked.edits.push((
                                edit_key("cost"),
                                edit_item(id, move |i| {
                                    if let Data::Part(p) = &mut i.data {
                                        p.unit_cost = c;
                                    }
                                }),
                            )),
                            Err(()) => {
                                asked.said = Some(tr("That is not a number from 0.").to_owned())
                            }
                        }
                    }
                });
            });
            ui.label(caption(look, tr("Sourcing")));
            if let Some(v) = choice(ui, look, p.sourcing, &Sourcing::ALL, Sourcing::label) {
                asked.edits.push((
                    String::new(),
                    edit_item(id, move |i| {
                        if let Data::Part(p) = &mut i.data {
                            p.sourcing = v;
                        }
                    }),
                ));
            }
        }
        Data::Verification(v) => {
            eng::panel_header(ui, look, tr("Verification"), |_| {});
            ui.label(caption(look, tr("Method")));
            if let Some(m) = choice(ui, look, v.method, &Method::ALL, Method::label) {
                asked.edits.push((
                    String::new(),
                    edit_item(id, move |i| {
                        if let Data::Verification(v) = &mut i.data {
                            v.method = m;
                        }
                    }),
                ));
            }
            ui.label(caption(look, tr("Result")));
            if let Some(o) = choice(ui, look, v.outcome, &Outcome::ALL, Outcome::label) {
                asked.edits.push((
                    String::new(),
                    edit_item(id, move |i| {
                        if let Data::Verification(v) = &mut i.data {
                            v.outcome = o;
                        }
                    }),
                ));
            }
            ui.label(caption(look, tr("Evidence: a report, a log or a file")));
            if let Some(t) = text(ui, look, key("evidence"), &v.evidence, "", true) {
                asked.edits.push((
                    edit_key("evidence"),
                    edit_item(id, move |i| {
                        if let Data::Verification(v) = &mut i.data {
                            v.evidence = t;
                        }
                    }),
                ));
            }
        }
        Data::Risk(r) => risk(ui, look, r, id, key, edit_key, asked),
        Data::Artifact(a) => {
            eng::panel_header(ui, look, tr("File"), |_| {});
            ui.label(caption(look, tr("Made with")));
            if let Some(v) = choice(ui, look, a.app, &nexo_core::App::ALL, nexo_core::App::label) {
                asked.edits.push((
                    String::new(),
                    edit_item(id, move |i| {
                        if let Data::Artifact(a) = &mut i.data {
                            a.app = v;
                        }
                    }),
                ));
            }
            eng::properties(ui, "artifact-props", |ui| {
                eng::property(ui, look, tr("Path"), |ui| {
                    if let Some(v) = text(
                        ui,
                        look,
                        key("path"),
                        &a.path,
                        tr("relative to this project"),
                        false,
                    ) {
                        asked.edits.push((
                            edit_key("path"),
                            edit_item(id, move |i| {
                                if let Data::Artifact(a) = &mut i.data {
                                    a.path = v;
                                }
                            }),
                        ));
                    }
                });
                eng::property(ui, look, tr("Revision"), |ui| {
                    if let Some(v) = text(ui, look, key("arevision"), &a.revision, "", false) {
                        asked.edits.push((
                            edit_key("arevision"),
                            edit_item(id, move |i| {
                                if let Data::Artifact(a) = &mut i.data {
                                    a.revision = v;
                                }
                            }),
                        ));
                    }
                });
                eng::property(ui, look, tr("Checksum"), |ui| {
                    let shown = if a.hash.is_empty() {
                        tr("not recorded").to_owned()
                    } else {
                        a.hash.chars().take(16).collect::<String>() + "…"
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(shown)
                                .font(eng::value_font())
                                .color(color(look.palette.text_secondary)),
                        )
                        .truncate(),
                    );
                });
            });
        }
    }
}

fn risk(
    ui: &mut Ui,
    look: &Look,
    r: &nexo_core::item::Risk,
    id: &str,
    key: &dyn Fn(&str) -> Id,
    edit_key: &dyn Fn(&str) -> String,
    asked: &mut Asked,
) {
    eng::panel_header(ui, look, tr("Risk"), |_| {});
    let fields: [(&str, &'static str, &str); 5] = [
        ("function", tr("Function"), &r.function),
        ("failure", tr("Failure mode"), &r.failure_mode),
        ("effect", tr("Effect"), &r.effect),
        ("cause", tr("Cause"), &r.cause),
        ("action", tr("Action"), &r.action),
    ];
    for (name, label, current) in fields {
        ui.label(caption(look, label));
        if let Some(v) = text(ui, look, key(name), current, "", name == "action") {
            let name = name.to_owned();
            asked.edits.push((
                edit_key(&name),
                edit_item(id, move |i| {
                    if let Data::Risk(r) = &mut i.data {
                        match name.as_str() {
                            "function" => r.function = v,
                            "failure" => r.failure_mode = v,
                            "effect" => r.effect = v,
                            "cause" => r.cause = v,
                            _ => r.action = v,
                        }
                    }
                }),
            ));
        }
    }
    ui.add_space(4.0);
    ui.label(caption(
        look,
        tr("Severity · occurrence · detection (1 best, 10 worst)"),
    ));
    let mut rating = (r.rating.severity, r.rating.occurrence, r.rating.detection);
    let changed = rating_row(ui, &mut rating);
    if changed {
        asked.edits.push((
            edit_key("rating"),
            edit_item(id, move |i| {
                if let Data::Risk(r) = &mut i.data {
                    r.rating = nexo_core::item::Rating::new(rating.0, rating.1, rating.2);
                }
            }),
        ));
    }
    ui.label(caption(
        look,
        trf("Risk priority number {}", &[&r.rating.rpn().to_string()]),
    ));
    ui.add_space(4.0);
    let mut after = r.residual.is_some();
    if ui
        .checkbox(&mut after, tr("Rated again after the action"))
        .changed()
    {
        let value = after.then_some(r.rating);
        asked.edits.push((
            String::new(),
            edit_item(id, move |i| {
                if let Data::Risk(r) = &mut i.data {
                    r.residual = value;
                }
            }),
        ));
    }
    if let Some(res) = r.residual {
        let mut rating = (res.severity, res.occurrence, res.detection);
        if rating_row(ui, &mut rating) {
            asked.edits.push((
                edit_key("residual"),
                edit_item(id, move |i| {
                    if let Data::Risk(r) = &mut i.data {
                        r.residual =
                            Some(nexo_core::item::Rating::new(rating.0, rating.1, rating.2));
                    }
                }),
            ));
        }
        ui.label(caption(
            look,
            trf(
                "Priority number after the action {}",
                &[&res.rpn().to_string()],
            ),
        ));
    }
}

/// Three ratings from 1 to 10 side by side; whether any changed.
fn rating_row(ui: &mut Ui, rating: &mut (u8, u8, u8)) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        for value in [&mut rating.0, &mut rating.1, &mut rating.2] {
            changed |= ui
                .add(egui::DragValue::new(value).range(1..=10).speed(0.1))
                .changed();
        }
    });
    changed
}

fn lifecycle(ui: &mut Ui, look: &Look, item: &Item, doc: &Open, asked: &mut Asked) {
    eng::panel_header(ui, look, tr("Life cycle"), |_| {});
    ui.label(
        RichText::new(tr(item.state.label()))
            .font(eng::body())
            .color(state_ink(look, item.state)),
    );
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for to in item.state.transitions() {
            let label = match to {
                State::Draft => tr("Back to draft"),
                State::InReview => tr("Send to review"),
                State::Released => tr("Release"),
                State::Obsolete => tr("Retire"),
            };
            if chip(ui, look, label, false).clicked() {
                asked.state = Some(*to);
            }
        }
    });
    if item.state != State::Released && item.state != State::Obsolete {
        let blockers = nexo_core::lifecycle::release_blockers(item);
        if !blockers.is_empty() {
            ui.add_space(4.0);
            ui.label(caption(look, tr("To release it:")));
            for b in blockers {
                note(ui, look, format!("• {}", tr(b.label())));
            }
        }
    }
    if item.state == State::Released {
        ui.add_space(4.0);
        note(
            ui,
            look,
            tr("Released: changing it needs an approved engineering change, or the checks flag it."),
        );
        let named = doc.project.changes.iter().any(|c| {
            c.state.authorises() && c.affected.iter().any(|a| a.as_str() == item.id.as_str())
        });
        if named {
            note(ui, look, tr("An approved change names it."));
        }
    }
}

fn links(ui: &mut Ui, look: &Look, doc: &Open, item: &Item, asked: &mut Asked) {
    let id = item.id.as_str();
    eng::panel_header(ui, look, tr("Links"), |ui| {
        if crate::widgets::icon_button(ui, look, "add", tr("Add a link…"), 24.0, false).clicked()
        {
            asked.link_from = Some(id.to_owned());
        }
    });
    let mut any = false;
    for l in doc.project.links_from(id) {
        any = true;
        link_row(
            ui,
            look,
            doc,
            l.kind.label(),
            l.to.as_str(),
            l.quantity,
            false,
            || {
                asked.unlink = Some((id.to_owned(), l.kind, l.to.as_str().to_owned()));
            },
            |to| asked.goto = Some(to.to_owned()),
        );
    }
    for l in doc.project.links_to(id) {
        any = true;
        link_row(
            ui,
            look,
            doc,
            l.kind.label(),
            l.from.as_str(),
            l.quantity,
            true,
            || {
                asked.unlink = Some((l.from.as_str().to_owned(), l.kind, id.to_owned()));
            },
            |to| asked.goto = Some(to.to_owned()),
        );
    }
    if !any {
        note(ui, look, tr("No links yet."));
    }
}

#[allow(clippy::too_many_arguments)]
fn link_row(
    ui: &mut Ui,
    look: &Look,
    doc: &Open,
    kind: &'static str,
    other: &str,
    quantity: Option<f64>,
    incoming: bool,
    remove: impl FnOnce(),
    go: impl FnOnce(&str),
) {
    ui.horizontal(|ui| {
        let relation = if incoming {
            trf("{} by", &[&tr(kind).to_lowercase()])
        } else {
            tr(kind).to_lowercase()
        };
        ui.label(caption(look, relation));
        let title = doc.project.item(other).map_or("", |i| i.title.as_str());
        let mut label = format!("{other}  {title}");
        if let Some(q) = quantity {
            label.push_str(&format!("  × {}", number(q)));
        }
        let response = ui
            .add(
                egui::Label::new(
                    RichText::new(label)
                        .font(eng::body())
                        .color(color(look.palette.accent_text)),
                )
                .truncate()
                .sense(egui::Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            go(other);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::widgets::icon_button(ui, look, "close", tr("Remove the link"), 22.0, false)
                .clicked()
            {
                remove();
            }
        });
    });
}
