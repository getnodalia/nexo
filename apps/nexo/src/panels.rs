// SPDX-License-Identifier: MIT OR Apache-2.0
//! The panels around the centre: the navigator, the checks panel, the status bar and Home. They
//! draw and collect what the person did; the workspace carries it out.

use std::path::PathBuf;

use egui::{RichText, Ui};
use nexo_analysis::finding::{fill, Severity};
use nexo_app::commands::Cmd;
use nexo_app::i18n::{tr, trf};
use nexo_app::settings::Settings;
use nexo_app::workspace::{Open, View};
use nexo_core::Kind;
use nodalia_theme::engineering::{self as eng_ui, Look, StartCard, TreeHit, TreeRow};
use nodalia_theme::for_egui::color;

use crate::widgets::{centred, icon, icon_button, table, Cell, Column};

/// The command that shows `view`, whose icon and label the navigator borrows.
pub fn view_command(view: View) -> Cmd {
    match view {
        View::Items => Cmd::ShowItems,
        View::Matrix => Cmd::ShowMatrix,
        View::Trace => Cmd::ShowTrace,
        View::Bom => Cmd::ShowBom,
        View::Fmea => Cmd::ShowFmea,
        View::Changes => Cmd::ShowChanges,
        View::Baselines => Cmd::ShowBaselines,
        View::Artifacts => Cmd::ShowArtifacts,
    }
}

// --- Navigator ----------------------------------------------------------------------------------

/// How many things each view holds, for its row in the navigator. A view that is a way of looking
/// (traceability) has no count.
fn count(doc: &Open, view: View) -> Option<usize> {
    match view {
        View::Items => Some(doc.project.items.len()),
        View::Matrix => Some(doc.analysis.coverage.rows.len()),
        View::Trace => None,
        View::Bom => Some(nexo_analysis::bom::roots(&doc.project).len()),
        View::Fmea => Some(doc.analysis.risks.len()),
        View::Changes => Some(doc.project.changes.len()),
        View::Baselines => Some(doc.project.baselines.len()),
        View::Artifacts => Some(
            doc.project
                .items
                .iter()
                .filter(|i| i.kind() == Kind::Artifact)
                .count(),
        ),
    }
}

pub fn navigator(ui: &mut Ui, look: &Look, doc: Option<&mut Open>) {
    let Some(doc) = doc else {
        eng_ui::panel_header(ui, look, tr("Navigator"), |_| {});
        centred(ui, look, tr("No project is open."));
        return;
    };
    let mut pick_view: Option<View> = None;
    let mut pick_kind: Option<Kind> = None;
    let bounds = ui.available_rect_before_wrap();
    ui.set_clip_rect(ui.clip_rect().intersect(bounds));
    egui::ScrollArea::vertical()
        .id_salt("navigator-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            eng_ui::panel_header(ui, look, tr("Views"), |_| {});
            for view in View::ALL {
                let label = match count(doc, view) {
                    Some(n) => format!("{} ({n})", tr(view.label())),
                    None => tr(view.label()).to_owned(),
                };
                let (_, hit) = eng_ui::tree_row(
                    ui,
                    look,
                    &TreeRow {
                        depth: 0,
                        expanded: None,
                        icon: view_command(view).icon(),
                        label: &label,
                        selected: doc.view == view,
                        muted: false,
                    },
                );
                if hit != TreeHit::None {
                    pick_view = Some(view);
                }
            }
            ui.add_space(8.0);
            eng_ui::panel_header(ui, look, tr("Kinds of item"), |_| {});
            for kind in Kind::ALL {
                let n = doc
                    .project
                    .items
                    .iter()
                    .filter(|i| i.kind() == kind)
                    .count();
                let label = format!("{} ({n})", tr(kind.label()));
                let (_, hit) = eng_ui::tree_row(
                    ui,
                    look,
                    &TreeRow {
                        depth: 0,
                        expanded: None,
                        icon: kind_icon(kind),
                        label: &label,
                        selected: doc.view == View::Items && doc.kind_filter == Some(kind),
                        muted: n == 0,
                    },
                );
                if hit != TreeHit::None {
                    pick_kind = Some(kind);
                }
            }
        });
    if let Some(view) = pick_view {
        doc.view = view;
    }
    if let Some(kind) = pick_kind {
        doc.view = View::Items;
        doc.kind_filter = Some(kind);
    }
}

