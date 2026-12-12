//! CAD Free View: a free CAD viewer for iOS, running the CADCraft `CadApp` through eframe (winit + wgpu
//! on Metal) with the touch front end of `cadcraft-ui-touch` around it.
//!
//! Drawings live in the app's Documents folder (shown by the Files app); the home screen lists
//! them, imports more through the system file picker and picks up drawings other apps share.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod models;
mod platform;

use std::path::PathBuf;

use cadcraft_engine::Session;
use cadcraft_ui_egui::{CadApp, Services};
use cadcraft_ui_touch::{Action, Drawings, TouchUi};

/// File format hooks for the engine, as the desktop app installs them.
fn install_io() {
    use cadcraft_engine::cmd::{exchange, file};
    file::set_io(file::IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
    file::set_controlled_read(|b, name, control| cadcraft_io::read_controlled(b, name, control).map_err(|e| e.to_string()));
    file::set_noted_io(file::NotedIo {
        write: |d, name| cadcraft_io::write_framed_noted(d, name, None).map_err(|e| e.to_string()),
        plot: |d, space, opts| cadcraft_io::plotter::plot_noted(d, space, opts).map_err(|e| e.to_string()),
    });
    file::set_image_decoder(|b| cadcraft_io::raster::decode(b).map_err(|e| e.to_string()));
    file::set_write_as(|d, name, o| {
        cadcraft_io::write_with(d, name, &cadcraft_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
    });
    exchange::set_pdf_import(|bytes, options| cadcraft_io::pdf_read::read_json(bytes, options).map_err(|e| e.to_string()));
    file::set_entity_codec(file::EntityCodec { groups: cadcraft_io::entity_groups, entity: cadcraft_io::entity_from_groups });
    file::set_entity_sub_record(cadcraft_io::entity_sub_record);
    file::set_object_records(cadcraft_io::object_records);
    file::set_proxies_lost(cadcraft_io::proxies_lost);
    file::set_dwg_compat_lost(cadcraft_io::dwg_compat_lost);
    file::set_dwg_notes(cadcraft_io::dwg_notes);
    // iOS forbids child processes, so the DWG conversion runs in this process. A DWG that makes
    // the third-party reader abort ends the app instead of only a worker (tracked risk).
    cadcraft_io::dwg_worker::allow_in_process();
}

struct Shell {
    cad: CadApp,
    touch: TouchUi,
    documents: Option<PathBuf>,
    model: Option<models::Viewer>,
}

impl Shell {
    fn open_file(&mut self, path: &std::path::Path, ctx: &egui::Context) {
        if cadcraft_ui_touch::is_model(path) {
            self.model = Some(models::Viewer::open(path, ctx));
            let path = path.to_string_lossy().into_owned();
            let recent = &mut self.cad.ui.recent_files;
            recent.retain(|name| *name != path);
            recent.insert(0, path);
            recent.truncate(cadcraft_ui_egui::RECENT_FILES);
        } else {
            self.model = None;
            self.cad.open_path(path);
        }
    }
    /// Import picks and files shared by other apps, then open the last drawing.
    fn take_arrivals(&mut self, ctx: &egui::Context) {
        let mut arrived: Vec<PathBuf> = Vec::new();
        if let Some(docs) = &self.documents {
            arrived.extend(platform::take_inbox(docs));
        }
        let picked_files = platform::take_picked();
        if !picked_files.is_empty() || !arrived.is_empty() {
            self.touch.drawings.error = None;
            self.touch.drawings.notice = None;
        }
        for shared in platform::take_shared() {
            match shared {
                Ok(path) => arrived.push(path),
                Err(e) => self.touch.drawings.error = Some(e),
            }
        }
        for picked in picked_files {
            if let Some(ext) =
                picked.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).filter(|e| matches!(e.as_str(), "jpg" | "jpeg" | "png"))
            {
                let format = if ext == "jpeg" { "jpg".into() } else { ext };
                let result = platform::read_media(&picked).map(|bytes| (format, bytes));
                self.touch.media_result(result);
                continue;
            }
            if platform::fonts::is_font(&picked) {
                match platform::fonts::install(&picked) {
                    Ok(name) => {
                        self.touch.drawings.notice = Some(cadcraft_ui_egui::i18n::t("Installed font: {name}").replace("{name}", &name));
                    }
                    Err(e) => self.touch.drawings.error = Some(e),
                }
                continue;
            }
            match &self.documents {
                Some(docs) => match platform::import(&picked, docs, true) {
                    Ok(path) => arrived.push(path),
                    Err(e) => self.touch.drawings.error = Some(e),
                },
                None => arrived.push(picked),
            }
        }
        if let Some(last) = arrived.last() {
            self.touch.drawings.refresh();
            self.open_file(last, ctx);
        }
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        use cadcraft_ui_egui::theme::{active, luminance};
        let dark = active() == egui::Theme::Dark;
        let top = if self.model.is_some() { dark } else { luminance(self.touch.top_color(&self.cad)) < 0.5 };
        if platform::fit_window(top, dark) {
            ctx.request_repaint();
        }
        cadcraft_ui_egui::i18n::with_language(self.cad.language(), || {
            self.take_arrivals(ctx);
            let active = self.touch.capturing_voice();
            // Stop as soon as the app loses focus. Keep the note for placement
            // after the user returns to the drawing.
            if active && (self.model.is_some() || !ctx.input(|i| i.focused)) {
                self.touch.media_result(platform::finish_recording().map(|bytes| ("m4a".into(), bytes)));
            } else if let Some(note) = platform::poll_recording(active) {
                self.touch.media_result(note.map(|bytes| ("m4a".into(), bytes)));
            }
        });
        self.cad.guarded_logic(ctx);
        self.cad.close_path(ctx);
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // The window covers the whole screen: say what the system and the keyboard cover of it.
        let mut insets = platform::safe_area();
        let zoom = ctx.zoom_factor();
        for side in [&mut insets.left, &mut insets.right, &mut insets.top, &mut insets.bottom] {
            *side /= zoom;
        }
        raw.safe_area_insets = Some(egui::SafeAreaInsets(insets));
        raw.system_theme = platform::system_theme().or(raw.system_theme);
        if self.model.is_some() {
            return;
        }
        self.touch.raw_input_hook(raw);
        self.cad.raw_input_hook(ctx, raw);
        self.cad.before_input(ctx);
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        cadcraft_ui_egui::framework::before_ui(ui.ctx(), &*frame);
        if let Some(viewer) = &mut self.model {
            let open = cadcraft_ui_egui::i18n::with_language(self.cad.language(), || viewer.show(ui));
            if !open {
                self.model = None;
                ui.ctx().request_repaint();
            }
            return;
        }
        let actions = self.touch.show(&mut self.cad, ui);
        cadcraft_ui_egui::i18n::with_language(self.cad.language(), || {
            for action in actions {
                match action {
                    Action::OpenModel(path) => self.open_file(&path, ui.ctx()),
                    Action::OpenLink(url) => platform::open_link(url),
                    Action::PickPhoto => platform::pick_photo(ui.ctx()),
                    Action::RecordVoice => match platform::start_recording(ui.ctx()) {
                        Ok(()) => self.touch.recording_started(),
                        Err(e) => self.touch.media_result(Err(e)),
                    },
                    Action::FinishRecording => self.touch.media_result(platform::finish_recording().map(|b| ("m4a".into(), b))),
                    Action::PreviewMedia { format, data } => {
                        if let Err(e) = platform::preview_media(&format, &data) {
                            self.touch.media_result(Err(e));
                        }
                    }
                    Action::Share(path) => {
                        if let Err(e) = platform::present_file(&path, false) {
                            self.touch.presentation_error(e);
                        }
                    }
                    Action::Print(path) => {
                        if let Err(e) = platform::present_file(&path, true) {
                            self.touch.presentation_error(e);
                        }
                    }
                    Action::Tick => platform::tick(),
                    Action::PickFiles => platform::pick_files(ui.ctx()),
                    Action::SavePreferences => {
                        if let Some(storage) = frame.storage_mut() {
                            eframe::App::save(self, storage);
                            storage.flush();
                        }
                    }
                }
            }
        });
    }
    /// Preferences (drawing-area colours, interface settings) survive restarts. iOS may end the
    /// app at any time once it is in the background, so they are written often, not only on exit.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(cadcraft_ui_egui::options::PROFILE_KEY, self.cad.profile_json());
        storage.set_string(cadcraft_ui_egui::PREFS_KEY, self.cad.prefs_json());
    }
    fn auto_save_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(5)
    }
    fn persist_egui_memory(&self) -> bool {
        false
    }
}

