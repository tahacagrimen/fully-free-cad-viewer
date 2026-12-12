//! Finger-sized controls shared by the screens: toolbar tools (icon over label), bar icon buttons,
//! list rows and the sheet frame. Colours come from the theme tokens.

use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::icons::{self, Icon};
use cadcraft_ui_egui::theme::Tokens;
use egui::{Align2, FontId, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::TARGET;

/// A toolbar tool: an icon over a short label, highlighted while `selected`. `label` is the English
/// key; it is translated here.
pub(crate) fn tool(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool, width: f32) -> egui::Response {
    let tokens = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(width, crate::TOOLBAR), Sense::click());
    let painter = ui.painter_at(rect);
    let pill = Rect::from_center_size(pos2(rect.center().x, rect.min.y + 20.0), vec2(48.0, 30.0));
    if selected {
        painter.rect_filled(pill, 15.0, tokens.accent.gamma_multiply(0.35));
    } else if response.is_pointer_button_down_on() {
        painter.rect_filled(pill, 15.0, tokens.control_hover);
    }
    icons::paint(&painter, Rect::from_center_size(pill.center(), Vec2::splat(22.0)), icon, false);
    let ink = if selected { tokens.accent } else { tokens.text_dim };
    painter.text(pos2(rect.center().x, rect.min.y + 44.0), Align2::CENTER_CENTER, t(label), FontId::proportional(11.5), ink);
    icons::describe_control(ui, &response, label, Some(selected), false);
    response
}

/// An icon button for the top bar, 44 points square.
pub(crate) fn bar_icon(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    let tokens = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(TARGET), Sense::click());
    if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect.shrink(4.0), 10.0, tokens.control_hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(24.0)), icon, false);
    icons::describe_control(ui, &response, label, None, false);
    response
}

/// A wide filled button, the main action of a screen.
pub(crate) fn primary(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let tokens = Tokens::get();
    let text = egui::RichText::new(t(label)).size(17.0).strong().color(egui::Color32::WHITE);
    ui.add(egui::Button::new(text).fill(tokens.accent).corner_radius(12.0).min_size(vec2(ui.available_width(), 50.0)))
}

/// A small rounded text button (sheet headers).
pub(crate) fn chip(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let tokens = Tokens::get();
    ui.add(egui::Button::new(egui::RichText::new(t(label)).size(15.0)).fill(tokens.control).corner_radius(16.0).min_size(vec2(TARGET, 34.0)))
}

/// One option of a segmented switch: a pill, filled with the accent colour while `selected`.
pub(crate) fn segment(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let tokens = Tokens::get();
    let (fill, ink) = if selected { (tokens.accent, egui::Color32::WHITE) } else { (tokens.control, tokens.text) };
    let response = ui.add(egui::Button::new(egui::RichText::new(t(label)).size(14.0).color(ink)).fill(fill).corner_radius(15.0).min_size(vec2(TARGET, 34.0)));
    icons::describe_control(ui, &response, label, Some(selected), false);
    response
}

/// A full-width tappable row of `height`; the caller paints its content in the returned rect.
/// Shows the press, draws the divider under it and names it for assistive technology.
pub(crate) fn row(ui: &mut egui::Ui, height: f32, label: &str, selected: Option<bool>) -> (Rect, egui::Response) {
    let tokens = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 8.0, tokens.control_hover);
    }
    ui.painter().hline(rect.x_range(), rect.max.y, Stroke::new(1.0, tokens.border));
    icons::describe_control(ui, &response, label, selected, false);
    (rect, response)
}

/// A row with a label and an on/off switch. True when tapped (the caller flips the setting).
pub(crate) fn switch_row(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    let tokens = Tokens::get();
    let (rect, response) = row(ui, 52.0, label, Some(on));
    let painter = ui.painter_at(rect);
    painter.text(pos2(rect.min.x + 6.0, rect.center().y), Align2::LEFT_CENTER, t(label), FontId::proportional(16.0), tokens.text);
    let track = Rect::from_center_size(pos2(rect.max.x - 34.0, rect.center().y), vec2(50.0, 30.0));
    painter.rect_filled(track, 15.0, if on { tokens.toggle_on } else { tokens.control });
    let knob = if on { track.right_center() - vec2(15.0, 0.0) } else { track.left_center() + vec2(15.0, 0.0) };
    painter.circle_filled(knob, 12.0, egui::Color32::WHITE);
    response.clicked()
}

/// A check mark drawn with lines, so it doesn't depend on a font having the glyph.
pub(crate) fn check(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let pts = [center + vec2(-6.0, 0.0), center + vec2(-2.0, 4.5), center + vec2(7.0, -5.0)];
    painter.line(pts.to_vec(), Stroke::new(2.2, color));
}

/// A right-pointing chevron drawn with lines (list rows that open something).
pub(crate) fn chevron(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    let pts = [center + vec2(-3.0, -6.0), center + vec2(3.0, 0.0), center + vec2(-3.0, 6.0)];
    painter.line(pts.to_vec(), Stroke::new(1.8, color));
}

/// A bottom sheet over the lower part of `safe`, with a grab handle, a title, a Done chip and
/// room for `extra` header chips. `content` fills the rest. Returns false when Done was tapped.
pub(crate) fn sheet(
    ctx: &egui::Context,
    id: &'static str,
    safe: Rect,
    title: &str,
    extra: impl FnOnce(&mut egui::Ui),
    content: impl FnOnce(&mut egui::Ui),
) -> bool {
    let tokens = Tokens::get();
    let height = (safe.height() * 0.6).max(260.0).min(safe.height());
    let rect = Rect::from_min_max(pos2(safe.min.x, safe.max.y - height), safe.max);
    let mut keep = true;
    egui::Area::new(egui::Id::unique(id)).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
        let frame = egui::Frame::NONE
            .fill(tokens.panel)
            .stroke(Stroke::new(1.0, tokens.border))
            .corner_radius(egui::CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 })
            .inner_margin(egui::Margin { left: 16, right: 16, top: 8, bottom: 8 });
        frame.show(ui, |ui| {
            let inner = rect.size() - vec2(32.0, 16.0);
            ui.set_min_size(inner);
            ui.set_max_size(inner);
            let handle = Rect::from_center_size(pos2(ui.max_rect().center().x, ui.max_rect().min.y + 3.0), vec2(36.0, 5.0));
            ui.painter().rect_filled(handle, 2.5, tokens.text_faint);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t(title)).size(20.0).strong().color(tokens.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip(ui, "Done").clicked() {
                        keep = false;
                    }
                    extra(ui);
                });
            });
            ui.add_space(6.0);
            content(ui);
        });
    });
    keep
}
