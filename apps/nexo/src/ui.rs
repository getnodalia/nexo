// SPDX-License-Identifier: MIT OR Apache-2.0
//! The window: title bar, ribbon, navigator, the view, properties, checks panel and status bar.
//! Everything here only draws and collects what the person did; the app carries it out after the
//! frame, so no widget holds a borrow of the state it changes.

use egui::{pos2, vec2, Id, Rect, Sense, Ui, UiBuilder};
use nexo_app::commands::Cmd;
use nexo_app::i18n::tr;
use nexo_app::workspace::View;
use nodalia_theme::engineering::{
    self as eng, layout, menu, Document, Look, TitleAction, TitleBar, TitleLabels,
};
use nodalia_theme::for_egui::color;
use nodalia_theme::Mode;

use crate::app::{App, Overlay};
use crate::panels::HomeAction;
use crate::{chrome, inspector, overlays, panels, views};

const RIBBON_H: f32 = 84.0;
const MIN_CENTER: f32 = 440.0;
const CHECKS_H: f32 = 270.0;

fn file_menu_id() -> Id {
    Id::unique("nexo-file-menu")
}

fn app_menu_id() -> Id {
    Id::unique("nexo-app-menu")
}

pub fn show(ui: &mut Ui, app: &mut App) {
    let ctx = ui.ctx().clone();
    let (look, mode) = app.look(&ctx);
    let ndl = app.ndl_controls();
    let full = ui.max_rect();
    ui.painter()
        .rect_filled(full, 0.0, color(look.palette.surface_window));

    let mut cmds: Vec<Cmd> = Vec::new();
    let gap = layout::GAP;

    let title = Rect::from_min_size(full.min, vec2(full.width(), layout::TITLE_BAR));
    title_bar(ui, title, app, &look, mode, ndl, &mut cmds);

    let ribbon = Rect::from_min_max(
        pos2(full.left() + gap, title.bottom()),
        pos2(full.right() - gap, title.bottom() + RIBBON_H),
    );
    island(ui, &look, ribbon, "ribbon", |ui| {
        ribbon_tools(ui, &look, app, &mut cmds)
    });

    let status = Rect::from_min_max(
        pos2(full.left() + gap, full.bottom() - layout::STATUS_BAR),
        pos2(full.right() - gap, full.bottom()),
    );
    let body = Rect::from_min_max(
        pos2(full.left() + gap, ribbon.bottom() + gap),
        pos2(full.right() - gap, status.top()),
    );

    let has_doc = !app.home && app.ws.active().is_some();
    // Side panels give way before the view does.
    let mut left = app.settings.show_navigator && has_doc;
    let mut right = app.settings.show_properties && has_doc;
    let room = |l: bool, r: bool| {
        body.width()
            - if l { layout::BROWSER_WIDTH + gap } else { 0.0 }
            - if r {
                layout::PROPERTIES_WIDTH + gap
            } else {
                0.0
            }
    };
    if room(left, right) < MIN_CENTER {
        right = false;
    }
    if room(left, right) < MIN_CENTER {
        left = false;
    }
    let mut x0 = body.left();
    let mut x1 = body.right();
    if left {
        let r = Rect::from_min_max(
            body.min,
            pos2(body.left() + layout::BROWSER_WIDTH, body.bottom()),
        );
        island(ui, &look, r, "navigator", |ui| {
            panels::navigator(ui, &look, app.ws.active_mut());
        });
        x0 = r.right() + gap;
    }
    if right {
        let r = Rect::from_min_max(
            pos2(body.right() - layout::PROPERTIES_WIDTH, body.top()),
            body.max,
        );
        let mut asked = inspector::Asked::default();
        island(ui, &look, r, "properties", |ui| {
            asked = inspector::show(ui, &look, app.ws.active());
        });
        carry_out(app, asked, &mut cmds);
        x1 = r.left() - gap;
    }
    let column = Rect::from_min_max(pos2(x0, body.top()), pos2(x1, body.bottom()));
    let show_checks = app.settings.show_results && has_doc;
    let checks_h = if show_checks {
        CHECKS_H.min(column.height() * 0.42).max(150.0)
    } else {
        0.0
    };
    let centre = Rect::from_min_max(
        column.min,
        pos2(
            column.right(),
            column.bottom() - if show_checks { checks_h + gap } else { 0.0 },
        ),
    );
    island(ui, &look, centre, "document", |ui| {
        centre_content(ui, &look, app, &ctx, &mut cmds);
    });
    if show_checks {
        let r = Rect::from_min_max(pos2(column.left(), centre.bottom() + gap), column.max);
        island(ui, &look, r, "checks", |ui| {
            panels::checks(ui, &look, app.ws.active_mut(), &mut cmds)
        });
    }

    ui.scope_builder(UiBuilder::new().max_rect(status), |ui| {
        let busy = app
            .ws
            .docs()
            .iter()
            .any(|d| d.analysing || d.checking_files)
            || app.loading > 0;
        let doc = if app.home { None } else { app.ws.active() };
        panels::status(ui, &look, doc, busy);
    });

    overlays::show(&ctx, app, &look);
    toasts(ui, app, &look);
    if ndl {
        chrome::resize_edges(ui, full);
    }
    for cmd in cmds {
        app.run(cmd);
    }
}

