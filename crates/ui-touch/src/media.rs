//! Select or record media, tap to place a note, and open notes recovered from the drawing.
use crate::glyphs::Glyph;
use crate::theme::{self, Palette, Weight};
use crate::widgets::{self, End, Row, Tone};
use crate::{Action, TARGET};
use cadcraft_engine::cmd::file::{base64_decode, base64_encode};
use cadcraft_engine::geom::Vec2;
use cadcraft_ui_egui::{CadApp, i18n::t};
use serde_json::{Value, json};

#[derive(Default)]
pub(crate) struct Media {
    pending: Option<(String, Vec<u8>)>,
    pub(crate) recording: bool,
    pub(crate) message: String,
    notes: Vec<Value>,
}

impl Media {
    pub(crate) fn receive(&mut self, result: Result<(String, Vec<u8>), String>) {
        self.recording = false;
        match result {
            Ok(value) => {
                self.pending = Some(value);
                self.message = t("Tap the drawing to place the note.").into();
            }
            Err(e) => self.message = e,
        }
    }
    pub(crate) fn refresh(&mut self, app: &mut CadApp) {
        match app.run("markup.media.list", json!({})) {
            Ok(Value::Array(notes)) => self.notes = notes,
            Err(e) => self.message = e,
            _ => {}
        }
    }
    /// After undo or redo the drawing may have other notes, and the last message no longer holds.
    pub(crate) fn changed(&mut self, app: &mut CadApp) {
        if self.pending.is_none() && !self.recording {
            self.message.clear();
        }
        self.refresh(app);
    }
    pub(crate) fn tap(&mut self, app: &mut CadApp, world: Vec2) {
        let Some((format, bytes)) = &self.pending else { return };
        let label = t(if format == "m4a" { "Voice note" } else { "Photo" });
        let height = app.canvas.xf.map(|xf| 14.0 / xf.scale);
        match app.run("markup.attach", json!({"at":world,"format":format,"data":base64_encode(bytes),"label":label,"height":height})) {
            Ok(_) => {
                self.pending = None;
                self.message = t("Note attached.").into();
                self.refresh(app);
            }
            Err(e) => self.message = e,
        }
    }
    /// The card at the bottom: what to do next, the ways to add a note and the notes there are.
    /// Returns its rect and whether the tool stays.
    pub(crate) fn show(&mut self, app: &mut CadApp, ctx: &egui::Context, bottom: f32, actions: &mut Vec<Action>) -> (egui::Rect, bool) {
        let p = Palette::get();
        let mut keep = true;
        let rect = widgets::bottom_card(ctx, "touch_media_card", bottom, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - TARGET - 8.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(6.0);
                    ui.label(theme::text(t("Photos and voice notes"), 17.0, Weight::Bold, p.text));
                    let hint = t("Attach a note, then tap where it belongs.");
                    widgets::announce(ui, if self.message.is_empty() { hint } else { &self.message }, p.text_dim);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    keep = self.recording || !widgets::close_button(ui, "Done").clicked();
                });
            });
            if self.recording {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
                if widgets::button(ui, Some(Glyph::Stop), "Finish recording", Tone::Danger).clicked() {
                    actions.push(Action::FinishRecording);
                }
                return;
            }
            if self.pending.is_some() {
                if widgets::button(ui, None, "Cancel", Tone::Quiet).clicked() {
                    self.pending = None;
                    self.message.clear();
                }
                return;
            }
            ui.columns_const(|[left, right]| {
                if widgets::button(left, Some(Glyph::Photo), "Photo", Tone::Main).clicked() {
                    actions.push(Action::PickPhoto);
                }
                if widgets::button(right, Some(Glyph::Mic), "Voice note", Tone::Main).clicked() {
                    actions.push(Action::RecordVoice);
                }
            });
            if !self.notes.is_empty() {
                self.list(app, ui, actions);
            }
        });
        (rect, keep)
    }

    /// The notes in the drawing; a tap opens one.
    fn list(&mut self, app: &mut CadApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::ScrollArea::vertical().max_height(168.0).show(ui, |ui| {
            widgets::group(ui, |ui| {
                for (i, note) in self.notes.iter().enumerate() {
                    let (Some(id), Some(label)) = (note["handle"].as_str(), note["label"].as_str()) else { continue };
                    let glyph = if note["format"] == "m4a" { Glyph::Mic } else { Glyph::Photo };
                    let label = format!("{label} {}", i + 1);
                    if !Row::named(&label).glyph(glyph).end(End::Forward).show(ui).clicked() {
                        continue;
                    }
                    match app.run("markup.media", json!({"handle":id})) {
                        Ok(r) => {
                            if let (Some(format), Some(data)) = (r["format"].as_str(), r["data"].as_str().and_then(base64_decode)) {
                                actions.push(Action::PreviewMedia { format: format.into(), data });
                            }
                        }
                        Err(e) => self.message = e,
                    }
                }
            });
        });
    }
}
