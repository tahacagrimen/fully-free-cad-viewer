//! The read-only model viewport uses the same floating controls as the drawing viewer.
use cadcraft_ui_egui::i18n::t;
use egui::{Rect, pos2, vec2};

use crate::glyphs::Glyph;
use crate::theme::{self, Palette, Weight};
use crate::{GAP, Layout, TARGET, files, widgets};

pub enum ModelAction {
    Back,
    Fit,
    Zoom(f64),
}

/// Back, the file's name and, with `view`, the view buttons over the model. Call after drawing it.
pub fn model_controls(ctx: &egui::Context, title: &str, view: bool) -> Option<ModelAction> {
    theme::style(ctx);
    let p = Palette::get();
    let layout = Layout::of(ctx);
    let (left, right) = (layout.safe.min.x + GAP, layout.safe.max.x - GAP);
    let mut action = None;
    let back = Rect::from_min_size(pos2(left, layout.top), egui::Vec2::splat(TARGET));
    let tapped = widgets::overlay(ctx, "model_back", back, |ui| widgets::round_button(ui, Glyph::Back, "Back to drawings").clicked());
    if tapped || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        action = Some(ModelAction::Back);
    }
    let painter = ctx.layer_painter(egui::LayerId::background());
    let name = theme::line(&painter, &files::stem(title), 15.5, Weight::Semibold, p.text, right - left - 2.0 * (TARGET + GAP) - 36.0);
    let pill = Rect::from_center_size(pos2(layout.safe.center().x, back.center().y), vec2(name.size().x + 36.0, TARGET));
    widgets::overlay(ctx, "model_title", pill, |ui| {
        widgets::surface(ui.painter(), pill, TARGET / 2.0);
        ui.painter().galley(pill.center() - name.size() / 2.0, name, p.text);
    });
    if !view {
        return action;
    }
    let tools = Rect::from_min_max(pos2(right - TARGET - 4.0, layout.bottom - 3.0 * TARGET - 4.0), pos2(right, layout.bottom));
    widgets::overlay(ctx, "model_tools", tools, |ui| {
        widgets::surface(ui.painter(), tools, TARGET / 2.0 + 2.0);
        ui.add_space(2.0);
        for (glyph, label, command) in [
            (Glyph::ZoomIn, "Zoom in", ModelAction::Zoom(1.25)),
            (Glyph::ZoomOut, "Zoom out", ModelAction::Zoom(0.8)),
            (Glyph::Fit, "Fit", ModelAction::Fit),
        ] {
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                if widgets::icon_button(ui, glyph, label).clicked() {
                    action = Some(command);
                }
            });
        }
    });
    action
}

/// A card in the middle of the screen.
fn card(ctx: &egui::Context, add: impl FnOnce(&mut egui::Ui)) {
    let p = Palette::get();
    let width = (ctx.content_rect().width() - 64.0).clamp(1.0, 320.0);
    let area = egui::Area::new(egui::Id::unique("model_card")).order(egui::Order::Middle).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO);
    area.show(ctx, |ui| {
        egui::Frame::NONE.fill(p.sheet).corner_radius(26).inner_margin(22).show(ui, |ui| {
            ui.set_width(width - 44.0);
            ui.vertical_centered(add);
        });
    });
}

/// The model is being read.
pub fn model_loading(ctx: &egui::Context) {
    card(ctx, |ui| {
        ui.add(egui::Spinner::new().size(30.0).color(Palette::get().tint));
        ui.add_space(6.0);
        widgets::announce(ui, t("Opening model…"), Palette::get().text);
    });
}

/// The model could not be read.
pub fn model_failed(ctx: &egui::Context, error: &str) {
    let p = Palette::get();
    card(ctx, |ui| {
        let title = theme::text(t("The 3D model could not be opened."), 17.0, Weight::Bold, p.text);
        let label = ui.add(egui::Label::new(title).wrap().halign(egui::Align::Center));
        ctx.accesskit_node_builder(label.id, |node| node.set_live(egui::accesskit::Live::Polite));
        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            ui.add(egui::Label::new(theme::text(t(error), 14.0, Weight::Regular, p.text_dim)).wrap().halign(egui::Align::Center));
        });
    });
}

/// What the viewer leaves out of this model, under the title.
pub fn model_note(ctx: &egui::Context, notes: &[String]) {
    if notes.is_empty() {
        return;
    }
    let layout = Layout::of(ctx);
    let width = (layout.safe.width() - 2.0 * GAP).min(420.0);
    let area = egui::Area::new(egui::Id::unique("model_notes"))
        .order(egui::Order::Middle)
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(pos2(layout.safe.center().x, layout.top + TARGET + GAP))
        .fade_in(false);
    area.show(ctx, |ui| {
        let backdrop = ui.painter().add(egui::Shape::Noop);
        let frame = egui::Frame::NONE.inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.set_max_width(width - 28.0);
            for note in notes {
                widgets::announce(ui, t(note), Palette::get().text_dim);
            }
        });
        widgets::surface_into(ui.painter(), backdrop, frame.response.rect, 16.0);
    });
}
