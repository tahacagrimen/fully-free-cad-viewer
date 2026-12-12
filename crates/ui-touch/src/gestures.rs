//! One-finger navigation on the canvas.
//!
//! The canvas pans on a middle-button drag and fits the drawing on a middle double-click. A touch
//! arrives as a primary-button press, so a press that starts on the canvas (with no sheet open)
//! is handed over as the middle button, and so is its release. Presses elsewhere (the bars, the
//! sheets, the home screen) stay primary, so buttons work as usual.
//!
//! A canvas press released where it started, with one finger, is also reported as a tap
//! ([`Gestures::take_taps`]) for tools that pick points, such as the measure tool.
//!
//! While a tool takes taps ([`Use::Pick`]) the press reaches the canvas only once the finger moves
//! past the slop: two quick picks must not turn into the double tap that fits the drawing.
//!
//! When the tool in use aims ([`Use::Aim`]), holding the finger still for a moment starts
//! aiming instead: the view stops following the finger, which now moves an aim point shown above
//! it ([`Gestures::aim`]), and lifting the finger picks that point (also a tap, flagged as aimed).

/// How far (screen points) a finger may drift and still make a tap rather than a pan.
const SLOP: f32 = 10.0;
/// How long (seconds) a still finger is held before aiming starts.
const HOLD: f64 = 0.35;

/// What a finger on the canvas does besides panning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    /// Nothing: the canvas belongs to a sheet or the home screen.
    Off,
    /// Look around only.
    View,
    /// Taps pick points or objects.
    Pick,
    /// As `Pick`, and a held finger aims.
    Aim,
}

/// A point picked on the canvas, in screen points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tap {
    /// Where the finger was.
    pub(crate) at: egui::Pos2,
    /// The finger aimed (held, then moved) before it lifted: the pick is above it.
    pub(crate) aimed: bool,
}

#[derive(Default)]
pub(crate) struct Gestures {
    /// Where the canvas was drawn last frame (screen points).
    canvas: Option<egui::Rect>,
    /// Controls drawn over the canvas last frame (a tool's card, the search bar): touches there
    /// stay clicks.
    over: Vec<egui::Rect>,
    /// The press now down started on the canvas and is being handed over as the middle button.
    panning: bool,
    /// That press, while it is kept back because it may still be a pick ([`Use::Pick`]).
    held: Option<egui::Event>,
    /// The canvas has been given that press, so it needs the release too.
    sent: bool,
    /// Where that press started, while it can still be a tap.
    tap_from: Option<egui::Pos2>,
    /// When that press started (input time, seconds).
    pressed_at: f64,
    /// Where the finger is now, while aiming.
    aiming: Option<egui::Pos2>,
    /// Fingers on the screen now.
    fingers: usize,
    /// Taps since the last [`Gestures::take_taps`].
    taps: Vec<Tap>,
    stroke: Vec<egui::Pos2>,
    completed: Vec<Vec<egui::Pos2>>,
    tracing: bool,
}

impl Gestures {
    pub(crate) fn set_canvas(&mut self, rect: egui::Rect) {
        self.canvas = Some(rect);
    }

    pub(crate) fn clear_canvas(&mut self) {
        self.canvas = None;
    }

    pub(crate) fn set_over_canvas(&mut self, rects: Vec<egui::Rect>) {
        self.over = rects;
    }

    pub(crate) fn stroke(&self) -> &[egui::Pos2] {
        &self.stroke
    }

    pub(crate) fn take_strokes(&mut self) -> Vec<Vec<egui::Pos2>> {
        std::mem::take(&mut self.completed)
    }

    pub(crate) fn clear_stroke(&mut self) {
        self.tracing = false;
        self.stroke.clear();
        self.completed.clear();
    }

    /// A single touch on the drawing traces ink in freehand mode. Other controls keep
    /// their clicks, and a second finger cancels the stroke so pinch can zoom.
    pub(crate) fn trace(&mut self, raw: &mut egui::RawInput) {
        raw.events.retain(|event| {
            let egui::Event::Touch { phase, pos, .. } = event else {
                return !(self.tracing && matches!(event, egui::Event::PointerButton { .. } | egui::Event::PointerMoved(_)));
            };
            match phase {
                egui::TouchPhase::Start => {
                    self.fingers += 1;
                    self.tracing = self.fingers == 1 && self.canvas.is_some_and(|c| c.contains(*pos)) && !self.over.iter().any(|r| r.contains(*pos));
                    self.stroke.clear();
                    if self.tracing {
                        self.stroke.push(*pos);
                    }
                }
                egui::TouchPhase::Move
                    if self.tracing && self.stroke.len() < 65_535 && self.stroke.last().is_some_and(|p| p.distance(*pos) >= 1.0) =>
                {
                    self.stroke.push(*pos);
                }
                egui::TouchPhase::End | egui::TouchPhase::Cancel => {
                    self.fingers = self.fingers.saturating_sub(1);
                    if self.tracing && *phase == egui::TouchPhase::End {
                        if self.stroke.last() != Some(pos) {
                            self.stroke.push(*pos);
                        }
                        if self.stroke.len() > 1 {
                            self.completed.push(std::mem::take(&mut self.stroke));
                        }
                    }
                    self.tracing = false;
                    self.stroke.clear();
                }
                _ => {}
            }
            true
        });
    }

