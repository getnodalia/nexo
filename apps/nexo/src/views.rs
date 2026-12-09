// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the centre of the window shows: the items, the verification matrix, traceability, the bill
//! of materials, the risks, the engineering changes, the baselines and the linked files. They
//! draw what the analyses found and collect what the person picked; nothing here edits a
//! project except choosing a change's state.

use egui::{Color32, RichText, Ui};
use nexo_analysis::artifacts::Status as FileStatus;
use nexo_analysis::baseline::Delta;
use nexo_analysis::coverage::Status as Coverage;
use nexo_app::i18n::{tr, trf};
use nexo_app::workspace::{describe, Open, View};
use nexo_core::{ChangeState, Kind, State};
use nodalia_theme::engineering::{self as eng, Look};
use nodalia_theme::for_egui::color;

use crate::widgets::{centred, chip, field, note, table, Cell, Column};

/// What a view asks the app to do after the frame.
#[derive(Default)]
pub struct Out {
    pub toast: Option<String>,
}

/// The ink a life-cycle state is written in.
pub fn state_ink(look: &Look, state: State) -> Color32 {
    let p = &look.palette;
    match state {
        State::Draft => color(p.text_secondary),
        State::InReview => color(p.status_info_fg),
        State::Released => color(p.status_success_fg),
        State::Obsolete => color(p.text_tertiary),
    }
}

fn caption(look: &Look, text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .font(eng::caption())
        .color(color(look.palette.text_secondary))
}

/// The title of item `id`, or nothing when it is gone.
fn title_of(doc: &Open, id: &str) -> String {
    doc.project
        .item(id)
        .map_or_else(String::new, |i| i.title.clone())
}

/// A number the way a person reads it: no trailing zeros, thousands left alone.
pub fn number(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

pub fn show(ui: &mut Ui, look: &Look, doc: &mut Open, now: f64) -> Out {
    let mut out = Out::default();
    match doc.view {
        View::Items => items(ui, look, doc),
        View::Matrix => matrix(ui, look, doc),
        View::Trace => trace(ui, look, doc),
        View::Bom => bom(ui, look, doc),
        View::Fmea => fmea(ui, look, doc),
        View::Changes => changes(ui, look, doc, now, &mut out),
        View::Baselines => baselines(ui, look, doc),
        View::Artifacts => artifacts(ui, look, doc),
    }
    out
}

// --- Items --------------------------------------------------------------------------------------

fn items(ui: &mut Ui, look: &Look, doc: &mut Open) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        field(look).show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut doc.filter)
                    .frame(egui::Frame::NONE)
                    .font(eng::body())
                    .hint_text(tr("Filter by identifier, title or tag"))
                    .desired_width(260.0),
            );
        });
        if chip(ui, look, tr("All"), doc.kind_filter.is_none()).clicked() {
            doc.kind_filter = None;
        }
        for kind in Kind::ALL {
            if chip(ui, look, tr(kind.label()), doc.kind_filter == Some(kind)).clicked() {
                doc.kind_filter = Some(kind);
            }
        }
    });
    ui.add_space(6.0);
    let list = doc.visible_indices();
    if list.is_empty() {
        let text = if doc.project.items.is_empty() {
            tr("No items yet. Add a requirement or a part from the ribbon.")
        } else {
            tr("No item matches.")
        };
        centred(ui, look, text);
        return;
    }
    let project = std::sync::Arc::clone(&doc.project);
    let selected = doc.selection.as_deref().and_then(|s| {
        list.iter()
            .position(|&i| project.items.get(i).is_some_and(|it| it.id.as_str() == s))
    });
    let p = look.palette;
    let columns = [
        Column::new(tr("Identifier"), 1.2),
        Column::new(tr("Title"), 4.0),
        Column::new(tr("Kind"), 1.4),
        Column::new(tr("State"), 1.3),
        Column::new(tr("Owner"), 1.6),
    ];
    let clicked = table(
        ui,
        look,
        "items-table",
        &columns,
        list.len(),
        selected,
        |row| {
            let Some(item) = list.get(row).and_then(|&i| project.items.get(i)) else {
                return Vec::new();
            };
            vec![
                Cell::mono(item.id.as_str()),
                Cell::new(item.title.as_str()),
                Cell::new(tr(item.kind().label())).ink(color(p.text_secondary)),
                Cell::new(tr(item.state.label())).ink(state_ink(look, item.state)),
                Cell::new(item.owner.as_str()).ink(color(p.text_secondary)),
            ]
        },
    );
    if let Some(row) = clicked {
        let id = list
            .get(row)
            .and_then(|&i| project.items.get(i))
            .map(|i| i.id.as_str().to_owned());
        doc.select(id);
    }
}

