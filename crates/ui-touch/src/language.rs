//! The touch app follows the first system language unless the user chooses a language.
use cadcraft_ui_egui::{
    CadApp,
    i18n::{Preference, locale_language, t},
};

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

pub(super) fn picker(app: &mut CadApp, ui: &mut egui::Ui) -> Result<bool, String> {
    let mut next = app.ui.interface_language;
    egui::ComboBox::from_label(t("Interface language")).selected_text(label(next)).show_ui(ui, |ui| {
        for choice in CHOICES {
            ui.selectable_value(&mut next, choice, label(choice));
        }
    });
    if next == app.ui.interface_language {
        return Ok(false);
    }
    app.run("ui.language", serde_json::json!({"lang":next.code()}))?;
    ui.ctx().request_repaint();
    Ok(true)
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
