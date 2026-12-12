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
mod ios_window;

/// Keep the app inside the screen's safe area, with the strips around it in `chrome` (sRGB with
/// alpha). Call once a frame.
pub fn fit_window(chrome: egui::Color32) {
    #[cfg(target_os = "ios")]
    ios_window::fit(chrome.to_srgba_unmultiplied());
    #[cfg(not(target_os = "ios"))]
    let _ = chrome;
}

/// Bottom inset inside the safe-area window, in UIKit points.
pub fn keyboard_overlap() -> f32 {
    #[cfg(target_os = "ios")]
    return ios_window::keyboard_overlap();
    #[cfg(not(target_os = "ios"))]
    0.0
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

/// Files picked since the last call (temporary copies the system made for the app).
pub fn take_picked() -> Vec<PathBuf> {
    #[cfg(target_os = "ios")]
    return ios_picker::take();
    #[cfg(not(target_os = "ios"))]
    Vec::new()
}

/// Drawings other apps handed over since the last call, moved from `Documents/Inbox` into
/// `Documents`. Other files in the inbox are deleted: the app can't open them.
pub fn take_inbox(documents: &Path) -> Vec<PathBuf> {
    let inbox = documents.join("Inbox");
    let Ok(read) = std::fs::read_dir(&inbox) else { return Vec::new() };
    let mut moved = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if !cadcraft_ui_touch::is_drawing(&path) {
            if let Err(e) = std::fs::remove_file(&path) {
                log::warn!("inbox: can't remove {}: {e}", path.display());
            }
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
    let to = free_name(documents, Path::new(name));
    let done = if take { std::fs::rename(from, &to).or_else(|_| std::fs::copy(from, &to).map(|_| ())) } else { std::fs::copy(from, &to).map(|_| ()) };
    done.map_err(|e| format!("can't copy {} to {}: {e}", from.display(), to.display()))?;
    if take {
        let _ = std::fs::remove_file(from);
    }
    Ok(to)
}

/// `dir/name`, or `dir/name 2.ext`, `dir/name 3.ext` … when that is taken.
fn free_name(dir: &Path, name: &Path) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = name.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..10_000).map(|n| dir.join(format!("{stem} {n}{ext}"))).find(|p| !p.exists()).unwrap_or(first)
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
