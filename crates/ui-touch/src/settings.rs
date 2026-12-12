//! Preferences of the touch app: language, appearance and the drawing background.
//!
//! It follows the first system language unless the user chooses one.
use cadcraft_ui_egui::{
    CadApp,
    i18n::{Preference, locale_language, t},
    theme::ThemePref,
};

use crate::glyphs::Glyph;
use crate::run;
use crate::sheet::Sheet;
use crate::widgets::{self, End, Row};

const PRIVACY_POLICY: &str = "https://github.com/tahacagrimen/fully-free-cad-viewer/blob/main/apps/cadview-ios/PRIVACY.md";
const SUPPORT: &str = "https://github.com/tahacagrimen/fully-free-cad-viewer/blob/main/apps/cadview-ios/SUPPORT.md";

const CHOICES: [Preference; 7] =
    [Preference::Auto, Preference::English, Preference::Turkish, Preference::German, Preference::Italian, Preference::Spanish, Preference::French];

pub(super) fn prepare(app: &mut CadApp) {
    // The desktop resolver tries every preferred locale. Mobile should use English
    // when the primary language is unavailable, even with a supported second choice.
    let code = app.system_languages.first().and_then(|tag| locale_language(tag));
    let supported = CHOICES.iter().skip(1).find(|p| Some(p.code()) == code);
    app.system_languages = vec![supported.unwrap_or(&Preference::English).code().into()];
    if !CHOICES.contains(&app.ui.interface_language) {
        app.ui.interface_language = Preference::Auto;
    }
}

fn label(choice: Preference) -> &'static str {
    if choice == Preference::Auto { t("System language") } else { choice.name() }
}

/// What the settings sheet reports.
pub(super) struct Shown {
    pub(super) open: bool,
    pub(super) changed: bool,
    /// The user wants to choose a font file.
    pub(super) add_font: bool,
    /// A web page the user wants to read.
    pub(super) link: Option<&'static str>,
}

/// Whether the drawing area is white.
pub(crate) fn white(app: &CadApp) -> bool {
    app.options.model_background == Some(egui::Color32::WHITE)
}

pub(crate) fn set_white(app: &mut CadApp, white: bool) {
    // Null puts back the theme's own drawing-area colour.
    let colour = if white { serde_json::json!("#ffffff") } else { serde_json::Value::Null };
    run(app, "options", serde_json::json!({"modelBackground": colour}));
}

pub(super) fn show(app: &mut CadApp, ctx: &egui::Context) -> Shown {
    const THEMES: [ThemePref; 3] = ThemePref::ALL;
    let (mut theme, mut language, mut background, mut add_font, mut link) = (None, None, None, false, None);
    let (now, white) = (app.ui.interface_language, white(app));
    let sheet = Sheet::new("touch_settings", t("Settings")).show(
        ctx,
        |_| {},
        |ui| {
            widgets::heading(ui, "Appearance");
            let current = THEMES.iter().position(|p| *p == app.ui.theme).unwrap_or(0);
            theme = widgets::segmented(ui, "theme", &["Automatic", "Light", "Dark"], current).and_then(|i| THEMES.get(i));
            widgets::heading(ui, "Drawing background");
            background = widgets::segmented(ui, "background", &["Dark", "White"], usize::from(white));
            widgets::heading(ui, "Interface language");
            widgets::group(ui, |ui| {
                for choice in CHOICES {
                    if Row::named(label(choice)).end(End::Check(choice == now)).show(ui).clicked() && choice != now {
                        language = Some(choice);
                    }
                }
            });
            widgets::heading(ui, "Fonts");
            widgets::group(ui, |ui| {
                add_font = Row::new("Add an SHX font…").glyph(Glyph::Text).end(End::Forward).show(ui).clicked();
            });
            widgets::note(ui, t("Drawings that use this font will show their text with it."));
            widgets::heading(ui, "About");
            widgets::group(ui, |ui| {
                for (name, url) in [("Privacy Policy", PRIVACY_POLICY), ("Support", SUPPORT)] {
                    if Row::new(name).end(End::Forward).show(ui).clicked() {
                        link = Some(url);
                    }
                }
            });
            widgets::note(ui, t("CAD Free View is free, has no ads or accounts, and keeps your drawings on this device."));
        },
    );
    let changed = theme.is_some() || language.is_some() || background.is_some();
    if let Some(theme) = theme {
        run(app, "ui.theme", serde_json::json!({"theme": theme.as_str()}));
    }
    if let Some(i) = background {
        set_white(app, i == 1);
    }
    if let Some(language) = language {
        run(app, "ui.language", serde_json::json!({"lang": language.code()}));
    }
    if changed {
        ctx.request_repaint();
    }
    Shown { open: sheet.open, changed, add_font, link }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_engine::Session;
    use cadcraft_ui_egui::Services;

    #[test]
    fn the_first_device_language_decides_and_a_saved_override_wins() {
        let mut app = CadApp::new(Session::empty(), Services::default());
        for (locale, expected) in [
            ("tr-TR", "tr"),
            ("en-AU", "en"),
            ("de_CH", "de"),
            ("it-CH", "it"),
            ("es-419", "es"),
            ("fr-CA", "fr"),
            ("ja-JP", "en"),
            ("pl-PL", "en"),
            ("", "en"),
        ] {
            app.system_languages = vec![locale.into(), "it-IT".into()];
            prepare(&mut app);
            assert_eq!(app.language(), expected, "{locale}");
        }
        app.run("ui.language", serde_json::json!({"lang":"fr"})).unwrap();
        let mut reopened = CadApp::new(Session::empty(), Services::default());
        reopened.system_languages = vec!["de-AT".into()];
        reopened.load_profile(&app.profile_json());
        reopened.load_prefs(&app.prefs_json());
        prepare(&mut reopened);
        assert_eq!(reopened.language(), "fr");
        reopened.run("ui.language", serde_json::json!({"lang":"auto"})).unwrap();
        assert_eq!(reopened.language(), "de");
    }
}
