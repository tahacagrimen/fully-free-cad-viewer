//! Touch-first front end for phones and tablets.
//!
//! It wraps the desktop [`CadApp`]: the desktop bars and palettes are switched off
//! ([`TouchUi::prepare`]) and the drawing canvas fills the whole screen, with floating bars, tool
//! cards and bottom sheets with finger-sized targets over it. Everything it changes goes through
//! registered commands (`app.run`), so automation can do the same.
//!
//! Gestures on the canvas: one finger pans and a double tap fits the drawing (the touch is handed
//! to the canvas as a middle-button drag, which pans there); two fingers pinch to zoom. A tap goes
//! to the tool in use.
//!
//! Screens: the home screen lists the drawings on the device; a drawing shows under a top row
//! (back, its name, find and share) and over a tab bar (layers, views, measure, markup, more). A
//! tool puts its own card in the tab bar's place.
//!
//! The look is in `theme` (colours, type), `glyphs` (icons), `widgets` (controls) and `sheet` (the
//! bottom sheet and the alert).
//!
//! The platform host (the iOS app) owns files: [`TouchUi::show`] returns [`Action`]s, such as
//! "show the system file picker", for it to carry out.

mod bookmarks;
mod drafting;
mod files;
mod gestures;
mod glyphs;
mod measure;
mod media;
mod model;
mod output;
mod preview;
mod save;
mod search;
mod settings;
mod sheet;
mod sheets;
mod theme;
mod widgets;

use cadcraft_doc::Space;
use cadcraft_engine::geom::Vec2;
use cadcraft_ui_egui::CadApp;
use cadcraft_ui_egui::canvas::Xf;
use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::theme::Tokens;
use egui::{Rect, pos2, vec2};

pub use files::{Drawings, is_drawing, is_model};
use gestures::Use;
use glyphs::Glyph;
pub use model::{ModelAction, model_controls, model_failed, model_loading, model_note};
use theme::{Palette, Weight};
use widgets::Tone;

/// Minimum size of a tappable control, in points (Apple's minimum is 44).
const TARGET: f32 = 44.0;
/// Height of the tab bar.
const BAR: f32 = 62.0;
/// Space between floating controls, and between them and the screen's edges.
const GAP: f32 = 12.0;

/// Something only the platform host can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Show the system file picker so the user can import drawings.
    PickFiles,
    OpenModel(std::path::PathBuf),
    /// Open a web page in the browser.
    OpenLink(&'static str),
    PickPhoto,
    RecordVoice,
    FinishRecording,
    PreviewMedia {
        format: String,
        data: Vec<u8>,
    },
    Share(std::path::PathBuf),
    Print(std::path::PathBuf),
    /// A light tap the finger feels: a point was picked.
    Tick,
    /// A preference changed: write the preferences now (the app may be ended at any time, and
    /// an idle app runs no frames for a periodic save).
    SavePreferences,
}

/// Which bottom sheet is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Layers,
    Views,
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

/// The view the drawing was last fitted to, and the screen then: its size, and its safe area but
/// for the bottom, which the keyboard moves.
#[derive(Clone, Copy, PartialEq)]
struct Fitted {
    screen: [f32; 5],
    center: Vec2,
    height: f64,
}

/// State of the touch front end.
pub struct TouchUi {
    page: Option<Page>,
    tool: Option<Tool>,
    measure: measure::Measure,
    search: search::Search,
    drafting: drafting::Drafting,
    media: media::Media,
    layers: sheets::Layers,
    bookmarks: bookmarks::Bookmarks,
    counts: Option<sheets::Counts>,
    save: save::Save,
    confirm_close: bool,
    gestures: gestures::Gestures,
    /// Identity of the drawing shown last frame.
    shown: Option<u64>,
    /// Fit the drawing between the bars as soon as the canvas has its size.
    fit: bool,
    fitted: Option<Fitted>,
    /// Drawings the host keeps in its documents folder (shown on the home screen).
    pub drawings: Drawings,
    actions: Vec<Action>,
}

/// The screen's parts this frame.
struct Layout {
    full: Rect,
    safe: Rect,
    /// Top edge of the top row.
    top: f32,
    /// Bottom edge of the tab bar or of a tool's card.
    bottom: f32,
}

