//! Bottom sheets: the layer list and the model/layout switcher.

use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::icons::{self, Icon};
use cadcraft_ui_egui::theme::Tokens;
use egui::{Align2, FontId, pos2, vec2};

use crate::{TARGET, run, widgets};

/// What the layer sheet shows for one layer.
struct Row {
    name: String,
    visible: bool,
    current: bool,
    color: egui::Color32,
}

/// The layer sheet: each layer with its colour and a bulb that shows whether it is drawn; a tap
/// turns it off, or back on (thawing it if it was frozen). Returns false when it should close.
pub(crate) fn layers(app: &mut CadApp, ctx: &egui::Context, safe: egui::Rect) -> bool {
    let tokens = Tokens::get();
    let current = app.session.try_doc().map(|d| d.header.str("CLAYER", "0")).unwrap_or_default();
    let rows: Vec<Row> = app
        .session
        .doc()
        .map(|d| {
            d.layers
                .iter()
                .map(|l| {
                    let rgb = l.color.resolve(cadcraft_color::Color::Index(7), cadcraft_color::Color::Index(7));
                    Row {
                        current: l.name.eq_ignore_ascii_case(&current),
                        name: l.name.clone(),
                        visible: l.on && !l.frozen,
                        color: egui::Color32::from_rgb(rgb.0, rgb.1, rgb.2),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let shown = rows.iter().filter(|r| r.visible).count();
    let mut show_all = false;
    let mut toggled: Option<&Row> = None;
    let mut action = None;
    let mut previous = false;
    let can_restore = app.session.try_doc().is_some_and(|d| !d.header.str("CADCRAFT_LAYERP", "").is_empty());
    let keep = widgets::sheet(
        ctx,
        "touch_layers",
        safe,
        "Layers",
        |ui| {
            show_all = widgets::chip(ui, "Show all").clicked();
            if can_restore {
                previous = widgets::chip(ui, "Previous").clicked();
            }
        },
        |ui| {
            let summary = t("{shown} of {total} shown").replace("{shown}", &shown.to_string()).replace("{total}", &rows.len().to_string());
            ui.label(egui::RichText::new(summary).size(13.0).color(tokens.text_dim));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for row in &rows {
                    let (rect, response) = widgets::row(ui, 50.0, &row.name, Some(row.visible));
                    let painter = ui.painter_at(rect);
                    painter.circle_filled(pos2(rect.min.x + 14.0, rect.center().y), 7.0, row.color);
                    let ink = if row.visible { tokens.text } else { tokens.text_faint };
                    painter.text(pos2(rect.min.x + 34.0, rect.center().y), Align2::LEFT_CENTER, &row.name, FontId::proportional(16.0), ink);
                    let bulb = egui::Rect::from_center_size(pos2(rect.max.x - 20.0, rect.center().y), vec2(24.0, 24.0));
                    icons::paint(&painter, bulb, if row.visible { Icon::Bulb } else { Icon::BulbOff }, !row.visible);
                    if response.clicked() {
                        toggled = Some(row);
                    }
                    ui.push_id(&row.name, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if widgets::chip(ui, "Show only").clicked() {
                                action = Some(("layiso", &row.name));
                            }
                            if row.current {
                                ui.label(t("Current layer"));
                            } else if widgets::chip(ui, "Make current").clicked() {
                                action = Some(("layer.current", &row.name));
                            }
                        });
                    });
                }
            });
        },
    );
    if previous {
        run(app, "layerp", serde_json::json!({}));
    }
    if let Some((id, name)) = action {
        run(app, id, serde_json::json!({"name": name}));
    }
    if show_all {
        run(app, "layon", serde_json::json!({"thaw": true}));
    }
    if let Some(row) = toggled {
        let params = if row.visible {
            serde_json::json!({"name": row.name, "on": false})
        } else {
            serde_json::json!({"name": row.name, "on": true, "frozen": false})
        };
        run(app, "layer.set", params);
    }
    keep
}

