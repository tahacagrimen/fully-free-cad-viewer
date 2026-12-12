//! Touch-first front end for phones and tablets.
//!
//! It wraps the desktop [`CadApp`]: the desktop bars and palettes are switched off
//! ([`TouchUi::prepare`]) and this crate draws a top bar, a bottom bar and bottom sheets with
//! finger-sized targets around the same drawing canvas. Everything it changes goes through
//! registered commands (`app.run`), so automation can do the same.
//!
//! Gestures on the canvas: one finger pans and a double tap fits the drawing (the touch is handed
//! to the canvas as a middle-button drag, which pans there, and a middle double-click, which zooms
//! to the extents); two fingers pinch to zoom. A tap goes to the tool in use (measure).
//!
//! Screens: the home screen lists the drawings on the device; a drawing shows under a top bar
//! (back, name) above a toolbar (fit, layers, layouts, measure, find, more), with bottom sheets
//! for the layer list, the layout switcher and display options.
//!
//! The platform host (the iOS app) owns files: [`TouchUi::show`] returns [`Action`]s, such as
//! "show the system file picker", for it to carry out.

mod bookmarks;
mod drafting;
mod files;
mod gestures;
mod language;
mod measure;
mod media;
mod model;
mod output;
mod save;
mod search;
mod sheets;
mod widgets;

use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::icons::Icon;
use cadcraft_ui_egui::theme::Tokens;
pub use files::{Drawings, is_drawing, is_model};
pub use model::{ModelAction, model_controls};

/// Height of the top bar, in points (Apple's minimum touch target is 44).
const BAR: f32 = 52.0;
/// Height of the bottom toolbar (icon over label).
const TOOLBAR: f32 = 58.0;
/// Minimum size of a tappable control.
const TARGET: f32 = 44.0;

/// Something only the platform host can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Show the system file picker so the user can import drawings.
    PickFiles,
    OpenModel(std::path::PathBuf),
    PickPhoto,
    RecordVoice,
    FinishRecording,
    PreviewMedia {
        format: String,
        data: Vec<u8>,
    },
    Share(std::path::PathBuf),
    Print(std::path::PathBuf),
    /// A preference changed: write the preferences now (the app may be ended at any time, and
    /// an idle app runs no frames for a periodic save).
    SavePreferences,
}

/// Which bottom sheet is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sheet {
    Layers,
    Layouts,
    Save,
    More,
}

/// A tool shown over the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    /// Takes taps on the drawing.
    Measure,
    Markup,
    Media,
    Edit,
    /// The search bar.
    Find,
}

/// State of the touch front end.
pub struct TouchUi {
    sheet: Option<Sheet>,
    tool: Option<Tool>,
    measure: measure::Measure,
    search: search::Search,
    drafting: drafting::Drafting,
    media: media::Media,
    bookmarks: bookmarks::Bookmarks,
    counts: Option<Result<serde_json::Value, String>>,
    save: save::Save,
    confirm_close: bool,
    gestures: gestures::Gestures,
    /// Identity of the drawing fitted and shown last frame.
    shown: Option<u64>,
    /// Drawings the host keeps in its documents folder (shown on the home screen).
    pub drawings: Drawings,
    actions: Vec<Action>,
}

impl TouchUi {
    pub fn new(drawings: Drawings) -> Self {
        Self {
            sheet: None,
            tool: None,
            measure: measure::Measure::default(),
            search: search::Search::default(),
            drafting: drafting::Drafting::default(),
            media: media::Media::default(),
            bookmarks: bookmarks::Bookmarks::default(),
            counts: None,
            save: save::Save::default(),
            confirm_close: false,
            gestures: gestures::Gestures::default(),
            shown: None,
            drawings,
            actions: Vec::new(),
        }
    }