impl Layout {
    fn of(ctx: &egui::Context) -> Self {
        let (full, safe) = (ctx.viewport_rect(), ctx.content_rect());
        let covered = full.max.y - safe.max.y;
        let bottom = if covered > sheet::KEYBOARD {
            safe.max.y - 8.0
        } else if covered > 1.0 {
            // Beside the home indicator's strip, as close to it as the system's own bars.
            full.max.y - 22.0
        } else {
            full.max.y - GAP
        };
        Self { full, safe, top: safe.min.y + if safe.min.y > full.min.y { 2.0 } else { GAP }, bottom }
    }

    /// The part of the canvas between the top row and `floor`, the top edge of what is below it,
    /// and left of `right`.
    fn inner(&self, floor: f32, right: f32) -> Rect {
        let top = self.top + TARGET + 14.0;
        Rect::from_min_max(pos2(self.safe.min.x, top), pos2(right, (floor - 14.0).max(top + 40.0)))
    }

    /// What changes when the screen turns or the window is resized.
    fn screen(&self) -> [f32; 5] {
        [self.full.width(), self.full.height(), self.safe.min.x, self.safe.min.y, self.safe.max.x]
    }
}

impl TouchUi {
    pub fn new(drawings: Drawings) -> Self {
        Self {
            page: None,
            tool: None,
            measure: measure::Measure::default(),
            search: search::Search::default(),
            drafting: drafting::Drafting::default(),
            media: media::Media::default(),
            layers: sheets::Layers::default(),
            bookmarks: bookmarks::Bookmarks::default(),
            counts: None,
            save: save::Save::default(),
            confirm_close: false,
            gestures: gestures::Gestures::default(),
            shown: None,
            fit: false,
            fitted: None,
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
        self.media.message = t("Recording…").into();
    }
    pub fn capturing_voice(&self) -> bool {
        self.tool == Some(Tool::Media) && self.media.recording
    }

    /// The system could not share or print: say so where the user asked for it.
    pub fn presentation_error(&mut self, message: String) {
        if self.page == Some(Page::Save) {
            self.save.error = Some(message);
        } else {
            self.drawings.error = Some(message);
        }
    }

    /// The colour behind the status bar, which the host matches with light or dark symbols.
    pub fn top_color(&self, app: &CadApp) -> egui::Color32 {
        match app.session.try_state() {
            None => Palette::get().back,
            // The grey around a layout's sheet (the canvas paints it).
            Some(state) if state.space.is_paper() => egui::Color32::from_rgb(0x50, 0x57, 0x63),
            Some(_) => Tokens::get().canvas,
        }
    }

    /// Switch off the desktop bars, palettes and canvas labels: on a phone the drawing gets the
    /// whole screen under the floating bars. The grid starts off, as in a viewer.
    pub fn prepare(app: &mut CadApp) {
        theme::install();
        cadcraft_ui_egui::gpu::set_dense_screen(true);
        settings::prepare(app);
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
        // The layer sheet leaves the drawing above it usable, so its changes can be looked at.
        let covered = self.confirm_close || self.tool == Some(Tool::Measure) && self.measure.covers();
        let canvas_active = matches!(self.page, None | Some(Page::Layers)) && !covered;
        if canvas_active && self.tool == Some(Tool::Markup) && self.drafting.freehand() {
            self.gestures.trace(raw);
            return;
        }
        self.gestures.clear_stroke();
        let how = match self.tool {
            _ if !canvas_active => Use::Off,
            Some(Tool::Measure) => Use::Aim,
            Some(Tool::Markup | Tool::Media | Tool::Edit) => Use::Pick,
            Some(Tool::Find) | None => Use::View,
        };
        self.gestures.rewrite(raw, how);
    }

    /// Draw one frame: the app's canvas, the bars, cards and sheets over it, and the home screen
    /// when no drawing is open. Returns what the host has to do.
    pub fn show(&mut self, app: &mut CadApp, ui: &mut egui::Ui) -> Vec<Action> {
        let language = app.language();
        cadcraft_ui_egui::i18n::with_language(language, || self.draw(app, ui));
        std::mem::take(&mut self.actions)
    }

    fn draw(&mut self, app: &mut CadApp, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let layout = Layout::of(&ctx);
        let has_doc = !app.session.docs.is_empty();
        app.ui.show_axes = app.session.settings.gridmode;
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(layout.full));
        body.set_clip_rect(layout.full);
        // The canvas (and the app's own windows and cards, such as "Opening ...").
        app.guarded_ui(&mut body);
        theme::style(&ctx);
        match app.canvas.rect {
            Some(canvas) if has_doc => self.gestures.set_canvas(canvas),
            _ => self.gestures.clear_canvas(),
        }
        let shown = app.session.try_state().map(|d| d.uid);
        if shown != self.shown && (shown.is_none() || app.canvas.rect.is_some()) {
            self.switched(shown);
        }
        let mut over = Vec::new();
        if has_doc {
            self.viewer(app, &ctx, &layout, &body.painter().clone(), &mut over);
            self.drawings.previews.take(app, &ctx);
        } else {
            self.page = None;
            self.tool = None;
            self.measure.clear();
            files::home(self, app, &ctx);
        }
        self.gestures.set_over_canvas(over);
        if let Some(error) = app.take_open_error() {
            log::warn!("open failed: {error}");
            self.drawings.error = Some(error);
        }
    }

