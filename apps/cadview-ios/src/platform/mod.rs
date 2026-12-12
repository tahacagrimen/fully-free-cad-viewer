//! What the app needs from the operating system: where drawings live, the system file picker,
//! and drawings handed over by other apps.
//!
//! On iOS the app's Documents folder holds the user's drawings; with `UIFileSharingEnabled` and
//! `LSSupportsOpeningDocumentsInPlace` in Info.plist the Files app shows it under "On My iPhone".
//! A drawing shared to the app from another app ("Open in…", AirDrop, Mail) arrives as a copy in
//! `Documents/Inbox`. Elsewhere (a desktop build used for development) there is no picker.

use std::path::{Path, PathBuf};

pub(crate) mod fonts;
#[cfg(target_os = "ios")]
mod ios_picker;
#[cfg(target_os = "ios")]
mod ios_scene;
#[cfg(target_os = "ios")]
mod ios_window;

/// Tell the system about the app's scene. Call before the app starts.
pub fn adopt_scenes() {
    #[cfg(target_os = "ios")]
    ios_scene::register();
}

/// Show the app's window and let it draw on the whole screen. Call before the first frame.
pub fn cover_the_screen(cc: &eframe::CreationContext<'_>) {
    #[cfg(target_os = "ios")]
    ios_window::cover_the_screen(cc);
    #[cfg(not(target_os = "ios"))]
    let _ = cc;
}

/// Keep the window as large as the screen gives it, with status bar symbols that are readable on
/// what the app draws behind them (`dark_top`) and system dialogs in the app's theme (`dark_app`).
/// Call once a frame. True when the screen's safe area or the system's appearance changed.
pub fn fit_window(dark_top: bool, dark_app: bool) -> bool {
    #[cfg(target_os = "ios")]
    return ios_window::fit(dark_top, dark_app);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (dark_top, dark_app);
        false
    }
}

/// What the status bar, the cutout, the home indicator and the software keyboard cover, in UIKit
/// points.
pub fn safe_area() -> egui::epaint::MarginF32 {
    #[cfg(target_os = "ios")]
    {
        let [left, top, right, bottom] = ios_window::screen().unwrap_or_default().insets;
        let bottom = bottom.max(ios_window::keyboard_overlap());
        egui::epaint::MarginF32 { left, right, top, bottom }
    }
    #[cfg(not(target_os = "ios"))]
    egui::epaint::MarginF32::ZERO
}

/// The system's light or dark appearance, when it is known.
pub fn system_theme() -> Option<egui::Theme> {
    #[cfg(target_os = "ios")]
    return ios_window::screen().map(|s| if s.dark { egui::Theme::Dark } else { egui::Theme::Light });
    #[cfg(not(target_os = "ios"))]
    None
}

/// A light tap the finger feels.
pub fn tick() {
    #[cfg(target_os = "ios")]
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        objc2_ui_kit::UISelectionFeedbackGenerator::new(mtm).selectionChanged();
    }
}

/// Where pictures of the drawings are kept. The system may empty it.
pub fn previews_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library").join("Caches").join("previews"))
}

/// The folder the home screen lists.
pub fn documents_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let dir = PathBuf::from(home).join("Documents");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// The file preferences are kept in: in the app's Library, which the Files app doesn't show.
pub fn settings_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let dir = PathBuf::from(home).join("Library").join("Application Support");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("settings.ron"))
}

/// The drawing shipped in the app bundle, next to the executable.
pub fn bundled_sample() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    ["sample.dwg", "sample.dxf"].iter().map(|name| dir.join(name)).find(|p| p.is_file())
}

/// Show the system file picker. Picked files arrive later through [`take_picked`].
pub fn pick_files(ctx: &egui::Context) {
    #[cfg(target_os = "ios")]
    ios_picker::show(ctx);
    #[cfg(not(target_os = "ios"))]
    log::warn!("no file picker on this platform ({ctx:?})");
}

/// Open a web page in the user's browser.
pub fn open_link(url: &str) {
    #[cfg(target_os = "ios")]
    ios_picker::open_link(url);
    #[cfg(not(target_os = "ios"))]
    log::warn!("no browser on this platform ({url})");
}

pub fn present_file(path: &Path, print: bool) -> Result<(), String> {
    #[cfg(target_os = "ios")]
    return ios_picker::present_file(path, print);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (path, print);
        Err("System sharing is available on iOS.".into())
    }
}