// --- Verification matrix ------------------------------------------------------------------------

fn coverage_ink(look: &Look, status: Coverage) -> Color32 {
    let p = &look.palette;
    match status {
        Coverage::Verified => color(p.status_success_fg),
        Coverage::Failed => color(p.status_danger_fg),
        Coverage::Pending => color(p.status_info_fg),
        Coverage::NotVerified => color(p.status_warning_fg),
    }
}

fn matrix(ui: &mut Ui, look: &Look, doc: &mut Open) {
    let cov = doc.analysis.coverage.clone();
    if cov.rows.is_empty() {
        centred(
            ui,
            look,
            tr("No requirements yet. The matrix shows how each one is satisfied and verified."),
        );
        return;
    }
    let s = &cov.summary;
    ui.label(caption(
        look,
        trf(
            "{} requirements · {} satisfied · {} verified · {} failed · {} waiting · {} without verification",
            &[
                &s.requirements.to_string(),
                &s.satisfied.to_string(),
                &s.verified.to_string(),
                &s.failed.to_string(),
                &s.pending.to_string(),
                &s.not_verified.to_string(),
            ],
        ),
    ));
    ui.add_space(6.0);
    let selected = doc
        .selection
        .as_deref()
        .and_then(|sel| cov.rows.iter().position(|r| r.id == sel));
    let columns = [
        Column::new(tr("Requirement"), 1.2),
        Column::new(tr("Title"), 3.2),
        Column::new(tr("Method"), 1.3),
        Column::new(tr("Satisfied by"), 2.2),
        Column::new(tr("Verified by"), 2.2),
        Column::new(tr("Status"), 1.6),
    ];
    let p = look.palette;
    let clicked = table(
        ui,
        look,
        "matrix-table",
        &columns,
        cov.rows.len(),
        selected,
        |i| {
            let Some(r) = cov.rows.get(i) else {
                return Vec::new();
            };
            let none = || Cell::new("—").ink(color(p.text_tertiary));
            let join = |v: &[String]| {
                if v.is_empty() {
                    none()
                } else {
                    Cell::mono(v.join(", "))
                }
            };
            let method = if r.required {
                Cell::new(tr(r.method.label()))
            } else {
                Cell::new(tr("Not required")).ink(color(p.text_tertiary))
            };
            vec![
                Cell::mono(r.id.as_str()),
                Cell::new(r.title.as_str()),
                method,
                join(&r.satisfied_by),
                join(&r.verified_by),
                Cell::new(tr(r.status.label())).ink(coverage_ink(look, r.status)),
            ]
        },
    );
    if let Some(i) = clicked {
        doc.select(cov.rows.get(i).map(|r| r.id.clone()));
    }
}

// --- Traceability -------------------------------------------------------------------------------

fn trace(ui: &mut Ui, look: &Look, doc: &mut Open) {
    let Some(subject) = doc.trace_subject.clone().or_else(|| doc.selection.clone()) else {
        centred(
            ui,
            look,
            tr("Select an item to see what it comes from and what depends on it."),
        );
        return;
    };
    let Some(trace) = doc.trace().cloned() else {
        centred(ui, look, tr("That item is not in the project."));
        return;
    };
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{subject}  {}", title_of(doc, &subject)))
                .font(eng::panel_title())
                .color(color(look.palette.text_primary)),
        );
    });
    ui.label(caption(
        look,
        tr("Upstream is where it comes from (requirements it derives from, what it verifies). Downstream is what depends on it. Click an item to follow the chain."),
    ));
    ui.add_space(6.0);
    let mut picked: Option<String> = None;
    ui.columns(2, |cols| {
        for (col, (title, reach)) in cols.iter_mut().zip([
            (tr("Upstream"), &trace.upstream),
            (tr("Downstream"), &trace.downstream),
        ]) {
            eng::panel_header(col, look, &format!("{title} ({})", reach.len()), |_| {});
            if reach.is_empty() {
                centred(col, look, tr("Nothing here."));
                continue;
            }
            let columns = [
                Column::new(tr("Identifier"), 1.4),
                Column::new(tr("Title"), 3.0),
                Column::new(tr("Link"), 1.6),
            ];
            let clicked = table(col, look, title, &columns, reach.len(), None, |i| {
                let Some(r) = reach.get(i) else {
                    return Vec::new();
                };
                vec![
                    Cell::mono(r.id.as_str()).indent(8.0 * (r.depth.saturating_sub(1)) as f32),
                    Cell::new(title_of(doc, &r.id)),
                    Cell::new(tr(r.via.label())).ink(color(look.palette.text_secondary)),
                ]
            });
            if let Some(i) = clicked {
                picked = reach.get(i).map(|r| r.id.clone());
            }
        }
    });
    if let Some(id) = picked {
        doc.trace_subject = None;
        doc.select(Some(id));
    }
}

