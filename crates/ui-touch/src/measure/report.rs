//! A drawing's measurement list and its CSV or paginated PDF export.
use std::path::Path;

use cadcraft_engine::Session;
use cadcraft_ui_egui::i18n::t;
use serde_json::json;

use super::Reading;
use crate::{output, widgets};

#[derive(Default)]
pub(super) struct Report {
    entries: Vec<Reading>,
    name: String,
    status: String,
}

impl Report {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, reading: Option<&Reading>, dir: Option<&Path>, scale: f64, precision: usize) {
        ui.collapsing(t("Measurement list"), |ui| {
            if ui.add_enabled(reading.is_some(), egui::Button::new(t("Add measurement"))).clicked()
                && let Some(value) = reading
            {
                self.entries.push(value.clone());
                self.status.clear();
            }
            if self.entries.is_empty() {
                return;
            }
            let mut remove = None;
            egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                for (i, r) in self.entries.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        let fields = values(r, scale).into_iter().map(|(k, v)| format!("{} {v:.precision$}", t(k))).collect::<Vec<_>>();
                        ui.label(format!("{}. {}", i + 1, fields.join(" · ")));
                        if ui.small_button(t("Remove")).clicked() {
                            remove = Some(i);
                        }
                    });
                }
            });
            if let Some(i) = remove {
                self.entries.remove(i);
            }
            if self.name.is_empty() && !ui.memory(|m| m.has_focus(ui.scope_id().with("report_name"))) {
                self.name = t("Measurements").into();
            }
            let label = ui.label(t("Report name"));
            ui.add(egui::TextEdit::singleline(&mut self.name).id(ui.scope_id().with("report_name"))).labelled_by(label.id);
            ui.horizontal_wrapped(|ui| {
                for ext in ["csv", "pdf"] {
                    if widgets::chip(ui, if ext == "csv" { "Export CSV" } else { "Export PDF" }).clicked() {
                        let result = dir
                            .ok_or_else(|| t("Drawings folder unavailable.").to_owned())
                            .and_then(|dir| output::create(dir, &self.name, ext, |path| self.write(path, ext, scale, precision)));
                        self.status = match result {
                            Ok((path, ())) => t("Saved {name}.").replace("{name}", &path.file_name().unwrap_or_default().to_string_lossy()),
                            Err(e) => e,
                        };
                    }
                }
            });
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
        });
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
