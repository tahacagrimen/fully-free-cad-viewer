//! Select or record media, tap to place a note, and open notes recovered from the drawing.
use crate::{Action, widgets};
use cadcraft_engine::cmd::file::{base64_decode, base64_encode};
use cadcraft_engine::geom::Vec2;
use cadcraft_ui_egui::{CadApp, i18n::t, theme::Tokens};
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
    pub(crate) fn show(&mut self, app: &mut CadApp, ctx: &egui::Context, actions: &mut Vec<Action>) -> (Option<egui::Rect>, bool) {
        let Some(canvas) = app.canvas.rect else { return (None, true) };
        let mut keep = true;
        let panel = egui::Area::new(egui::Id::unique("media_notes"))
            .order(egui::Order::Foreground)
            .fixed_pos(canvas.min + egui::vec2(8.0, 6.0))
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(Tokens::get().panel).inner_margin(8).corner_radius(10).show(ui, |ui| {
                    ui.set_width((canvas.width() - 32.0).max(1.0));
                    ui.horizontal_wrapped(|ui| {
                        if self.recording {
                            ctx.request_repaint_after(std::time::Duration::from_millis(500));
                            if widgets::chip(ui, "Finish recording").clicked() {
                                actions.push(Action::FinishRecording);
                            }
                        } else if self.pending.is_some() {
                            if widgets::chip(ui, "Cancel").clicked() {
                                self.pending = None;
                                self.message.clear();
                            }
                        } else {
                            if widgets::chip(ui, "Attach photo").clicked() {
                                actions.push(Action::PickPhoto);
                            }
                            if widgets::chip(ui, "Record voice note").clicked() {
                                actions.push(Action::RecordVoice);
                            }
                        }
                        if !self.recording && widgets::chip(ui, "Done").clicked() {
                            keep = false;
                        }
                    });
                    if !self.message.is_empty() {
                        let r = ui.label(&self.message);
                        ctx.accesskit_node_builder(r.id, |n| n.set_live(egui::accesskit::Live::Polite));
                    }
                    if self.recording || self.pending.is_some() {
                        return;
                    }
                    egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                        for note in &self.notes {
                            let (Some(id), Some(label)) = (note["handle"].as_str(), note["label"].as_str()) else { continue };
                            if ui.add(egui::Button::new(format!("{label} ({id})")).min_size(egui::vec2(44.0, 44.0))).clicked() {
                                match app.run("markup.media", json!({"handle":id})) {
                                    Ok(r) => {
                                        if let (Some(format), Some(data)) = (r["format"].as_str(), r["data"].as_str().and_then(base64_decode)) {
                                            actions.push(Action::PreviewMedia { format: format.into(), data });
                                        }
                                    }
                                    Err(e) => self.message = e,
                                }
                            }
                        }
                    });
                });
            });
        (Some(panel.response.rect), keep)
    }
}