// --- Bill of materials --------------------------------------------------------------------------

fn bom(ui: &mut Ui, look: &Look, doc: &mut Open) {
    let roots = nexo_analysis::bom::roots(&doc.project);
    if roots.is_empty() {
        centred(
            ui,
            look,
            tr("No assemblies yet. Add parts and join them with “contains” links."),
        );
        return;
    }
    let current = doc
        .bom_root
        .clone()
        .filter(|r| roots.contains(r))
        .or_else(|| roots.first().cloned());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(caption(look, tr("Assembly")));
        for root in &roots {
            let text = format!("{root}  {}", title_of(doc, root));
            if chip(ui, look, &text, current.as_deref() == Some(root.as_str())).clicked() {
                doc.bom_root = Some(root.clone());
            }
        }
    });
    ui.add_space(6.0);
    doc.bom_root = current;
    let currency = doc.project.currency.clone();
    let Some(bom) = doc.bom().cloned() else {
        centred(ui, look, tr("That assembly cannot be listed."));
        return;
    };
    for warning in &bom.warnings {
        ui.label(
            RichText::new(warning.as_str())
                .font(eng::caption())
                .color(color(look.palette.status_warning_fg)),
        );
    }
    let t = &bom.totals;
    let mass = if t.unknown_mass > 0 {
        trf(
            "{} kg (parts of unknown mass: {})",
            &[&number(t.mass_kg), &t.unknown_mass.to_string()],
        )
    } else {
        trf("{} kg", &[&number(t.mass_kg)])
    };
    let cost = if t.unknown_cost > 0 {
        trf(
            "{} {} (parts of unknown cost: {})",
            &[&number(t.cost), &currency, &t.unknown_cost.to_string()],
        )
    } else {
        trf("{} {}", &[&number(t.cost), &currency])
    };
    ui.label(caption(look, trf("Mass {} · Cost {}", &[&mass, &cost])));
    ui.add_space(6.0);
    let columns = [
        Column::new(tr("Part"), 3.6),
        Column::new(tr("Number"), 1.8),
        Column::new(tr("Rev."), 0.8),
        Column::number(tr("Per parent"), 1.1),
        Column::number(tr("Total"), 1.1),
        Column::number(tr("Mass (kg)"), 1.2),
        Column::number(tr("Cost"), 1.2),
    ];
    let p = look.palette;
    let unknown = || Cell::new("?").ink(color(p.status_warning_fg));
    let clicked = table(
        ui,
        look,
        "bom-table",
        &columns,
        bom.lines.len(),
        None,
        |i| {
            let Some(l) = bom.lines.get(i) else {
                return Vec::new();
            };
            vec![
                Cell::new(format!("{}  {}", l.id, l.title)).indent(14.0 * l.depth as f32),
                Cell::mono(l.number.as_str()),
                Cell::mono(l.revision.as_str()),
                Cell::mono(number(l.per_parent)),
                Cell::mono(number(l.total)),
                l.mass_kg.map_or_else(unknown, |m| Cell::mono(number(m))),
                l.unit_cost.map_or_else(unknown, |c| Cell::mono(number(c))),
            ]
        },
    );
    if let Some(i) = clicked {
        doc.select(bom.lines.get(i).map(|l| l.id.clone()));
    }
}

// --- Risks --------------------------------------------------------------------------------------

