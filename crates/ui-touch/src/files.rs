//! The home screen: drawings kept in the host's documents folder, and the way to add more.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::icons::describe_control;
use egui::{Rect, Sense, Vec2, pos2, vec2};

use crate::glyphs::{self, Glyph};
use crate::preview::Previews;
use crate::theme::{self, Palette, Weight};
use crate::widgets::{self, End, Row, Tone};
use crate::{Action, TARGET, TouchUi};

mod manage;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Order {
    #[default]
    Modified,
    Name,
}

/// How often the folder is listed again while the home screen shows (files can arrive from the
/// Files app or from another app at any time).
const RESCAN: Duration = Duration::from_secs(2);
/// With more drawings than this the list gets a search field.
const MANY: usize = 6;
/// Space between the content and the screen's edges.
const MARGIN: f32 = 18.0;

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
    pub(crate) previews: Previews,
    entries: Vec<Entry>,
    order: Order,
    query: String,
    item: Option<manage::Item>,
    settings: bool,
    scanned: Option<Instant>,
}

#[derive(Clone)]
struct Entry {
    path: PathBuf,
    name: String,
    bytes: u64,
    modified: SystemTime,
}

impl Entry {
    /// "DXF  ·  1.2 MB  ·  Today, 14:32".
    fn detail(&self) -> String {
        format!("{}  ·  {}  ·  {}", kind(&self.path), size(self.bytes), when(self.modified, SystemTime::now()))
    }
}

impl Drawings {
    pub fn new(dir: Option<PathBuf>, sample: Option<PathBuf>) -> Self {
        Self { dir, sample, ..Self::default() }
    }

    /// Keep small pictures of the drawings in `dir` (a cache: the system may empty it).
    pub fn with_previews(mut self, dir: Option<PathBuf>) -> Self {
        self.previews.dir = dir;
        self
    }

    /// List the folder again on the next frame.
    pub fn refresh(&mut self) {
        self.scanned = None;
    }

    fn rescan_if_due(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(RESCAN);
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
pub fn is_model(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "stl" | "obj" | "ifc" | "step" | "stp"))
}
pub fn is_drawing(path: &Path) -> bool {
    if is_model(path) {
        return true;
    }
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

/// The listed drawings among the recently opened ones, latest first. They are matched by name:
/// iOS moves the app's folder with every update, so an older path no longer exists.
fn recent<'a>(files: &[String], entries: &'a [Entry]) -> Vec<&'a Entry> {
    let mut found: Vec<&Entry> = Vec::new();
    for file in files {
        let name = Path::new(file).file_name().unwrap_or_default();
        if let Some(entry) = entries.iter().find(|e| e.path.file_name() == Some(name))
            && !found.iter().any(|f| f.path == entry.path)
        {
            found.push(entry);
        }
    }
    found
}

/// A file size for people: "840 KB", "12.3 MB".
fn size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB * KB { format!("{:.0} KB", (b / KB).max(1.0)) } else { format!("{:.1} MB", b / (KB * KB)) }
}

/// When a file last changed, in local time: "Today, 14:32", or the date.
fn when(modified: SystemTime, now: SystemTime) -> String {
    use chrono::Datelike;
    let local = chrono::DateTime::<chrono::Local>::from;
    let (at, now) = (local(modified), local(now));
    let time = at.format("%H:%M");
    match now.date_naive().signed_duration_since(at.date_naive()).num_days() {
        0 => format!("{}, {time}", t("Today")),
        1 => format!("{}, {time}", t("Yesterday")),
        _ => t("{year}-{month}-{day}")
            .replace("{year}", &at.year().to_string())
            .replace("{month}", &format!("{:02}", at.month()))
            .replace("{day}", &format!("{:02}", at.day())),
    }
}

/// "DWG" or "DXF" from the file name.
fn kind(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default()
}

/// A file's name without its type, which the screens show beside it.
pub(crate) fn stem(name: &str) -> String {
    let path = Path::new(name);
    if is_drawing(path) { path.file_stem().unwrap_or_default().to_string_lossy().into_owned() } else { name.to_owned() }
}

