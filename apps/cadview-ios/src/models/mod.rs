//! The read-only 3D viewport. Import runs off the UI thread. The depth-tested image is
//! regenerated when the camera or size changes, and reused between touch events: a small one while
//! the model moves, and one as fine as the screen once it stays still.
mod read;
#[cfg(test)]
mod tests;

use cadcraft_ui_egui::{i18n::t, theme::Tokens};
use cadcraft_ui_touch::{ModelAction, model_controls, model_failed, model_loading, model_note};
use craft_raster3d::{Camera, Projection};
use read::Model;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

const HOME_YAW: f64 = -0.65;
const HOME_PITCH: f64 = 0.45;
/// Longest side of the image while the model moves, and at most once it stays still, in pixels.
const MOVING: f32 = 760.0;
const STILL: f32 = 2600.0;
/// How long (seconds) the model stays still before the fine image is made.
const SETTLE: f64 = 0.15;

pub(super) struct Viewer {
    pub path: PathBuf,
    receiver: Option<Receiver<Result<Model, String>>>,
    model: Option<Model>,
    error: Option<String>,
    texture: Option<egui::TextureHandle>,
    rect: egui::Vec2,
    /// When the view last changed, until the fine image of it is made.
    moved: Option<f64>,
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
            rect: egui::Vec2::ZERO,
            moved: None,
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
        let ctx = ui.ctx().clone();
        let full = ctx.viewport_rect();
        ui.set_clip_rect(full);
        ui.painter().rect_filled(full, 0.0, Tokens::get().chrome_dark);
        let title = self.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if let Some(error) = &self.error {
            model_failed(&ctx, error);
            return !matches!(model_controls(&ctx, &title, false), Some(ModelAction::Back));
        }
        if self.model.is_none() {
            model_loading(&ctx);
            return !matches!(model_controls(&ctx, &title, false), Some(ModelAction::Back));
        }
        let response = ui.interact(full, ui.scope_id().with("model"), egui::Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, t("3D model")));
        let action = model_controls(&ctx, &title, true);
        let mut changed = std::mem::take(&mut self.first_frame) || action.is_some();
        match action {
            Some(ModelAction::Back) => return false,
            Some(ModelAction::Zoom(factor)) => self.zoom = (self.zoom * factor).clamp(0.1, 12.0),
            Some(ModelAction::Fit) => self.home(),
            None if response.double_clicked() => {
                self.home();
                changed = true;
            }
            None => {}
        }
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
        let rect = full;
        let Some(model) = &mut self.model else { return true };
        let now = ui.input(|i| i.time);
        changed |= self.rect != rect.size() || self.texture.is_none();
        let settled = !changed && self.moved.is_some_and(|at| now - at >= SETTLE);
        if changed || settled {
            self.rect = rect.size();
            let most = if settled { STILL } else { MOVING };
            let resolution = (most / rect.width().max(rect.height())).min(ctx.pixels_per_point());
            let size = [(rect.width() * resolution).max(1.0) as u32, (rect.height() * resolution).max(1.0) as u32];
            self.moved = (!settled).then_some(now);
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
        if let Some(at) = self.moved {
            ctx.request_repaint_after_secs((SETTLE - (now - at)).max(0.0) as f32 + 0.01);
        }
        if let Some(texture) = &self.texture {
            ui.painter().image(texture.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        model_note(&ctx, &model.notes);
        true
    }

    /// The view the model is first shown in.
    fn home(&mut self) {
        (self.yaw, self.pitch, self.zoom) = (HOME_YAW, HOME_PITCH, 1.0);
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
