//! Bookmarks are the file's named views, saved and restored by the engine.

use cadcraft_ui_egui::{CadApp, i18n::t};
use serde_json::json;

use crate::glyphs::Glyph;
use crate::theme::Palette;
use crate::widgets::{self, End, Row, Tone};

#[derive(Default)]
pub(crate) struct Bookmarks {
    name: String,
    message: Option<Result<String, String>>,
}

impl Bookmarks {
    /// The bookmarks and a field to add one. True when a bookmark's view was restored.
    pub(crate) fn show(&mut self, app: &mut CadApp, ui: &mut egui::Ui) -> bool {
        let names: Vec<_> = app.session.try_doc().map(|d| d.views.iter().map(|v| v.name.clone()).collect()).unwrap_or_default();
        let mut restored = false;
        let mut delete = None;
        if !names.is_empty() {
            widgets::group(ui, |ui| {
                for name in &names {
                    let row = Row::named(name).glyph(Glyph::Bookmark).end(End::Room).show(ui);
                    if widgets::row_button(ui, &row, Glyph::Trash, &t("Delete bookmark {name}").replace("{name}", name)) {
                        delete = Some(name);
                    } else if row.clicked() {
                        match app.run("view", json!({"option":"restore", "name":name})) {
                            Ok(_) => restored = true,
                            Err(e) => self.message = Some(Err(e)),
                        }
                    }
                }
            });
        }
        if let Some(name) = delete {
            self.message = match app.run("view", json!({"option":"delete", "name":name})) {
                Ok(_) => Some(Ok(t("Bookmark deleted.").into())),
                Err(e) => Some(Err(e)),
            };
        }
        widgets::field(ui, &mut self.name, "Bookmark name", "Bookmark name");
        let name = self.name.trim();
        let exists = names.iter().any(|n| n.eq_ignore_ascii_case(name));
        let save =
            ui.add_enabled_ui(!name.is_empty() && !exists, |ui| widgets::button(ui, Some(Glyph::Plus), "Bookmark this view", Tone::Quiet).clicked());
        if save.inner {
            match app.run("view", json!({"option":"save", "name":name})) {
                Ok(_) => {
                    self.message = Some(Ok(t("Bookmark added.").into()));
                    self.name.clear();
                }
                Err(e) => self.message = Some(Err(e)),
            }
        }
        match &self.message {
            Some(Ok(message)) => widgets::announce(ui, message, Palette::get().text_dim),
            Some(Err(message)) => widgets::announce(ui, message, Palette::get().danger),
            None => {}
        }
        restored
    }
}
