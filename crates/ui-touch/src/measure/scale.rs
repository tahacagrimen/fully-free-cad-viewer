//! Calibration changes readings from this drawing, leaving its geometry intact.
use cadcraft_ui_egui::i18n::t;

use super::{Format, Reading};
use crate::glyphs::Glyph;
use crate::sheet::Sheet;
use crate::theme::Palette;
use crate::widgets::{self, Row, Tone};

#[derive(Default)]
pub(super) struct Scale {
    pub(super) factor: Option<f64>,
    pub(super) precision: Option<usize>,
    known: String,
    status: Option<Result<String, String>>,
}

impl Scale {
    /// The scale sheet. Returns whether it stays open.
    pub(super) fn show(&mut self, ctx: &egui::Context, reading: Option<&Reading>, format: &Format) -> bool {
        let sheet = Sheet::new("touch_scale", t("Scale and precision")).fits();
        sheet.show(ctx, |_| {}, |ui| self.content(ui, reading, format)).open
    }

    fn content(&mut self, ui: &mut egui::Ui, reading: Option<&Reading>, format: &Format) {
        let measured = match reading {
            Some(Reading::Distance { distance, .. }) | Some(Reading::Length(distance)) => Some(*distance).filter(|d| *d > 0.0),
            _ => None,
        };
        widgets::group(ui, |ui| {
            Row::new("Scale factor").value(self.factor.unwrap_or(1.0).to_string()).show(ui);
            let (less, more) = widgets::stepper(ui, "Decimal places", format.precision, 8);
            if less {
                self.precision = Some(format.precision.saturating_sub(1));
            }
            if more {
                self.precision = Some((format.precision + 1).min(8));
            }
        });
        widgets::heading(ui, "Calibrate");
        match measured {
            Some(distance) => widgets::note(ui, &t("Measured: {length}. Enter how long it really is.").replace("{length}", &format.length(distance))),
            None => widgets::note(ui, t("Measure a distance you know first, then enter its length here.")),
        }
        ui.add_enabled_ui(measured.is_some(), |ui| {
            let field = widgets::field(ui, &mut self.known, "Known length", "Known length");
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if widgets::button(ui, Some(Glyph::Check), "Calibrate", Tone::Main).clicked() || enter {
                self.calibrate(measured);
            }
        });
        if self.factor.is_some() && widgets::button(ui, None, "Reset scale", Tone::Quiet).clicked() {
            self.factor = None;
            self.status = None;
        }
        match &self.status {
            Some(Ok(message)) => widgets::announce(ui, message, Palette::get().text_dim),
            Some(Err(message)) => widgets::announce(ui, message, Palette::get().danger),
            None => {}
        }
    }

    fn calibrate(&mut self, measured: Option<f64>) {
        let known = self.known.trim().replace(',', ".").parse::<f64>().ok();
        let factor = measured.zip(known).map(|(measured, known)| known / measured).filter(|f| f.is_finite() && *f > 0.0);
        self.status = Some(match factor {
            Some(factor) => {
                self.factor = Some(factor);
                Ok(t("Calibration applied.").into())
            }
            None => Err(t("Measure a nonzero length and enter its known length.").into()),
        });
    }
}