/// The NDL icon that stands for a kind of item.
pub fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Requirement => Cmd::AddRequirement.icon(),
        Kind::Part => Cmd::AddPart.icon(),
        Kind::Verification => Cmd::AddVerification.icon(),
        Kind::Risk => Cmd::AddRisk.icon(),
        Kind::Artifact => Cmd::AddArtifact.icon(),
    }
}

// --- Checks -------------------------------------------------------------------------------------

fn severity_style(look: &Look, s: Severity) -> (&'static str, egui::Color32) {
    let p = &look.palette;
    match s {
        Severity::Error => ("error", color(p.status_danger_fg)),
        Severity::Warning => ("warning", color(p.status_warning_fg)),
        Severity::Info => ("info", color(p.status_info_fg)),
    }
}

/// A finding's message in the person's language.
pub fn finding_text(f: &nexo_analysis::finding::Finding) -> String {
    fill(tr(f.rule.english()), &f.args)
}

/// "3 warnings", "1 warning": the count of one kind of finding, in the current language.
fn count_text(n: usize, kind: &str) -> String {
    let n_text = n.to_string();
    match (kind, n == 1) {
        ("error", true) => trf("{} error", &[&n_text]),
        ("error", false) => trf("{} errors", &[&n_text]),
        ("warning", true) => trf("{} warning", &[&n_text]),
        ("warning", false) => trf("{} warnings", &[&n_text]),
        (_, true) => trf("{} note", &[&n_text]),
        (_, false) => trf("{} notes", &[&n_text]),
    }
}

pub fn checks(ui: &mut Ui, look: &Look, doc: Option<&mut Open>, cmds: &mut Vec<Cmd>) {
    let Some(doc) = doc else {
        centred(ui, look, tr("No project is open."));
        return;
    };
    let (errors, warnings, notes) = doc.analysis.counts();
    let p = look.palette;
    let mut picked: Option<usize> = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for (n, name) in [(errors, "error"), (warnings, "warning"), (notes, "info")] {
            let ink = match name {
                "error" => color(p.status_danger_fg),
                "warning" => color(p.status_warning_fg),
                _ => color(p.status_info_fg),
            };
            icon(
                ui,
                name,
                16.0,
                if n > 0 { ink } else { color(p.text_tertiary) },
            );
            ui.label(
                RichText::new(count_text(n, name))
                    .font(eng_ui::body())
                    .color(if n > 0 {
                        color(p.text_primary)
                    } else {
                        color(p.text_tertiary)
                    }),
            );
        }
        let (text, ink) = if doc.analysis_rev != Some(doc.rev) {
            (tr("Checking…"), color(p.text_secondary))
        } else if doc.analysis.gate_ready {
            (tr("Ready to release"), color(p.status_success_fg))
        } else {
            (tr("Not ready to release"), color(p.status_warning_fg))
        };
        ui.label(RichText::new(text).font(eng_ui::body()).color(ink));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, look, "close", tr("Hide the checks panel"), 26.0, false).clicked() {
                cmds.push(Cmd::ToggleBottomPanel);
            }
            ui.add_enabled_ui(!doc.analysis.findings.is_empty(), |ui| {
                if icon_button(ui, look, "arrow-down", tr("Next finding"), 28.0, false).clicked() {
                    cmds.push(Cmd::NextFinding);
                }
                if icon_button(ui, look, "arrow-up", tr("Previous finding"), 28.0, false).clicked()
                {
                    cmds.push(Cmd::PreviousFinding);
                }
            });
        });
    });
    ui.add_space(4.0);
    if doc.analysis.findings.is_empty() {
        let text = if doc.analysis_rev != Some(doc.rev) {
            tr("Checking the project…")
        } else {
            tr("No findings. The checks passed.")
        };
        centred(ui, look, text);
        return;
    }
    let findings = doc.analysis.findings.clone();
    let columns = [
        Column::new(tr("Severity"), 1.0),
        Column::new(tr("Finding"), 9.0),
    ];
    let clicked = table(
        ui,
        look,
        "checks-table",
        &columns,
        findings.len(),
        doc.finding,
        |i| {
            let Some(f) = findings.get(i) else {
                return Vec::new();
            };
            let (_, ink) = severity_style(look, f.severity);
            vec![
                Cell::new(tr(f.severity.label())).ink(ink),
                Cell::new(finding_text(f)),
            ]
        },
    );
    if let Some(i) = clicked {
        picked = Some(i);
    }
    if let Some(i) = picked {
        doc.finding = Some(i);
        let subject = findings.get(i).and_then(|f| f.subject()).map(str::to_owned);
        doc.select(subject);
    }
}