/// Carry out what the properties panel asked for.
fn carry_out(app: &mut App, asked: inspector::Asked, cmds: &mut Vec<Cmd>) {
    for (key, edit) in asked.edits {
        app.edit(&key, edit);
    }
    cmds.extend(asked.commands);
    if let Some(to) = asked.state {
        // The command carries the same rules as the menu: the state the item can move to.
        cmds.push(match to {
            nexo_core::State::Draft => Cmd::Reopen,
            nexo_core::State::InReview => Cmd::ToReview,
            nexo_core::State::Released => Cmd::Release,
            nexo_core::State::Obsolete => Cmd::MakeObsolete,
        });
    }
    if let Some(from) = asked.link_from {
        app.overlay = Overlay::Link {
            from,
            kind: nexo_core::LinkKind::Satisfies,
            filter: String::new(),
            quantity: String::new(),
        };
    }
    if let Some((from, kind, to)) = asked.unlink {
        app.edit("", |p| {
            p.remove_link(&from, &to, kind);
            Ok(())
        });
    }
    if let Some(text) = asked.said {
        app.toast(text);
    }
    if let Some(id) = asked.goto {
        if let Some(doc) = app.ws.active_mut() {
            doc.select(Some(id));
        }
    }
}

/// A rounded panel surface filling `rect`.
fn island(ui: &mut Ui, look: &Look, rect: Rect, id: &str, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(id), |ui| {
        eng::island(look).show(ui, |ui| {
            let inner = vec2(rect.width() - 16.0, rect.height() - 12.0);
            ui.set_min_size(inner);
            ui.set_max_size(inner);
            add(ui);
        });
    });
}

fn centre_content(
    ui: &mut Ui,
    look: &Look,
    app: &mut App,
    ctx: &egui::Context,
    cmds: &mut Vec<Cmd>,
) {
    if app.home || app.ws.active().is_none() {
        let icon = app.icon(ctx);
        match panels::home(ui, look, icon, &app.settings) {
            Some(HomeAction::New) => cmds.push(Cmd::New),
            Some(HomeAction::Sample) => app.open_sample(),
            Some(HomeAction::Open) => cmds.push(Cmd::Open),
            Some(HomeAction::Recent(path)) => app.open_path(path),
            None => {}
        }
        return;
    }
    let now = ctx.input(|i| i.time);
    let mut toast = None;
    if let Some(doc) = app.ws.active_mut() {
        let view: View = doc.view;
        eng::panel_header(ui, look, tr(view.label()), |_| {});
        toast = views::show(ui, look, doc, now).toast;
    }
    if let Some(text) = toast {
        app.toast(text);
    }
}

