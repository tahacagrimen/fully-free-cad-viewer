//! The read-only 3D viewport. Import runs off the UI thread. The depth-tested image is
//! regenerated when the camera or size changes, and reused between touch events.
mod read;
#[cfg(test)]
mod tests;

use cadcraft_ui_egui::{i18n::t, theme::Tokens};
use cadcraft_ui_touch::{ModelAction, model_controls};
use craft_raster3d::{Camera, Projection};
use read::Model;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

const HOME_YAW: f64 = -0.65;
const HOME_PITCH: f64 = 0.45;

pub(super) struct Viewer {
    pub path: PathBuf,
    receiver: Option<Receiver<Result<Model, String>>>,
    model: Option<Model>,
    error: Option<String>,
    texture: Option<egui::TextureHandle>,
    size: [u32; 2],
    yaw: f64,
    pitch: f64,
    zoom: f64,
    first_frame: bool,
}

impl Viewer {
    pub fn open(path: &Path, ctx: &egui::Context) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let source = path.to_owned();
        let repaint = ctx.clone();
        let spawn = std::thread::Builder::new().name("model-reader".into()).stack_size(8 * 1024 * 1024).spawn(move || {
            let result = read::read(&source);
            let _ = tx.send(result);
            repaint.request_repaint();
        });
        Self {
            path: path.to_owned(),
            receiver: Some(rx),
            model: None,
            error: spawn.err().map(|e| e.to_string()),
            texture: None,
            size: [0, 0],
            yaw: HOME_YAW,
            pitch: HOME_PITCH,
            zoom: 1.0,
            first_frame: true,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> bool {
        if let Some(rx) = &self.receiver {
            match rx.try_recv() {
                Ok(result) => {
                    match result {
                        Ok(model) => self.model = Some(model),
                        Err(e) => self.error = Some(e),
                    }
                    self.receiver = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.error.get_or_insert_with(|| t("The model reader stopped.").into());
                    self.receiver = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let action = model_controls(ui, &self.path.file_name().unwrap_or_default().to_string_lossy());
        let mut changed = self.first_frame || action.is_some();
        match action {
            Some(ModelAction::Back) => return false,
            Some(ModelAction::Fit) => {
                self.yaw = HOME_YAW;
                self.pitch = HOME_PITCH;
                self.zoom = 1.0;
            }
            Some(ModelAction::Zoom(factor)) => self.zoom = (self.zoom * factor).clamp(0.1, 12.0),
            None => {}
        }
        let tokens = Tokens::get();
        ui.painter().rect_filled(ui.available_rect_before_wrap(), 0.0, tokens.chrome_dark);
        if let Some(error) = &self.error {
            egui::Frame::NONE.fill(tokens.panel).inner_margin(12).show(ui, |ui| {
                let label = ui.strong(t("The 3D model could not be opened."));
                ui.ctx().accesskit_node_builder(label.id, |node| node.set_live(egui::accesskit::Live::Polite));
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(t(error));
                });
            });
            return true;
        }
        let Some(model) = &mut self.model else {
            ui.spinner();
            ui.label(t("Opening model…"));
            return true;
        };
        if self.first_frame {
            changed = true;
            self.first_frame = false;
        }
        for note in &model.notes {
            ui.label(t(note));
        }
        let (rect, response) = ui.allocate_exact_size(ui.available_size().max(egui::vec2(1.0, 1.0)), egui::Sense::drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, t("3D model")));
        if response.dragged() {
            let d = ui.input(|i| i.pointer.delta());
            self.yaw -= f64::from(d.x) * 0.012;
            self.pitch = (self.pitch + f64::from(d.y) * 0.012).clamp(-1.54, 1.54);
            changed |= d != egui::Vec2::ZERO;
        }
        let rotation = ui.input(|i| {
            let key = |k| i32::from(i.key_pressed(k));
            (key(egui::Key::ArrowRight) - key(egui::Key::ArrowLeft), key(egui::Key::ArrowUp) - key(egui::Key::ArrowDown))
        });
        if rotation != (0, 0) {
            self.yaw += f64::from(rotation.0) * 0.15;
            self.pitch = (self.pitch + f64::from(rotation.1) * 0.15).clamp(-1.54, 1.54);
            changed = true;
        }
        let pinch = ui.input(|i| i.zoom_delta());
        if pinch != 1.0 {
            self.zoom = (self.zoom * f64::from(pinch)).clamp(0.1, 12.0);
            changed = true;
        }
        let resolution = (760.0 / rect.width().max(rect.height())).min(1.0);
        let size = [(rect.width() * resolution).max(1.0) as u32, (rect.height() * resolution).max(1.0) as u32];
        if changed || self.size != size || self.texture.is_none() {
            self.size = size;
            match render(model, size, self.yaw, self.pitch, self.zoom) {
                Ok(image) => match &mut self.texture {
                    Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                    None => self.texture = Some(ui.ctx().load_texture("3D model", image, egui::TextureOptions::LINEAR)),
                },
                Err(e) => {
                    self.error = Some(e);
                    ui.ctx().request_repaint();
                }
            }
        }
        if let Some(texture) = &self.texture {
            ui.painter().image(texture.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        true
    }
}
fn render(model: &mut Model, [width, height]: [u32; 2], yaw: f64, pitch: f64, zoom: f64) -> Result<egui::ColorImage, String> {
    let scene = &mut model.scene;
    scene.width = width;
    scene.height = height;
    // Camera::fit_scene takes the viewing direction. Keep the key light above and
    // to one side of the camera so adjacent faces remain distinct while orbiting.
    let forward = |az: f64, el: f64| [-az.cos() * el.cos(), -az.sin() * el.cos(), -el.sin()];
    let direction = forward(yaw, pitch);
    if let Some(key) = scene.lights.first_mut() {
        key.dir = forward(yaw + 0.44, (pitch + 0.34).min(1.5)).map(|x| x as f32);
    }
    let mut camera = Camera::fit_scene(scene, direction, [0.0, 0.0, 1.0], false, f64::from(width) / f64::from(height)).map_err(|e| e.to_string())?;
    if let Projection::Orthographic { height } = &mut camera.projection {
        *height /= zoom;
    }
    camera.apply(scene).map_err(|e| e.to_string())?;
    let (mut image, _) = craft_raster3d::try_render_cpu(scene, &Default::default()).map_err(|e| e.to_string())?;
    craft_raster3d::try_encode(&mut image).map_err(|e| e.to_string())?;
    let pixels = image
        .data
        .into_iter()
        .map(|p| {
            let [r, g, b, a] = p.map(|v| (255.0 * v.clamp(0.0, 1.0)).round() as u8);
            egui::Color32::from_rgba_premultiplied(r, g, b, a)
        })
        .collect();
    Ok(egui::ColorImage::new([width as usize, height as usize], pixels))
}
