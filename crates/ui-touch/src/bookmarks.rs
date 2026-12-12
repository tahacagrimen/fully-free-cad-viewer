//! Bookmarks are the file's named views, saved and restored by the engine.

use cadcraft_ui_egui::{CadApp, i18n::t};
use serde_json::json;

#[derive(Default)]
pub(crate) struct Bookmarks {
    name: String,
    message: Option<String>,
}

impl Bookmarks {
    pub(crate) fn show(&mut self, app: &mut CadApp, ui: &mut egui::Ui) -> bool {
        let names: Vec<_> = app.session.try_doc().map(|d| d.views.iter().map(|v| v.name.clone()).collect()).unwrap_or_default();
        let label = ui.label(t("Bookmark name"));
        ui.text_edit_singleline(&mut self.name).labelled_by(label.id);
        let name = self.name.trim();
        let exists = names.iter().any(|n| n.eq_ignore_ascii_case(name));
        if ui.add_enabled(!name.is_empty() && !exists, egui::Button::new(t("Bookmark this view"))).clicked() {
            match app.run("view", json!({"option":"save", "name":name})) {
                Ok(_) => { self.message = Some(t("Bookmark added.").into()); self.name.clear(); }
                Err(e) => self.message = Some(e),
            }
        }
        let mut restored = false;
        for name in names {
            if ui.button(&name).clicked() {
                match app.run("view", json!({"option":"restore", "name":name})) {
                    Ok(_) => restored = true,
                    Err(e) => self.message = Some(e),
                }
            }
        }
        if let Some(message) = &self.message {
            let label = ui.label(message);
            ui.ctx().accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
        }
        restored
    }
}
