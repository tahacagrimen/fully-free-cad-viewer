//! The measure tool: distance between two points, area and perimeter of a shape traced point by
//! point, or the coordinates of one point.
//!
//! A tap picks a point where the finger is; holding the finger still first starts aiming: the
//! point is then shown above the finger, with a magnifier, and lifting the finger picks it. Every
//! pick snaps to the nearest object snap point (end, middle, centre, intersection, node,
//! quadrant) within a finger's reach, using the drawing's own snap code. The numbers come from the
//! inquiry commands (`dist`, `area`, `id`), so automation measures the same way.

mod report;
mod scale;

use cadcraft_engine::geom::Vec2;
use cadcraft_engine::snap;
use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::canvas::Xf;
use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::theme::Tokens;
use egui::{Rect, Stroke, pos2, vec2};

use crate::gestures::Tap;
use crate::widgets;

/// How far from a tap (in screen points) a snap point still catches it: about a fingertip.
const REACH: f64 = 22.0;
/// How far above the finger the aim point sits, so the finger doesn't hide it.
const AIM_OFFSET: f32 = 72.0;
/// Size of the magnifier, and how much it enlarges.
const LOUPE: f32 = 132.0;
const LOUPE_ZOOM: f64 = 3.0;
/// Snaps tried when the drawing has none switched on (OSMODE 0).
const FALLBACK: u32 = snap::mode::END | snap::mode::MID | snap::mode::CEN | snap::mode::INT | snap::mode::NOD | snap::mode::QUA;

/// What is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Mode {
    #[default]
    Distance,
    Area,
    Point,
    Angle,
    Length,
}

impl Mode {
    const ALL: [Mode; 5] = [Mode::Distance, Mode::Area, Mode::Point, Mode::Angle, Mode::Length];

    fn label(self) -> &'static str {
        match self {
            Mode::Distance => "Distance",
            Mode::Area => "Area",
            Mode::Point => "Point",
            Mode::Angle => "Angle",
            Mode::Length => "Length",
        }
    }
}

/// What the last inquiry command reported.
#[derive(Debug, Clone)]
enum Reading {
    Distance { distance: f64, dx: f64, dy: f64, angle: f64 },
    Area { area: f64, perimeter: f64 },
    Point { x: f64, y: f64 },
    Angle(f64),
    Length(f64),
}

/// One picked point: where it is and which snap caught it, if any.
#[derive(Debug, Clone, Copy)]
struct Pick {
    at: Vec2,
    snap: Option<&'static str>,
}

#[derive(Default)]
pub(crate) struct Measure {
    mode: Mode,
    scale: scale::Scale,
    report: report::Report,
    picks: Vec<Pick>,
    reading: Option<Reading>,
    error: Option<String>,
}

impl Measure {
    /// Forget the points (the tool was switched off or the drawing changed); the mode stays.
    pub(crate) fn clear(&mut self) {
        self.picks.clear();
        self.reading = None;
        self.error = None;
    }

    /// A pick on the canvas.
    pub(crate) fn tap(&mut self, app: &mut CadApp, tap: Tap) {
        let Some(xf) = app.canvas.xf else { return };
        let at = if tap.aimed { aim_point(tap.at) } else { tap.at };
        if self.mode == Mode::Length {
            self.clear();
            let point = xf.to_world(at);
            match app.session.state().and_then(|s| app.session.pick_object(&s.edit_space(), point, REACH / xf.scale)) {
                Ok(Some(handle)) => match app.run("measuregeom", serde_json::json!({"mode": "length", "handle": handle.hex()})) {
                    Ok(v) => {
                        if let Some(length) = v["length"].as_f64() {
                            self.picks.push(Pick { at: point, snap: None });
                            self.reading = Some(Reading::Length(length));
                        } else {
                            self.error = Some(t("Could not measure the object.").into());
                        }
                    }
                    Err(e) => self.error = Some(e),
                },
                Ok(None) => self.error = Some(t("No object at this point.").into()),
                Err(e) => self.error = Some(e.to_string()),
            }
            return;
        }
        let pick = snapped(app, &xf, at);
        self.push_pick(app, pick);
    }

