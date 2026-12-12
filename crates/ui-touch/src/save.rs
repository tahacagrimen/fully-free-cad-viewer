//! Save the active drawing, or export its current contents as a separate drawing.

use std::path::{Path, PathBuf};

use cadcraft_ui_egui::{CadApp, i18n::t};
use serde_json::{Value, json};

use crate::widgets;

#[derive(Default)]
pub(super) struct Save {
    stem: String,
    dwg: bool,
    version: Option<u16>,
    plot_format: usize,
    paper: usize,
    landscape: bool,
    last_output: Option<PathBuf>,
    pub(super) message: Option<String>,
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
        self.paper = 4;
        self.last_output = None;
    }

    pub(super) fn show(
        &mut self,
        app: &mut CadApp,
        ctx: &egui::Context,
        safe: egui::Rect,
        dir: Option<&Path>,
        actions: &mut Vec<crate::Action>,
    ) -> bool {
        let writable = app.session.try_state().and_then(|s| s.path.as_deref()).is_some_and(|path| dir.is_some() && Path::new(path).parent() == dir);
        widgets::sheet(
            ctx,
            "touch_save",
            safe,
            "Save drawing",
            |_| {},
            |ui| {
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
                            if widgets::segment(ui, label, self.dwg == dwg).clicked() {
                                self.dwg = dwg;
                            }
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
                    ui.collapsing(t("Export sheet"), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (i, label) in ["PDF", "PNG", "JPG"].iter().enumerate() {
                                if widgets::segment(ui, label, self.plot_format == i).clicked() {
                                    self.plot_format = i;
                                }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (i, label) in ["A0", "A1", "A2", "A3", "A4"].iter().enumerate() {
                                if widgets::segment(ui, label, self.paper == i).clicked() {
                                    self.paper = i;
                                }
                            }
                        });
                        ui.checkbox(&mut self.landscape, t("Landscape"));
                        if widgets::chip(ui, "Export").clicked() {
                            self.message = Some(self.export(app, dir).unwrap_or_else(|e| e));
                        }
                    });
                    if let Some(path) = self.last_output.as_deref().or_else(|| app.session.try_state()?.path.as_deref().map(Path::new)) {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        ui.label(name.as_ref());
                        ui.horizontal_wrapped(|ui| {
                            if widgets::chip(ui, "Share file").clicked() {
                                actions.push(crate::Action::Share(path.to_owned()));
                            }
                            let printable = path.extension().and_then(|e| e.to_str()).is_some_and(|s| matches!(s, "pdf" | "png" | "jpg"));
                            if printable && widgets::chip(ui, "Print").clicked() {
                                actions.push(crate::Action::Print(path.to_owned()));
                            }
                        });
                    }
                    if let Some(message) = &self.message {
                        let label = ui.label(message);
                        ctx.accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
                    }
                });
            },
        )
    }

    fn copy(&mut self, app: &mut CadApp, dir: Option<&Path>) -> Result<String, String> {
        let mut params = json!({});
        if self.dwg
            && let Some(version) = self.version
        {
            params["version"] = json!(version);
        }
        self.write(app, dir, if self.dwg { "dwg" } else { "dxf" }, "export", params)
    }

    fn export(&mut self, app: &mut CadApp, dir: Option<&Path>) -> Result<String, String> {
        let (format, device) = [("pdf", "CADCraft PDF"), ("png", "CADCraft PNG"), ("jpg", "CADCraft JPEG")][self.plot_format];
        self.write(app, dir, format, "plot", json!({"device":device,"paper":format!("A{}",self.paper),"landscape":self.landscape,"fit":true}))
    }

    fn write(&mut self, app: &mut CadApp, dir: Option<&Path>, ext: &str, cmd: &str, mut params: Value) -> Result<String, String> {
        let dir = dir.ok_or_else(|| t("Drawings folder unavailable.").to_owned())?;
        let (path, report) = crate::output::create(dir, &self.stem, ext, |path| {
            params["path"] = json!(path);
            app.run(cmd, params)
        })?;
        let message = t("Saved {name}.").replace("{name}", &path.file_name().unwrap_or_default().to_string_lossy());
        self.last_output = Some(path);
        Ok(summary(&message, &report))
    }
}

fn summary(message: &str, report: &Value) -> String {
    let mut lines = vec![message.to_owned()];
    if let Some(warnings) = report["warnings"].as_array() {
        lines.extend(warnings.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    if let Some(lost) = report["notSaved"].as_object().filter(|m| !m.is_empty()) {
        lines.push(
            t("Objects omitted from this file: {objects}")
                .replace("{objects}", &lost.iter().map(|(k, v)| format!("{k} ({v})")).collect::<Vec<_>>().join(", ")),
        );
    }
    lines.join("\n")
}
