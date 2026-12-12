//! Text search: find text in the drawing and step through the matches.
//!
//! The search bar sits at the top of the canvas. Each change of the query runs FIND
//! (`find {find}`) over the current space; the current match is zoomed to (`zoom` object, then out
//! twice so its surroundings show) and selected (`select`), which highlights it. Closing the bar
//! clears the selection.

use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::icons::Icon;
use cadcraft_ui_egui::theme::Tokens;
use egui::{Rect, Stroke, vec2};

use crate::{TARGET, run, widgets};

#[derive(Default)]
pub(crate) struct Search {
    query: String,
    /// The query the matches are for.
    searched: String,
    replacement: String,
    report: Option<String>,
    /// Handles (hex) of the objects holding the text, in drawing order.
    matches: Vec<serde_json::Value>,
    current: usize,
    /// The field still has to take the keyboard focus (just opened).
    focus: bool,
    error: Option<String>,
}

impl Search {
    /// Open the bar with the keyboard up, keeping the last query.
    pub(crate) fn open(&mut self) {
        self.focus = true;
    }

    /// Close the bar: the highlight goes.
    pub(crate) fn close(&mut self, app: &mut CadApp) {
        if !self.matches.is_empty() {
            run(app, "select", serde_json::json!({"clear": true}));
        }
        self.matches.clear();
        self.searched.clear();
        self.report = None;
    }

    /// The bar. Returns its rect (touches there are its own) and whether it stays open.
    pub(crate) fn show(&mut self, app: &mut CadApp, ctx: &egui::Context) -> (Option<Rect>, bool) {
        let tokens = Tokens::get();
        let Some(canvas) = app.canvas.rect else { return (None, true) };
        let width = canvas.width() - 24.0;
        let (mut step, mut close) = (0_isize, false);
        let mut replace = None;
        let response = egui::Area::new(egui::Id::unique("touch_search")).order(egui::Order::Foreground).fixed_pos(canvas.min + vec2(12.0, 10.0)).show(ctx, |ui| {
            egui::Frame::NONE.fill(tokens.panel).stroke(Stroke::new(1.0, tokens.border)).corner_radius(14.0).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(width - 20.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let field_width = (ui.available_width() - 3.0 * TARGET - 56.0).max(80.0);
                    let field = egui::TextEdit::singleline(&mut self.query)
                        .hint_text(t("Find text in the drawing"))
                        .font(egui::FontId::proportional(16.0))
                        .desired_width(field_width)
                        .margin(egui::Margin::symmetric(8, 8));
                    let field = ui.add(field);
                    if std::mem::take(&mut self.focus) {
                        field.request_focus();
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        step = 1;
                    }
                    let count = if self.matches.is_empty() { String::new() } else { format!("{}/{}", self.current + 1, self.matches.len()) };
                    ui.add_sized(vec2(52.0, TARGET), egui::Label::new(egui::RichText::new(count).size(13.0).color(tokens.text_dim)));
                    if widgets::bar_icon(ui, Icon::ChevronUp, "Previous match").clicked() {
                        step = -1;
                    }
                    if widgets::bar_icon(ui, Icon::ChevronDown, "Next match").clicked() {
                        step = 1;
                    }
                    close = widgets::bar_icon(ui, Icon::Close, "Close search").clicked();
                });
                ui.collapsing(t("Replace text"), |ui| {
                    let label = ui.label(t("Replacement text"));
                    ui.text_edit_singleline(&mut self.replacement).labelled_by(label.id);
                    ui.add_enabled_ui(!self.matches.is_empty() && self.query.trim() == self.searched, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if widgets::chip(ui, "Replace in object").clicked() { replace = Some(false); }
                            if widgets::chip(ui, "Replace all").clicked() { replace = Some(true); }
                        });
                    });
                    if let Some(report) = &self.report {
                        let label = ui.label(report);
                        ctx.accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
                    }
                });
                let note = match (&self.error, self.searched.is_empty(), self.matches.len()) {
                    (Some(e), ..) => Some(e.clone()),
                    (None, false, 0) => Some(t("No text matches.").to_owned()),
                    _ => None,
                };
                if let Some(note) = note {
                    ui.label(egui::RichText::new(note).size(13.0).color(tokens.text_dim));
                }
            });
        });
        if close {
            self.close(app);
            return (Some(response.response.rect), false);
        }
        let query = self.query.trim().to_owned();
        if let Some(all) = replace {
            let handles = if all { self.matches.as_slice() } else { self.matches.get(self.current..=self.current).unwrap_or_default() };
            let mut writable = Vec::new();
            if let Some(doc) = app.session.try_doc() {
                for handle in handles {
                    if let Some(entity) = handle.as_str().and_then(cadcraft_doc::Handle::parse_hex).and_then(|h| doc.entity(h))
                        && !doc.layer(&entity.common.layer).is_some_and(|layer| layer.locked) {
                        writable.push(handle);
                    }
                }
            }
            let skipped = handles.len() - writable.len();
            match app.run("find", serde_json::json!({"find":query, "replace":self.replacement, "handles":writable})) {
                Ok(result) => {
                    self.search(app, &query);
                    self.report = Some(t("Replaced {n} occurrences. Locked objects skipped: {locked}.")
                        .replace("{n}", &result["total"].to_string()).replace("{locked}", &skipped.to_string()));
                }
                Err(e) => self.error = Some(e),
            }
        } else if query != self.searched {
            self.report = None;
            self.search(app, &query);
        } else if step != 0 && !self.matches.is_empty() {
            let n = self.matches.len() as isize;
            self.current = usize::try_from((self.current as isize + step).rem_euclid(n)).unwrap_or(0);
            self.go_to_current(app);
        }
        (Some(response.response.rect), true)
    }

    fn search(&mut self, app: &mut CadApp, query: &str) {
        self.searched = query.to_owned();
        self.current = 0;
        self.error = None;
        let had = !self.matches.is_empty();
        self.matches.clear();
        if query.is_empty() {
            if had {
                run(app, "select", serde_json::json!({"clear": true}));
            }
            return;
        }
        match app.run("find", serde_json::json!({"find": query})) {
            Ok(v) => {
                self.matches = v.get("matches").and_then(serde_json::Value::as_array).map(|m| m.iter().filter_map(|m| m.get("handle").cloned()).collect()).unwrap_or_default();
                if self.matches.is_empty() {
                    if had {
                        run(app, "select", serde_json::json!({"clear": true}));
                    }
                } else {
                    self.go_to_current(app);
                }
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Show the current match: zoom to it with some room around, and select it.
    fn go_to_current(&self, app: &mut CadApp) {
        let Some(handle) = self.matches.get(self.current) else { return };
        run(app, "zoom", serde_json::json!({"mode": "object", "handles": [handle]}));
        for _ in 0..2 {
            run(app, "zoom", serde_json::json!({"mode": "out"}));
        }
        run(app, "select", serde_json::json!({"handles": [handle]}));
    }
}
