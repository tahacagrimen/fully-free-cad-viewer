//! The layer list, the views (model, layouts and bookmarks) and the "More" sheet.

use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::icons::describe_control;
use egui::{Rect, Sense, Vec2, pos2, vec2};

use crate::glyphs::{self, Glyph};
use crate::sheet::{Sheet, Shown};
use crate::theme::{self, Palette, Weight};
use crate::widgets::{self, End, Row, Tone};
use crate::{TARGET, bookmarks, run, settings};

/// The layer sheet's name, for closing it from outside.
pub(crate) const LAYERS: &str = "touch_layers";
/// With more layers than this the list gets a search field.
const MANY: usize = 10;

/// A report of COUNTLIST, or why there is none.
pub(crate) type Counts = Result<serde_json::Value, String>;

/// What the layer sheet shows for one layer.
struct Layer {
    name: String,
    visible: bool,
    current: bool,
    locked: bool,
    color: egui::Color32,
}

fn read(app: &CadApp) -> Vec<Layer> {
    let Ok(doc) = app.session.doc() else { return Vec::new() };
    let current = doc.header.str("CLAYER", "0");
    let canvas = cadcraft_ui_egui::theme::Tokens::get().canvas;
    let canvas = cadcraft_color::Rgb(canvas.r(), canvas.g(), canvas.b());
    let white = cadcraft_color::Color::Index(7);
    let layers = doc.layers.iter().map(|l| {
        // As the drawing shows it: colour 7 is black on a white background.
        let rgb = cadcraft_color::display_rgb(l.color.resolve(white, white), l.color == white, canvas);
        Layer {
            current: l.name.eq_ignore_ascii_case(&current),
            name: l.name.clone(),
            visible: l.on && !l.frozen,
            locked: l.locked,
            color: egui::Color32::from_rgb(rgb.0, rgb.1, rgb.2),
        }
    });
    layers.collect()
}

/// The layer sheet: each layer with its colour and an eye that hides it or shows it (thawing it if
/// it was frozen). A tap on the name opens what else can be done with the layer.
#[derive(Default)]
pub(crate) struct Layers {
    query: String,
    open: Option<String>,
}

impl Layers {
    pub(crate) fn show(&mut self, app: &mut CadApp, ctx: &egui::Context) -> Shown {
        let layers = read(app);
        let visible = layers.iter().filter(|l| l.visible).count();
        let can_restore = app.session.try_doc().is_some_and(|d| !d.header.str("CADCRAFT_LAYERP", "").is_empty());
        let mut command = None;
        let shown = Sheet::new(LAYERS, t("Layers")).see_through().show(
            ctx,
            |_| {},
            |ui| {
                if layers.len() > MANY {
                    widgets::field_with(ui, Some(Glyph::Search), &mut self.query, "Search layers", "Search layers");
                }
                let mut pills = |ui: &mut egui::Ui| {
                    let all = ui.add_enabled_ui(visible < layers.len(), |ui| widgets::pill(ui, None, "Show all", Tone::Quiet));
                    if all.inner.clicked() {
                        command = Some(("layon", serde_json::json!({"thaw": true})));
                    }
                    if can_restore && widgets::pill(ui, Some(Glyph::Undo), "Previous", Tone::Quiet).clicked() {
                        command = Some(("layerp", serde_json::json!({})));
                    }
                };
                ui.horizontal(|ui| {
                    let summary =
                        t("{shown} of {total} shown").replace("{shown}", &visible.to_string()).replace("{total}", &layers.len().to_string());
                    ui.add_space(6.0);
                    ui.label(theme::text(summary, 14.0, Weight::Medium, Palette::get().text_dim));
                    if !can_restore {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), &mut pills);
                    }
                });
                // Both buttons and the summary don't fit side by side in every language.
                if can_restore {
                    ui.horizontal(&mut pills);
                }
                let wanted = self.query.trim().to_lowercase();
                let matching: Vec<&Layer> = layers.iter().filter(|l| wanted.is_empty() || l.name.to_lowercase().contains(&wanted)).collect();
                if matching.is_empty() {
                    widgets::note(ui, t("No layers match your search."));
                    return;
                }
                widgets::group(ui, |ui| {
                    for layer in matching {
                        let open = self.open.as_deref() == Some(&layer.name);
                        ui.push_id(&layer.name, |ui| {
                            let (name, eye) = layer_row(ui, layer, open);
                            if name {
                                self.open = (!open).then(|| layer.name.clone());
                            }
                            if eye {
                                let params = if layer.visible {
                                    serde_json::json!({"name": layer.name, "on": false})
                                } else {
                                    serde_json::json!({"name": layer.name, "on": true, "frozen": false})
                                };
                                command = Some(("layer.set", params));
                            }
                            if open && let Some(id) = layer_actions(ui, layer) {
                                command = Some((id, serde_json::json!({"name": layer.name})));
                            }
                        });
                    }
                });
            },
        );
        if let Some((id, params)) = command {
            run(app, id, params);
            ctx.request_repaint();
        }
        shown
    }
}