/// Minimal stderr logger (the Xcode and simulator consoles show stderr).
struct StderrLog;

impl log::Log for StderrLog {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record<'_>) {
        if self.enabled(r.metadata()) {
            eprintln!("[{}] {}: {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

static LOGGER: StderrLog = StderrLog;

fn main() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    if let Err(e) = run() {
        log::error!("the app could not start: {e}");
    }
}

fn run() -> eframe::Result {
    install_io();
    platform::adopt_scenes();
    // eframe has no default storage folder on iOS; the window always fills the screen.
    let mut options = eframe::NativeOptions { persistence_path: platform::settings_file(), persist_window: false, ..Default::default() };
    // wgpu's default limits ask for more than some Apple GPUs report (the iOS simulator's Metal
    // device has 15 inter-stage shader variables, the default wants 16), and the device is then
    // refused. Ask for exactly what the adapter supports.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut options.wgpu_options.wgpu_setup {
        create.device_descriptor = std::sync::Arc::new(|adapter| eframe::egui_wgpu::wgpu::DeviceDescriptor {
            label: Some("cadview device"),
            required_limits: adapter.limits(),
            ..Default::default()
        });
    }
    eframe::run_native(
        "CAD Free View",
        options,
        Box::new(|cc| {
            cadcraft_ui_egui::framework::install_headless(&cc.egui_ctx);
            let mut cad = CadApp::new(Session::empty(), Services::default());
            #[cfg(target_os = "ios")]
            {
                cad.system_languages = objc2_foundation::NSLocale::preferredLanguages().iter().map(|s| s.to_string()).collect();
            }
            if let Some(rs) = &cc.wgpu_render_state {
                cad.set_wgpu(rs, None);
            }
            // Until the user chooses, the app looks as the system does.
            cad.ui.theme = cadcraft_ui_egui::theme::ThemePref::System;
            if let Some(storage) = cc.storage {
                if let Some(profile) = storage.get_string(cadcraft_ui_egui::options::PROFILE_KEY) {
                    cad.load_profile(&profile);
                }
                if let Some(prefs) = storage.get_string(cadcraft_ui_egui::PREFS_KEY) {
                    cad.load_prefs(&prefs);
                }
            }
            // After the saved preferences, which may name panels the touch screens hide.
            TouchUi::prepare(&mut cad);
            platform::cover_the_screen(cc);
            platform::receive_urls(&cc.egui_ctx);
            platform::fonts::restore();
            let documents = platform::documents_dir();
            let touch = TouchUi::new(Drawings::new(documents.clone(), platform::bundled_sample()).with_previews(platform::previews_dir()));
            Ok(Box::new(Shell { cad, touch, documents, model: None }))
        }),
    )
}