fn fmea(ui: &mut Ui, look: &Look, doc: &mut Open) {
    let rows = doc.analysis.risks.clone();
    if rows.is_empty() {
        centred(
            ui,
            look,
            tr("No risks yet. Add a risk to rate its severity, occurrence and detection."),
        );
        return;
    }
    let high = rows.iter().filter(|r| r.high).count();
    ui.label(caption(
        look,
        trf(
            "{} risks · {} at or above an RPN of {}. Sorted by risk priority number, highest first.",
            &[
                &rows.len().to_string(),
                &high.to_string(),
                &nexo_analysis::fmea::HIGH_RPN.to_string(),
            ],
        ),
    ));
    ui.add_space(6.0);
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(rows.get(i).map_or(0, |r| r.rpn)));
    let selected = doc.selection.as_deref().and_then(|sel| {
        order
            .iter()
            .position(|&i| rows.get(i).is_some_and(|r| r.id == sel))
    });
    let columns = [
        Column::new(tr("Identifier"), 1.1),
        Column::new(tr("Function"), 2.2),
        Column::new(tr("Failure mode"), 2.6),
        Column::number("S", 0.5),
        Column::number("O", 0.5),
        Column::number("D", 0.5),
        Column::number("RPN", 0.8),
        Column::number(tr("After"), 0.8),
        Column::new(tr("Action"), 2.6),
    ];
    let p = look.palette;
    let clicked = table(
        ui,
        look,
        "fmea-table",
        &columns,
        order.len(),
        selected,
        |i| {
            let Some(r) = order.get(i).and_then(|&k| rows.get(k)) else {
                return Vec::new();
            };
            let rpn_ink = if r.high {
                color(p.status_danger_fg)
            } else {
                color(p.text_primary)
            };
            vec![
                Cell::mono(r.id.as_str()),
                Cell::new(r.function.as_str()),
                Cell::new(r.failure_mode.as_str()),
                Cell::mono(r.rating.severity.to_string()),
                Cell::mono(r.rating.occurrence.to_string()),
                Cell::mono(r.rating.detection.to_string()),
                Cell::mono(r.rpn.to_string()).ink(rpn_ink),
                r.residual_rpn.map_or_else(
                    || Cell::new("—").ink(color(p.text_tertiary)),
                    |n| Cell::mono(n.to_string()),
                ),
                Cell::new(r.action.as_str()).ink(color(p.text_secondary)),
            ]
        },
    );
    if let Some(i) = clicked {
        doc.select(
            order
                .get(i)
                .and_then(|&k| rows.get(k))
                .map(|r| r.id.clone()),
        );
    }
}

// --- Engineering changes ------------------------------------------------------------------------

fn change_ink(look: &Look, state: ChangeState) -> Color32 {
    let p = &look.palette;
    match state {
        ChangeState::Proposed => color(p.status_info_fg),
        ChangeState::Approved => color(p.status_warning_fg),
        ChangeState::Implemented => color(p.status_success_fg),
        ChangeState::Rejected => color(p.text_tertiary),
    }
}

fn changes(ui: &mut Ui, look: &Look, doc: &mut Open, now: f64, out: &mut Out) {
    if doc.project.changes.is_empty() {
        centred(
            ui,
            look,
            tr("No engineering changes. Open one before editing a released item: an approved change is what makes the edit legitimate."),
        );
        return;
    }
    let project = std::sync::Arc::clone(&doc.project);
    let selected = doc
        .change
        .as_deref()
        .and_then(|c| project.changes.iter().position(|x| x.id.as_str() == c));
    let Some(pick) = selected.and_then(|i| project.changes.get(i)) else {
        return changes_table(ui, look, doc, selected);
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(caption(look, trf("{} is", &[pick.id.as_str()])));
        for state in ChangeState::ALL {
            if chip(ui, look, tr(state.label()), pick.state == state).clicked()
                && pick.state != state
            {
                let id = pick.id.as_str().to_owned();
                if let Err(e) = doc.edit("", now, |p| p.set_change_state(&id, state)) {
                    out.toast = Some(describe(&e));
                }
            }
        }
    });
    ui.add_space(2.0);
    if !pick.reason.trim().is_empty() {
        note(ui, look, pick.reason.clone());
    }
    let named: Vec<&str> = pick.affected.iter().map(|a| a.as_str()).collect();
    note(
        ui,
        look,
        if named.is_empty() {
            tr("It names no items yet.").to_owned()
        } else {
            trf("It names {}.", &[&named.join(", ")])
        },
    );
    ui.add_space(6.0);
    changes_table(ui, look, doc, selected);
}