    fn push_pick(&mut self, app: &mut CadApp, pick: Pick) {
        match self.mode {
            Mode::Angle if self.picks.len() >= 3 => self.clear(),
            Mode::Distance if self.picks.len() >= 2 => self.clear(),
            Mode::Point => self.clear(),
            _ => {}
        }
        if self.mode == Mode::Angle && self.picks.last().is_some_and(|p| p.at == pick.at) {
            self.error = Some(t("Pick a different point to define the angle.").into());
            return;
        }
        self.picks.push(pick);
        self.recompute(app);
    }

    /// Run the inquiry command for the points picked so far.
    fn recompute(&mut self, app: &mut CadApp) {
        let xy = |p: &Pick| serde_json::json!([p.at.x, p.at.y]);
        let (id, params) = match (self.mode, &self.picks[..]) {
            (Mode::Distance, [a, b]) => ("dist", serde_json::json!({"p1": xy(a), "p2": xy(b)})),
            (Mode::Area, picks) if picks.len() >= 3 => ("area", serde_json::json!({"points": picks.iter().map(xy).collect::<Vec<_>>()})),
            (Mode::Angle, [a, v, b]) => ("angle.measure", serde_json::json!({"vertex": xy(v), "p1": xy(a), "p2": xy(b)})),
            (Mode::Point, [a]) => ("id", serde_json::json!({"at": xy(a)})),
            _ => {
                self.reading = None;
                self.error = None;
                return;
            }
        };
        match app.run(id, params) {
            Ok(v) => {
                let f = |k: &str| v.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
                self.reading = Some(match self.mode {
                    Mode::Length => return,
                    Mode::Distance => Reading::Distance { distance: f("distance"), dx: f("dx"), dy: f("dy"), angle: f("angle") },
                    Mode::Area => Reading::Area { area: f("area"), perimeter: f("perimeter") },
                    Mode::Angle => Reading::Angle(f("angle")),
                    Mode::Point => Reading::Point { x: f("x"), y: f("y") },
                });
                self.error = None;
            }
            Err(e) => {
                self.reading = None;
                self.error = Some(e);
            }
        }
    }

