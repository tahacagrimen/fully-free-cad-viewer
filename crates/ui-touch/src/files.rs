//! The home screen: drawings kept in the host's documents folder, and the way to add more.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::theme::Tokens;

use cadcraft_ui_egui::icons::Icon;

use crate::{Action, TouchUi, widgets};

mod manage;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Order {
    #[default]
    Modified,
    Name,
    Recent,
}

/// How often the folder is listed again while the home screen shows (files can arrive from the
/// Files app or from another app at any time).
const RESCAN: Duration = Duration::from_secs(2);

/// Drawings in the host's documents folder.
#[derive(Default)]
pub struct Drawings {
    /// The folder listed on the home screen (on iOS, the app's Documents folder, which the Files
    /// app shows under "On My iPhone").
    pub dir: Option<PathBuf>,
    /// A drawing shipped with the app, offered as "Sample drawing".
    pub sample: Option<PathBuf>,
    /// The last error to show (a file that would not open, a failed import).
    pub error: Option<String>,
    pub notice: Option<String>,
    entries: Vec<Entry>,
    order: Order,
    manage: bool,
    edit: Option<manage::Edit>,
    scanned: Option<Instant>,
}

struct Entry {
    path: PathBuf,
    name: String,
    bytes: u64,
    modified: SystemTime,
}

impl Drawings {
    pub fn new(dir: Option<PathBuf>, sample: Option<PathBuf>) -> Self {
        Self { dir, sample, ..Self::default() }
    }

    /// List the folder again on the next frame.
    pub fn refresh(&mut self) {
        self.scanned = None;
    }

    fn rescan_if_due(&mut self) {
        if self.scanned.is_some_and(|at| at.elapsed() < RESCAN) {
            return;
        }
        self.scanned = Some(Instant::now());
        self.entries = self.dir.as_deref().map(list).unwrap_or_default();
        if self.order == Order::Name {
            self.entries.sort_by_cached_key(|e| e.name.to_lowercase());
        }
    }
}

/// Whether a file name is a drawing the app opens.
pub fn is_drawing(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dwg") || e.eq_ignore_ascii_case("dxf"))
}

/// The drawings in `dir`, newest first.
fn list(dir: &Path) -> Vec<Entry> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut entries: Vec<Entry> = read
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let meta = e.metadata().ok()?;
            (meta.is_file() && is_drawing(&path)).then(|| Entry {
                name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                bytes: meta.len(),
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                path,
            })
        })
        .collect();
    entries.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
    entries
}

/// A file size for people: "840 KB", "12.3 MB".
fn size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB * KB { format!("{:.0} KB", (b / KB).max(1.0)) } else { format!("{:.1} MB", b / (KB * KB)) }
}

/// When a file last changed, in local time.
fn when(modified: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(modified).format("%Y-%m-%d %H:%M").to_string()
}

/// "DWG" or "DXF" from the file name.
fn kind(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default()
}

