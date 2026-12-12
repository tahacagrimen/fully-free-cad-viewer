//! Line icons of the touch front end, drawn here on a 24-unit grid with one stroke weight. They
//! are our own artwork. Each is a short path: `M`ove, `L`ine, `C`urve and `Z` close as in an SVG
//! path, `O cx cy r` a circle, `D cx cy r` a dot, `A cx cy r from to` an arc (degrees, clockwise
//! from the right) and `R x y w h r` a rounded rectangle.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

macro_rules! glyphs {
    ($($name:ident $path:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Glyph { $($name),* }

        impl Glyph {
            #[cfg(test)]
            const ALL: &[Glyph] = &[$(Glyph::$name),*];

            fn path(self) -> &'static str {
                match self { $(Glyph::$name => $path),* }
            }
        }
    };
}

glyphs! {
    Back "M 14.5 5 L 7.5 12 L 14.5 19",
    Forward "M 9.5 6 L 15.5 12 L 9.5 18",
    Up "M 6 14.5 L 12 8.5 L 18 14.5",
    Down "M 6 9.5 L 12 15.5 L 18 9.5",
    Close "M 6.5 6.5 L 17.5 17.5 M 17.5 6.5 L 6.5 17.5",
    Plus "M 12 5 L 12 19 M 5 12 L 19 12",
    Minus "M 5 12 L 19 12",
    Check "M 5 12.5 L 10 17.5 L 19.5 7",
    More "D 5.5 12 1.7 D 12 12 1.7 D 18.5 12 1.7",
    Settings "M 4 7 L 9.5 7 M 15 7 L 20 7 O 12.2 7 2.6 M 4 17 L 7 17 M 12.4 17 L 20 17 O 9.7 17 2.6",
    Search "O 10.5 10.5 6.2 M 15.2 15.2 L 20 20",
    Layers "M 12 3.5 L 20.5 8 L 12 12.5 L 3.5 8 Z M 3.5 12.2 L 12 16.7 L 20.5 12.2 M 3.5 16.2 L 12 20.7 L 20.5 16.2",
    Sheets "R 8 3.5 12 14 2.5 M 5 7.5 C 4.2 7.7 4 8.3 4 9.2 L 4 18 C 4 19.7 4.8 20.5 6.5 20.5 L 15 20.5 C 15.9 20.5 16.5 20.3 16.7 19.8",
    Ruler "M 15.8 3 L 21 8.2 L 8.2 21 L 3 15.8 Z M 12.6 6.2 L 14.9 8.5 M 9.4 9.4 L 12.9 12.9 M 6.2 12.6 L 8.5 14.9",
    Pen "M 4.5 19.5 L 5.6 15 L 16 4.6 C 17 3.6 18.3 3.6 19.3 4.7 C 20.4 5.7 20.4 7 19.4 8 L 9 18.4 Z M 14 6.6 L 17.4 10",
    Fit "M 4 9 L 4 6 C 4 4.8 4.8 4 6 4 L 9 4 M 15 4 L 18 4 C 19.2 4 20 4.8 20 6 L 20 9 M 20 15 L 20 18 C 20 19.2 19.2 20 18 20 L 15 20 M 9 20 L 6 20 C 4.8 20 4 19.2 4 18 L 4 15",
    Share "M 12 14.5 L 12 3.5 M 8 7.2 L 12 3.2 L 16 7.2 M 8 10.5 L 7 10.5 C 5.6 10.5 5 11.1 5 12.5 L 5 18.5 C 5 19.9 5.6 20.5 7 20.5 L 17 20.5 C 18.4 20.5 19 19.9 19 18.5 L 19 12.5 C 19 11.1 18.4 10.5 17 10.5 L 16 10.5",
    Save "M 12 3.5 L 12 14.5 M 8 10.8 L 12 14.8 L 16 10.8 M 4.5 14.5 L 4.5 17.5 C 4.5 19.3 5.7 20.5 7.5 20.5 L 16.5 20.5 C 18.3 20.5 19.5 19.3 19.5 17.5 L 19.5 14.5",
    Copy "R 8.5 8.5 11.5 11.5 2.6 M 5.5 15.3 C 4.5 15.2 4 14.5 4 13.2 L 4 6.6 C 4 4.9 4.9 4 6.6 4 L 13.2 4 C 14.5 4 15.2 4.5 15.3 5.5",
    Page "M 13.5 3.5 L 7.5 3.5 C 6 3.5 5 4.5 5 6 L 5 18 C 5 19.5 6 20.5 7.5 20.5 L 16.5 20.5 C 18 20.5 19 19.5 19 18 L 19 9 Z M 13.5 3.5 L 13.5 9 L 19 9",
    Print "M 7 9 L 7 4 L 17 4 L 17 9 M 7 17 L 6 17 C 4.6 17 3.5 16 3.5 14.5 L 3.5 11.5 C 3.5 10 4.6 9 6 9 L 18 9 C 19.4 9 20.5 10 20.5 11.5 L 20.5 14.5 C 20.5 16 19.4 17 18 17 L 17 17 R 7 13.5 10 7 1",
    Undo "M 8 4.5 L 4 8.5 L 8 12.5 M 4.5 8.5 L 14.5 8.5 C 17.8 8.5 20 10.7 20 13.8 C 20 16.9 17.8 19 14.5 19 L 10 19",
    Redo "M 16 4.5 L 20 8.5 L 16 12.5 M 19.5 8.5 L 9.5 8.5 C 6.2 8.5 4 10.7 4 13.8 C 4 16.9 6.2 19 9.5 19 L 14 19",
    Trash "M 4.5 6.5 L 19.5 6.5 M 9 6.2 L 9.6 4 L 14.4 4 L 15 6.2 M 6.3 6.8 L 7.2 18.3 C 7.3 19.7 8.2 20.5 9.5 20.5 L 14.5 20.5 C 15.8 20.5 16.7 19.7 16.8 18.3 L 17.7 6.8 M 10 10.5 L 10.3 16.5 M 14 10.5 L 13.7 16.5",
    Photo "R 3.5 5 17 14 3 O 8.5 10 1.6 M 4 17 L 9.3 13.4 L 12 15.4 L 15.5 11.6 L 20.2 15.8",
    Mic "R 9 3 6 11 3 M 5.5 11.5 C 5.5 15.3 8.2 17.6 12 17.6 C 15.8 17.6 18.5 15.3 18.5 11.5 M 12 17.8 L 12 21",
    Stop "R 6.5 6.5 11 11 2.5",
    Grid "R 4 4 16 16 2.5 M 9.33 4 L 9.33 20 M 14.67 4 L 14.67 20 M 4 9.33 L 20 9.33 M 4 14.67 L 20 14.67",
    Contrast "O 12 12 8 M 12 4 L 12 20 M 14.5 5 L 14.5 19 M 17 6.6 L 17 17.4",
    Eye "M 2.8 12 C 5 7.6 8.3 5.5 12 5.5 C 15.7 5.5 19 7.6 21.2 12 C 19 16.4 15.7 18.5 12 18.5 C 8.3 18.5 5 16.4 2.8 12 Z O 12 12 2.9",
    EyeOff "M 4.5 4.5 L 19.5 19.5 M 9.6 5.8 C 10.4 5.6 11.2 5.5 12 5.5 C 15.7 5.5 19 7.6 21.2 12 C 20.5 13.4 19.7 14.5 18.8 15.4 M 6.4 7.4 C 5 8.5 3.8 10 2.8 12 C 5 16.4 8.3 18.5 12 18.5 C 13.6 18.5 15.1 18.1 16.5 17.3",
    Bookmark "M 6.5 5.8 C 6.5 4.4 7.3 3.5 8.8 3.5 L 15.2 3.5 C 16.7 3.5 17.5 4.4 17.5 5.8 L 17.5 20.2 L 12 15.8 L 6.5 20.2 Z",
    List "M 9 6.5 L 20 6.5 M 9 12 L 20 12 M 9 17.5 L 20 17.5 D 4.8 6.5 1.2 D 4.8 12 1.2 D 4.8 17.5 1.2",
    Blocks "R 4 4 6.7 6.7 1.8 R 13.3 4 6.7 6.7 1.8 R 4 13.3 6.7 6.7 1.8 R 13.3 13.3 6.7 6.7 1.8",
    Model "M 12 3.2 L 19.8 7.6 L 19.8 16.4 L 12 20.8 L 4.2 16.4 L 4.2 7.6 Z M 4.4 7.7 L 12 12 L 19.6 7.7 M 12 12 L 12 20.6",
    Replace "M 16 3.5 L 19.5 7 L 16 10.5 M 19 7 L 5 7 M 8 13.5 L 4.5 17 L 8 20.5 M 5 17 L 19 17",
    Clear "M 20 19.5 L 10 19.5 M 9.6 19.3 L 4.6 14.3 C 3.7 13.4 3.7 12.3 4.6 11.4 L 11.8 4.6 C 12.7 3.7 13.8 3.7 14.7 4.6 L 19.4 9.3 C 20.3 10.2 20.3 11.3 19.4 12.2 L 12.3 19.3 M 8 8.4 L 15.6 16",
    Distance "M 4 8 L 4 16 M 20 8 L 20 16 M 4.5 12 L 19.5 12 M 7.5 9.3 L 4.8 12 L 7.5 14.7 M 16.5 9.3 L 19.2 12 L 16.5 14.7",
    Area "M 5 8 L 13.5 4.5 L 20 11 L 16.5 19.5 L 6.5 18 Z D 5 8 1.7 D 13.5 4.5 1.7 D 20 11 1.7 D 16.5 19.5 1.7 D 6.5 18 1.7",
    Point "M 12 3 L 12 8 M 12 16 L 12 21 M 3 12 L 8 12 M 16 12 L 21 12 O 12 12 4 D 12 12 1.3",
    Angle "M 18.5 5 L 4.5 18.5 L 20 18.5 A 4.5 18.5 8.5 -44 0",
    Length "M 4 18 C 5 10 10 13 12 10.5 C 14 8 13.5 5 20 5 D 4 18 1.7 D 20 5 1.7",
    Line "M 5.5 18.5 L 18.5 5.5 D 5.5 18.5 1.8 D 18.5 5.5 1.8",
    Arrow "M 5 19 L 18.5 5.5 M 10.5 5 L 19 5 L 19 13.5",
    Rectangle "R 4 6 16 12 1.5",
    Ellipse "M 3.8 12 C 3.8 8.4 7.3 6 12 6 C 16.7 6 20.2 8.4 20.2 12 C 20.2 15.6 16.7 18 12 18 C 7.3 18 3.8 15.6 3.8 12 Z",
    Text "M 5.5 8 L 5.5 5 L 18.5 5 L 18.5 8 M 12 5 L 12 19 M 9.5 19 L 14.5 19",
    Leader "M 20 6 L 11 6 L 5 18 M 4.7 12.6 L 4.7 18.6 L 10 15.7 M 14 10 L 20 10",
    Cloud "M 7 18 C 4.6 18 3.2 16.4 3.2 14.5 C 3.2 12.6 4.5 11.3 6.2 11 C 6 7.9 8 5.8 10.8 5.8 C 12.9 5.8 14.6 7 15.3 8.9 C 18.4 8.5 20.8 10.5 20.8 13.5 C 20.8 16.2 19 18 16.5 18 Z",
    Freehand "M 3.5 15.5 C 5.5 8 8.5 5.5 9.8 7 C 11.3 8.7 6.5 15.8 8.2 17 C 9.8 18.1 12.8 11 14.6 12 C 16.1 12.9 13.6 16.6 15.2 17.2 C 16.8 17.8 18.6 15.8 20.5 14",
    Trim "O 6.5 6.8 2.6 O 6.5 17.2 2.6 M 8.7 8.2 L 20 16.2 M 8.7 15.8 L 20 7.8",
    Extend "M 19.5 4 L 19.5 20 M 4 12 L 15.5 12 M 11.8 8.3 L 15.5 12 L 11.8 15.7",
    Offset "M 4 19.5 L 4 12 C 4 7.5 7.5 4 12 4 L 19.5 4 M 10.5 19.5 L 10.5 13.5 C 10.5 11.6 11.6 10.5 13.5 10.5 L 19.5 10.5",
    Fillet "M 5 20 L 5 14 C 5 8.5 8.5 5 14 5 L 20 5",
    Chamfer "M 5 20 L 5 12 L 12 5 L 20 5",
    ZoomIn "O 10.5 10.5 6.2 M 15.2 15.2 L 20 20 M 10.5 7.8 L 10.5 13.2 M 7.8 10.5 L 13.2 10.5",
    ZoomOut "O 10.5 10.5 6.2 M 15.2 15.2 L 20 20 M 7.8 10.5 L 13.2 10.5",
}