    /// Rewrite this frame's events for what the canvas is used for.
    pub(crate) fn rewrite(&mut self, raw: &mut egui::RawInput, how: Use) {
        let now = raw.time.unwrap_or(self.pressed_at);
        let mut events = std::mem::take(&mut raw.events);
        if how == Use::Aim && self.aiming.is_none() && self.tap_from.is_some() && now - self.pressed_at >= HOLD {
            self.aiming = self.tap_from.take();
            self.held = None;
            // The canvas would keep drawing its crosshair where the finger first pressed.
            events.push(egui::Event::PointerGone);
        }
        for event in events {
            match event {
                egui::Event::Touch { phase, .. } => self.count_fingers(phase),
                egui::Event::PointerMoved(pos) => {
                    if let Some(at) = &mut self.aiming {
                        // Aiming: the finger moves the aim point, not the view.
                        *at = pos;
                        continue;
                    }
                    if self.tap_from.is_none_or(|from| from.distance(pos) > SLOP) {
                        // A drag or a pinch: the canvas takes over from where the finger pressed.
                        self.tap_from = None;
                        self.sent |= self.held.is_some();
                        raw.events.extend(self.held.take());
                    }
                    if self.held.is_some() {
                        continue;
                    }
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers } => {
                    let free = self.canvas.is_some_and(|r| r.contains(pos)) && !self.over.iter().any(|r| r.contains(pos));
                    self.panning = how != Use::Off && free;
                    self.tap_from = (self.panning && self.fingers <= 1).then_some(pos);
                    self.pressed_at = now;
                    self.aiming = None;
                    self.held = None;
                    if self.panning {
                        let press = egui::Event::PointerButton { pos, button: egui::PointerButton::Middle, pressed: true, modifiers };
                        self.sent = how == Use::View || self.tap_from.is_none();
                        if self.sent {
                            raw.events.push(press);
                        } else {
                            self.held = Some(press);
                        }
                        continue;
                    }
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers } if self.panning => {
                    self.panning = false;
                    if let Some(at) = self.aiming.take() {
                        self.taps.push(Tap { at, aimed: true });
                    } else if let Some(from) = self.tap_from.take()
                        && from.distance(pos) <= SLOP
                    {
                        self.taps.push(Tap { at: from, aimed: false });
                    }
                    self.held = None;
                    if std::mem::take(&mut self.sent) {
                        raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Middle, pressed: false, modifiers });
                    }
                    continue;
                }
                _ => {}
            }
            raw.events.push(event);
        }
    }

    fn count_fingers(&mut self, phase: egui::TouchPhase) {
        match phase {
            egui::TouchPhase::Start => {
                self.fingers += 1;
                // A second finger makes a pinch, not a tap.
                if self.fingers > 1 {
                    self.tap_from = None;
                }
            }
            egui::TouchPhase::End | egui::TouchPhase::Cancel => self.fingers = self.fingers.saturating_sub(1),
            egui::TouchPhase::Move => {}
        }
    }

    /// Whether a still press may still turn into aiming: the host keeps frames coming until then.
    pub(crate) fn waiting_to_aim(&self) -> bool {
        self.tap_from.is_some() && self.aiming.is_none()
    }

    /// Where the aiming finger is, while it aims.
    pub(crate) fn aim(&self) -> Option<egui::Pos2> {
        self.aiming
    }

    /// Canvas taps since the last call.
    pub(crate) fn take_taps(&mut self) -> Vec<Tap> {
        std::mem::take(&mut self.taps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    fn buttons(raw: &egui::RawInput) -> Vec<egui::PointerButton> {
        raw.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::PointerButton { button, .. } => Some(*button),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_touch_on_the_canvas_pans_and_one_on_a_bar_stays_a_click() {
        let mut g = Gestures::default();
        g.set_canvas(egui::Rect::from_min_max(egui::pos2(0.0, 50.0), egui::pos2(400.0, 800.0)));
        let on_canvas = egui::pos2(200.0, 400.0);
        let on_bar = egui::pos2(200.0, 20.0);
        let mut raw = egui::RawInput {
            events: vec![press(on_canvas, true), press(on_canvas, false), press(on_bar, true), press(on_bar, false)],
            ..Default::default()
        };
        g.rewrite(&mut raw, Use::View);
        use egui::PointerButton::{Middle, Primary};
        assert_eq!(buttons(&raw), vec![Middle, Middle, Primary, Primary]);
    }

    #[test]
    fn a_release_off_the_canvas_ends_the_pan_it_started() {
        let mut g = Gestures::default();
        g.set_canvas(egui::Rect::from_min_max(egui::pos2(0.0, 50.0), egui::pos2(400.0, 800.0)));
        let mut raw =
            egui::RawInput { events: vec![press(egui::pos2(10.0, 60.0), true), press(egui::pos2(10.0, 10.0), false)], ..Default::default() };
        g.rewrite(&mut raw, Use::View);
        assert_eq!(buttons(&raw), vec![egui::PointerButton::Middle; 2]);
    }

    #[test]
    fn a_still_press_is_a_tap_and_a_drag_or_pinch_is_not() {
        let mut g = Gestures::default();
        g.set_canvas(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 800.0)));
        let at = egui::pos2(100.0, 100.0);
        let far = egui::pos2(160.0, 100.0);
        let touch = |phase| egui::Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(1), phase, pos: at, force: None };
        let mut raw = egui::RawInput { events: vec![press(at, true), press(at, false)], ..Default::default() };
        g.rewrite(&mut raw, Use::View);
        assert_eq!(g.take_taps(), vec![Tap { at, aimed: false }]);
        let mut raw = egui::RawInput { events: vec![press(at, true), egui::Event::PointerMoved(far), press(far, false)], ..Default::default() };
        g.rewrite(&mut raw, Use::View);
        assert!(g.take_taps().is_empty(), "a drag pans");
        let events = vec![
            touch(egui::TouchPhase::Start),
            press(at, true),
            touch(egui::TouchPhase::Start),
            press(at, false),
            touch(egui::TouchPhase::End),
            touch(egui::TouchPhase::End),
        ];
        let mut raw = egui::RawInput { events, ..Default::default() };
        g.rewrite(&mut raw, Use::View);
        assert!(g.take_taps().is_empty(), "two fingers pinch");
    }

    #[test]
    fn a_held_finger_aims_instead_of_panning() {
        let mut g = Gestures::default();
        g.set_canvas(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 800.0)));
        let at = egui::pos2(100.0, 300.0);
        let to = egui::pos2(180.0, 260.0);
        let mut raw = egui::RawInput { time: Some(1.0), events: vec![press(at, true)], ..Default::default() };
        g.rewrite(&mut raw, Use::Aim);
        assert!(g.aim().is_none() && g.waiting_to_aim());
        let mut raw = egui::RawInput { time: Some(1.0 + HOLD + 0.05), events: vec![egui::Event::PointerMoved(to)], ..Default::default() };
        g.rewrite(&mut raw, Use::Aim);
        assert_eq!(g.aim(), Some(to), "the aim follows the finger");
        assert!(!raw.events.iter().any(|e| matches!(e, egui::Event::PointerMoved(_))), "the view doesn't pan while aiming");
        assert!(raw.events.contains(&egui::Event::PointerGone), "the canvas crosshair goes away while aiming");
        let mut raw = egui::RawInput { time: Some(2.0), events: vec![press(to, false)], ..Default::default() };
        g.rewrite(&mut raw, Use::Aim);
        assert_eq!(g.take_taps(), vec![Tap { at: to, aimed: true }]);
        assert!(g.aim().is_none());
    }

    #[test]
    fn an_open_sheet_keeps_touches_as_clicks() {
        let mut g = Gestures::default();
        g.set_canvas(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 800.0)));
        let mut raw = egui::RawInput { events: vec![press(egui::pos2(200.0, 400.0), true)], ..Default::default() };
        g.rewrite(&mut raw, Use::Off);
        assert_eq!(buttons(&raw), vec![egui::PointerButton::Primary]);
    }

    #[test]
    fn quick_picks_never_reach_the_canvas_as_a_double_tap_but_a_drag_still_pans() {
        let mut g = Gestures::default();
        g.set_canvas(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 800.0)));
        let at = egui::pos2(100.0, 300.0);
        let mut raw = egui::RawInput { events: vec![press(at, true), press(at, false), press(at, true), press(at, false)], ..Default::default() };
        g.rewrite(&mut raw, Use::Pick);
        assert!(buttons(&raw).is_empty(), "the canvas sees no click");
        assert_eq!(g.take_taps().len(), 2);
        let to = egui::pos2(160.0, 300.0);
        let mut raw = egui::RawInput { events: vec![press(at, true), egui::Event::PointerMoved(to), press(to, false)], ..Default::default() };
        g.rewrite(&mut raw, Use::Pick);
        assert_eq!(buttons(&raw), vec![egui::PointerButton::Middle; 2], "the drag pans from where it started");
        assert!(matches!(raw.events[0], egui::Event::PointerButton { pos, .. } if pos == at));
        assert!(g.take_taps().is_empty());
    }
}