    /// Draw the picks, the aim point and magnifier while aiming, and the card with the modes and
    /// the result at the top of the canvas. Returns the card's rect (touches there are its own).
    pub(crate) fn show(&mut self, app: &mut CadApp, ctx: &egui::Context, aim: Option<egui::Pos2>, dir: Option<&std::path::Path>) -> Option<Rect> {
        let tokens = Tokens::get();
        let (Some(xf), Some(canvas)) = (app.canvas.xf, app.canvas.rect) else { return None };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("touch_measure_marks"))).with_clip_rect(canvas);
        let ink = tokens.snap;
        let points: Vec<egui::Pos2> = self.picks.iter().map(|p| xf.to_screen(p.at)).collect();
        for pair in points.windows(2) {
            painter.line_segment([pair[0], pair[1]], Stroke::new(2.0, ink));
        }
        if self.mode == Mode::Area
            && points.len() >= 3
            && let (Some(first), Some(last)) = (points.first(), points.last())
        {
            painter.line_segment([*last, *first], Stroke::new(1.5, ink.gamma_multiply(0.5)));
        }
        for p in &points {
            painter.circle_filled(*p, 5.0, ink);
            painter.circle_stroke(*p, 9.0, Stroke::new(1.5, ink));
        }
        let card = self.card(app, ctx, canvas, &tokens, dir);
        if let Some(finger) = aim {
            let at = aim_point(finger);
            let preview = snapped(app, &xf, at);
            let shown = xf.to_screen(preview.at);
            if let Some(last) = points.last()
                && self.mode != Mode::Point
                && !(self.mode == Mode::Distance && points.len() >= 2)
                && !(self.mode == Mode::Angle && points.len() >= 3)
            {
                painter.line_segment([*last, shown], Stroke::new(1.5, ink.gamma_multiply(0.7)));
            }
            reticle(&painter, at, tokens.crosshair);
            if preview.snap.is_some() {
                painter.rect_stroke(Rect::from_center_size(shown, vec2(12.0, 12.0)), 0.0, Stroke::new(2.0, ink), egui::StrokeKind::Middle);
            }
            loupe(app, ctx, &xf, at, preview, card.max.y + 10.0);
        }
        Some(card)
    }

    /// The card at the top of the canvas: the mode switch, Undo and Clear, and the result.
    fn card(&mut self, app: &mut CadApp, ctx: &egui::Context, canvas: Rect, tokens: &Tokens, dir: Option<&std::path::Path>) -> Rect {
        let (title, detail) = self.texts(app);
        let width = canvas.width() - 24.0;
        let mut switch_to = None;
        let (mut undo, mut clear) = (false, false);
        let response = egui::Area::new(egui::Id::unique("touch_measure_card"))
            .order(egui::Order::Foreground)
            .fixed_pos(canvas.min + vec2(12.0, 10.0))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(tokens.panel)
                    .stroke(Stroke::new(1.0, tokens.border))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(width - 24.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for mode in Mode::ALL {
                                if widgets::segment(ui, mode.label(), self.mode == mode).clicked() && self.mode != mode {
                                    switch_to = Some(mode);
                                }
                            }
                            if !self.picks.is_empty() {
                                clear = widgets::chip(ui, "Clear").clicked();
                                if self.mode == Mode::Area {
                                    undo = widgets::chip(ui, "Undo").clicked();
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(title).size(17.0).strong().color(tokens.text));
                        ui.label(egui::RichText::new(detail).size(13.0).color(tokens.text_dim));
                        let precision = app.session.try_doc().map(|d| d.header.i64("LUPREC", 4).clamp(0, 8) as usize).unwrap_or(4);
                        self.scale.show(ui, self.reading.as_ref(), precision);
                        self.report.show(ui, self.reading.as_ref(), dir, self.scale.factor.unwrap_or(1.0), self.scale.precision.unwrap_or(precision));
                    });
            });
        if let Some(mode) = switch_to {
            self.mode = mode;
            self.clear();
        }
        if undo {
            self.picks.pop();
            self.recompute(app);
        }
        if clear {
            self.clear();
        }
        response.response.rect
    }

    /// The card's two lines: the result (or what to do next) and its details.
    fn texts(&self, app: &CadApp) -> (String, String) {
        let (lunits, luprec) = app.session.try_doc().map(|d| (d.header.i64("LUNITS", 2), d.header.i64("LUPREC", 4))).unwrap_or((2, 4));
        let precision = self.scale.precision.unwrap_or(luprec.clamp(0, 8) as usize);
        let factor = self.scale.factor.unwrap_or(1.0);
        let length = |v: f64| cadcraft_engine::units::format_distance(v * factor, lunits, precision as i64);
        // Areas are plain numbers in square drawing units, with the drawing's decimal places.
        let area = |v: f64| format!("{:.*}", precision, v * factor * factor);
        let hint = "Hold to aim with the magnifier; points snap to ends, middles and centres.";
        let snapped_last = || {
            self.picks
                .last()
                .and_then(|p| p.snap)
                .map(|s| format!("{}: {}", t("Snapped"), t(s)))
                .unwrap_or_else(|| t("No snap point nearby").to_owned())
        };
        if let Some(e) = &self.error {
            return (t("Could not measure").to_owned(), e.clone());
        }
        match (&self.reading, self.mode, self.picks.len()) {
            (Some(Reading::Distance { distance, dx, dy, angle }), ..) => (
                format!("{}  {}", t("Distance"), length(*distance)),
                format!("ΔX {}   ΔY {}   {} {:.*}°", length(*dx), length(*dy), t("Angle"), self.scale.precision.unwrap_or(1), angle),
            ),
            (Some(Reading::Area { area: a, perimeter }), _, n) => {
                (format!("{}  {}", t("Area"), area(*a)), format!("{} {}   ·   {} {n}", t("Perimeter"), length(*perimeter), t("Points")))
            }
            (Some(Reading::Length(value)), ..) => {
                (format!("{}  {}", t("Length"), length(*value)), t("Tap another object to measure its length.").into())
            }
            (None, Mode::Length, _) => (t("Tap an object").into(), t("Measure the length of a line, arc or polyline.").into()),
            (Some(Reading::Angle(v)), ..) => (format!("{}  {:.*}°", t("Angle"), self.scale.precision.unwrap_or(2), v), snapped_last()),
            (None, Mode::Angle, 0) => (t("Tap a point on the first ray").into(), t(hint).into()),
            (None, Mode::Angle, 1) => (t("Tap the angle vertex").into(), snapped_last()),
            (None, Mode::Angle, _) => (t("Tap a point on the second ray").into(), snapped_last()),
            (Some(Reading::Point { x, y }), ..) => (format!("X {}   Y {}", length(*x), length(*y)), snapped_last()),
            (None, Mode::Distance, 0) | (None, Mode::Area, 0) | (None, Mode::Point, _) => (t("Tap the first point").to_owned(), t(hint).to_owned()),
            (None, Mode::Distance, _) => (t("Tap the second point").to_owned(), snapped_last()),
            (None, Mode::Area, _) => (t("Tap the next corner").to_owned(), snapped_last()),
        }
    }
}

