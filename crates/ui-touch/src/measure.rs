//! The measure tool: distance between two points, area and perimeter of a shape traced point by
//! point, or the coordinates of one point.
//!
//! A tap picks a point where the finger is; holding the finger still first starts aiming: the
//! point is then shown above the finger, with a magnifier, and lifting the finger picks it. Every
//! pick snaps to the nearest object snap point (end, middle, centre, intersection, node,
//! quadrant) within a finger's reach, using the drawing's own snap code. The numbers come from the
//! inquiry commands (`dist`, `area`, `id`), so automation measures the same way.
//!
//! The card at the bottom shows the result and what to do next; the list of kept measurements and
//! the scale are sheets opened from it.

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
use crate::glyphs::Glyph;
use crate::theme::{self, Palette, Weight, mark_ink};
use crate::widgets::{self, Tone};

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

const MODES: [(Mode, Glyph, &str); 5] = [
    (Mode::Distance, Glyph::Distance, "Distance"),
    (Mode::Area, Glyph::Area, "Area"),
    (Mode::Angle, Glyph::Angle, "Angle"),
    (Mode::Length, Glyph::Length, "Length"),
    (Mode::Point, Glyph::Point, "Point"),
];

/// A sheet opened from the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    List,
    Scale,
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
    page: Option<Page>,
    /// The snap point the aim was on in the last frame.
    aimed_at: Option<Vec2>,
}

/// How this drawing's numbers are written.
struct Format {
    /// LUNITS: decimal, engineering, architectural...
    units: i64,
    precision: usize,
    factor: f64,
    /// The drawing's unit, for decimal numbers that are not calibrated.
    suffix: &'static str,
}

impl Format {
    fn length(&self, v: f64) -> String {
        format!("{}{}", cadcraft_engine::units::format_distance(v * self.factor, self.units, self.precision as i64), self.suffix)
    }

    /// Areas are plain numbers in square drawing units, with the drawing's decimal places.
    fn area(&self, v: f64) -> String {
        let square = if self.suffix.is_empty() { "" } else { "²" };
        format!("{:.*}{}{square}", self.precision, v * self.factor * self.factor, self.suffix)
    }
}

impl Measure {
    /// Forget the points (the tool was switched off or the drawing changed); the mode stays.
    pub(crate) fn clear(&mut self) {
        self.picks.clear();
        self.reading = None;
        self.error = None;
    }

    /// One of its sheets covers the drawing.
    pub(crate) fn covers(&self) -> bool {
        self.page.is_some()
    }