    pub fn media_result(&mut self, result: Result<(String, Vec<u8>), String>) {
        if self.tool == Some(Tool::Media) {
            self.media.receive(result);
        }
    }
    pub fn recording_started(&mut self) {
        self.media.recording = true;
        self.media.message = cadcraft_ui_egui::i18n::t("Recording…").into();
    }
    pub fn capturing_voice(&self) -> bool {
        self.tool == Some(Tool::Media) && self.media.recording
    }

    pub fn presentation_error(&mut self, message: String) {
        self.save.message = Some(message);
    }

    /// Switch off the desktop bars, palettes and canvas labels: on a phone the drawing gets the
    /// whole screen between the touch bars. The grid starts off, as in a viewer.
    pub fn prepare(app: &mut CadApp) {
        language::prepare(app);
        let ui = &mut app.ui;
        ui.in_window_menu = false;
        ui.show_toolbar = false;
        ui.show_file_tabs = false;
        ui.show_status_bar = false;
        ui.show_command_line = false;
        ui.show_viewcube = false;
        ui.show_viewport_controls = false;
        ui.show_palettes = false;
        ui.show_toolsets = false;
        ui.show_toolsets_strip = false;
        ui.start_tab = false;
        for (id, params) in [("ui.hidepalettes", serde_json::json!({})), ("grid", serde_json::json!({"on": false}))] {
            if let Err(e) = app.run(id, params) {
                log::warn!("{id}: {e}");
            }
        }
    }

    /// Rewrite raw input before the app sees it (call from `eframe::App::raw_input_hook`, before
    /// `CadApp::raw_input_hook`): a one-finger touch on the canvas becomes a middle-button drag.
    pub fn raw_input_hook(&mut self, raw: &mut egui::RawInput) {
        let canvas_active = self.sheet.is_none() && !self.confirm_close;
        if canvas_active && self.tool == Some(Tool::Markup) && self.drafting.freehand() {
            self.gestures.trace(raw);
        } else {
            self.gestures.clear_stroke();
            self.gestures.rewrite(raw, canvas_active, canvas_active && self.tool == Some(Tool::Measure));
        }
    }

    /// Draw one frame: bars and sheets, the app's canvas in between, and the home screen when no
    /// drawing is open. Returns what the host has to do.
    pub fn show(&mut self, app: &mut CadApp, ui: &mut egui::Ui) -> Vec<Action> {
        let language = app.language();
        cadcraft_ui_egui::i18n::with_language(language, || self.draw(app, ui));
        std::mem::take(&mut self.actions)
    }