    /// Another drawing (or none) is shown: points, matches and sheets belonged to the last one.
    fn switched(&mut self, shown: Option<u64>) {
        if shown.is_some() {
            self.actions.push(Action::SavePreferences);
            self.fit = true;
        }
        self.measure = measure::Measure::default();
        self.search = search::Search::default();
        self.layers = sheets::Layers::default();
        self.bookmarks = bookmarks::Bookmarks::default();
        self.confirm_close = false;
        self.page = None;
        self.counts = None;
        self.tool = None;
        self.fitted = None;
        self.gestures.clear_stroke();
        self.gestures.take_taps();
        self.drawings.refresh();
        self.shown = shown;
    }

    /// Everything over the open drawing. `over` collects where its controls are.
    fn viewer(&mut self, app: &mut CadApp, ctx: &egui::Context, layout: &Layout, canvas: &egui::Painter, over: &mut Vec<Rect>) {
        let taps = self.gestures.take_taps();
        if !taps.is_empty() && self.page == Some(Page::Layers) {
            sheet::Sheet::dismiss(ctx, sheets::LAYERS);
        }
        let card = match self.tool {
            Some(Tool::Measure) => self.measure_tool(app, ctx, layout, canvas, taps),
            Some(tool @ (Tool::Edit | Tool::Markup)) => {
                let editing = tool == Tool::Edit;
                for tap in taps {
                    self.drafting.tap(app, tap.at, editing);
                    self.actions.push(Action::Tick);
                }
                for stroke in self.gestures.take_strokes() {
                    self.drafting.stroke(app, &stroke);
                }
                self.drafting.paint(app, canvas, self.gestures.stroke());
                let (rect, keep) = self.drafting.show(ctx, layout.bottom, editing);
                if !keep {
                    self.leave_tool(app);
                }
                Some(rect)
            }
            Some(Tool::Media) => {
                for tap in taps {
                    if let Some(xf) = app.canvas.xf {
                        self.media.tap(app, xf.to_world(tap.at));
                    }
                }
                let (rect, keep) = self.media.show(app, ctx, layout.bottom, &mut self.actions);
                if !keep {
                    self.leave_tool(app);
                }
                Some(rect)
            }
            Some(Tool::Find) => {
                let (rect, keep) = self.search.show(app, ctx, layout.top);
                over.push(rect);
                if !keep {
                    self.leave_tool(app);
                }
                None
            }
            None => None,
        };
        if self.tool != Some(Tool::Find) {
            self.top_row(app, ctx, layout, over);
        }
        let mut right = layout.safe.max.x;
        let floor = match card {
            Some(rect) => {
                over.push(rect);
                if widgets::sideways(ctx) {
                    right = rect.min.x;
                    layout.bottom + GAP
                } else {
                    rect.min.y
                }
            }
            // While typing in the search bar the tab bar would sit on the keyboard.
            None if layout.full.max.y - layout.safe.max.y > sheet::KEYBOARD => layout.safe.max.y,
            None => self.tab_bar(app, ctx, layout, over),
        };
        self.corner_buttons(app, ctx, pos2(right, floor) - egui::Vec2::splat(GAP), layout.safe.min.x + GAP, over);
        self.fit_when_due(app, ctx, layout, layout.inner(floor, right));
        self.pages(app, ctx, over);
        if self.confirm_close {
            self.close_alert(app, ctx);
        }
    }

    fn measure_tool(
        &mut self,
        app: &mut CadApp,
        ctx: &egui::Context,
        layout: &Layout,
        canvas: &egui::Painter,
        taps: Vec<gestures::Tap>,
    ) -> Option<Rect> {
        for tap in taps {
            self.measure.tap(app, tap);
            self.actions.push(Action::Tick);
        }
        // A still finger turns into aiming after a moment, with no input to wake a frame.
        if self.gestures.waiting_to_aim() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let snapped = self.measure.marks(app, ctx, canvas, self.gestures.aim(), layout.top + TARGET + GAP);
        if snapped {
            self.actions.push(Action::Tick);
        }
        let (rect, keep) = self.measure.show(app, ctx, layout.bottom, self.drawings.dir.as_deref(), &mut self.actions);
        if !keep {
            self.leave_tool(app);
        }
        Some(rect)
    }

