//! The read-only model viewport uses the same controls as the drawing viewer.
use super::{BAR, TOOLBAR, widgets};
use cadcraft_ui_egui::{icons::Icon, theme::Tokens};

pub enum ModelAction {
    Back,
    Fit,
    Zoom(f64),
}

pub fn model_controls(ui: &mut egui::Ui, title: &str) -> Option<ModelAction> {
    let tokens = Tokens::get();
    let mut action = None;
    let bar = egui::Frame::NONE.fill(tokens.chrome);
    egui::Panel::top("model_title").exact_size(BAR).frame(bar).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            if widgets::bar_icon(ui, Icon::ChevronLeft, "Back to drawings").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                action = Some(ModelAction::Back);
            }
            ui.add(egui::Label::new(egui::RichText::new(title).strong().size(17.0).color(tokens.text)).truncate());
        });
    });
    egui::Panel::bottom("model_tools").exact_size(TOOLBAR).frame(bar).show(ui, |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let width = ui.available_width() / 3.0;
        ui.horizontal(|ui| {
            for (icon, label, command) in [
                (Icon::ZoomExtents, "Fit", ModelAction::Fit),
                (Icon::ZoomIn, "Zoom in", ModelAction::Zoom(1.25)),
                (Icon::ZoomOut, "Zoom out", ModelAction::Zoom(0.8)),
            ] {
                if widgets::tool(ui, icon, label, false, width).clicked() {
                    action = Some(command);
                }
            }
        });
    });
    action
}