    fn draw(&mut self, app: &mut CadApp, ui: &mut egui::Ui) {
        let tokens = Tokens::get();
        let ctx = ui.ctx().clone();
        // The host keeps the window inside the safe area, so `content_rect` is all usable.
        let safe = ctx.content_rect();
        let has_doc = !app.session.docs.is_empty();
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(safe));
        if has_doc {
            self.top_bar(app, &mut body, &tokens);
            self.toolbar(app, &mut body, &tokens);
        }
        // The canvas (and the app's own windows and cards, such as "Opening ...").
        app.guarded_ui(&mut body);
        match app.canvas.rect {
            Some(canvas) if has_doc => self.gestures.set_canvas(canvas),
            _ => self.gestures.clear_canvas(),
        }
        let taps = self.gestures.take_taps();
        // A drawing opens with the whole of it on screen, once the canvas has its size.
        let shown = app.session.try_state().map(|d| d.uid);
        if shown != self.shown && app.canvas.rect.is_some() {
            if shown.is_some() {
                self.actions.push(Action::SavePreferences);
                run(app, "zoom", serde_json::json!({"mode": "extents"}));
            }
            // Points and matches belong to the drawing they were found in.
            self.measure = measure::Measure::default();
            self.search = search::Search::default();
            self.bookmarks = bookmarks::Bookmarks::default();
            self.confirm_close = false;
            self.sheet = None;
            self.counts = None;
            self.tool = None;
            self.gestures.clear_stroke();
            self.shown = shown;
        }
        let mut over_canvas = Vec::new();
        if !has_doc {
            self.sheet = None;
            self.tool = None;
            self.measure.clear();
            files::home(self, app, &ctx, safe, &tokens);
        } else {
            match self.tool {
                Some(Tool::Measure) => {
                    for tap in taps {
                        self.measure.tap(app, tap);
                    }
                    over_canvas.extend(self.measure.show(app, &ctx, self.gestures.aim(), self.drawings.dir.as_deref()));
                    // A still finger turns into aiming after a moment, with no input to wake a frame.
                    if self.gestures.waiting_to_aim() {
                        ctx.request_repaint_after(std::time::Duration::from_millis(50));
                    }
                }
                Some(tool @ (Tool::Edit | Tool::Markup)) => {
                    let editing = tool == Tool::Edit;
                    for tap in taps {
                        self.drafting.tap(app, tap.at, editing);
                    }
                    for stroke in self.gestures.take_strokes() {
                        self.drafting.stroke(app, &stroke);
                    }
                    let (rect, keep) = self.drafting.show(app, &ctx, editing, self.gestures.stroke());
                    over_canvas.extend(rect);
                    if egui::Popup::is_any_open(&ctx) {
                        over_canvas.extend(app.canvas.rect);
                    }
                    if !keep {
                        self.tool = None;
                    }
                }
                Some(Tool::Media) => {
                    for tap in taps {
                        if let Some(xf) = app.canvas.xf {
                            self.media.tap(app, xf.to_world(tap.at));
                        }
                    }
                    let (rect, keep) = self.media.show(app, &ctx, &mut self.actions);
                    over_canvas.extend(rect);
                    if !keep {
                        self.tool = None;
                    }
                }
                Some(Tool::Find) => {
                    let (rect, keep) = self.search.show(app, &ctx);
                    over_canvas.extend(rect);
                    if !keep {
                        self.tool = None;
                    }
                }
                None => {}
            }
            if let Some(sheet) = self.sheet {
                let background = app.options.model_background;
                let mut new_tool = None;
                let keep = match sheet {
                    Sheet::Layers => sheets::layers(app, &ctx, safe),
                    Sheet::Layouts => sheets::layouts(app, &ctx, safe, &mut self.bookmarks),
                    Sheet::Save => self.save.show(app, &ctx, safe, self.drawings.dir.as_deref(), &mut self.actions),
                    Sheet::More => sheets::more(app, &ctx, safe, &mut self.counts, &mut new_tool),
                };
                if let Some(tool) = new_tool {
                    self.switch_tool(app, tool);
                } else if !keep {
                    self.sheet = None;
                }
                if app.options.model_background != background {
                    self.actions.push(Action::SavePreferences);
                }
            }
        }
        if self.confirm_close && has_doc {
            let modal = cadcraft_ui_egui::modal::instant(&ctx, egui::Id::unique("touch_close")).show(&ctx, |ui| {
                ui.heading(cadcraft_ui_egui::i18n::t("Close drawing with unsaved changes?"));
                if widgets::chip(ui, "Save drawing").clicked() {
                    self.save.open(app);
                    self.sheet = Some(Sheet::Save);
                    ui.close();
                }
                if widgets::chip(ui, "Discard changes").clicked() {
                    close_current(app);
                    ui.close();
                }
                if widgets::chip(ui, "Keep editing").clicked() {
                    ui.close();
                }
            });
            if modal.should_close() {
                self.confirm_close = false;
            }
        }
        self.gestures.set_over_canvas(over_canvas);
        if let Some(error) = app.take_open_error() {
            log::warn!("open failed: {error}");
            self.drawings.error = Some(error);
        }
    }

    /// Back to the drawing list, and the drawing's name.
    fn top_bar(&mut self, app: &mut CadApp, ui: &mut egui::Ui, tokens: &Tokens) {
        let title = app.session.state().map(|d| d.title.clone()).unwrap_or_default();
        egui::Panel::top("touch_top").exact_size(BAR).frame(egui::Frame::NONE.fill(tokens.chrome)).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(4.0);
                if widgets::bar_icon(ui, Icon::ChevronLeft, "Back to drawings").clicked() {
                    if app.session.try_state().is_some_and(|st| st.is_dirty()) {
                        self.confirm_close = true;
                    } else {
                        close_current(app);
                    }
                }
                let shown = if app.session.try_state().is_some_and(|st| st.is_dirty()) { format!("{title} *") } else { title };
                let width = (ui.available_width() - TARGET - 4.0).max(0.0);
                ui.allocate_ui_with_layout(egui::vec2(width, BAR), egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(shown).strong().size(17.0).color(tokens.text)).truncate());
                });
                if widgets::bar_icon(ui, Icon::Save, "Save drawing").clicked() {
                    self.save.open(app);
                    self.toggle_sheet(Sheet::Save);
                }
            });
        });
    }

    /// The tools under the drawing.
    fn toolbar(&mut self, app: &mut CadApp, ui: &mut egui::Ui, tokens: &Tokens) {
        egui::Panel::bottom("touch_toolbar").exact_size(TOOLBAR).frame(egui::Frame::NONE.fill(tokens.chrome)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let width = ui.available_width() / 6.0;
            ui.horizontal(|ui| {
                if widgets::tool(ui, Icon::ZoomExtents, "Fit", false, width).clicked() {
                    run(app, "zoom", serde_json::json!({"mode": "extents"}));
                }
                if widgets::tool(ui, Icon::Layers, "Layers", self.sheet == Some(Sheet::Layers), width).clicked() {
                    self.toggle_sheet(Sheet::Layers);
                }
                if widgets::tool(ui, Icon::PageSetup, "Layouts", self.sheet == Some(Sheet::Layouts), width).clicked() {
                    self.toggle_sheet(Sheet::Layouts);
                }
                if widgets::tool(ui, Icon::Distance, "Measure", self.tool == Some(Tool::Measure), width).clicked() {
                    self.switch_tool(app, Tool::Measure);
                }
                if widgets::tool(ui, Icon::Search, "Find", self.tool == Some(Tool::Find), width).clicked() {
                    self.switch_tool(app, Tool::Find);
                }
                if widgets::tool(ui, Icon::Menu, "More", self.sheet == Some(Sheet::More), width).clicked() {
                    self.toggle_sheet(Sheet::More);
                }
            });
        });
    }

    /// Turn `tool` on, or off when it is on; the other tool and any sheet close.
    fn switch_tool(&mut self, app: &mut CadApp, tool: Tool) {
        let on = self.tool != Some(tool);
        if self.tool == Some(Tool::Find) {
            self.search.close(app);
        }
        self.measure.clear();
        self.sheet = None;
        self.tool = on.then_some(tool);
        if matches!(tool, Tool::Edit | Tool::Markup) {
            self.drafting.start(tool == Tool::Edit);
        }
        if self.tool == Some(Tool::Media) {
            self.media = media::Media::default();
            self.media.refresh(app);
        }
        if self.tool == Some(Tool::Find) {
            self.search.open();
        }
    }

    fn toggle_sheet(&mut self, sheet: Sheet) {
        self.counts = None;
        self.sheet = if self.sheet == Some(sheet) { None } else { Some(sheet) };
    }
}

/// Close the drawing after the caller has handled any unsaved changes.
fn close_current(app: &mut CadApp) {
    let index = app.session.active;
    run(app, "close", serde_json::json!({"index": index}));
}

/// Run a registered command; a failure is logged (the touch controls only offer what applies).
fn run(app: &mut CadApp, id: &str, params: serde_json::Value) {
    if let Err(e) = app.run(id, params) {
        log::warn!("{id}: {e}");
    }
}