    /// The floating row over the drawing: back, the drawing's name (it opens the views) and find
    /// and share.
    fn top_row(&mut self, app: &mut CadApp, ctx: &egui::Context, layout: &Layout, over: &mut Vec<Rect>) {
        let Some(state) = app.session.try_state() else { return };
        let (title, dirty) = (files::stem(&state.title), state.is_dirty());
        let space = match &state.space {
            Space::Model => t("Model").to_owned(),
            Space::Paper(name) => name.clone(),
        };
        let detail = if dirty { format!("{space}  ·  {}", t("Edited")) } else { space };
        let row = Rect::from_min_max(pos2(layout.safe.min.x + GAP, layout.top), pos2(layout.safe.max.x - GAP, layout.top + TARGET));
        let back = Rect::from_min_size(row.min, egui::Vec2::splat(TARGET));
        let tools = Rect::from_min_max(pos2(row.max.x - 2.0 * TARGET - 4.0, row.min.y), row.max);
        // Centred on the screen, as wide as the name needs.
        let room = (tools.min.x - row.center().x).min(row.center().x - back.max.x) - 8.0;
        let room = (2.0 * room).max((tools.min.x - back.max.x - 16.0).min(220.0));
        let middle = (back.max.x + 8.0 + room / 2.0).max(row.center().x).min(tools.min.x - 8.0 - room / 2.0);
        over.extend([back, tools]);
        let go_back = widgets::overlay(ctx, "touch_back", back, |ui| widgets::round_button(ui, Glyph::Back, "Back to drawings").clicked());
        if go_back {
            if dirty {
                self.confirm_close = true;
            } else {
                close_current(app);
            }
            ctx.request_repaint();
        }
        let p = Palette::get();
        let painter = ctx.layer_painter(egui::LayerId::background());
        let name = theme::line(&painter, &title, 15.5, Weight::Semibold, p.text, room - 34.0);
        let line = theme::line(&painter, &detail, 11.5, Weight::Medium, if dirty { p.tint } else { p.text_dim }, room - 34.0);
        let width = (name.size().x.max(line.size().x) + 34.0).clamp(96.0_f32.min(room), room);
        let pill = Rect::from_center_size(pos2(middle, row.center().y), vec2(width, TARGET));
        over.push(pill);
        let views = widgets::overlay(ctx, "touch_title", pill, |ui| {
            let (rect, response) = ui.allocate_exact_size(pill.size(), egui::Sense::click());
            widgets::surface(ui.painter(), rect, TARGET / 2.0);
            if response.is_pointer_button_down_on() {
                ui.painter().rect_filled(rect, TARGET / 2.0, p.press);
            }
            let x = |galley: &egui::Galley| rect.center().x - galley.size().x / 2.0;
            ui.painter().galley(pos2(x(&name), rect.center().y - name.size().y + 3.0), name, p.text);
            ui.painter().galley(pos2(x(&line), rect.center().y + 4.0), line, p.text_dim);
            let label = format!("{title}, {detail}");
            cadcraft_ui_egui::icons::describe_control(ui, &response, &label, None, false);
            response.clicked()
        });
        if views {
            self.open_page(Page::Views);
            ctx.request_repaint();
        }
        let (find, share) = widgets::overlay(ctx, "touch_top_tools", tools, |ui| {
            widgets::surface(ui.painter(), tools, TARGET / 2.0);
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                let find = widgets::icon_button(ui, Glyph::Search, "Find").clicked();
                (find, widgets::icon_button(ui, Glyph::Share, "Save and share").clicked())
            })
            .inner
        });
        if find {
            self.enter_tool(app, Tool::Find);
        }
        if share {
            self.save.open(app);
            self.open_page(Page::Save);
        }
    }

    /// The tabs under the drawing. Returns their top edge.
    fn tab_bar(&mut self, app: &mut CadApp, ctx: &egui::Context, layout: &Layout, over: &mut Vec<Rect>) -> f32 {
        let width = (layout.safe.width() - 2.0 * GAP).clamp(1.0, 460.0);
        let rect = Rect::from_min_size(pos2(layout.safe.center().x - width / 2.0, layout.bottom - BAR), vec2(width, BAR));
        over.push(rect);
        let mut picked = None;
        widgets::overlay(ctx, "touch_tabs", rect, |ui| {
            widgets::surface(ui.painter(), rect, BAR / 2.0);
            let size = vec2((width - 12.0) / 5.0, BAR);
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                for (i, (glyph, label)) in
                    [(Glyph::Layers, "Layers"), (Glyph::Sheets, "Views"), (Glyph::Ruler, "Measure"), (Glyph::Pen, "Markup"), (Glyph::More, "More")]
                        .into_iter()
                        .enumerate()
                {
                    if widgets::tab(ui, glyph, label, false, size).clicked() {
                        picked = Some(i);
                    }
                }
            });
        });
        match picked {
            Some(0) => self.open_page(Page::Layers),
            Some(1) => self.open_page(Page::Views),
            Some(2) => self.enter_tool(app, Tool::Measure),
            Some(3) => self.enter_tool(app, Tool::Markup),
            Some(_) => self.open_page(Page::More),
            None => {}
        }
        if picked.is_some() {
            ctx.request_repaint();
        }
        rect.min.y
    }

    /// Fit at the right, with its lower right corner at `corner`, and undo and redo at the left.
    fn corner_buttons(&mut self, app: &mut CadApp, ctx: &egui::Context, corner: egui::Pos2, left: f32, over: &mut Vec<Rect>) {
        let fit = Rect::from_min_max(corner - egui::Vec2::splat(TARGET), corner);
        over.push(fit);
        if widgets::overlay(ctx, "touch_fit", fit, |ui| widgets::round_button(ui, Glyph::Fit, "Fit").clicked()) {
            self.fit = true;
            ctx.request_repaint();
        }
        let (undo, redo) = app.session.try_state().map(|s| (!s.undo.is_empty(), !s.redo.is_empty())).unwrap_or_default();
        if !undo && !redo {
            return;
        }
        let pair = Rect::from_min_size(pos2(left, corner.y - TARGET), vec2(2.0 * TARGET + 4.0, TARGET));
        over.push(pair);
        let command = widgets::overlay(ctx, "touch_undo", pair, |ui| {
            widgets::surface(ui.painter(), pair, TARGET / 2.0);
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                let mut command = None;
                for (enabled, glyph, label, id) in [(undo, Glyph::Undo, "Undo", "u"), (redo, Glyph::Redo, "Redo", "redo")] {
                    if ui.add_enabled_ui(enabled, |ui| widgets::icon_button(ui, glyph, label).clicked()).inner {
                        command = Some(id);
                    }
                }
                command
            })
            .inner
        });
        if let Some(id) = command {
            run(app, id, serde_json::json!({}));
            self.counts = None;
            self.drafting.message = None;
            if self.tool == Some(Tool::Media) {
                self.media.changed(app);
            }
            ctx.request_repaint();
        }
    }

    /// The open bottom sheet.
    fn pages(&mut self, app: &mut CadApp, ctx: &egui::Context, over: &mut Vec<Rect>) {
        let Some(page) = self.page else { return };
        let background = app.options.model_background;
        let mut next = None;
        let keep = match page {
            Page::Layers => {
                let shown = self.layers.show(app, ctx);
                over.push(shown.rect);
                shown.open
            }
            Page::Views => {
                let (open, fit) = sheets::views(app, ctx, &mut self.bookmarks);
                self.fit |= fit;
                open
            }
            Page::Save => self.save.show(app, ctx, self.drawings.dir.as_deref(), &mut self.actions),
            Page::More => sheets::more(app, ctx, &mut self.counts, &mut next),
        };
        if let Some(tool) = next {
            self.enter_tool(app, tool);
            ctx.request_repaint();
        } else if !keep {
            self.page = None;
            ctx.request_repaint();
        }
        if app.options.model_background != background {
            self.actions.push(Action::SavePreferences);
        }
    }

    fn close_alert(&mut self, app: &mut CadApp, ctx: &egui::Context) {
        let writable = save::writable(app, self.drawings.dir.as_deref());
        let mut choice = None;
        let open = sheet::alert(ctx, "touch_close", "Keep your changes?", t("This drawing has changes that are not saved."), |ui| {
            let main = if writable { "Save and close" } else { "Save a copy" };
            if widgets::button(ui, None, main, Tone::Main).clicked() {
                choice = Some(0);
            }
            if widgets::button(ui, None, "Discard changes", Tone::Danger).clicked() {
                choice = Some(1);
            }
            if widgets::button(ui, None, "Keep editing", Tone::Quiet).clicked() {
                choice = Some(2);
            }
            choice.is_some()
        });
        match choice {
            Some(0) => {
                self.save.open(app);
                if !writable {
                    self.save.copy_page();
                    self.open_page(Page::Save);
                } else if self.save.save(app) {
                    close_current(app);
                } else {
                    // The sheet says why, and offers a copy.
                    self.open_page(Page::Save);
                }
            }
            Some(1) => close_current(app),
            _ => {}
        }
        if !open {
            self.confirm_close = false;
            ctx.request_repaint();
        }
    }

    /// Fit the drawing between the bars when it was opened, when asked, on a double tap, and when
    /// the screen turned and the view is still the fitted one.
    fn fit_when_due(&mut self, app: &mut CadApp, ctx: &egui::Context, layout: &Layout, inner: Rect) {
        let Some(canvas) = app.canvas.rect else { return };
        let double_tap = matches!(self.tool, None | Some(Tool::Find))
            && ctx.input(|i| {
                i.pointer.button_double_clicked(egui::PointerButton::Middle) && i.pointer.latest_pos().is_some_and(|p| canvas.contains(p))
            });
        let view = app.session.try_state().map(|s| s.view());
        let turned = self.fitted.zip(view).is_some_and(|(f, v)| f.screen != layout.screen() && f.center == v.center && f.height == v.height)
            && self.page.is_none();
        if std::mem::take(&mut self.fit) || double_tap || turned {
            fit_between(app, canvas, inner);
            self.fitted = app.session.try_state().map(|s| s.view()).map(|v| Fitted { screen: layout.screen(), center: v.center, height: v.height });
            ctx.request_repaint();
        }
    }

    fn open_page(&mut self, page: Page) {
        self.counts = None;
        self.page = Some(page);
    }

    /// Start `tool`; another tool and any sheet close.
    fn enter_tool(&mut self, app: &mut CadApp, tool: Tool) {
        self.leave_tool(app);
        self.page = None;
        self.tool = Some(tool);
        match tool {
            Tool::Edit | Tool::Markup => self.drafting.start(tool == Tool::Edit),
            Tool::Media => {
                self.media = media::Media::default();
                self.media.refresh(app);
            }
            Tool::Find => self.search.open(),
            Tool::Measure => {}
        }
    }

    fn leave_tool(&mut self, app: &mut CadApp) {
        if self.tool == Some(Tool::Find) {
            self.search.close(app);
        }
        self.measure.clear();
        self.tool = None;
    }
}