    fn format(&self, app: &CadApp) -> Format {
        let header = app.session.try_doc().map(|d| (d.header.i64("LUNITS", 2), d.header.i64("LUPREC", 4), d.header.i64("INSUNITS", 0)));
        let (units, precision, inserted) = header.unwrap_or((2, 4, 0));
        let suffix = match inserted {
            _ if units != 2 || self.scale.factor.is_some() => "",
            1 => " in",
            2 => " ft",
            4 => " mm",
            5 => " cm",
            6 => " m",
            7 => " km",
            _ => "",
        };
        Format { units, precision: self.scale.precision.unwrap_or(precision.clamp(0, 8) as usize), factor: self.scale.factor.unwrap_or(1.0), suffix }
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

    /// Draw the picks on the canvas and, while a finger aims, the aim point and the magnifier
    /// (its top edge at `top`). True when the aim has just caught another snap point.
    pub(crate) fn marks(&mut self, app: &CadApp, ctx: &egui::Context, canvas: &egui::Painter, aim: Option<egui::Pos2>, top: f32) -> bool {
        let Some(xf) = app.canvas.xf else { return false };
        let ink = mark_ink();
        let points: Vec<egui::Pos2> = self.picks.iter().map(|p| xf.to_screen(p.at)).collect();
        if self.mode == Mode::Area
            && let [first, _, .., last] = &points[..]
        {
            mark_line(canvas, *last, *first, 0.55);
        }
        for pair in points.windows(2) {
            mark_line(canvas, pair[0], pair[1], 1.0);
        }
        for p in &points {
            canvas.circle(*p, 5.5, ink, Stroke::new(2.0, Tokens::get().canvas));
        }
        self.value_label(canvas, &points, &self.format(app));
        let Some(finger) = aim else {
            self.aimed_at = None;
            return false;
        };
        let at = aim_point(finger);
        let preview = snapped(app, &xf, at);
        let shown = xf.to_screen(preview.at);
        let full = match self.mode {
            Mode::Point | Mode::Length => 0,
            Mode::Distance => 2,
            Mode::Angle => 3,
            Mode::Area => usize::MAX,
        };
        if let Some(last) = points.last()
            && points.len() < full
        {
            mark_line(canvas, *last, shown, 0.7);
        }
        reticle(canvas, at, Tokens::get().crosshair);
        if preview.snap.is_some() {
            canvas.rect_stroke(Rect::from_center_size(shown, vec2(13.0, 13.0)), 2.0, Stroke::new(2.5, ink), egui::StrokeKind::Middle);
        }
        loupe(app, ctx, &xf, at, preview, top);
        let caught = preview.snap.map(|_| preview.at);
        let new = caught.is_some() && caught != self.aimed_at;
        self.aimed_at = caught;
        new
    }

    /// The result beside what was measured.
    fn value_label(&self, canvas: &egui::Painter, points: &[egui::Pos2], format: &Format) {
        let (text, at) = match (&self.reading, points) {
            (Some(Reading::Distance { distance, .. }), [a, b]) => (format.length(*distance), *a + (*b - *a) / 2.0),
            (Some(Reading::Area { area, .. }), points) if !points.is_empty() => {
                let sum = points.iter().fold(egui::Vec2::ZERO, |sum, p| sum + p.to_vec2());
                (format.area(*area), (sum / points.len() as f32).to_pos2())
            }
            (Some(Reading::Angle(angle)), [_, vertex, _]) => (self.degrees(*angle, 2), *vertex + vec2(0.0, 24.0)),
            (Some(Reading::Length(length)), [at]) => (format.length(*length), *at - vec2(0.0, 24.0)),
            _ => return,
        };
        let p = Palette::get();
        let text = theme::line(canvas, &text, 13.5, Weight::Semibold, p.text, 220.0);
        let pill = Rect::from_center_size(at, text.size() + vec2(18.0, 8.0));
        widgets::surface(canvas, pill, pill.height() / 2.0);
        canvas.galley(pill.center() - text.size() / 2.0, text, p.text);
    }

    fn degrees(&self, angle: f64, digits: usize) -> String {
        format!("{angle:.*}°", self.scale.precision.unwrap_or(digits))
    }

    /// The card at the bottom of the screen: the result or what to do next, the modes, and the
    /// way to the kept measurements and the scale. Returns its rect and whether the tool stays.
    pub(crate) fn show(
        &mut self,
        app: &mut CadApp,
        ctx: &egui::Context,
        bottom: f32,
        dir: Option<&std::path::Path>,
        actions: &mut Vec<crate::Action>,
    ) -> (Rect, bool) {
        let format = self.format(app);
        let (title, detail) = self.texts(&format);
        let p = Palette::get();
        let (mut mode, mut undo, mut clear, mut keep) = (None, false, false, true);
        let rect = widgets::bottom_card(ctx, "touch_measure_card", bottom, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let buttons = if self.picks.is_empty() { 1.0 } else { 3.0 };
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - buttons * crate::TARGET);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add_space(4.0);
                    let size = if self.reading.is_some() { 24.0 } else { 18.0 };
                    let label = ui.add(egui::Label::new(theme::text(title, size, Weight::Bold, p.text)).wrap());
                    ctx.accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
                    ui.add(
                        egui::Label::new(theme::text(detail, 13.5, Weight::Regular, if self.error.is_some() { p.danger } else { p.text_dim })).wrap(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    keep = !widgets::close_button(ui, "Done").clicked();
                    if !self.picks.is_empty() {
                        clear = widgets::icon_button(ui, Glyph::Clear, "Clear").clicked();
                        undo = widgets::icon_button(ui, Glyph::Undo, "Remove last point").clicked();
                    }
                });
            });
            mode = widgets::tabs(ui, "measure_modes", &MODES, self.mode);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let add = ui.add_enabled_ui(self.reading.is_some(), |ui| widgets::pill(ui, Some(Glyph::Plus), "Keep", Tone::Main).clicked());
                if add.inner
                    && let Some(reading) = &self.reading
                {
                    self.report.add(reading.clone());
                }
                if widgets::pill_text(ui, Some(Glyph::List), "Kept measurements", &self.report.label(), Tone::Quiet).clicked() {
                    self.page = Some(Page::List);
                }
                if widgets::pill(ui, Some(Glyph::Ruler), "Scale", Tone::Quiet).clicked() {
                    self.page = Some(Page::Scale);
                }
            });
        });
        if let Some(mode) = mode {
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
        let open = match self.page {
            Some(Page::List) => self.report.show(ctx, dir, &format, actions),
            Some(Page::Scale) => self.scale.show(ctx, self.reading.as_ref(), &format),
            None => false,
        };
        if !open && self.page.take().is_some() || mode.is_some() || undo || clear {
            ctx.request_repaint();
        }
        (rect, keep)
    }

    /// The card's two lines: the result (or what to do next) and its details.
    fn texts(&self, format: &Format) -> (String, String) {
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
                format.length(*distance),
                format!("ΔX {}   ΔY {}   {} {}", format.length(*dx), format.length(*dy), t("Angle"), self.degrees(*angle, 1)),
            ),
            (Some(Reading::Area { area, perimeter }), _, n) => {
                (format.area(*area), format!("{} {}   ·   {} {n}", t("Perimeter"), format.length(*perimeter), t("Points")))
            }
            (Some(Reading::Length(value)), ..) => (format.length(*value), t("Tap another object to measure its length.").into()),
            (None, Mode::Length, _) => (t("Tap an object").into(), t("Measure the length of a line, arc or polyline.").into()),
            (Some(Reading::Angle(v)), ..) => (self.degrees(*v, 2), snapped_last()),
            (None, Mode::Angle, 0) => (t("Tap a point on the first ray").into(), t(hint).into()),
            (None, Mode::Angle, 1) => (t("Tap the angle vertex").into(), snapped_last()),
            (None, Mode::Angle, _) => (t("Tap a point on the second ray").into(), snapped_last()),
            (Some(Reading::Point { x, y }), ..) => (format!("X {}   Y {}", format.length(*x), format.length(*y)), snapped_last()),
            (None, Mode::Distance, 0) | (None, Mode::Area, 0) | (None, Mode::Point, _) => (t("Tap the first point").to_owned(), t(hint).to_owned()),
            (None, Mode::Distance, _) => (t("Tap the second point").to_owned(), snapped_last()),
            (None, Mode::Area, _) => (t("Tap the next corner").to_owned(), snapped_last()),
        }
    }
}