fn ribbon_tools(ui: &mut Ui, look: &Look, app: &App, cmds: &mut Vec<Cmd>) {
    let doc = app.ws.active();
    let has = doc.is_some() && !app.home;
    let selected = has && doc.is_some_and(|d| d.selection.is_some());
    let can_undo = has && doc.is_some_and(|d| d.can_undo());
    let can_redo = has && doc.is_some_and(|d| d.can_redo());
    let findings = has && doc.is_some_and(|d| !d.analysis.findings.is_empty());
    let s = &app.settings;
    let tool = |ui: &mut Ui, cmd: Cmd, enabled: bool, active: bool, cmds: &mut Vec<Cmd>| {
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                eng::ribbon_tool(ui, look, cmd.icon(), short_label(cmd), active)
            })
            .inner;
        let hint = match cmd.shortcut_label(cfg!(target_os = "macos")) {
            Some(k) => format!("{}  {k}", cmd.translated()),
            None => cmd.translated().to_owned(),
        };
        if response.on_hover_text(hint).clicked() && enabled {
            cmds.push(cmd);
        }
    };
    let offset_id = ui.scope_id().with("ribbon-offset");
    let offset: f32 = ui.ctx().data(|d| d.get_temp(offset_id)).unwrap_or(0.0);
    let scrolled = egui::ScrollArea::horizontal()
        .id_salt("ribbon-scroll")
        .horizontal_scroll_offset(offset)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                eng::ribbon_group(ui, look, tr("Project"), |ui| {
                    tool(ui, Cmd::New, true, false, cmds);
                    tool(ui, Cmd::Open, true, false, cmds);
                    tool(ui, Cmd::Save, has, false, cmds);
                });
                eng::ribbon_group(ui, look, tr("Edit"), |ui| {
                    tool(ui, Cmd::Undo, can_undo, false, cmds);
                    tool(ui, Cmd::Redo, can_redo, false, cmds);
                    tool(ui, Cmd::Delete, selected, false, cmds);
                });
                eng::ribbon_group(ui, look, tr("Add"), |ui| {
                    tool(ui, Cmd::AddRequirement, has, false, cmds);
                    tool(ui, Cmd::AddPart, has, false, cmds);
                    tool(ui, Cmd::AddVerification, has, false, cmds);
                    tool(ui, Cmd::AddRisk, has, false, cmds);
                    tool(ui, Cmd::AddArtifact, has, false, cmds);
                });
                eng::ribbon_group(ui, look, tr("Life cycle"), |ui| {
                    tool(ui, Cmd::ToReview, selected, false, cmds);
                    tool(ui, Cmd::Release, selected, false, cmds);
                    tool(ui, Cmd::Reopen, selected, false, cmds);
                    tool(ui, Cmd::MakeObsolete, selected, false, cmds);
                });
                eng::ribbon_group(ui, look, tr("Control"), |ui| {
                    tool(ui, Cmd::NewChange, has, false, cmds);
                    tool(ui, Cmd::CaptureBaseline, has, false, cmds);
                    tool(ui, Cmd::RecordArtifacts, has, false, cmds);
                });
                eng::ribbon_group(ui, look, tr("Panels"), |ui| {
                    tool(ui, Cmd::ToggleNavigator, true, s.show_navigator, cmds);
                    tool(ui, Cmd::ToggleProperties, true, s.show_properties, cmds);
                    tool(ui, Cmd::ToggleBottomPanel, true, s.show_results, cmds);
                });
                eng::ribbon_group(ui, look, tr("Checks"), |ui| {
                    tool(ui, Cmd::PreviousFinding, findings, false, cmds);
                    tool(ui, Cmd::NextFinding, findings, false, cmds);
                });
            });
        });
    ribbon_arrows(ui, look, offset_id, &scrolled);
}