/// A layer's colour, name and eye. Returns whether the name and the eye were tapped.
fn layer_row(ui: &mut egui::Ui, layer: &Layer, open: bool) -> (bool, bool) {
    let p = Palette::get();
    let (rect, response) = widgets::plain_row(ui, 54.0, 50.0);
    let swatch = Rect::from_center_size(pos2(rect.min.x + 26.0, rect.center().y), vec2(20.0, 20.0));
    let shown = if layer.visible { layer.color } else { layer.color.gamma_multiply(0.45) };
    ui.painter().rect(swatch, 6.0, shown, egui::Stroke::new(1.0, p.faint), egui::StrokeKind::Inside);
    let left = rect.min.x + 50.0;
    let room = rect.max.x - 60.0 - left;
    let ink = if layer.visible { p.text } else { p.text_dim };
    let name = theme::line(ui.painter(), &layer.name, 16.5, if layer.current { Weight::Semibold } else { Weight::Regular }, ink, room);
    let note = match (layer.current, layer.locked) {
        (true, true) => format!("{}  ·  {}", t("Current layer"), t("Locked")),
        (true, false) => t("Current layer").to_owned(),
        (false, true) => t("Locked").to_owned(),
        (false, false) => String::new(),
    };
    if note.is_empty() {
        ui.painter().galley(pos2(left, rect.center().y - name.size().y / 2.0), name, ink);
    } else {
        ui.painter().galley(pos2(left, rect.center().y - name.size().y + 1.0), name, ink);
        let note = theme::line(ui.painter(), &note, 12.5, Weight::Regular, p.text_dim, room);
        ui.painter().galley(pos2(left, rect.center().y + 3.0), note, p.text_dim);
    }
    describe_control(ui, &response, &layer.name, Some(open), false);
    let spot = Rect::from_center_size(pos2(rect.max.x - 30.0, rect.center().y), vec2(52.0, TARGET));
    let eye = ui.interact(spot, response.id.with("eye"), Sense::click());
    if eye.is_pointer_button_down_on() {
        ui.painter().circle_filled(spot.center(), 19.0, p.press);
    }
    let (glyph, ink) = if layer.visible { (Glyph::Eye, p.tint) } else { (Glyph::EyeOff, p.text_dim) };
    glyphs::paint(ui.painter(), spot.center(), 23.0, glyph, ink);
    let label = t("Show layer {name}").replace("{name}", &layer.name);
    describe_control(ui, &eye, &label, Some(layer.visible), false);
    (response.clicked(), eye.clicked())
}

/// What else can be done with a layer, as a command.
fn layer_actions(ui: &mut egui::Ui, layer: &Layer) -> Option<&'static str> {
    let mut picked = None;
    let frame = egui::Frame::NONE.inner_margin(egui::Margin { left: 46, right: 8, top: 0, bottom: 10 });
    frame.show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if widgets::pill(ui, Some(Glyph::Eye), "Show only", Tone::Quiet).clicked() {
                picked = Some("layiso");
            }
            if !layer.current && widgets::pill(ui, Some(Glyph::Pen), "Make current", Tone::Quiet).clicked() {
                picked = Some("layer.current");
            }
        })
    });
    picked
}

/// Model, the layouts and the bookmarks. Returns whether it stays open, and whether the drawing
/// must be fitted to the screen (another space was chosen).
pub(crate) fn views(app: &mut CadApp, ctx: &egui::Context, bookmarks: &mut bookmarks::Bookmarks) -> (bool, bool) {
    const ID: &str = "touch_views";
    let current = app.session.state().map(|d| d.space.clone()).unwrap_or_default();
    let mut names: Vec<(String, i64)> =
        app.session.doc().map(|d| d.layouts.iter().map(|l| (l.name.clone(), i64::from(l.tab_order))).collect()).unwrap_or_default();
    names.sort_by_key(|(_, order)| *order);
    let mut pick: Option<String> = None;
    let mut restored = false;
    let shown = Sheet::new(ID, t("Views")).show(
        ctx,
        |_| {},
        |ui| {
            widgets::group(ui, |ui| {
                if Row::new("Model").glyph(Glyph::Model).end(End::Check(!current.is_paper())).show(ui).clicked() {
                    pick = Some("Model".into());
                }
            });
            if !names.is_empty() {
                widgets::heading(ui, "Layouts");
                widgets::group(ui, |ui| {
                    for (name, _) in &names {
                        if Row::named(name).glyph(Glyph::Sheets).end(End::Check(current.layout() == Some(name))).show(ui).clicked() {
                            pick = Some(name.clone());
                        }
                    }
                });
            }
            widgets::heading(ui, "Bookmarks");
            restored = bookmarks.show(app, ui);
        },
    );
    let mut fit = false;
    if let Some(name) = pick {
        if name != current.tab_name() {
            run(app, "layout.set", serde_json::json!({"name": name}));
            fit = true;
        }
        Sheet::dismiss(ctx, ID);
    }
    if restored {
        Sheet::dismiss(ctx, ID);
    }
    (shown.open, fit)
}