fn changes_table(ui: &mut Ui, look: &Look, doc: &mut Open, selected: Option<usize>) {
    let project = std::sync::Arc::clone(&doc.project);
    let columns = [
        Column::new(tr("Change"), 1.0),
        Column::new(tr("Title"), 3.4),
        Column::new(tr("State"), 1.4),
        Column::number(tr("Items"), 0.8),
        Column::new(tr("Reason"), 3.4),
    ];
    let p = look.palette;
    let clicked = table(
        ui,
        look,
        "changes-table",
        &columns,
        project.changes.len(),
        selected,
        |i| {
            let Some(c) = project.changes.get(i) else {
                return Vec::new();
            };
            vec![
                Cell::mono(c.id.as_str()),
                Cell::new(c.title.as_str()),
                Cell::new(tr(c.state.label())).ink(change_ink(look, c.state)),
                Cell::mono(c.affected.len().to_string()),
                Cell::new(c.reason.as_str()).ink(color(p.text_secondary)),
            ]
        },
    );
    if let Some(i) = clicked {
        doc.change = project.changes.get(i).map(|c| c.id.as_str().to_owned());
    }
}

// --- Baselines ----------------------------------------------------------------------------------

/// The name of a field a baseline comparison found different, in the person's language.
fn field_name(key: &str) -> &'static str {
    match key {
        "title" => tr("title"),
        "text" => tr("text"),
        "owner" => tr("owner"),
        "tags" => tr("tags"),
        "details" => tr("details"),
        _ => tr("something"),
    }
}

fn baselines(ui: &mut Ui, look: &Look, doc: &mut Open) {
    if doc.project.baselines.is_empty() {
        centred(
            ui,
            look,
            tr("No baselines. Capture one when the design is reviewed: later changes to released items are compared with it."),
        );
        return;
    }
    let names: Vec<(String, String, usize)> = doc
        .project
        .baselines
        .iter()
        .map(|b| (b.name.clone(), b.at.clone(), b.items.len()))
        .collect();
    let current = doc
        .baseline_pick
        .clone()
        .filter(|n| names.iter().any(|(m, _, _)| m == n))
        .or_else(|| names.last().map(|(n, _, _)| n.clone()));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(caption(look, tr("Compare with")));
        for (name, at, count) in &names {
            let text = format!("{name} · {at} · {count}");
            if chip(ui, look, &text, current.as_deref() == Some(name.as_str())).clicked() {
                doc.baseline_pick = Some(name.clone());
            }
        }
    });
    doc.baseline_pick = current;
    ui.add_space(6.0);
    let Some(diff) = doc.diff().cloned() else {
        centred(ui, look, tr("That baseline is not in the project."));
        return;
    };
    let uncontrolled = diff.uncontrolled().count();
    let p = look.palette;
    if diff.is_unchanged() {
        ui.label(
            RichText::new(trf("The project is the same as {}.", &[&diff.baseline]))
                .font(eng::body())
                .color(color(p.status_success_fg)),
        );
        return;
    }
    ui.horizontal(|ui| {
        ui.label(caption(
            look,
            trf(
                "{} items differ from {} and {} links.",
                &[
                    &diff.items.len().to_string(),
                    &diff.baseline,
                    &diff.links.len().to_string(),
                ],
            ),
        ));
        if uncontrolled > 0 {
            ui.label(
                RichText::new(trf(
                    "{} without an approved change",
                    &[&uncontrolled.to_string()],
                ))
                .font(eng::caption())
                .color(color(p.status_danger_fg)),
            );
        }
    });
    ui.add_space(6.0);
    let selected = doc
        .selection
        .as_deref()
        .and_then(|sel| diff.items.iter().position(|d| d.id == sel));
    let columns = [
        Column::new(tr("Identifier"), 1.2),
        Column::new(tr("Title"), 3.0),
        Column::new(tr("Difference"), 1.2),
        Column::new(tr("What changed"), 2.2),
        Column::new(tr("Control"), 2.4),
    ];
    let clicked = table(
        ui,
        look,
        "diff-table",
        &columns,
        diff.items.len(),
        selected,
        |i| {
            let Some(d) = diff.items.get(i) else {
                return Vec::new();
            };
            let ink = match d.delta {
                Delta::Added => color(p.status_success_fg),
                Delta::Removed => color(p.status_danger_fg),
                Delta::Modified => color(p.status_warning_fg),
            };
            let what: Vec<&str> = d.fields.iter().map(|f| field_name(f)).collect();
            let control = if d.is_uncontrolled() {
                Cell::new(tr("Released, changed without an approved change"))
                    .ink(color(p.status_danger_fg))
            } else if d.was_released && d.authorised {
                Cell::new(tr("Released, authorised by a change")).ink(color(p.status_success_fg))
            } else if d.was_released {
                Cell::new(tr("Released")).ink(color(p.text_secondary))
            } else {
                Cell::new("—").ink(color(p.text_tertiary))
            };
            vec![
                Cell::mono(d.id.as_str()),
                Cell::new(title_of(doc, &d.id)),
                Cell::new(tr(d.delta.label())).ink(ink),
                Cell::new(what.join(", ")).ink(color(p.text_secondary)),
                control,
            ]
        },
    );
    if let Some(i) = clicked {
        doc.select(diff.items.get(i).map(|d| d.id.clone()));
    }
}

