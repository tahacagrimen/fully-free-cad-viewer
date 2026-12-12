//! What can be done with a file of the list: open, share, rename, copy and delete. The bundled
//! sample is never offered here.

use std::io;
use std::path::{Path, PathBuf};

use cadcraft_ui_egui::i18n::t;

use crate::glyphs::Glyph;
use crate::sheet::{self, Sheet};
use crate::widgets::{self, Row, Tone};

const SHEET: &str = "touch_file";

/// A file whose choices are shown.
pub(super) struct Item {
    pub(super) path: PathBuf,
    step: Step,
}

enum Step {
    Choose,
    Rename { stem: String, focus: bool, error: Option<String> },
    Delete,
}

/// What was done, or what the home screen has to do.
pub(super) enum Done {
    Open,
    Share,
    Copied,
    /// The file has a new name, or none when it was deleted.
    Moved(Option<PathBuf>),
}

impl Item {
    pub(super) fn new(path: PathBuf) -> Self {
        Self { path, step: Step::Choose }
    }

    /// Returns whether it stays open, and what was done.
    pub(super) fn show(&mut self, ctx: &egui::Context, detail: &str) -> (bool, Option<Result<Done, String>>) {
        let path = &self.path;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match &mut self.step {
            Step::Choose => {
                let (mut done, mut next) = (None, None);
                let shown = Sheet::new(SHEET, &name).fits().show(
                    ctx,
                    |_| {},
                    |ui| {
                        widgets::note(ui, detail);
                        widgets::group(ui, |ui| {
                            if Row::new("Open").glyph(Glyph::Page).show(ui).clicked() {
                                done = Some(Ok(Done::Open));
                            }
                            if Row::new("Share file").glyph(Glyph::Share).show(ui).clicked() {
                                done = Some(Ok(Done::Share));
                            }
                        });
                        widgets::group(ui, |ui| {
                            if Row::new("Rename").glyph(Glyph::Text).show(ui).clicked() {
                                let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                                next = Some(Step::Rename { stem, focus: true, error: None });
                            }
                            if Row::new("Duplicate").glyph(Glyph::Copy).show(ui).clicked() {
                                done = Some(duplicate(path).map(|_| Done::Copied).map_err(|e| e.to_string()));
                            }
                        });
                        widgets::group(ui, |ui| {
                            if Row::new("Delete").glyph(Glyph::Trash).danger().show(ui).clicked() {
                                next = Some(Step::Delete);
                            }
                        });
                    },
                );
                if let Some(next) = next {
                    self.step = next;
                    ctx.request_repaint();
                }
                (shown.open && done.is_none(), done)
            }
            Step::Rename { stem, focus, error } => {
                let mut done = None;
                let message = error.clone().unwrap_or_default();
                let open = sheet::alert(ctx, "touch_rename", "Rename drawing", &message, |ui| {
                    let field = widgets::field(ui, stem, "File name", "File name");
                    if std::mem::take(focus) {
                        field.request_focus();
                    }
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if widgets::button(ui, None, "Rename", Tone::Main).clicked() || enter {
                        match rename(path, stem) {
                            Ok(new) => done = Some(Ok(Done::Moved(Some(new)))),
                            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => *error = Some(t("A file already has that name.").into()),
                            Err(e) => *error = Some(e.to_string()),
                        }
                    }
                    widgets::button(ui, None, "Cancel", Tone::Quiet).clicked() || done.is_some()
                });
                (open, done)
            }
            Step::Delete => {
                let mut done = None;
                let message = t("{name} will be removed from this device.").replace("{name}", &name);
                let open = sheet::alert(ctx, "touch_delete", "Delete drawing?", &message, |ui| {
                    if widgets::button(ui, None, "Delete", Tone::Danger).clicked() {
                        done = Some(std::fs::remove_file(path).map(|()| Done::Moved(None)).map_err(|e| e.to_string()));
                    }
                    widgets::button(ui, None, "Cancel", Tone::Quiet).clicked() || done.is_some()
                });
                (open, done)
            }
        }
    }
}

/// A copy beside the file, under the first free name.
fn duplicate(from: &Path) -> io::Result<PathBuf> {
    let stem = from.file_stem().unwrap_or_default().to_string_lossy();
    for n in 2..10_000 {
        let mut name = std::ffi::OsString::from(format!("{stem} {n}."));
        name.push(from.extension().unwrap_or_default());
        let to = from.with_file_name(name);
        match std::fs::File::create_new(&to) {
            Ok(mut file) => {
                let copied = std::fs::File::open(from).and_then(|mut source| io::copy(&mut source, &mut file));
                if let Err(e) = copied {
                    let _ = std::fs::remove_file(&to);
                    return Err(e);
                }
                return Ok(to);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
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
        let copies = [duplicate(&dir.join("Level 1.2.DWG")).unwrap(), duplicate(&dir.join("Level 1.2.DWG")).unwrap()];
        assert_ne!(copies[0], copies[1]);
        assert!(copies.iter().all(|c| std::fs::read(c).unwrap() == b"plan"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
