//! Small pictures of the drawings on the home screen. A drawing is pictured when it is opened,
//! from the copy already in memory and off the UI thread: listing a folder never parses a file,
//! which for a damaged one could end the app.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use cadcraft_engine::doc::Space;
use cadcraft_render::raster::{self, RasterOptions, View};
use cadcraft_ui_egui::CadApp;

/// Pixels: three per point at the size the home screen shows.
const SIZE: [u32; 2] = [480, 320];
/// A drawing with more objects is not pictured: drawing it twice would take too much memory.
const MOST_OBJECTS: usize = 250_000;

#[derive(Default)]
pub(crate) struct Previews {
    /// The host's cache folder; none means no pictures.
    pub dir: Option<PathBuf>,
    /// Pictures read so far, with the picture file's time.
    shown: HashMap<PathBuf, (SystemTime, egui::TextureHandle)>,
    /// The drawing (id and file time) last pictured.
    taken: Option<(u64, SystemTime)>,
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

impl Previews {
    fn file(&self, drawing: &Path) -> Option<PathBuf> {
        Some(self.dir.as_deref()?.join(format!("{}.png", drawing.file_name()?.to_string_lossy())))
    }

    /// Picture the open drawing unless its picture is newer than its file. Call every frame.
    pub fn take(&mut self, app: &CadApp, ctx: &egui::Context) {
        let Some(state) = app.session.try_state() else { return };
        let Some(path) = state.path.as_deref().map(PathBuf::from) else { return };
        // A file that was just saved has a new time, so it is pictured again.
        let Some(time) = modified(&path) else { return };
        if self.taken == Some((state.uid, time)) {
            return;
        }
        self.taken = Some((state.uid, time));
        let Some(to) = self.file(&path) else { return };
        if modified(&to).is_some_and(|at| at >= time) || state.doc.model.len() > MOST_OBJECTS {
            return;
        }
        let (doc, ctx) = (state.doc.clone(), ctx.clone());
        let spawned = std::thread::Builder::new().name("preview".into()).stack_size(8 << 20).spawn(move || {
            if let Some(png) = picture(&doc) {
                if let Err(e) = cadcraft_engine::atomic_write::write_atomic_making_folders(&to, &png) {
                    log::warn!("preview: {e}");
                }
                ctx.request_repaint();
            }
        });
        if let Err(e) = spawned {
            log::warn!("preview: {e}");
        }
    }

    /// The picture of `drawing`, whose file changed at `time`, when there is an up-to-date one.
    pub fn show(&mut self, ctx: &egui::Context, drawing: &Path, time: SystemTime) -> Option<egui::TextureHandle> {
        let file = self.file(drawing)?;
        let at = modified(&file).filter(|at| *at >= time)?;
        if let Some((read, texture)) = self.shown.get(&file)
            && *read == at
        {
            return Some(texture.clone());
        }
        let picture = tiny_skia::Pixmap::decode_png(&std::fs::read(&file).ok()?).ok()?;
        let size = [picture.width() as usize, picture.height() as usize];
        let image = egui::ColorImage::from_rgba_premultiplied(size, picture.data());
        let texture = ctx.load_texture("drawing preview", image, egui::TextureOptions::LINEAR);
        self.shown.insert(file, (at, texture.clone()));
        Some(texture)
    }

    /// Keep the picture of a renamed drawing, or drop a deleted one's.
    pub fn moved(&mut self, old: &Path, new: Option<&Path>) {
        let Some(from) = self.file(old) else { return };
        self.shown.remove(&from);
        let _ = match new.and_then(|new| self.file(new)) {
            Some(to) => std::fs::rename(from, to),
            None => std::fs::remove_file(from),
        };
    }
}

/// The model (or, when it is empty, the first layout) on white paper.
fn picture(doc: &cadcraft_doc::Drawing) -> Option<Vec<u8>> {
    let space = match doc.layouts.first() {
        Some(layout) if doc.model.is_empty() => Space::Paper(layout.name.clone()),
        _ => Space::Model,
    };
    let list = cadcraft_render::build(doc, &space, &cadcraft_render::Options { text: true, linetypes: false, tolerance: 0.01, ..Default::default() });
    if list.bounds.is_empty() {
        return None;
    }
    let view = View::fit(&list.bounds, SIZE[0], SIZE[1], 0.1);
    raster::render_png(&list, &view, &RasterOptions { background: cadcraft_color::Rgb(255, 255, 255), hairline: 1.6, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_engine::Session;

    #[test]
    fn a_drawing_with_lines_has_a_picture_and_an_empty_one_has_none() {
        let mut session = Session::new();
        assert!(picture(session.doc().unwrap()).is_none());
        session.execute("line", &serde_json::json!({"points": [[0, 0], [100, 50]]})).unwrap();
        let png = picture(session.doc().unwrap()).unwrap();
        let image = tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert!(image.pixels().iter().any(|p| p.red() < 128), "the line shows on the paper");
    }
}
