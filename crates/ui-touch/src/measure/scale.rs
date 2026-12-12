//! Calibration changes readings from this drawing, leaving its geometry intact.
use super::{Reading, t, widgets};

#[derive(Default)]
pub(super) struct Scale {
    pub(super) factor: Option<f64>,
    pub(super) precision: Option<usize>,
    known: String,
    message: String,
}

impl Scale {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, reading: Option<&Reading>, default: usize) {
        ui.collapsing(t("Scale and precision"), |ui| {
            let mut digits = self.precision.unwrap_or(default);
            if ui.add(egui::Slider::new(&mut digits, 0..=8).text(t("Decimal places"))).changed() {
                self.precision = Some(digits);
            }
            ui.label(t("Scale factor: {factor}").replace("{factor}", &self.factor.unwrap_or(1.0).to_string()));
            let label = ui.label(t("Known length"));
            ui.text_edit_singleline(&mut self.known).labelled_by(label.id);
            if widgets::chip(ui, "Calibrate").clicked() {
                let raw = match reading {
                    Some(Reading::Distance { distance, .. }) | Some(Reading::Length(distance)) => Some(*distance),
                    _ => None,
                };
                self.message = match raw.zip(self.known.trim().replace(',', ".").parse::<f64>().ok()).and_then(|(measured, known)| {
                    let factor = known / measured;
                    (measured > 0.0 && known > 0.0 && factor.is_finite() && factor > 0.0).then_some(factor)
                }) {
                    Some(scale) => {
                        self.factor = Some(scale);
                        t("Calibration applied.").into()
                    }
                    None => t("Measure a nonzero length and enter its known length.").into(),
                };
            }
            if self.factor.is_some() && widgets::chip(ui, "Reset scale").clicked() {
                self.factor = None;
                self.message.clear();
            }
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        });
    }
}