/// When the ribbon is wider than the window, an arrow at each end that has more to show, so a
/// tool is never cut off with no way to know there is another one behind it.
fn ribbon_arrows(
    ui: &mut Ui,
    look: &Look,
    offset_id: egui::Id,
    scrolled: &egui::scroll_area::ScrollAreaOutput<()>,
) {
    let view = scrolled.inner_rect;
    let max = (scrolled.content_size.x - view.width()).max(0.0);
    let at = scrolled.state.clamped_offset().x.clamp(0.0, max);
    ui.ctx().data_mut(|d| d.insert_temp(offset_id, at));
    if max < 1.0 {
        return;
    }
    for (side, enabled) in [(-1.0_f32, at > 1.0), (1.0, at < max - 1.0)] {
        if !enabled {
            continue;
        }
        let w = 22.0;
        let rect = if side < 0.0 {
            Rect::from_min_size(view.left_top(), vec2(w, view.height()))
        } else {
            Rect::from_min_size(pos2(view.right() - w, view.top()), vec2(w, view.height()))
        };
        let response = ui
            .interact(rect, offset_id.with(side as i32), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = if response.hovered() {
            color(look.palette.control_bg_hover)
        } else {
            color(look.palette.surface_panel)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 8.0, fill);
        let c = rect.center();
        let (dx, dy) = (3.0 * -side, 5.5);
        painter.line_segment(
            [pos2(c.x + dx, c.y - dy), pos2(c.x - dx, c.y)],
            egui::Stroke::new(1.8, color(look.palette.text_primary)),
        );
        painter.line_segment(
            [pos2(c.x - dx, c.y), pos2(c.x + dx, c.y + dy)],
            egui::Stroke::new(1.8, color(look.palette.text_primary)),
        );
        if response.clicked() {
            let next = (at + side * 260.0).clamp(0.0, max);
            ui.ctx().data_mut(|d| d.insert_temp(offset_id, next));
            ui.ctx().request_repaint();
        }
    }
}

/// A command's label as it fits under a ribbon icon.
fn short_label(cmd: Cmd) -> &'static str {
    match cmd {
        Cmd::New => tr("New"),
        Cmd::Open => tr("Open"),
        Cmd::Save => tr("Save"),
        Cmd::Undo => tr("Undo"),
        Cmd::Redo => tr("Redo"),
        Cmd::Delete => tr("Delete"),
        Cmd::AddRequirement => tr("Requirement"),
        Cmd::AddPart => tr("Part"),
        Cmd::AddVerification => tr("Verification"),
        Cmd::AddRisk => tr("Risk"),
        Cmd::AddArtifact => tr("File"),
        Cmd::ToReview => tr("Review"),
        Cmd::Release => tr("Release"),
        Cmd::Reopen => tr("Reopen"),
        Cmd::MakeObsolete => tr("Retire"),
        Cmd::NewChange => tr("Change"),
        Cmd::CaptureBaseline => tr("Baseline"),
        Cmd::RecordArtifacts => tr("Checksums"),
        Cmd::ToggleNavigator => tr("Navigator"),
        Cmd::ToggleProperties => tr("Properties"),
        Cmd::ToggleBottomPanel => tr("Checks"),
        Cmd::PreviousFinding => tr("Previous"),
        Cmd::NextFinding => tr("Next"),
        other => other.translated(),
    }
}

fn title_bar(
    ui: &mut Ui,
    bar: Rect,
    app: &mut App,
    look: &Look,
    mode: Mode,
    ndl: bool,
    cmds: &mut Vec<Cmd>,
) {
    let ctx = ui.ctx().clone();
    let controls_left = ndl && chrome::side() == nodalia_theme::titlebar::Side::Left;
    let controls_width = if ndl && !controls_left {
        chrome::CONTROLS_WIDTH
    } else {
        0.0
    };
    let leading_width = if controls_left {
        chrome::CONTROLS_WIDTH
    } else {
        chrome::leading_inset()
    };
    let names: Vec<(String, bool)> = app
        .ws
        .docs()
        .iter()
        .map(|d| (d.name(), d.dirty()))
        .collect();
    let documents: Vec<Document> = names
        .iter()
        .map(|(name, modified)| Document {
            name,
            modified: *modified,
        })
        .collect();
    let icon = app.icon(&ctx);
    let title = TitleBar {
        app: nexo_app::NAME,
        icon: Some(icon),
        documents: &documents,
        active: if app.home {
            None
        } else {
            app.ws.active_index()
        },
        labels: TitleLabels {
            home: tr("Home"),
            file: tr("File"),
            save: tr("Save"),
            undo: tr("Undo"),
            redo: tr("Redo"),
            new_document: tr("New project"),
            close_document: tr("Close"),
            search: tr("Search commands"),
            menu: tr("Main menu"),
        },
        quick_access: &[],
        controls_width,
        leading_width,
    };
    let out = ui
        .scope_builder(UiBuilder::new().max_rect(bar), |ui| {
            eng::title_bar_with(ui, look, &title, |ui, rect| {
                if chrome::drags_window(ndl) {
                    chrome::drag_area(ui, rect.with_max_x(rect.right() - controls_width))
                } else {
                    ui.interact(rect, ui.scope_id().with("nexo_title"), Sense::hover())
                }
            })
        })
        .inner;
    if ndl {
        chrome::controls(
            ui,
            if controls_left { bar } else { out.controls },
            &look.palette,
            mode,
        );
    }
    let anchor = |x: f32| pos2(x, bar.bottom() - 4.0);
    let at = |ui: &Ui, fallback: f32| ui.ctx().pointer_interact_pos().map_or(fallback, |p| p.x);
    match out.action {
        Some(TitleAction::Home) => app.home = true,
        Some(TitleAction::File) => {
            let x = at(ui, bar.left()) - 20.0;
            ui.data_mut(|d| d.insert_temp(file_menu_id().with("at"), anchor(x)));
            egui::Popup::toggle_id(&ctx, file_menu_id());
        }
        Some(TitleAction::Menu) => {
            let x = at(ui, bar.right());
            ui.data_mut(|d| d.insert_temp(app_menu_id().with("at"), anchor(x)));
            egui::Popup::toggle_id(&ctx, app_menu_id());
        }
        Some(TitleAction::NewDocument) => cmds.push(Cmd::New),
        Some(TitleAction::CloseDocument(i)) => {
            if let Some(id) = app.ws.docs().get(i).map(|d| d.id) {
                app.request_close(id);
            }
        }
        Some(TitleAction::Document(i)) => {
            app.ws.activate(i);
            app.home = false;
        }
        Some(TitleAction::Search) => cmds.push(Cmd::CommandSearch),
        Some(TitleAction::Save) => cmds.push(Cmd::Save),
        Some(TitleAction::Undo) => cmds.push(Cmd::Undo),
        Some(TitleAction::Redo) => cmds.push(Cmd::Redo),
        None => {}
    }
    title_menus(ui, look, cmds);
}