pub fn receive_urls(ctx: &egui::Context) {
    #[cfg(target_os = "ios")]
    ios_picker::receive_urls(ctx);
    #[cfg(not(target_os = "ios"))]
    let _ = ctx;
}

pub fn take_shared() -> Vec<Result<PathBuf, String>> {
    #[cfg(target_os = "ios")]
    return ios_picker::take_shared();
    #[cfg(not(target_os = "ios"))]
    Vec::new()
}

/// Files picked since the last call (temporary copies the system made for the app).
pub fn take_picked() -> Vec<PathBuf> {
    #[cfg(target_os = "ios")]
    return ios_picker::take();
    #[cfg(not(target_os = "ios"))]
    Vec::new()
}

/// Drawings other apps handed over since the last call, moved from `Documents/Inbox` into
/// `Documents`. Only supported drawings are consumed.
pub fn take_inbox(documents: &Path) -> Vec<PathBuf> {
    let inbox = documents.join("Inbox");
    let Ok(read) = std::fs::read_dir(&inbox) else { return Vec::new() };
    let mut moved = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() || !cadcraft_ui_touch::is_drawing(&path) {
            continue;
        }
        match import(&path, documents, true) {
            Ok(to) => moved.push(to),
            Err(e) => log::warn!("inbox: {e}"),
        }
    }
    moved
}

/// Put a copy of `from` into `documents` (moving it when `take` is set) under a name not in use
/// yet, and return the new path.
pub fn import(from: &Path, documents: &Path, take: bool) -> Result<PathBuf, String> {
    let name = from.file_name().ok_or_else(|| format!("{} has no file name", from.display()))?;
    // Prepare a complete copy before publishing a name in Documents. An import from
    // Files may race another import or the Files app itself.
    let mut staged = tempfile::NamedTempFile::new_in(documents).map_err(|e| e.to_string())?;
    std::fs::copy(from, staged.path()).map_err(|e| e.to_string())?;
    let name = Path::new(name);
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let extension = name.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for n in 1..=10_000 {
        let to = if n == 1 { documents.join(name) } else { documents.join(format!("{stem} {n}{extension}")) };
        match staged.persist_noclobber(&to) {
            Ok(_) => {
                if take {
                    let _ = std::fs::remove_file(from);
                }
                return Ok(to);
            }
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => staged = e.file,
            Err(e) => return Err(e.error.to_string()),
        }
    }
    Err("Too many drawings with the same name.".into())
}

pub fn read_media(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    const LIMIT: u64 = 8 * 1024 * 1024;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() as u64 > LIMIT {
        return Err(cadcraft_ui_egui::i18n::t("Choose a file up to 8 MiB.").into());
    }
    Ok(data)
}
#[cfg(target_os = "ios")]
pub(crate) use ios_picker::{finish_recording, pick_photo, poll_recording, preview_media, start_recording};
#[cfg(not(target_os = "ios"))]
pub(crate) use media_host::*;
#[cfg(not(target_os = "ios"))]
mod media_host {
    pub(crate) fn pick_photo(_: &egui::Context) {}
    pub(crate) fn start_recording(_: &egui::Context) -> Result<(), String> {
        Err("Recording requires iOS.".into())
    }
    pub(crate) fn finish_recording() -> Result<Vec<u8>, String> {
        Err("Recording requires iOS.".into())
    }
    pub(crate) fn poll_recording(_: bool) -> Option<Result<Vec<u8>, String>> {
        None
    }
    pub(crate) fn preview_media(_: &str, _: &[u8]) -> Result<(), String> {
        Err("Preview requires iOS.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_never_overwrites_a_drawing_with_the_same_name() {
        let dir = std::env::temp_dir().join(format!("cadview-import-{}", std::process::id()));
        let src = dir.join("src");
        let docs = dir.join("docs");
        std::fs::create_dir_all(&src).ok();
        std::fs::create_dir_all(&docs).ok();
        std::fs::write(src.join("plan.dxf"), b"new").ok();
        std::fs::write(docs.join("plan.dxf"), b"old").ok();
        let to = import(&src.join("plan.dxf"), &docs, false).unwrap_or_default();
        assert_ne!(to, docs.join("plan.dxf"));
        assert_eq!(std::fs::read(docs.join("plan.dxf")).unwrap_or_default(), b"old");
        assert_eq!(std::fs::read(&to).unwrap_or_default(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
