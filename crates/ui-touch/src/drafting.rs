//! Touch input for annotations and object editing. Geometry and undo belong to the engine.

use cadcraft_engine::geom::Vec2;
use cadcraft_ui_egui::{CadApp, i18n::t, theme::Tokens};
use egui::{Rect, Stroke};
use serde_json::{Value, json};

use crate::widgets;

#[derive(Default)]
pub(crate) struct Drafting {
    tool: &'static str,
    first: Option<(Vec2, Option<String>)>,
    text: String,
    distance: String,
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
const EDIT: &[(&str, &str)] = &[("trim", "Trim"), ("extend", "Extend"), ("offset", "Offset"), ("fillet", "Fillet"), ("chamfer", "Chamfer")];

impl Drafting {
    pub(crate) fn start(&mut self, editing: bool) {
        *self = Self { tool: if editing { "trim" } else { "line" }, distance: "1".into(), ..Default::default() };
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
            ("trim" | "extend", false) => "Tap a boundary object.",
            ("trim", true) => "Tap the portion to remove.",
            ("extend", true) => "Tap the end to extend.",
            ("offset", false) => "Tap the object to offset.",
            ("offset", true) => "Tap the side for the new object.",
            ("fillet" | "chamfer", false) => "Tap the first object near the end to keep.",
            ("fillet" | "chamfer", true) => "Tap the second object near the end to keep.",
            (_, false) => "Tap the first point.",
            (_, true) => "Tap the second point.",
        }
    }

    pub(crate) fn show(&mut self, app: &CadApp, ctx: &egui::Context, editing: bool, stroke: &[egui::Pos2]) -> (Option<Rect>, bool) {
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
                        let tools = if editing { EDIT } else { MARKUP };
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
                    if matches!(self.tool, "offset" | "fillet" | "chamfer") {
                        let label = ui.label(t(if self.tool == "fillet" { "Radius" } else { "Distance" }));
                        ui.text_edit_singleline(&mut self.distance).labelled_by(label.id);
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

    pub(crate) fn tap(&mut self, app: &mut CadApp, at: egui::Pos2, editing: bool) {
        let Some(xf) = app.canvas.xf else { return };
        let world = xf.to_world(at);
        let result = if editing { self.edit(app, world, 18.0 / xf.scale) } else { self.mark(app, world) };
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
        let height = app.canvas.xf.map(|xf| 14.0 / xf.scale);
        app.run("markup", json!({"kind":self.tool,"points":points,"text":self.text,"height":height})).map(|_| true)
    }

    fn edit(&mut self, app: &mut CadApp, point: Vec2, reach: f64) -> Result<bool, String> {
        let value = if matches!(self.tool, "offset" | "fillet" | "chamfer") {
            self.distance
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0 && (self.tool != "offset" || *n > 0.0))
                .ok_or_else(|| t("Enter a valid distance.").to_owned())?
        } else {
            0.0
        };
        let hit = || {
            let s = app.session.state().map_err(|e| e.to_string())?;
            app.session
                .pick_object(&s.edit_space(), point, reach)
                .map_err(|e| e.to_string())?
                .map(|h| h.hex())
                .ok_or_else(|| t("No object at this point.").to_owned())
        };
        let Some((first, Some(h1))) = &self.first else {
            self.first = Some((point, Some(hit()?)));
            return Ok(false);
        };
        let params: Value = match self.tool {
            "offset" => json!({"handle":h1,"distance":value,"side":point}),
            "trim" | "extend" => json!({"handle":hit()?,"pick":point,"edges":[h1]}),
            "fillet" => json!({"h1":h1,"p1":first,"h2":hit()?,"p2":point,"radius":value}),
            "chamfer" => json!({"h1":h1,"p1":first,"h2":hit()?,"p2":point,"d1":value,"d2":value}),
            _ => return Err(t("Choose an editing tool.").into()),
        };
        app.run(self.tool, params).map(|_| true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_engine::Session;
    use cadcraft_ui_egui::Services;
    #[test]
    fn touch_picks_edit_the_selected_geometry_and_undo_restores_it() {
        for (tool, edge, object, first, second) in [
            ("trim", [[5, -5], [5, 5]], [[0, 0], [10, 0]], [5, -4], [8, 0]),
            ("extend", [[8, -5], [8, 5]], [[0, 0], [5, 0]], [8, -4], [5, 0]),
            ("offset", [[0, 0], [10, 0]], [[25, 25], [30, 30]], [3, 0], [4, 2]),
            ("fillet", [[0, 0], [10, 0]], [[0, 0], [0, 10]], [8, 0], [0, 8]),
            ("chamfer", [[0, 0], [10, 0]], [[0, 0], [0, 10]], [8, 0], [0, 8]),
        ] {
            let mut app = CadApp::new(Session::new(), Services::default());
            for points in [edge, object] {
                app.run("line", json!({"points":points})).unwrap();
            }
            let previous = app.session.state().unwrap().doc.clone();
            let mut drafting = Drafting { tool, distance: "1".into(), ..Default::default() };
            let point = |p: [i32; 2]| Vec2::new(p[0] as f64, p[1] as f64);
            assert!(drafting.edit(&mut app, Vec2::new(1000.0, 1000.0), 0.1).is_err());
            assert!(!drafting.edit(&mut app, point(first), 0.1).unwrap());
            assert!(drafting.edit(&mut app, point(second), 0.1).unwrap_or_else(|e| panic!("{tool}: {e}")));
            let current = app.session.doc().unwrap();
            let changed =
                current.model.len() != previous.model.len() || current.model.iter().zip(previous.model.iter()).any(|(a, b)| a.kind != b.kind);
            assert!(changed, "{tool} left the original geometry intact");
            app.session.undo().unwrap();
            assert_eq!(app.session.doc().unwrap().model.len(), previous.model.len());
            assert!(app.session.doc().unwrap().model.iter().zip(previous.model.iter()).all(|(a, b)| a.kind == b.kind));
        }
    }
}
