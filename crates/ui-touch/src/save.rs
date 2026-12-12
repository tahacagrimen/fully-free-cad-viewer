//! Save the active drawing, or export its current contents as a separate drawing.

use std::path::Path;

use cadcraft_ui_egui::{CadApp, i18n::t};
use serde_json::{Value, json};

use crate::widgets;

#[derive(Default)]
pub(super) struct Save {
    stem: String,
    dwg: bool,
    version: Option<u16>,
    message: Option<String>,
}

impl Save {
    pub(super) fn open(&mut self, app: &CadApp) {
        let title = app.session.try_state().map(|s| s.title.as_str()).unwrap_or("Drawing");
        let path = Path::new(title);
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(title);
        self.stem = format!("{stem} {}", t("copy"));
        self.dwg = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("dwg"));
        self.message = None;
        self.version = None;
    }

    pub(super) fn show(&mut self, app: &mut CadApp, ctx: &egui::Context, safe: egui::Rect, dir: Option<&Path>) -> bool {
        let writable = app.session.try_state().and_then(|s| s.path.as_deref()).is_some_and(|path| dir.is_some() && Path::new(path).parent() == dir);
        widgets::sheet(ctx, "touch_save", safe, "Save drawing", |_| {}, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if writable && widgets::chip(ui, "Save").clicked() {
                    self.message = Some(match app.run("qsave", json!({})) {
                        Ok(report) => summary(t("Drawing saved."), &report),
                        Err(e) => e,
                    });
                }
                let label = ui.label(t("Copy name"));
                ui.text_edit_singleline(&mut self.stem).labelled_by(label.id);
                ui.horizontal_wrapped(|ui| {
                    for (dwg, label) in [(false, "DXF"), (true, "DWG")] {
                        if widgets::segment(ui, label, self.dwg == dwg).clicked() { self.dwg = dwg; }
                    }
                });
                if self.dwg {
                    egui::ComboBox::from_label(t("DWG version"))
                        .selected_text(self.version.map(|v| v.to_string()).unwrap_or_else(|| t("Drawing version").into()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.version, None, t("Drawing version"));
                            for version in [2000, 2004, 2007, 2010, 2013, 2018] {
                                ui.selectable_value(&mut self.version, Some(version), version.to_string());
                            }
                        });
                }
                if widgets::chip(ui, "Save a copy").clicked() {
                    self.message = Some(self.copy(app, dir).unwrap_or_else(|e| e));
                }
                if let Some(message) = &self.message {
                    let label = ui.label(message);
                    ctx.accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
                }
            });
        })
    }

    fn copy(&self, app: &mut CadApp, dir: Option<&Path>) -> Result<String, String> {
        let dir = dir.ok_or_else(|| t("Drawings folder unavailable.").to_owned())?;
        let stem = self.stem.trim();
        if Path::new(stem).file_name().and_then(|n| n.to_str()) != Some(stem) || stem.starts_with('.') {
            return Err(t("Enter a file name without a folder.").to_owned());
        }
        let name = format!("{stem}.{}", if self.dwg { "dwg" } else { "dxf" });
        let target = dir.join(&name);
        // Encode with the registered export command, keeping the open document and its
        // undo history intact. Publish only the finished file without replacing another entry.
        let work = tempfile::tempdir_in(dir).map_err(|e| e.to_string())?;
        let path = work.path().join(&name);
        let mut params = json!({"path": path});
        if self.dwg && let Some(version) = self.version {
            params["version"] = json!(version);
        }
        let report = app.run("export", params)?;
        std::fs::hard_link(&path, &target).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists { t("A drawing already has that name.").into() } else { e.to_string() }
        })?;
        Ok(summary(&t("Saved {name}.").replace("{name}", &name), &report))
    }
}

fn summary(message: &str, report: &Value) -> String {
    let mut lines = vec![message.to_owned()];
    if let Some(warnings) = report["warnings"].as_array() {
        lines.extend(warnings.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    if let Some(lost) = report["notSaved"].as_object().filter(|m| !m.is_empty()) {
        lines.push(t("Objects omitted from this file: {objects}").replace("{objects}", &lost.iter().map(|(k,v)| format!("{k} ({v})")).collect::<Vec<_>>().join(", ")));
    }
    lines.join("\n")
}