// --- Status bar ---------------------------------------------------------------------------------

pub fn status(ui: &mut Ui, look: &Look, doc: Option<&Open>, busy: bool) {
    let p = &look.palette;
    eng_ui::status_bar(
        ui,
        |ui| {
            let Some(doc) = doc else {
                ui.label(RichText::new(tr("No project")).color(color(p.text_secondary)));
                return;
            };
            let n = doc.project.items.len();
            let text = if n == 1 {
                trf("{} item", &["1"])
            } else {
                trf("{} items", &[&n.to_string()])
            };
            eng_ui::status_value(ui, look, &text);
            ui.label(RichText::new("·").color(color(p.text_tertiary)));
            let (e, w, _) = doc.analysis.counts();
            if doc.analysis_rev != Some(doc.rev) {
                ui.label(RichText::new(tr("Checking…")).color(color(p.text_secondary)));
            } else if e > 0 {
                ui.label(RichText::new(count_text(e, "error")).color(color(p.status_danger_fg)));
            } else if w > 0 {
                ui.label(RichText::new(count_text(w, "warning")).color(color(p.status_warning_fg)));
            } else {
                ui.label(RichText::new(tr("Checks passed")).color(color(p.status_success_fg)));
            }
            if busy {
                ui.label(RichText::new("·").color(color(p.text_tertiary)));
                ui.label(RichText::new(tr("Working…")).color(color(p.accent_text)));
            }
        },
        |ui| {
            if let Some(doc) = doc {
                if let Some(baseline) = doc.project.baselines.last() {
                    eng_ui::status_value(ui, look, &trf("Baseline {}", &[baseline.name.as_str()]));
                }
                if !doc.project.name.trim().is_empty() {
                    if !doc.project.baselines.is_empty() {
                        ui.label(RichText::new("·").color(color(p.text_tertiary)));
                    }
                    eng_ui::status_value(ui, look, &doc.project.name);
                }
            }
        },
    );
}

// --- Home ---------------------------------------------------------------------------------------

/// What Home asked for.
pub enum HomeAction {
    New,
    Sample,
    Open,
    Recent(PathBuf),
}

pub fn home(
    ui: &mut Ui,
    look: &Look,
    icon: egui::TextureId,
    settings: &Settings,
) -> Option<HomeAction> {
    let mut action = None;
    egui::ScrollArea::vertical()
        .id_salt("home-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(12.0);
            eng_ui::home_header(
                ui,
                look,
                Some(icon),
                nexo_app::NAME,
                tr("Requirements, parts, verification and risks in one traceable project."),
            );
            ui.label(
                RichText::new(tr("Start"))
                    .font(eng_ui::panel_title())
                    .color(color(look.palette.text_primary)),
            );
            ui.add_space(8.0);
            let cards = [
                StartCard {
                    icon: "new",
                    name: tr("New project"),
                    detail: tr("An empty project to fill with requirements and parts"),
                },
                StartCard {
                    icon: "sketch",
                    name: tr("Sample: electric scooter"),
                    detail: tr("A small product with requirements, a bill of materials, risks and a baseline"),
                },
                StartCard {
                    icon: "open",
                    name: tr("Open…"),
                    detail: tr("A project from your computer"),
                },
            ];
            match eng_ui::start_cards(ui, look, &cards) {
                Some(0) => action = Some(HomeAction::New),
                Some(1) => action = Some(HomeAction::Sample),
                Some(_) => action = Some(HomeAction::Open),
                None => {}
            }
            ui.add_space(22.0);
            ui.label(
                RichText::new(tr("Recent projects"))
                    .font(eng_ui::panel_title())
                    .color(color(look.palette.text_primary)),
            );
            ui.add_space(8.0);
            let names: Vec<(String, String)> = settings
                .recent
                .iter()
                .map(|p| (nexo_app::workspace::file_name(p), crate::app::folder_of(p)))
                .collect();
            let list: Vec<eng_ui::RecentDocument> = names
                .iter()
                .map(|(name, folder)| eng_ui::RecentDocument {
                    name,
                    folder,
                    when: "",
                    icon: "sketch",
                    thumbnail: None,
                })
                .collect();
            if let Some(i) =
                eng_ui::recent_documents(ui, look, &list, tr("Projects you open appear here."))
            {
                if let Some(path) = settings.recent.get(i) {
                    action = Some(HomeAction::Recent(path.clone()));
                }
            }
        });
    action
}