/// The drawing's picture in `rect`, or its type on a tinted tile while there is none.
fn thumbnail(ui: &egui::Ui, previews: &mut Previews, path: &Path, modified: SystemTime, rect: Rect, radius: f32) {
    let p = Palette::get();
    if let Some(picture) = previews.show(ui.ctx(), path, modified) {
        // Fill the tile, cropping the picture's longer side.
        let (have, want) = (picture.size_vec2(), rect.size());
        let part = want / have / (want.x / have.x).max(want.y / have.y);
        let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
        egui::Image::new(&picture).uv(uv).corner_radius(radius).paint_at(ui, rect);
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
        return;
    }
    ui.painter().rect_filled(rect, radius, p.tint_soft);
    let glyph = if is_model(path) { Glyph::Model } else { Glyph::Page };
    let large = rect.height() > 60.0;
    let up = if large { 10.0 } else { 6.0 };
    glyphs::paint(ui.painter(), rect.center() - vec2(0.0, up), if large { 34.0 } else { 20.0 }, glyph, p.tint);
    let text = theme::line(ui.painter(), &kind(path), if large { 12.0 } else { 9.5 }, Weight::Bold, p.tint, rect.width());
    ui.painter().galley(pos2(rect.center().x - text.size().x / 2.0, rect.center().y + if large { 14.0 } else { 6.0 }), text, p.tint);
}

/// What a tap on the home screen asks for.
enum Ask {
    Open(PathBuf),
    /// Show what can be done with the file.
    Item(PathBuf),
}

/// A recently opened drawing: its picture over its name.
fn recent_card(ui: &mut egui::Ui, previews: &mut Previews, entry: &Entry) -> Option<Ask> {
    const SIZE: Vec2 = vec2(164.0, 152.0);
    let p = Palette::get();
    let (rect, response) = ui.allocate_exact_size(SIZE, Sense::click());
    ui.painter().rect_filled(rect, 18.0, if response.is_pointer_button_down_on() { p.press } else { p.card });
    let picture = Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(SIZE.x - 12.0, 94.0));
    thumbnail(ui, previews, &entry.path, entry.modified, picture, 13.0);
    let room = SIZE.x - 24.0;
    let name = theme::line(ui.painter(), &stem(&entry.name), 14.5, Weight::Semibold, p.text, room);
    ui.painter().galley(pos2(rect.min.x + 12.0, picture.max.y + 7.0), name, p.text);
    let detail = theme::line(ui.painter(), &when(entry.modified, SystemTime::now()), 12.0, Weight::Regular, p.text_dim, room);
    ui.painter().galley(pos2(rect.min.x + 12.0, picture.max.y + 27.0), detail, p.text_dim);
    describe_control(ui, &response, &entry.name, None, false);
    asked(&response, &entry.path)
}

fn asked(response: &egui::Response, path: &Path) -> Option<Ask> {
    if response.long_touched() || response.secondary_clicked() {
        Some(Ask::Item(path.to_owned()))
    } else {
        response.clicked().then(|| Ask::Open(path.to_owned()))
    }
}

/// One drawing of the list: its picture, name and details, and a button for what else to do.
fn drawing_row(ui: &mut egui::Ui, previews: &mut Previews, entry: &Entry) -> Option<Ask> {
    let p = Palette::get();
    let (rect, response) = widgets::plain_row(ui, 68.0, 86.0);
    let picture = Rect::from_min_size(pos2(rect.min.x + 12.0, rect.center().y - 22.0), vec2(62.0, 44.0));
    thumbnail(ui, previews, &entry.path, entry.modified, picture, 9.0);
    let left = picture.max.x + 12.0;
    let room = rect.max.x - 52.0 - left;
    let name = theme::line(ui.painter(), &stem(&entry.name), 16.0, Weight::Medium, p.text, room);
    ui.painter().galley(pos2(left, rect.center().y - name.size().y), name, p.text);
    let detail = theme::line(ui.painter(), &entry.detail(), 12.5, Weight::Regular, p.text_dim, room);
    ui.painter().galley(pos2(left, rect.center().y + 3.0), detail, p.text_dim);
    describe_control(ui, &response, &entry.name, None, false);
    let spot = Rect::from_center_size(pos2(rect.max.x - 26.0, rect.center().y), Vec2::splat(TARGET));
    let more = ui.interact(spot, response.id.with("more"), Sense::click());
    if more.is_pointer_button_down_on() {
        ui.painter().circle_filled(spot.center(), 18.0, p.press);
    }
    glyphs::paint(ui.painter(), spot.center(), 20.0, Glyph::More, p.text_dim);
    describe_control(ui, &more, &t("Options for {name}").replace("{name}", &entry.name), None, false);
    if more.clicked() { Some(Ask::Item(entry.path.clone())) } else { asked(&response, &entry.path) }
}

