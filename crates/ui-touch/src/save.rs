//! Save the active drawing, share it, or write its current contents as another file.

use std::path::{Path, PathBuf};

use cadcraft_ui_egui::{CadApp, i18n::t};
use serde_json::{Value, json};

use crate::Action;
use crate::glyphs::Glyph;
use crate::sheet::Sheet;
use crate::theme::{self, Palette, Weight};
use crate::widgets::{self, End, Row, Tone};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Page {
    #[default]
    Main,
    /// Save a copy as a drawing.
    Copy,
    /// Export a sheet as a document or a picture.
    Export,
}

#[derive(Default)]
pub(super) struct Save {
    page: Page,
    stem: String,
    dwg: bool,
    version: Option<u16>,
    /// The version list is open.
    versions: bool,
    plot_format: usize,
    paper: usize,
    landscape: bool,
    last_output: Option<PathBuf>,
    message: Option<String>,
    pub(super) error: Option<String>,
}

/// Whether the open drawing is a file of `dir`, which Save may replace (the sample is not).
pub(super) fn writable(app: &CadApp, dir: Option<&Path>) -> bool {
    app.session.try_state().and_then(|s| s.path.as_deref()).is_some_and(|path| dir.is_some() && Path::new(path).parent() == dir)
}

impl Save {
    pub(super) fn open(&mut self, app: &CadApp) {
        let title = app.session.try_state().map(|s| s.title.as_str()).unwrap_or("Drawing");
        *self = Self {
            dwg: Path::new(title).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("dwg")),
            paper: 4,
            landscape: self.landscape,
            plot_format: self.plot_format,
            ..Self::default()
        };
    }

    /// Go to "Save a copy".
    pub(super) fn copy_page(&mut self) {
        self.page = Page::Copy;
        self.stem.clear();
    }

    /// The name offered for a copy or an export; a copy must not have the drawing's own name.
    fn offer_name(&mut self, app: &CadApp) {
        if self.stem.is_empty() {
            let title = app.session.try_state().map(|s| crate::files::stem(&s.title)).unwrap_or_else(|| "Drawing".into());
            self.stem = if self.page == Page::Copy { format!("{title} {}", t("copy")) } else { title };
        }
    }

    /// Write the drawing to its file. False when it could not be saved ([`Save::show`] says why).
    pub(super) fn save(&mut self, app: &mut CadApp) -> bool {
        match app.run("qsave", json!({})) {
            Ok(report) => {
                self.error = None;
                self.message = Some(summary(t("Drawing saved."), &report));
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// The sheet. Returns whether it stays open.
    pub(super) fn show(&mut self, app: &mut CadApp, ctx: &egui::Context, dir: Option<&Path>, actions: &mut Vec<Action>) -> bool {
        let title = match self.page {
            Page::Main => t("Save and share"),
            Page::Copy => t("Save a copy"),
            Page::Export => t("Export sheet"),
        };
        let page = self.page;
        let shown = Sheet::new("touch_save", title).fits().back(page != Page::Main).show(
            ctx,
            |_| {},
            |ui| {
                match page {
                    Page::Main => self.main(app, ui, dir, actions),
                    Page::Copy => self.copy_form(app, ui, dir),
                    Page::Export => self.export_form(app, ui, dir),
                }
                if let Some(error) = &self.error {
                    widgets::announce(ui, error, Palette::get().danger);
                }
            },
        );
        if shown.back {
            self.page = Page::Main;
            self.error = None;
        }
        if self.page != page {
            self.stem.clear();
            ctx.request_repaint();
        }
        shown.open
    }

    fn main(&mut self, app: &mut CadApp, ui: &mut egui::Ui, dir: Option<&Path>, actions: &mut Vec<Action>) {
        let (writable, dirty) = (writable(app, dir), app.session.try_state().is_some_and(|s| s.is_dirty()));
        let path = app.session.try_state().and_then(|s| s.path.as_deref()).map(PathBuf::from);
        self.result(ui, actions);
        widgets::group(ui, |ui| {
            if writable {
                let detail = if dirty { t("Replace the file with your changes") } else { t("All changes are saved") };
                let save = ui.add_enabled_ui(dirty, |ui| Row::new("Save").glyph(Glyph::Save).detail(detail).show(ui));
                if save.inner.clicked() {
                    self.save(app);
                }
            }
            // The file on disk doesn't have the changes yet: sharing it would send the old drawing.
            let (label, detail) = match (dirty, writable) {
                (false, _) => ("Share file", t("Send the drawing to another app or person")),
                (true, true) => ("Save and share", t("Save your changes, then send the drawing")),
                (true, false) => ("Share with changes", t("Save a copy with your changes first")),
            };
            if Row::new(label).glyph(Glyph::Share).detail(detail).show(ui).clicked() {
                match path.filter(|_| !dirty || writable) {
                    Some(path) if !dirty || self.save(app) => actions.push(Action::Share(path)),
                    Some(_) => {}
                    None => self.page = Page::Copy,
                }
            }
        });
        widgets::group(ui, |ui| {
            if Row::new("Save a copy").glyph(Glyph::Copy).detail(t("As DXF or DWG, in another version")).end(End::Forward).show(ui).clicked() {
                self.page = Page::Copy;
            }
            if Row::new("Export sheet").glyph(Glyph::Print).detail(t("PDF, PNG or JPG for sharing and printing")).end(End::Forward).show(ui).clicked()
            {
                self.page = Page::Export;
            }
        });
    }

    /// What was just written, with the ways to pass it on.
    fn result(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(message) = &self.message else { return };
        let p = Palette::get();
        egui::Frame::NONE.fill(p.tint_soft).corner_radius(16).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (first, rest) = message.split_once('\n').unwrap_or((message, ""));
            let label = ui.add(egui::Label::new(theme::text(first, 15.5, Weight::Semibold, p.text)).wrap());
            ui.ctx().accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
            if !rest.is_empty() {
                ui.add(egui::Label::new(theme::text(rest, 13.5, Weight::Regular, p.text_dim)).wrap());
            }
            let Some(path) = &self.last_output else { return };
            ui.horizontal(|ui| {
                if widgets::pill(ui, Some(Glyph::Share), "Share file", Tone::Main).clicked() {
                    actions.push(Action::Share(path.clone()));
                }
                let printable = path.extension().and_then(|e| e.to_str()).is_some_and(|s| matches!(s, "pdf" | "png" | "jpg"));
                if printable && widgets::pill(ui, Some(Glyph::Print), "Print", Tone::Quiet).clicked() {
                    actions.push(Action::Print(path.clone()));
                }
            });
        });
    }

    fn copy_form(&mut self, app: &mut CadApp, ui: &mut egui::Ui, dir: Option<&Path>) {
        self.offer_name(app);
        widgets::field(ui, &mut self.stem, "Copy name", "Copy name");
        if let Some(i) = widgets::segmented(ui, "copy_format", &["DXF", "DWG"], usize::from(self.dwg)) {
            self.dwg = i == 1;
        }
        if self.dwg {
            let name = |version: Option<u16>| version.map_or_else(|| t("Drawing version").to_owned(), |v| v.to_string());
            widgets::group(ui, |ui| {
                if Row::new("DWG version").value(name(self.version)).end(End::Forward).show(ui).clicked() {
                    self.versions = !self.versions;
                }
                if !self.versions {
                    return;
                }
                for version in [None, Some(2018), Some(2013), Some(2010), Some(2007), Some(2004), Some(2000)] {
                    if Row::named(&name(version)).end(End::Check(self.version == version)).show(ui).clicked() {
                        self.version = version;
                        self.versions = false;
                    }
                }
            });
        }
        if widgets::button(ui, Some(Glyph::Save), "Save a copy", Tone::Main).clicked() {
            let result = self.copy(app, dir);
            self.finish(result);
        }
    }

    fn export_form(&mut self, app: &mut CadApp, ui: &mut egui::Ui, dir: Option<&Path>) {
        self.offer_name(app);
        widgets::field(ui, &mut self.stem, "File name", "File name");
        if let Some(i) = widgets::segmented(ui, "export_format", &["PDF", "PNG", "JPG"], self.plot_format) {
            self.plot_format = i;
        }
        widgets::heading(ui, "Paper");
        if let Some(i) = widgets::segmented(ui, "paper", &["A0", "A1", "A2", "A3", "A4"], self.paper) {
            self.paper = i;
        }
        if let Some(i) = widgets::segmented(ui, "orientation", &["Portrait", "Landscape"], usize::from(self.landscape)) {
            self.landscape = i == 1;
        }
        ui.add_space(4.0);
        if widgets::button(ui, Some(Glyph::Print), "Export", Tone::Main).clicked() {
            let result = self.export(app, dir);
            self.finish(result);
        }
    }

    /// Back to the first page with what was written, or the reason on this one.
    fn finish(&mut self, result: Result<String, String>) {
        match result {
            Ok(message) => {
                self.message = Some(message);
                self.error = None;
                self.page = Page::Main;
            }
            Err(e) => self.error = Some(e),
        }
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