// --- Linked files -------------------------------------------------------------------------------

fn file_ink(look: &Look, status: FileStatus) -> Color32 {
    let p = &look.palette;
    match status {
        FileStatus::Unchanged => color(p.status_success_fg),
        FileStatus::Changed => color(p.status_warning_fg),
        FileStatus::Unhashed => color(p.text_secondary),
        FileStatus::Missing | FileStatus::Unreadable => color(p.status_danger_fg),
    }
}

fn artifacts(ui: &mut Ui, look: &Look, doc: &mut Open) {
    let linked: Vec<(String, String, String, String, String)> = doc
        .project
        .items
        .iter()
        .filter_map(|i| i.artifact().map(|a| (i, a)))
        .map(|(i, a)| {
            (
                i.id.as_str().to_owned(),
                i.title.clone(),
                a.app.label().to_owned(),
                a.path.clone(),
                a.revision.clone(),
            )
        })
        .collect();
    if linked.is_empty() {
        centred(
            ui,
            look,
            tr("No files linked. Add a file from another Nodalia app to trace it to requirements and parts."),
        );
        return;
    }
    if doc.path.is_none() {
        ui.label(caption(
            look,
            tr("Save the project to check its files: their paths are relative to it."),
        ));
    } else {
        ui.label(caption(
            look,
            tr("Nexo records each file and its checksum; it never opens or changes them. “Record the files’ checksums” in the Life cycle menu notes what they are now."),
        ));
    }
    ui.add_space(6.0);
    let reports = doc
        .artifacts
        .as_ref()
        .map(|(_, r)| r.clone())
        .unwrap_or_default();
    let selected = doc
        .selection
        .as_deref()
        .and_then(|sel| linked.iter().position(|l| l.0 == sel));
    let columns = [
        Column::new(tr("Identifier"), 1.1),
        Column::new(tr("Title"), 2.4),
        Column::new(tr("App"), 1.3),
        Column::new(tr("File"), 3.2),
        Column::new(tr("Rev."), 0.8),
        Column::new(tr("State of the file"), 1.8),
    ];
    let p = look.palette;
    let clicked = table(
        ui,
        look,
        "files-table",
        &columns,
        linked.len(),
        selected,
        |i| {
            let Some(l) = linked.get(i) else {
                return Vec::new();
            };
            let status = reports.iter().find(|r| r.id == l.0).map_or_else(
                || Cell::new(tr("Not checked")).ink(color(p.text_tertiary)),
                |r| Cell::new(tr(r.status.label())).ink(file_ink(look, r.status)),
            );
            vec![
                Cell::mono(l.0.as_str()),
                Cell::new(l.1.as_str()),
                Cell::new(tr(app_label(&l.2))),
                Cell::mono(l.3.as_str()),
                Cell::mono(l.4.as_str()),
                status,
            ]
        },
    );
    if let Some(i) = clicked {
        doc.select(linked.get(i).map(|l| l.0.clone()));
    }
}

/// `label` as the `'static` text the translator needs: the model's labels are static strings.
fn app_label(label: &str) -> &'static str {
    nexo_core::App::ALL
        .iter()
        .map(|a| a.label())
        .find(|l| *l == label)
        .unwrap_or("")
}
