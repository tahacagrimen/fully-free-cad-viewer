//! Publish a completed export in Documents without replacing an existing file.
use std::path::{Path, PathBuf};

use cadcraft_ui_egui::i18n::t;

pub(crate) fn create<T>(dir: &Path, stem: &str, ext: &str, write: impl FnOnce(&Path) -> Result<T, String>) -> Result<(PathBuf, T), String> {
    let stem = stem.trim();
    if Path::new(stem).file_name().and_then(|n| n.to_str()) != Some(stem) || stem.starts_with('.') {
        return Err(t("Enter a file name without a folder.").into());
    }
    let name = format!("{stem}.{ext}");
    let target = dir.join(&name);
    let work = tempfile::tempdir_in(dir).map_err(|e| e.to_string())?;
    let staged = work.path().join(name);
    let report = write(&staged)?;
    std::fs::hard_link(staged, &target)
        .map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { t("A file already has that name.").to_owned() } else { e.to_string() })?;
    Ok((target, report))
}
