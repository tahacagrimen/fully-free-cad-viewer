//! A drawing's measurement list and its CSV or paginated PDF export.
use std::path::{Path, PathBuf};

use cadcraft_engine::Session;
use cadcraft_ui_egui::i18n::t;
use serde_json::json;

use super::{Format, Reading};
use crate::glyphs::Glyph;
use crate::sheet::Sheet;
use crate::theme::Palette;
use crate::widgets::{self, End, Row, Tone};
use crate::{Action, output};

#[derive(Default)]
pub(super) struct Report {
    entries: Vec<Reading>,
    name: Option<String>,
    saved: Option<PathBuf>,
    status: Option<Result<String, String>>,
}

impl Report {
    pub(super) fn add(&mut self, reading: Reading) {
        self.entries.push(reading);
        self.saved = None;
        self.status = None;
    }

    /// The button that opens the list: how many are kept.
    pub(super) fn label(&self) -> String {
        if self.entries.is_empty() { t("List").to_owned() } else { format!("{} ({})", t("List"), self.entries.len()) }
    }

    /// The list, with its exports. Returns whether it stays open.
    pub(super) fn show(&mut self, ctx: &egui::Context, dir: Option<&Path>, format: &Format, actions: &mut Vec<Action>) -> bool {
        let sheet = Sheet::new("touch_measurements", t("Measurements"));
        let sheet = if self.entries.is_empty() { sheet.fits() } else { sheet };
        sheet.show(ctx, |_| {}, |ui| self.content(ui, dir, format, actions)).open
    }

    fn content(&mut self, ui: &mut egui::Ui, dir: Option<&Path>, format: &Format, actions: &mut Vec<Action>) {
        if self.entries.is_empty() {
            widgets::note(ui, t("Measure something and tap Keep to collect the results here."));
            return;
        }
        let mut remove = None;
        widgets::group(ui, |ui| {
            for (i, reading) in self.entries.iter().enumerate() {
                let (glyph, value, detail) = describe(reading, format);
                let row = Row::named(&value).glyph(glyph).detail(detail).end(End::Room).show(ui);
                if widgets::row_button(ui, &row, Glyph::Trash, &t("Remove measurement {n}").replace("{n}", &(i + 1).to_string())) {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove {
            self.entries.remove(i);
            self.saved = None;
        }
        widgets::heading(ui, "Export");
        let name = self.name.get_or_insert_with(|| t("Measurements").into());
        widgets::field(ui, name, "Report name", "Report name");
        let name = name.clone();
        ui.columns_const(|[left, right]| {
            for (ui, ext, label) in [(left, "pdf", "Export PDF"), (right, "csv", "Export CSV")] {
                if widgets::button(ui, None, label, Tone::Quiet).clicked() {
                    let result = dir
                        .ok_or_else(|| t("Drawings folder unavailable.").to_owned())
                        .and_then(|dir| output::create(dir, &name, ext, |path| self.write(path, ext, format.factor, format.precision)));
                    self.status = Some(result.map(|(path, ())| {
                        let message = t("Saved {name}.").replace("{name}", &path.file_name().unwrap_or_default().to_string_lossy());
                        self.saved = Some(path);
                        message
                    }));
                }
            }
        });
        match &self.status {
            Some(Ok(message)) => widgets::announce(ui, message, Palette::get().text_dim),
            Some(Err(message)) => widgets::announce(ui, message, Palette::get().danger),
            None => {}
        }
        if let Some(path) = &self.saved
            && widgets::button(ui, Some(Glyph::Share), "Share file", Tone::Main).clicked()
        {
            actions.push(Action::Share(path.clone()));
        }
    }

    fn write(&self, path: &Path, ext: &str, scale: f64, precision: usize) -> Result<(), String> {
        if self.entries.is_empty() {
            return Err(t("Add a measurement first.").into());
        }
        let mut rows = Vec::new();
        for (i, r) in self.entries.iter().enumerate() {
            for (kind, v) in values(r, scale) {
                if !v.is_finite() {
                    return Err(t("This value is too large to export.").into());
                }
                rows.push((i + 1, kind, format!("{v:.precision$}")));
            }
        }
        if ext == "csv" {
            let mut csv = String::from("Measurement,Quantity,Value\r\n");
            for (i, kind, v) in rows {
                csv.push_str(&format!("{i},{kind},{v}\r\n"));
            }
            return std::fs::write(path, csv).map_err(|e| e.to_string());
        }
        pdf(&rows, path)
    }
}

/// An icon, the result and its details for the list.
fn describe(reading: &Reading, format: &Format) -> (Glyph, String, String) {
    match *reading {
        Reading::Distance { distance, dx, dy, .. } => {
            (Glyph::Distance, format.length(distance), format!("ΔX {}   ΔY {}", format.length(dx), format.length(dy)))
        }
        Reading::Area { area, perimeter } => (Glyph::Area, format.area(area), format!("{} {}", t("Perimeter"), format.length(perimeter))),
        Reading::Angle(angle) => (Glyph::Angle, format!("{angle:.2}°"), t("Angle").into()),
        Reading::Length(length) => (Glyph::Length, format.length(length), t("Length").into()),
        Reading::Point { x, y } => (Glyph::Point, format!("X {}   Y {}", format.length(x), format.length(y)), t("Point").into()),
    }
}

fn values(r: &Reading, scale: f64) -> Vec<(&'static str, f64)> {
    match *r {
        Reading::Distance { distance, dx, dy, angle } => {
            vec![("Distance", distance * scale), ("Delta X", dx * scale), ("Delta Y", dy * scale), ("Angle (degrees)", angle)]
        }
        Reading::Angle(a) => vec![("Angle (degrees)", a)],
        Reading::Length(l) => vec![("Length", l * scale)],
        Reading::Area { area, perimeter } => vec![("Area", area * scale * scale), ("Perimeter", perimeter * scale)],
        Reading::Point { x, y } => vec![("X", x * scale), ("Y", y * scale)],
    }
}

fn pdf(rows: &[(usize, &str, String)], path: &Path) -> Result<(), String> {
    // Use the same font and vector PDF writer as drawing exports. Each group is a
    // paper-space layout in a separate in-memory document; the open drawing is untouched.
    let mut report = Session::new();
    let mut run = |id: &str, args| report.execute(id, &args).map_err(|e| e.to_string());
    run("undo", json!({"mode":"control","control":"none"}))?;
    let mut sheets = Vec::new();
    for (i, page) in rows.chunks(32).enumerate() {
        let name = format!("Report {}", i + 1);
        run("layout.new", json!({"name":name,"viewport":false}))?;
        run("layout.set", json!({"name":name}))?;
        run("pagesetup", json!({"layout":name,"paper":"A4","landscape":false,"paperUnits":"mm"}))?;
        run("text", json!({"at":[14,274],"height":5,"text":format!("{}  {}",t("Measurements"),i+1)}))?;
        for (line, (n, kind, value)) in page.iter().enumerate() {
            let y = 260.0 - line as f64 * 7.4;
            run("text", json!({"at":[14,y],"height":3.2,"text":format!("{n}.  {}   {value}",t(kind))}))?;
        }
        sheets.push(name);
    }
    run("exportpdf", json!({"path":path,"layouts":sheets,"landscape":false,"fit":false}))?;
    Ok(())
}