/// A square button of the "More" sheet: an icon over a label on a card.
fn tile(ui: &mut egui::Ui, glyph: Glyph, label: &str, width: f32) -> bool {
    let p = Palette::get();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 96.0), Sense::click());
    ui.painter().rect_filled(rect, 18.0, p.sheet_card);
    if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 18.0, p.press);
    }
    glyphs::paint(ui.painter(), rect.center() - vec2(0.0, 17.0), 27.0, glyph, p.tint);
    let text = theme::two_lines(ui.painter(), t(label), 13.5, Weight::Medium, p.text, width - 12.0);
    ui.painter().galley(pos2(rect.center().x, rect.center().y + 20.0 - text.size().y / 2.0), text, p.text);
    describe_control(ui, &response, label, None, false);
    response.clicked()
}

/// The other tools, display options and the block count. Returns whether it stays open.
pub(crate) fn more(app: &mut CadApp, ctx: &egui::Context, counts: &mut Option<Counts>, tool: &mut Option<crate::Tool>) -> bool {
    let grid = app.session.settings.gridmode;
    let white = settings::white(app);
    let (mut toggle_grid, mut toggle_white, mut count) = (false, false, false);
    let counting = counts.is_some();
    let title = if counting { t("Block count") } else { t("More") };
    let shown = Sheet::new("touch_more", title).fits().back(counting).show(
        ctx,
        |_| {},
        |ui| {
            if let Some(counts) = counts.as_ref() {
                block_counts(ui, counts);
                return;
            }
            let width = (ui.available_width() - 20.0) / 3.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(10.0);
                for (glyph, label, picked) in [
                    (Glyph::Trim, "Edit objects", crate::Tool::Edit),
                    (Glyph::Mic, "Media notes", crate::Tool::Media),
                    (Glyph::Search, "Find", crate::Tool::Find),
                ] {
                    if tile(ui, glyph, label, width) {
                        *tool = Some(picked);
                    }
                }
            });
            widgets::heading(ui, "Display");
            widgets::group(ui, |ui| {
                toggle_grid = Row::new("Grid").glyph(Glyph::Grid).end(End::Switch(grid)).show(ui).clicked();
                toggle_white = Row::new("White background").glyph(Glyph::Contrast).end(End::Switch(white)).show(ui).clicked();
            });
            widgets::heading(ui, "Drawing");
            widgets::group(ui, |ui| {
                count = Row::new("Count blocks").glyph(Glyph::Blocks).end(End::Forward).show(ui).clicked();
            });
        },
    );
    if shown.back {
        *counts = None;
    }
    if count {
        *counts = Some(app.run("countlist", serde_json::json!({"space": "current", "nested": true})));
    }
    if toggle_grid {
        run(app, "grid", serde_json::json!({"on": !grid}));
    }
    if toggle_white {
        settings::set_white(app, !white);
    }
    if shown.back || count || toggle_grid || toggle_white {
        ctx.request_repaint();
    }
    shown.open
}

fn block_counts(ui: &mut egui::Ui, counts: &Counts) {
    let p = Palette::get();
    let report = match counts {
        Ok(report) => report,
        Err(error) => return widgets::announce(ui, error, p.danger),
    };
    let total = report["total"].as_u64().unwrap_or_default();
    widgets::announce(ui, &t("Block references in this space: {n}").replace("{n}", &total.to_string()), p.text_dim);
    if report["truncated"] == true {
        widgets::note(ui, t("Counts are partial because the nesting limit was reached."));
    }
    let Some(blocks) = report["blocks"].as_object().filter(|b| !b.is_empty()) else { return };
    widgets::group(ui, |ui| {
        for (name, count) in blocks {
            Row::named(name).value(count.to_string()).show(ui);
        }
    });
}