/// The model / layout switcher. Returns false when it should close.
pub(crate) fn layouts(app: &mut CadApp, ctx: &egui::Context, safe: egui::Rect, bookmarks: &mut crate::bookmarks::Bookmarks) -> bool {
    let tokens = Tokens::get();
    let current = app.session.state().map(|d| d.space.clone()).unwrap_or_default();
    let mut names: Vec<(String, i64)> =
        app.session.doc().map(|d| d.layouts.iter().map(|l| (l.name.clone(), i64::from(l.tab_order))).collect()).unwrap_or_default();
    names.sort_by_key(|(_, order)| *order);
    let mut pick: Option<String> = None;
    let mut restored = false;
    let mut keep = widgets::sheet(
        ctx,
        "touch_layouts",
        safe,
        "Layouts",
        |_| {},
        |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.collapsing(t("Bookmarks"), |ui| {
                    restored = bookmarks.show(app, ui);
                });
                let model = matches!(current, cadcraft_doc::Space::Model);
                if choice(ui, &tokens, t("Model"), model) {
                    pick = Some("Model".into());
                }
                for (name, _) in &names {
                    let shown = matches!(&current, cadcraft_doc::Space::Paper(n) if n == name);
                    if choice(ui, &tokens, name, shown) {
                        pick = Some(name.clone());
                    }
                }
            });
        },
    );
    if restored {
        return false;
    }
    if let Some(name) = pick {
        run(app, "layout.set", serde_json::json!({"name": name}));
        keep = false;
    }
    keep
}

/// One row of a single-choice list, with a check mark on the current entry. True when tapped.
fn choice(ui: &mut egui::Ui, tokens: &Tokens, label: &str, current: bool) -> bool {
    let (rect, response) = widgets::row(ui, TARGET + 6.0, label, Some(current));
    let painter = ui.painter_at(rect);
    let ink = if current { tokens.accent } else { tokens.text };
    painter.text(pos2(rect.min.x + 8.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(16.0), ink);
    if current {
        widgets::check(&painter, pos2(rect.max.x - 18.0, rect.center().y), tokens.accent);
    }
    response.clicked()
}

/// Display options: the grid and a white or dark drawing background. Returns false when it
/// should close.
pub(crate) fn more(
    app: &mut CadApp,
    ctx: &egui::Context,
    safe: egui::Rect,
    counts: &mut Option<Result<serde_json::Value, String>>,
    tool: &mut Option<crate::Tool>,
) -> bool {
    let grid = app.session.settings.gridmode;
    let white = app.options.model_background == Some(egui::Color32::WHITE);
    let (mut toggle_grid, mut toggle_white) = (false, false);
    let keep = widgets::sheet(
        ctx,
        "touch_more",
        safe,
        "More",
        |_| {},
        |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (undo, redo) = app.session.try_state().map(|s| (!s.undo.is_empty(), !s.redo.is_empty())).unwrap_or_default();
                    for (enabled, label, command) in [(undo, "Undo", "u"), (redo, "Redo", "redo")] {
                        if ui.add_enabled(enabled, egui::Button::new(t(label)).min_size(vec2(TARGET, TARGET))).clicked() {
                            run(app, command, serde_json::json!({}));
                            *counts = None;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if widgets::chip(ui, "Markup").clicked() {
                        *tool = Some(crate::Tool::Markup);
                    }
                    if widgets::chip(ui, "Media notes").clicked() {
                        *tool = Some(crate::Tool::Media);
                    }
                    if widgets::chip(ui, "Edit objects").clicked() {
                        *tool = Some(crate::Tool::Edit);
                    }
                });
                toggle_grid = widgets::switch_row(ui, "Grid", grid);
                toggle_white = widgets::switch_row(ui, "White background", white);
                if widgets::chip(ui, "Count blocks").clicked() {
                    *counts = Some(app.run("countlist", serde_json::json!({"space": "current", "nested": true})));
                }
                match counts.as_ref() {
                    Some(Ok(report)) => {
                        let total = report["total"].as_u64().unwrap_or_default();
                        let label = ui.label(t("Block references in this space: {n}").replace("{n}", &total.to_string()));
                        ctx.accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
                        if report["truncated"] == true {
                            ui.label(t("Counts are partial because the nesting limit was reached."));
                        }
                        if let Some(blocks) = report["blocks"].as_object() {
                            for (name, count) in blocks {
                                ui.label(format!("{name}   {count}"));
                            }
                        }
                    }
                    Some(Err(error)) => {
                        ui.label(error);
                    }
                    None => {}
                }
            });
        },
    );
    if toggle_grid {
        run(app, "grid", serde_json::json!({"on": !grid}));
    }
    if toggle_white {
        // Null puts back the theme's own drawing-area colour.
        let colour = if white { serde_json::Value::Null } else { serde_json::json!("#ffffff") };
        run(app, "options", serde_json::json!({"modelBackground": colour}));
    }
    keep
}