/// The File menu and the hamburger menu, opened from the title bar.
fn title_menus(ui: &mut Ui, look: &Look, cmds: &mut Vec<Cmd>) {
    let ctx = ui.ctx().clone();
    let at = |id: Id| {
        ctx.data(|d| d.get_temp::<egui::Pos2>(id.with("at")))
            .unwrap_or_default()
    };
    let popup = |id: Id| {
        menu::popup(
            egui::Popup::new(id, ctx.clone(), at(id), ui.layer_id())
                .kind(egui::PopupKind::Menu)
                .open_memory(None),
            look,
        )
    };
    let mac = cfg!(target_os = "macos");
    let item = |ui: &mut Ui, cmd: Cmd, cmds: &mut Vec<Cmd>| {
        let shortcut = cmd.shortcut_label(mac);
        let mut row = menu::Item::new(cmd.translated()).gutter().icon(cmd.icon());
        if let Some(s) = &shortcut {
            row = row.shortcut(s);
        }
        if menu::item(ui, look, &row).clicked() {
            cmds.push(cmd);
            ui.close();
        }
    };
    popup(file_menu_id()).show(|ui| {
        ui.set_min_width(menu::metric::MIN_WIDTH + 40.0);
        for cmd in [Cmd::New, Cmd::Open] {
            item(ui, cmd, cmds);
        }
        menu::separator(ui, look);
        for cmd in [
            Cmd::Save,
            Cmd::SaveAs,
            Cmd::ExportCsv,
            Cmd::Reload,
            Cmd::CloseDocument,
        ] {
            item(ui, cmd, cmds);
        }
        menu::separator(ui, look);
        item(ui, Cmd::Quit, cmds);
    });
    popup(app_menu_id()).show(|ui| {
        ui.set_min_width(menu::metric::MIN_WIDTH);
        for cmd in [
            Cmd::Preferences,
            Cmd::KeyboardShortcuts,
            Cmd::CheckForUpdates,
            Cmd::About,
        ] {
            item(ui, cmd, cmds);
        }
    });
}

fn toasts(ui: &mut Ui, app: &App, look: &Look) {
    let p = &look.palette;
    let full = ui.max_rect();
    let mut y = full.bottom() - layout::STATUS_BAR - 12.0;
    for toast in app.toasts.iter().rev() {
        let galley = ui.painter().layout(
            toast.text.clone(),
            eng::body(),
            color(p.text_primary),
            380.0,
        );
        let size = galley.size() + vec2(28.0, 18.0);
        let rect = Rect::from_min_size(pos2(full.right() - size.x - 16.0, y - size.y), size);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            Id::unique(("nexo-toast", toast.text.len())),
        ));
        painter.rect_filled(rect, 12.0, color(p.surface_overlay));
        painter.rect_stroke(
            rect,
            12.0,
            egui::Stroke::new(1.0, color(p.border_default)),
            egui::StrokeKind::Inside,
        );
        painter.galley(rect.min + vec2(14.0, 9.0), galley, color(p.text_primary));
        y = rect.top() - 8.0;
    }
}
