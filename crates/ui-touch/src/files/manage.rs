//! Rename and delete local drawings. The bundled sample is never offered here.

use std::io;
use std::path::{Path, PathBuf};

use cadcraft_ui_egui::i18n::t;

pub(super) enum Edit {
    Rename { path: PathBuf, stem: String },
    Delete(PathBuf),
}

impl Edit {
    /// Returns the old and new paths after a successful change, for updating recent drawings.
    pub(super) fn show(&mut self, ctx: &egui::Context) -> (bool, Option<Result<(PathBuf, Option<PathBuf>), String>>) {
        let mut result = None;
        let response = cadcraft_ui_egui::modal::instant(ctx, egui::Id::unique("touch_file_edit")).show(ctx, |ui| {
            match self {
                Self::Rename { path, stem } => {
                    ui.heading(t("Rename drawing"));
                    let label = ui.label(t("File name"));
                    ui.text_edit_singleline(stem).labelled_by(label.id);
                    if ui.button(t("Rename")).clicked() {
                        result = Some(rename(path, stem).map(|new| (path.clone(), Some(new))).map_err(|e| e.to_string()));
                    }
                }
                Self::Delete(path) => {
                    ui.heading(t("Delete drawing?"));
                    ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                    if ui.button(t("Delete")).clicked() {
                        result = Some(std::fs::remove_file(&*path).map(|()| (path.clone(), None)).map_err(|e| e.to_string()));
                    }
                }
            }
            if ui.button(t("Cancel")).clicked() {
                ui.close();
            }
        });
        (response.should_close() || result.is_some(), result)
    }
}

/// Both paths are on the same Documents volume. Creating a hard link fails atomically if
/// another drawing already has this name, including one added concurrently through Files.
fn rename(from: &Path, stem: &str) -> io::Result<PathBuf> {
    let stem = stem.trim();
    if Path::new(stem).file_name().and_then(|s| s.to_str()) != Some(stem) || stem.starts_with('.') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, t("Enter a file name without a folder.")));
    }
    let mut name = std::ffi::OsString::from(stem);
    name.push(".");
    name.push(from.extension().unwrap_or_default());
    let to = from.with_file_name(name);
    if to != from {
        std::fs::hard_link(from, &to)?;
        std::fs::remove_file(from)?;
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_preserves_format_and_contents_and_refuses_collisions_and_other_folders() {
        let dir = std::env::temp_dir().join(format!("cadview-rename-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("Plan.DWG");
        let other = dir.join("Other.DWG");
        std::fs::write(&source, b"plan").unwrap();
        std::fs::write(&other, b"other").unwrap();
        assert!(rename(&source, "Other").is_err());
        assert!(rename(&source, "../outside").is_err());
        assert_eq!(std::fs::read(other).unwrap(), b"other");
        let moved = rename(&source, "Level 1.2").unwrap();
        assert_eq!(moved.file_name().unwrap(), "Level 1.2.DWG");
        assert_eq!(std::fs::read(moved).unwrap(), b"plan");
        assert!(!source.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
