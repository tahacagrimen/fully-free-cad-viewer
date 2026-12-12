//! Touch input for annotations and object editing. Geometry and undo belong to the engine.

use cadcraft_engine::geom::Vec2;
use cadcraft_ui_egui::{CadApp, i18n::t, theme::Tokens};
use egui::{Rect, Stroke};
use serde_json::json;

use crate::widgets;

#[derive(Default)]
pub(crate) struct Drafting {
    tool: &'static str,
    first: Option<(Vec2, Option<String>)>,
    text: String,
    message: String,
}

const MARKUP: &[(&str, &str)] = &[
    ("line", "Line"),
    ("arrow", "Arrow"),
    ("rectangle", "Rectangle"),
    ("ellipse", "Ellipse"),
    ("text", "Text"),
    ("leader", "Leader"),
    ("cloud", "Revision cloud"),
    ("freehand", "Freehand"),
];
impl Drafting {
    pub(crate) fn start(&mut self) {
        *self = Self { tool: "line", ..Default::default() };
    }

    pub(crate) fn freehand(&self) -> bool {
        self.tool == "freehand"
    }

    fn hint(&self) -> &'static str {
        match (self.tool, self.first.is_some()) {
            ("freehand", _) => "Draw a stroke with one finger.",
            ("text", _) => "Enter a note and tap its position.",
            ("leader", false) => "Enter a note and tap the arrow tip.",
            ("leader", true) => "Tap the note position.",
            (_, false) => "Tap the first point.",
            (_, true) => "Tap the second point.",
        }
    }

    pub(crate) fn show(&mut self, app: &CadApp, ctx: &egui::Context, stroke: &[egui::Pos2]) -> (Option<Rect>, bool) {
        let Some(canvas) = app.canvas.rect else { return (None, true) };
        let tokens = Tokens::get();
        let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("drafting_marks"))).with_clip_rect(canvas);
        if let (Some((p, _)), Some(xf)) = (&self.first, app.canvas.xf) {
            paint.circle_stroke(xf.to_screen(*p), 7.0, Stroke::new(2.0, tokens.snap));
        }
        if self.freehand() && stroke.len() > 1 {
            paint.line(stroke.to_vec(), Stroke::new(2.0, tokens.snap));
        }
        let mut keep = true;
        let card = egui::Area::new(egui::Id::unique("drafting_card"))
            .order(egui::Order::Foreground)
            .fixed_pos(canvas.min + egui::vec2(8.0, 6.0))
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(tokens.panel).inner_margin(7).corner_radius(10).show(ui, |ui| {
                    ui.set_width((canvas.width() - 30.0).max(1.0));
                    ui.horizontal_wrapped(|ui| {
                        let tools = MARKUP;
                        let name = tools.iter().find(|(id, _)| *id == self.tool).map(|(_, label)| *label).unwrap_or("");
                        egui::ComboBox::from_id_salt("drafting_mode").selected_text(t(name)).show_ui(ui, |ui| {
                            for &(id, label) in tools {
                                if ui.selectable_value(&mut self.tool, id, t(label)).changed() {
                                    self.first = None;
                                    self.message.clear();
                                }
                            }
                        });
                        if self.first.is_some() && widgets::chip(ui, "Start over").clicked() {
                            self.first = None;
                        }
                        if widgets::chip(ui, "Done").clicked() {
                            keep = false;
                        }
                    });
                    if matches!(self.tool, "text" | "leader") {
                        let label = ui.label(t("Note"));
                        ui.text_edit_singleline(&mut self.text).labelled_by(label.id);
                    }
                    ui.label(t(self.hint()));
                    if !self.message.is_empty() {
                        let r = ui.label(&self.message);
                        ctx.accesskit_node_builder(r.id, |n| n.set_live(egui::accesskit::Live::Polite));
                    }
                });
            });
        (Some(card.response.rect), keep)
    }

    pub(crate) fn tap(&mut self, app: &mut CadApp, at: egui::Pos2) {
        let Some(xf) = app.canvas.xf else { return };
        let world = xf.to_world(at);
        let result = self.mark(app, world);
        self.report(result);
    }

    fn report(&mut self, result: Result<bool, String>) {
        match result {
            Ok(true) => {
                self.first = None;
                self.message = t("Applied.").into();
            }
            Ok(false) => self.message.clear(),
            Err(error) => self.message = error,
        }
    }

    pub(crate) fn stroke(&mut self, app: &mut CadApp, positions: &[egui::Pos2]) {
        let Some(xf) = app.canvas.xf else { return };
        let points = positions.iter().map(|p| xf.to_world(*p)).collect::<Vec<_>>();
        let result = app.run("markup", json!({"kind":"freehand","points":points})).map(|_| true);
        self.report(result);
    }

    fn mark(&mut self, app: &mut CadApp, point: Vec2) -> Result<bool, String> {
        if self.freehand() {
            return Ok(false);
        }
        if matches!(self.tool, "text" | "leader") && self.text.trim().is_empty() {
            return Err(t("Enter a note first.").into());
        }
        let points = if self.tool == "text" {
            vec![point]
        } else if let Some((first, _)) = self.first {
            vec![first, point]
        } else {
            self.first = Some((point, None));
            return Ok(false);
        };
        app.run("markup", json!({"kind":self.tool,"points":points,"text":self.text})).map(|_| true)
    }
}