/// The home screen, edge to edge: a large title with settings and add, the last opened drawings,
/// then every drawing in the documents folder and the bundled sample.
pub(crate) fn home(touch: &mut TouchUi, app: &mut CadApp, ctx: &egui::Context) {
    touch.drawings.rescan_if_due(ctx);
    let p = Palette::get();
    let (full, safe) = (ctx.viewport_rect(), ctx.content_rect());
    let mut ask = None;
    let area = egui::Area::new(egui::Id::unique("touch_home")).order(egui::Order::Middle).fixed_pos(full.min).constrain(false).fade_in(false);
    area.show(ctx, |ui| {
        ui.set_clip_rect(full);
        ui.set_min_size(full.size());
        ui.set_max_size(full.size());
        ui.painter().rect_filled(full, 0.0, p.back);
        // Lines of text as wide as a tablet's screen are hard to follow.
        let width = (safe.width() - 2.0 * MARGIN).min(720.0);
        let left = safe.center().x - width / 2.0;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(safe.min.y - full.min.y + 8.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(left - full.min.x);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                    header(ui, touch);
                    banners(ui, &mut touch.drawings);
                    ask = drawings(ui, touch, app, full);
                    ui.add_space(full.max.y - safe.max.y + 28.0);
                });
            });
        });
        // Scrolled content must not run into the clock.
        let strip = Rect::from_min_max(full.min, pos2(full.max.x, safe.min.y));
        ui.painter().rect_filled(strip, 0.0, p.back.gamma_multiply(0.94));
    });
    match ask {
        Some(Ask::Open(path)) => open(touch, app, &path),
        Some(Ask::Item(path)) => touch.drawings.item = Some(manage::Item::new(path)),
        None => {}
    }
    item(touch, app, ctx);
    if touch.drawings.settings {
        let shown = crate::settings::show(app, ctx);
        touch.drawings.settings = shown.open;
        if shown.changed {
            touch.actions.push(Action::SavePreferences);
        }
        if shown.add_font {
            touch.actions.push(Action::PickFiles);
        }
        touch.actions.extend(shown.link.map(Action::OpenLink));
    }
}

fn open(touch: &mut TouchUi, app: &mut CadApp, path: &Path) {
    touch.drawings.error = None;
    touch.drawings.notice = None;
    if is_model(path) {
        touch.actions.push(Action::OpenModel(path.to_owned()));
    } else {
        app.open_path(path);
    }
}

fn header(ui: &mut egui::Ui, touch: &mut TouchUi) {
    let p = Palette::get();
    ui.horizontal(|ui| {
        ui.label(theme::text(t("Drawings"), 34.0, Weight::Bold, p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let at = ui.cursor().right_center() - vec2(TARGET / 2.0, 0.0);
            let (rect, add) = ui.allocate_exact_size(Vec2::splat(TARGET), Sense::click());
            ui.painter().circle_filled(at, 19.0, p.tint);
            if add.is_pointer_button_down_on() {
                ui.painter().circle_filled(at, 19.0, p.press);
            }
            glyphs::paint(ui.painter(), rect.center(), 22.0, Glyph::Plus, p.on_tint);
            describe_control(ui, &add, "Open from Files…", None, false);
            if add.clicked() {
                touch.actions.push(Action::PickFiles);
            }
            if widgets::icon_button(ui, Glyph::Settings, "Settings").clicked() {
                touch.drawings.settings = true;
            }
        });
    });
}

fn banners(ui: &mut egui::Ui, drawings: &mut Drawings) {
    for (message, error) in [(&mut drawings.notice, false), (&mut drawings.error, true)] {
        if message.as_deref().is_some_and(|m| widgets::banner(ui, m, error)) {
            *message = None;
        }
    }
}