/// Segments a curve is drawn with (icons are at most a few dozen points wide).
const STEPS: usize = 14;

struct Pen {
    rect: Rect,
    stroke: Stroke,
    shapes: Vec<Shape>,
    run: Vec<Pos2>,
}

impl Pen {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.rect.min + vec2(x, y) * (self.rect.width() / 24.0)
    }

    fn size(&self, v: f32) -> f32 {
        v * self.rect.width() / 24.0
    }

    /// End the open line, with round caps.
    fn lift(&mut self) {
        let run = std::mem::take(&mut self.run);
        if let ([first, .., last], true) = (&run[..], run.len() > 1) {
            for end in [first, last] {
                self.shapes.push(Shape::circle_filled(*end, self.stroke.width / 2.0, self.stroke.color));
            }
            self.shapes.push(Shape::line(run, self.stroke));
        }
    }

    fn curve(&mut self, a: Pos2, b: Pos2, end: Pos2) {
        let Some(&start) = self.run.last() else { return };
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            let p = start.to_vec2() * (u * u * u) + a.to_vec2() * (3.0 * u * u * t) + b.to_vec2() * (3.0 * u * t * t) + end.to_vec2() * (t * t * t);
            self.run.push(p.to_pos2());
        }
    }

    /// One command with its numbers; false when the path is malformed.
    fn step(&mut self, op: &str, n: &[f32]) -> bool {
        match (op, n) {
            ("M", &[x, y]) => {
                self.lift();
                self.run.push(self.at(x, y));
            }
            ("L", &[x, y]) => self.run.push(self.at(x, y)),
            ("C", &[ax, ay, bx, by, x, y]) => self.curve(self.at(ax, ay), self.at(bx, by), self.at(x, y)),
            ("Z", []) => {
                let run = std::mem::take(&mut self.run);
                self.shapes.push(Shape::closed_line(run, self.stroke));
            }
            ("O", &[x, y, r]) => {
                self.lift();
                self.shapes.push(Shape::circle_stroke(self.at(x, y), self.size(r), self.stroke));
            }
            ("D", &[x, y, r]) => {
                self.lift();
                self.shapes.push(Shape::circle_filled(self.at(x, y), self.size(r), self.stroke.color));
            }
            ("A", &[x, y, r, from, to]) => {
                self.lift();
                let turn = |i: usize| (from + (to - from) * i as f32 / STEPS as f32).to_radians();
                self.run = (0..=STEPS).map(|i| self.at(x + r * turn(i).cos(), y + r * turn(i).sin())).collect();
            }
            ("R", &[x, y, w, h, r]) => {
                self.lift();
                let rect = Rect::from_min_max(self.at(x, y), self.at(x + w, y + h));
                self.shapes.push(Shape::rect_stroke(rect, self.size(r), self.stroke, egui::StrokeKind::Middle));
            }
            _ => return false,
        }
        true
    }

    fn draw(&mut self, path: &str) -> bool {
        let mut words = path.split_ascii_whitespace().peekable();
        let mut good = true;
        while let Some(op) = words.next() {
            let mut numbers = Vec::new();
            while let Some(n) = words.peek().and_then(|w| w.parse::<f32>().ok()) {
                numbers.push(n);
                words.next();
            }
            good &= self.step(op, &numbers);
        }
        self.lift();
        good
    }
}

/// Draw `glyph` in `color`, `size` points wide, around `center`.
pub(crate) fn paint(painter: &Painter, center: Pos2, size: f32, glyph: Glyph, color: Color32) {
    let rect = Rect::from_center_size(pos2(center.x, center.y), vec2(size, size));
    let mut pen = Pen { rect, stroke: Stroke::new((size / 24.0 * 1.75).max(1.2), color), shapes: Vec::new(), run: Vec::new() };
    pen.draw(glyph.path());
    painter.extend(pen.shapes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_path_parses_and_stays_on_its_grid() {
        let grid = Rect::from_min_size(pos2(0.0, 0.0), vec2(24.0, 24.0));
        for glyph in Glyph::ALL {
            let mut pen = Pen { rect: grid, stroke: Stroke::new(1.75, Color32::WHITE), shapes: Vec::new(), run: Vec::new() };
            assert!(pen.draw(glyph.path()), "{glyph:?}");
            assert!(!pen.shapes.is_empty(), "{glyph:?}");
            for shape in &pen.shapes {
                assert!(grid.contains_rect(shape.visual_bounding_rect()), "{glyph:?} leaves its grid");
            }
        }
    }
}