/// A measured line, with an edge in the drawing's background colour so it stands out on any object.
fn mark_line(painter: &egui::Painter, a: egui::Pos2, b: egui::Pos2, strength: f32) {
    painter.line_segment([a, b], Stroke::new(5.5, Tokens::get().canvas.gamma_multiply(0.6 * strength)));
    painter.line_segment([a, b], Stroke::new(2.5, mark_ink().gamma_multiply(strength)));
}

/// The magnifier: the drawing around the aim point, enlarged, at `top` (under the top row) on the
/// side of the canvas away from the finger.
fn loupe(app: &CadApp, ctx: &egui::Context, xf: &Xf, at: egui::Pos2, preview: Pick, top: f32) {
    let tokens = Tokens::get();
    let canvas = xf.rect;
    let left = at.x > canvas.center().x;
    let safe = ctx.content_rect();
    let x = if left { safe.min.x + 14.0 } else { safe.max.x - 14.0 - LOUPE };
    let rect = Rect::from_min_size(pos2(x, top), vec2(LOUPE, LOUPE));
    let zoomed = Xf { rect, center: xf.to_world(at), scale: xf.scale * LOUPE_ZOOM, twist: xf.twist };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("touch_loupe"))).with_clip_rect(ctx.viewport_rect());
    let p = Palette::get();
    painter.add(egui::Shadow { offset: [0, 4], blur: 20, spread: 0, color: p.shadow }.as_shape(rect, 6.0));
    cadcraft_ui_egui::canvas::paint_view(app, &painter, rect, &zoomed);
    let clipped = painter.with_clip_rect(rect);
    reticle(&clipped, rect.center(), tokens.crosshair);
    if preview.snap.is_some() {
        let spot = Rect::from_center_size(zoomed.to_screen(preview.at), vec2(14.0, 14.0));
        clipped.rect_stroke(spot, 2.0, Stroke::new(2.5, mark_ink()), egui::StrokeKind::Middle);
    }
    painter.rect_stroke(rect, 6.0, Stroke::new(3.0, p.tint), egui::StrokeKind::Outside);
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