/// The magnifier: the drawing around the aim point, enlarged, at `top` (under the card) on the
/// side of the canvas away from the finger.
fn loupe(app: &CadApp, ctx: &egui::Context, xf: &Xf, at: egui::Pos2, preview: Pick, top: f32) {
    let tokens = Tokens::get();
    let canvas = xf.rect;
    let left = at.x > canvas.center().x;
    let x = if left { canvas.min.x + 12.0 } else { canvas.max.x - 12.0 - LOUPE };
    let rect = Rect::from_min_size(pos2(x, top), vec2(LOUPE, LOUPE));
    let zoomed = Xf { rect, center: xf.to_world(at), scale: xf.scale * LOUPE_ZOOM, twist: xf.twist };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("touch_loupe")));
    cadcraft_ui_egui::canvas::paint_view(app, &painter, rect, &zoomed);
    let clipped = painter.with_clip_rect(rect);
    reticle(&clipped, rect.center(), tokens.crosshair);
    if preview.snap.is_some() {
        clipped.rect_stroke(
            Rect::from_center_size(zoomed.to_screen(preview.at), vec2(14.0, 14.0)),
            0.0,
            Stroke::new(2.0, tokens.snap),
            egui::StrokeKind::Middle,
        );
    }
    painter.rect_stroke(rect, 10.0, Stroke::new(2.0, tokens.accent), egui::StrokeKind::Outside);
}

/// The point a finger aims at: above it, where the finger doesn't hide it.
fn aim_point(finger: egui::Pos2) -> egui::Pos2 {
    finger - vec2(0.0, AIM_OFFSET)
}

/// The world point a screen point picks: the nearest snap point within reach, or the point itself.
fn snapped(app: &CadApp, xf: &Xf, at: egui::Pos2) -> Pick {
    let raw = xf.to_world(at);
    let hit = app.session.state().ok().and_then(|st| {
        let osmode = match app.session.settings.osmode & !snap::mode::OFF {
            0 => FALLBACK,
            m => m,
        };
        snap::osnap_with_frozen(&st.doc, &st.edit_space(), raw, REACH / xf.scale, osmode, None, false, st.viewport_frozen())
    });
    match hit {
        Some(h) => Pick { at: h.point, snap: Some(h.name) },
        None => Pick { at: raw, snap: None },
    }
}

/// Crosshair lines with a small circle, marking where a point would be picked.
fn reticle(painter: &egui::Painter, at: egui::Pos2, color: egui::Color32) {
    let stroke = Stroke::new(1.5, color);
    painter.line_segment([at - vec2(16.0, 0.0), at - vec2(5.0, 0.0)], stroke);
    painter.line_segment([at + vec2(5.0, 0.0), at + vec2(16.0, 0.0)], stroke);
    painter.line_segment([at - vec2(0.0, 16.0), at - vec2(0.0, 5.0)], stroke);
    painter.line_segment([at + vec2(0.0, 5.0), at + vec2(0.0, 16.0)], stroke);
    painter.circle_stroke(at, 5.0, stroke);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_engine::Session;
    use cadcraft_ui_egui::Services;

    #[test]
    fn an_angle_uses_the_middle_pick_as_vertex_and_restarts_after_three_points() {
        let mut app = CadApp::new(Session::new(), Services::default());
        let mut measure = Measure { mode: Mode::Angle, ..Measure::default() };
        let pick = |x, y| Pick { at: Vec2::new(x, y), snap: None };
        measure.push_pick(&mut app, pick(5.0, 3.0));
        measure.push_pick(&mut app, pick(1.0, 3.0));
        measure.push_pick(&mut app, pick(1.0, 3.0));
        assert!(measure.error.is_some());
        measure.push_pick(&mut app, pick(1.0, 8.0));
        assert!(matches!(measure.reading, Some(Reading::Angle(a)) if (a - 90.0).abs() < 1e-9));
        measure.push_pick(&mut app, pick(0.0, 0.0));
        assert!(measure.reading.is_none() && measure.picks.len() == 1);
    }
}