/// Zoom to the drawing's extents as seen in `inner`, a part of `canvas`: the bars over the canvas
/// hide none of it.
fn fit_between(app: &mut CadApp, canvas: Rect, inner: Rect) {
    app.session.viewport_px = (f64::from(inner.width()), f64::from(inner.height()));
    run(app, "zoom", serde_json::json!({"mode": "extents"}));
    app.session.viewport_px = (f64::from(canvas.width()), f64::from(canvas.height()));
    let Some(view) = app.session.try_state().map(|s| s.view()) else { return };
    let xf = Xf { rect: inner, center: view.center, scale: f64::from(inner.height()) / view.height, twist: view.twist };
    let center = xf.to_world(canvas.center());
    let height = view.height * f64::from(canvas.height()) / f64::from(inner.height());
    run(app, "view.set", serde_json::json!({"center": [center.x, center.y], "height": height}));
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

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_engine::Session;
    use cadcraft_ui_egui::Services;

    #[test]
    fn a_fitted_drawing_lies_between_the_bars_not_under_them() {
        let mut app = CadApp::new(Session::new(), Services::default());
        app.run("line", serde_json::json!({"points": [[0, 0], [100, 300]]})).unwrap();
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 870.0));
        let inner = Rect::from_min_max(pos2(0.0, 120.0), pos2(400.0, 760.0));
        fit_between(&mut app, canvas, inner);
        let view = app.session.state().unwrap().view();
        let xf = Xf { rect: canvas, center: view.center, scale: 870.0 / view.height, twist: 0.0 };
        for corner in [Vec2::new(0.0, 0.0), Vec2::new(100.0, 300.0)] {
            assert!(inner.expand(1.0).contains(xf.to_screen(corner)), "{corner:?} is at {:?}", xf.to_screen(corner));
        }
    }
}
