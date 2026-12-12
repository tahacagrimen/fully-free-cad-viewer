//! Text search: find text in the drawing and step through the matches.
//!
//! The search bar takes the top row's place. Each change of the query runs FIND (`find {find}`)
//! over the current space; the current match is zoomed to (`zoom` object, then out twice so its
//! surroundings show) and selected (`select`), which highlights it. Closing the bar clears the
//! selection.

use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::i18n::t;
use egui::{Rect, pos2, vec2};

use crate::glyphs::Glyph;
use crate::theme::Palette;
use crate::widgets::{self, Tone};
use crate::{TARGET, run};

#[derive(Default)]
pub(crate) struct Search {
    query: String,
    /// The query the matches are for.
    searched: String,
    replacing: bool,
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

    /// The bar, with its top edge at `top`. Returns its rect (touches there are its own) and
    /// whether it stays open.
    pub(crate) fn show(&mut self, app: &mut CadApp, ctx: &egui::Context, top: f32) -> (Rect, bool) {
        let p = Palette::get();
        let safe = ctx.content_rect();
        let width = (safe.width() - 2.0 * crate::GAP).clamp(1.0, 560.0);
        let (mut step, mut close) = (0_isize, false);
        let mut replace = None;
        let area = egui::Area::new(egui::Id::unique("touch_search"))
            .order(egui::Order::Middle)
            .fixed_pos(pos2(safe.center().x - width / 2.0, top))
            .constrain(false)
            .fade_in(false);
        let response = area.show(ctx, |ui| {
            let backdrop = ui.painter().add(egui::Shape::Noop);
            let frame = egui::Frame::NONE.inner_margin(6).show(ui, |ui| {
                ui.set_width(width - 12.0);
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                ui.horizontal(|ui| {
                    let room = ui.available_width() - TARGET - 4.0;
                    let field = ui.allocate_ui(vec2(room, TARGET), |ui| {
                        widgets::field_with(ui, Some(Glyph::Search), &mut self.query, "Find text in the drawing", "Find text in the drawing")
                    });
                    let field = field.inner;
                    if std::mem::take(&mut self.focus) {
                        field.request_focus();
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        step = 1;
                    }
                    close = widgets::close_button(ui, "Close search").clicked();
                });
                if !self.searched.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        let (note, ink) = match &self.error {
                            Some(e) => (e.clone(), p.danger),
                            None if self.matches.is_empty() => (t("No text matches.").to_owned(), p.text_dim),
                            None => {
                                let of = t("{n} of {total}").replace("{n}", &(self.current + 1).to_string());
                                (of.replace("{total}", &self.matches.len().to_string()), p.text_dim)
                            }
                        };
                        widgets::announce(ui, &note, ink);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled_ui(!self.matches.is_empty(), |ui| {
                                if widgets::icon_button(ui, Glyph::Down, "Next match").clicked() {
                                    step = 1;
                                }
                                if widgets::icon_button(ui, Glyph::Up, "Previous match").clicked() {
                                    step = -1;
                                }
                                if widgets::icon_toggle(ui, Glyph::Replace, "Replace text", Some(self.replacing)).clicked() {
                                    self.replacing = !self.replacing;
                                }
                            });
                        });
                    });
                }
                if self.replacing && !self.searched.is_empty() {
                    widgets::field(ui, &mut self.replacement, "Replacement text", "Replacement text");
                    ui.add_enabled_ui(!self.matches.is_empty() && self.query.trim() == self.searched, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if widgets::pill(ui, None, "Replace in object", Tone::Quiet).clicked() {
                                replace = Some(false);
                            }
                            if widgets::pill(ui, None, "Replace all", Tone::Main).clicked() {
                                replace = Some(true);
                            }
                        });
                    });
                }
                if let Some(report) = &self.report {
                    widgets::announce(ui, report, p.text_dim);
                }
            });
            widgets::surface_into(ui.painter(), backdrop, frame.response.rect, 24.0);
        });
        let rect = response.response.rect;
        if close {
            self.close(app);
            return (rect, false);
        }
        let query = self.query.trim().to_owned();
        if let Some(all) = replace {
            let handles = if all { self.matches.as_slice() } else { self.matches.get(self.current..=self.current).unwrap_or_default() };
            let mut writable = Vec::new();
            if let Some(doc) = app.session.try_doc() {
                for handle in handles {
                    if let Some(entity) = handle.as_str().and_then(cadcraft_doc::Handle::parse_hex).and_then(|h| doc.entity(h))
                        && !doc.layer(&entity.common.layer).is_some_and(|layer| layer.locked)
                    {
                        writable.push(handle);
                    }
                }
            }
            let skipped = handles.len() - writable.len();
            match app.run("find", serde_json::json!({"find":query, "replace":self.replacement, "handles":writable})) {
                Ok(result) => {
                    self.search(app, &query);
                    self.report = Some(
                        t("Replaced {n} occurrences. Locked objects skipped: {locked}.")
                            .replace("{n}", &result["total"].to_string())
                            .replace("{locked}", &skipped.to_string()),
                    );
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
        (rect, true)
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
                self.matches = v
                    .get("matches")
                    .and_then(serde_json::Value::as_array)
                    .map(|m| m.iter().filter_map(|m| m.get("handle").cloned()).collect())
                    .unwrap_or_default();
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