/// Text cut to one line of `width`, ending in "…" when it doesn't fit.
fn one_line(painter: &egui::Painter, text: &str, size: f32, color: egui::Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(egui::FontId::proportional(size), color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    painter.layout_job(job)
}

/// One drawing in the list: a type badge, the name, a detail line and a chevron.
fn drawing_row(ui: &mut egui::Ui, tokens: &Tokens, path: &Path, name: &str, detail: &str) -> bool {
    let (rect, response) = widgets::row(ui, 68.0, name, None);
    let painter = ui.painter_at(rect);
    let badge = egui::Rect::from_min_size(egui::pos2(rect.min.x + 4.0, rect.center().y - 22.0), egui::vec2(44.0, 44.0));
    let fill = if kind(path) == "DWG" { tokens.accent } else { tokens.accent.gamma_multiply(0.55) };
    painter.rect_filled(badge, 10.0, fill);
    painter.text(badge.center(), egui::Align2::CENTER_CENTER, kind(path), egui::FontId::proportional(12.0), egui::Color32::WHITE);
    let left = badge.max.x + 12.0;
    let width = (rect.max.x - 28.0 - left).max(10.0);
    painter.galley(egui::pos2(left, rect.min.y + 13.0), one_line(&painter, name, 16.5, tokens.text, width), tokens.text);
    painter.galley(egui::pos2(left, rect.min.y + 38.0), one_line(&painter, detail, 13.0, tokens.text_dim, width), tokens.text_dim);
    widgets::chevron(&painter, egui::pos2(rect.max.x - 12.0, rect.center().y), tokens.text_faint);
    response.clicked()
}

/// A small section heading over a list.
fn section(ui: &mut egui::Ui, tokens: &Tokens, label: &str) {
    ui.add_space(14.0);
    ui.label(egui::RichText::new(t(label)).size(13.0).strong().color(tokens.text_dim));
    ui.add_space(2.0);
}

/// The home screen, over the whole safe area: a header with the add button, then the drawings in
/// the documents folder (newest first) and the bundled sample.
pub(crate) fn home(touch: &mut TouchUi, app: &mut CadApp, ctx: &egui::Context, safe: egui::Rect, tokens: &Tokens) {
    touch.drawings.rescan_if_due();
    let mut open: Option<PathBuf> = None;
    egui::Area::new(egui::Id::unique("touch_home")).order(egui::Order::Middle).fixed_pos(safe.min).show(ctx, |ui| {
        ui.set_min_size(safe.size());
        ui.set_max_size(safe.size());
        ui.painter().rect_filled(safe, 0.0, tokens.panel);
        // Header, in the bar colour so it runs on from the status bar.
        let header = egui::Rect::from_min_size(safe.min, egui::vec2(safe.width(), 84.0));
        ui.painter().rect_filled(header, 0.0, tokens.chrome);
        ui.scope_builder(egui::UiBuilder::new().max_rect(header.shrink2(egui::vec2(16.0, 8.0))), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t("Drawings")).size(30.0).strong().color(tokens.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::bar_icon(ui, Icon::Plus, "Open from Files…").clicked() {
                        touch.actions.push(Action::PickFiles);
                    }
                });
            });
            let count = touch.drawings.entries.len();
            let summary = if count == 1 {
                t("1 drawing on this device").to_owned()
            } else {
                t("{n} drawings on this device").replace("{n}", &count.to_string())
            };
            ui.label(egui::RichText::new(summary).size(13.0).color(tokens.text_dim));
        });
        let body = egui::Rect::from_min_max(egui::pos2(safe.min.x + 16.0, header.max.y), egui::pos2(safe.max.x - 16.0, safe.max.y));
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            let preference = app.ui.interface_language;
            let mut next = preference;
            egui::ComboBox::from_label(t("Interface language"))
                .selected_text(if preference.code() == "auto" { t("System language") } else { preference.name() })
                .show_ui(ui, |ui| {
                    use cadcraft_ui_egui::i18n::Preference;
                    for (choice, label) in
                        [(Preference::Auto, t("System language")), (Preference::English, "English"), (Preference::Turkish, "Türkçe")]
                    {
                        ui.selectable_value(&mut next, choice, label);
                    }
                });
            if next != preference {
                if let Err(e) = app.run("ui.language", serde_json::json!({"lang":next.code()})) {
                    touch.drawings.error = Some(e);
                } else {
                    touch.actions.push(Action::SavePreferences);
                }
            }
            if let Some(note) = &touch.drawings.notice {
                let label = ui.label(note);
                ctx.accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
            }
            if let Some(error) = &touch.drawings.error {
                ui.add_space(10.0);
                egui::Frame::NONE.fill(tokens.warn.gamma_multiply(0.25)).corner_radius(10.0).inner_margin(10).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let label = ui.label(egui::RichText::new(error).color(tokens.text));
                    ui.ctx().accesskit_node_builder(label.id, |node| node.set_live(egui::accesskit::Live::Polite));
                });
            }
            if touch.drawings.entries.is_empty() {
                empty(ui, touch, tokens);
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if !touch.drawings.entries.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for (order, label) in [(Order::Modified, "Modified"), (Order::Name, "Name"), (Order::Recent, "Recent")] {
                            if widgets::segment(ui, label, touch.drawings.order == order).clicked() {
                                touch.drawings.order = order;
                                touch.drawings.refresh();
                            }
                        }
                        if widgets::segment(ui, "Manage", touch.drawings.manage).clicked() {
                            touch.drawings.manage = !touch.drawings.manage;
                        }
                    });
                    let entries = &touch.drawings.entries;
                    let shown: Vec<_> = if touch.drawings.order == Order::Recent {
                        app.ui.recent_files.iter().filter_map(|p| entries.iter().find(|e| e.path == Path::new(p))).collect()
                    } else {
                        entries.iter().collect()
                    };
                    if shown.is_empty() {
                        ui.label(t("No recently opened drawings."));
                    }
                    for entry in shown {
                        let detail = format!("{}  ·  {}", when(entry.modified), size(entry.bytes));
                        if drawing_row(ui, tokens, &entry.path, &entry.name, &detail) {
                            open = Some(entry.path.clone());
                        }
                        if touch.drawings.manage {
                            ui.push_id(&entry.path, |ui| {
                                ui.horizontal(|ui| {
                                    if widgets::chip(ui, "Rename").clicked() {
                                        let stem = entry.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                                        touch.drawings.edit = Some(manage::Edit::Rename { path: entry.path.clone(), stem });
                                    }
                                    if widgets::chip(ui, "Delete").clicked() {
                                        touch.drawings.edit = Some(manage::Edit::Delete(entry.path.clone()));
                                    }
                                });
                            });
                        }
                    }
                }
                if let Some(sample) = &touch.drawings.sample {
                    section(ui, tokens, "Samples");
                    if drawing_row(ui, tokens, sample, t("Sample drawing"), t("A floor plan to try the app with")) {
                        open = Some(sample.clone());
                    }
                }
            });
        });
    });
    if let Some(edit) = &mut touch.drawings.edit {
        let (close, change) = edit.show(ctx);
        if close {
            touch.drawings.edit = None;
        }
        match change {
            Some(Ok((old, new))) => {
                app.ui.recent_files.retain_mut(|p| {
                    if Path::new(p) != old {
                        return true;
                    }
                    if let Some(path) = &new {
                        *p = path.to_string_lossy().into_owned();
                    }
                    new.is_some()
                });
                touch.drawings.error = None;
                touch.drawings.refresh();
                touch.actions.push(Action::SavePreferences);
            }
            Some(Err(e)) => touch.drawings.error = Some(e),
            None => {}
        }
    }
    if let Some(path) = open {
        touch.drawings.error = None;
        app.open_path(&path);
    }
}

/// What the home screen shows before any drawing has been added.
fn empty(ui: &mut egui::Ui, touch: &mut TouchUi, tokens: &Tokens) {
    ui.add_space(36.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
        cadcraft_ui_egui::icons::paint(ui.painter(), rect, Icon::Open, false);
        ui.add_space(10.0);
        ui.label(egui::RichText::new(t("No drawings yet")).size(19.0).strong().color(tokens.text));
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(t("Open a DWG or DXF drawing from Files. You can also choose its SHX fonts.")).size(14.0).color(tokens.text_dim),
        );
        ui.add_space(16.0);
        if widgets::primary(ui, "Open from Files…").clicked() {
            touch.actions.push(Action::PickFiles);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dwg_and_dxf_files_are_drawings() {
        assert!(is_drawing(Path::new("plan.DWG")) && is_drawing(Path::new("a/b.dxf")));
        assert!(!is_drawing(Path::new("notes.txt")) && !is_drawing(Path::new("dwg")));
    }
}