fn drawings(ui: &mut egui::Ui, touch: &mut TouchUi, app: &CadApp, full: Rect) -> Option<Ask> {
    let p = Palette::get();
    let mut ask = None;
    let Drawings { entries, previews, query, order, scanned, sample, .. } = &mut touch.drawings;
    if entries.is_empty() {
        query.clear();
        if empty(ui) {
            touch.actions.push(Action::PickFiles);
        }
    } else {
        if entries.len() > MANY {
            widgets::field_with(ui, Some(Glyph::Search), query, "Search drawings", "Search drawings");
        } else {
            query.clear();
        }
        let wanted = query.trim().to_lowercase();
        let recent = recent(&app.ui.recent_files, entries);
        if wanted.is_empty() && !recent.is_empty() {
            widgets::heading(ui, "Recent");
            let clip = ui.clip_rect();
            // The cards run off the screen's edges rather than stopping at the margin.
            let margin = ui.max_rect().min.x - full.min.x;
            let row = Rect::from_min_size(pos2(full.min.x, ui.cursor().min.y), vec2(full.width(), 152.0));
            ui.allocate_space(vec2(1.0, row.height()));
            // Not a nested layout: that would widen this column to the screen's edge.
            let mut strip = ui.new_child(egui::UiBuilder::new().id_salt("recent").max_rect(row));
            strip.set_clip_rect(clip);
            egui::ScrollArea::horizontal()
                .auto_shrink([false, true])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(&mut strip, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(margin);
                        for entry in recent {
                            ask = recent_card(ui, previews, entry).or(ask.take());
                            ui.add_space(10.0);
                        }
                        ui.add_space(margin - 10.0);
                    });
                });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(theme::text(t("On this device"), 14.0, Weight::Semibold, p.text_dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_max_width(170.0);
                if let Some(i) = widgets::segmented(ui, "order", &["Date", "Name"], usize::from(*order == Order::Name)) {
                    *order = if i == 1 { Order::Name } else { Order::Modified };
                    *scanned = None;
                }
            });
        });
        let shown: Vec<&Entry> = entries.iter().filter(|e| wanted.is_empty() || e.name.to_lowercase().contains(&wanted)).collect();
        if shown.is_empty() {
            widgets::note(ui, t("No drawings match your search."));
        } else {
            widgets::group(ui, |ui| {
                for entry in shown {
                    ask = ui.push_id(&entry.path, |ui| drawing_row(ui, previews, entry)).inner.or(ask.take());
                }
            });
        }
    }
    if let Some(sample) = sample.as_deref()
        && query.is_empty()
    {
        widgets::heading(ui, "Samples");
        let row = Row::new("Sample drawing").glyph(Glyph::Page).detail(t("A floor plan to try the app with")).end(End::Forward);
        if widgets::group(ui, |ui| row.show(ui)).clicked() {
            ask = Some(Ask::Open(sample.to_owned()));
        }
    }
    ask
}

/// What can be done with a file, and what came of it.
fn item(touch: &mut TouchUi, app: &mut CadApp, ctx: &egui::Context) {
    let Some(item) = &mut touch.drawings.item else { return };
    let entry = touch.drawings.entries.iter().find(|e| e.path == item.path).cloned();
    let detail = entry.map(|e| e.detail()).unwrap_or_default();
    let (keep, done) = item.show(ctx, &detail);
    let path = item.path.clone();
    if !keep {
        touch.drawings.item = None;
        ctx.request_repaint();
    }
    match done {
        Some(Ok(manage::Done::Open)) => open(touch, app, &path),
        Some(Ok(manage::Done::Share)) => touch.actions.push(Action::Share(path)),
        Some(Ok(manage::Done::Copied)) => {
            touch.drawings.error = None;
            touch.drawings.refresh();
        }
        Some(Ok(manage::Done::Moved(new))) => {
            touch.drawings.previews.moved(&path, new.as_deref());
            let name = path.file_name();
            app.ui.recent_files.retain_mut(|p| {
                if Path::new(p).file_name() != name {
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

/// What the home screen shows before any drawing has been added. True to open the file picker.
fn empty(ui: &mut egui::Ui) -> bool {
    let p = Palette::get();
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(96.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 48.0, p.tint_soft);
        glyphs::paint(ui.painter(), rect.center(), 46.0, Glyph::Page, p.tint);
        ui.add_space(8.0);
        ui.label(theme::text(t("No drawings yet"), 22.0, Weight::Bold, p.text));
        let hint = t("Open a drawing or 3D model from Files. You can also choose SHX fonts.");
        ui.add(egui::Label::new(theme::text(hint, 15.0, Weight::Regular, p.text_dim)).wrap().halign(egui::Align::Center));
        ui.add_space(10.0);
        let open = widgets::pill(ui, Some(Glyph::Plus), "Open from Files…", Tone::Main).clicked();
        ui.add_space(14.0);
        open
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dwg_and_dxf_files_are_drawings() {
        assert!(is_drawing(Path::new("plan.DWG")) && is_drawing(Path::new("a/b.dxf")));
        assert!(!is_drawing(Path::new("notes.txt")) && !is_drawing(Path::new("dwg")));
    }

    #[test]
    fn recent_drawings_are_found_after_an_update_moved_the_apps_folder() {
        let entry =
            |name: &str| Entry { path: Path::new("/new/Documents").join(name), name: name.into(), bytes: 1, modified: SystemTime::UNIX_EPOCH };
        let entries = [entry("a.dxf"), entry("b.dxf")];
        let files = ["/new/Documents/b.dxf", "/old/Documents/a.dxf", "/old/Documents/b.dxf", "/old/Documents/gone.dxf"].map(String::from);
        let names: Vec<_> = recent(&files, &entries).iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["b.dxf", "a.dxf"]);
    }
}
