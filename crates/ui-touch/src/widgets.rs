//! Finger-sized controls shared by the screens: floating bars and buttons, grouped rows, switches,
//! segmented choices, fields and banners. Colours and type come from [`crate::theme`]; labels are
//! English keys, translated here.

use cadcraft_ui_egui::i18n::t;
use cadcraft_ui_egui::icons::describe_control;
use egui::{Align2, Color32, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};

use crate::TARGET;
use crate::glyphs::{self, Glyph};
use crate::theme::{self, Palette, Weight};

/// Corner radius of grouped rows, fields and full-width buttons.
const RADIUS: f32 = 16.0;

/// A surface floating over the drawing: a soft shadow, the fill and a hairline edge.
pub(crate) fn surface(painter: &egui::Painter, rect: Rect, radius: f32) {
    let at = painter.add(egui::Shape::Noop);
    surface_into(painter, at, rect, radius);
}

/// [`surface`] in the place kept by `at`, for content that is measured before its backdrop.
pub(crate) fn surface_into(painter: &egui::Painter, at: egui::layers::ShapeIdx, rect: Rect, radius: f32) {
    let p = Palette::get();
    let shadow = egui::Shadow { offset: [0, 3], blur: 16, spread: 0, color: p.shadow }.as_shape(rect, radius);
    let fill = egui::epaint::RectShape::new(rect, radius, p.float, Stroke::new(1.0, p.line), StrokeKind::Inside);
    painter.set(at, egui::Shape::Vec(vec![shadow.into(), fill.into()]));
}

/// An area of exactly `rect` over the drawing, under the sheets.
pub(crate) fn overlay<R>(ctx: &egui::Context, id: &'static str, rect: Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let area = egui::Area::new(egui::Id::unique(id)).order(egui::Order::Middle).fixed_pos(rect.min).constrain_to(ctx.viewport_rect()).fade_in(false);
    area.show(ctx, |ui| {
        ui.set_min_size(rect.size());
        ui.set_max_size(rect.size());
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        add(ui)
    })
    .inner
}

/// A card floating at the bottom of the screen (a tool's controls), as tall as its content, with
/// its bottom edge at `bottom`; on a phone held sideways it stands at the right, beside the
/// drawing. Returns where it was drawn.
pub(crate) fn bottom_card(ctx: &egui::Context, id: &'static str, bottom: f32, add: impl FnOnce(&mut egui::Ui)) -> Rect {
    let safe = ctx.content_rect();
    let (width, pivot, x) = if sideways(ctx) {
        (372.0, Align2::RIGHT_BOTTOM, safe.max.x - 12.0)
    } else {
        ((safe.width() - 24.0).clamp(1.0, 460.0), Align2::CENTER_BOTTOM, safe.center().x)
    };
    let area = egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Middle)
        .pivot(pivot)
        .fixed_pos(pos2(x, bottom))
        .constrain_to(ctx.viewport_rect())
        .fade_in(false);
    area.show(ctx, |ui| {
        let backdrop = ui.painter().add(egui::Shape::Noop);
        let frame = egui::Frame::NONE.inner_margin(egui::Margin { left: 14, right: 14, top: 8, bottom: 14 }).show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            add(ui);
        });
        surface_into(ui.painter(), backdrop, frame.response.rect, 26.0);
    })
    .response
    .rect
}

/// Whether the screen is a phone's held sideways: too low for a card under the drawing.
pub(crate) fn sideways(ctx: &egui::Context) -> bool {
    let full = ctx.viewport_rect();
    full.height() < 500.0 && full.width() > 660.0
}

/// A 44-point icon button without a surface of its own.
pub(crate) fn icon_button(ui: &mut egui::Ui, glyph: Glyph, label: &str) -> egui::Response {
    icon_toggle(ui, glyph, label, None)
}

/// [`icon_button`] that can also show that what it opens is on.
pub(crate) fn icon_toggle(ui: &mut egui::Ui, glyph: Glyph, label: &str, on: Option<bool>) -> egui::Response {
    let p = Palette::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(TARGET), Sense::click());
    let on_now = on == Some(true);
    if response.is_pointer_button_down_on() {
        ui.painter().circle_filled(rect.center(), 19.0, p.press);
    } else if on_now {
        ui.painter().circle_filled(rect.center(), 19.0, p.tint_soft);
    }
    let ink = if !ui.is_enabled() {
        p.faint
    } else if on_now {
        p.tint
    } else {
        p.text
    };
    glyphs::paint(ui.painter(), rect.center(), 23.0, glyph, ink);
    describe_control(ui, &response, label, on, false);
    response
}

/// A round floating icon button.
pub(crate) fn round_button(ui: &mut egui::Ui, glyph: Glyph, label: &str) -> egui::Response {
    let at = ui.cursor().min;
    surface(ui.painter(), Rect::from_min_size(at, Vec2::splat(TARGET)), TARGET / 2.0);
    icon_button(ui, glyph, label)
}

/// The small round button that closes a panel.
pub(crate) fn close_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let p = Palette::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(TARGET), Sense::click());
    ui.painter().circle_filled(rect.center(), 15.0, if response.is_pointer_button_down_on() { p.press } else { p.fill });
    glyphs::paint(ui.painter(), rect.center(), 17.0, Glyph::Close, p.text_dim);
    describe_control(ui, &response, label, None, false);
    response
}

/// One choice of a bar: an icon over a short label, on a tinted pill while `selected`.
pub(crate) fn tab(ui: &mut egui::Ui, glyph: Glyph, label: &str, selected: bool, size: Vec2) -> egui::Response {
    let p = Palette::get();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let pill = rect.shrink2(vec2(2.0, 3.0));
    if selected {
        ui.painter().rect_filled(pill, (pill.height() / 2.0).min(20.0), p.tint_soft);
    } else if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(pill, (pill.height() / 2.0).min(20.0), p.press);
    }
    let ink = if selected { p.tint } else { p.text };
    glyphs::paint(ui.painter(), pos2(rect.center().x, rect.center().y - 9.0), 24.0, glyph, ink);
    let ink = if selected { p.tint } else { p.text_dim };
    let name = theme::line(ui.painter(), t(label), 11.0, Weight::Medium, ink, size.x - 6.0);
    ui.painter().galley(pos2(rect.center().x - name.size().x / 2.0, rect.center().y + 8.0), name, ink);
    describe_control(ui, &response, label, Some(selected), false);
    response
}

/// A row of [`tab`]s: side by side when they fit, else scrolling sideways. Returns a tapped one.
pub(crate) fn tabs<T: Copy + PartialEq>(ui: &mut egui::Ui, id: &str, items: &[(T, Glyph, &str)], current: T) -> Option<T> {
    const HEIGHT: f32 = 54.0;
    const LEAST: f32 = 62.0;
    let room = ui.available_width();
    let even = room / items.len().max(1) as f32;
    // When they scroll, half of one shows at the edge: there is more that way.
    let width = if even >= LEAST { even } else { room / ((room / LEAST - 0.5).floor().max(1.0) + 0.5) };
    let mut picked = None;
    egui::ScrollArea::horizontal().id_salt(id).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for &(value, glyph, label) in items {
                if tab(ui, glyph, label, value == current, vec2(width, HEIGHT)).clicked() {
                    picked = Some(value);
                }
            }
        });
    });
    picked
}

/// Choose one of a few short options. Returns the option tapped, when it isn't the current one.
pub(crate) fn segmented(ui: &mut egui::Ui, id: &str, labels: &[&str], current: usize) -> Option<usize> {
    let p = Palette::get();
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), TARGET), Sense::hover());
    let track = track.shrink2(vec2(0.0, 2.0));
    ui.painter().rect_filled(track, 13.0, p.fill);
    let width = track.width() / labels.len().max(1) as f32;
    let slot = |x: f32| Rect::from_min_size(track.min + vec2(width * x, 0.0), vec2(width, track.height()));
    let x = ui.ctx().animate_value_with_time(ui.scope_id().with(id), current as f32, ui.style().animation_time * 1.6);
    let thumb = slot(x).shrink(3.0);
    ui.painter().add(egui::Shadow { offset: [0, 1], blur: 4, spread: 0, color: p.shadow }.as_shape(thumb, 10.0));
    ui.painter().rect_filled(thumb, 10.0, if cadcraft_ui_egui::theme::active() == egui::Theme::Dark { p.press } else { p.card });
    let mut picked = None;
    for (i, label) in labels.iter().enumerate() {
        let rect = slot(i as f32);
        let response = ui.interact(rect.expand2(vec2(0.0, 2.0)), ui.scope_id().with((id, i)), Sense::click());
        let selected = i == current;
        let (ink, weight) = if selected { (p.text, Weight::Semibold) } else { (p.text_dim, Weight::Medium) };
        let text = theme::line(ui.painter(), t(label), 14.5, weight, ink, width - 8.0);
        ui.painter().galley(rect.center() - text.size() / 2.0, text, ink);
        describe_control(ui, &response, label, Some(selected), false);
        if response.clicked() && !selected {
            picked = Some(i);
        }
    }
    picked
}

/// How a button looks: the main action, another action, or one that destroys something.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Main,
    Quiet,
    Danger,
}

/// A filled button of `size` with an optional icon before its label.
fn filled(ui: &mut egui::Ui, glyph: Option<Glyph>, label: &str, shown: &str, tone: Tone, size: Vec2) -> egui::Response {
    let p = Palette::get();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (fill, ink) = match tone {
        _ if !ui.is_enabled() => (p.fill, p.faint),
        Tone::Main => (p.tint, p.on_tint),
        Tone::Quiet => (p.fill, p.text),
        Tone::Danger => (p.danger_soft, p.danger),
    };
    let radius = (rect.height() / 2.0).min(25.0);
    ui.painter().rect_filled(rect, radius, fill);
    if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, radius, p.press);
    }
    let icon = if glyph.is_some() { 26.0 } else { 0.0 };
    let text = theme::line(ui.painter(), shown, if size.y > 46.0 { 16.5 } else { 15.0 }, Weight::Semibold, ink, rect.width() - icon - 20.0);
    let left = rect.center().x - (text.size().x + icon) / 2.0;
    if let Some(glyph) = glyph {
        glyphs::paint(ui.painter(), pos2(left + 10.0, rect.center().y), 20.0, glyph, ink);
    }
    ui.painter().galley(pos2(left + icon, rect.center().y - text.size().y / 2.0), text, ink);
    describe_control(ui, &response, label, None, false);
    response
}

/// A full-width button.
pub(crate) fn button(ui: &mut egui::Ui, glyph: Option<Glyph>, label: &str, tone: Tone) -> egui::Response {
    let width = ui.available_width();
    filled(ui, glyph, label, t(label), tone, vec2(width, 50.0))
}

/// A button as wide as its label.
pub(crate) fn pill(ui: &mut egui::Ui, glyph: Option<Glyph>, label: &str, tone: Tone) -> egui::Response {
    pill_text(ui, glyph, label, t(label), tone)
}

/// [`pill`] showing `text` (a count, say) and named `label` for assistive technology.
pub(crate) fn pill_text(ui: &mut egui::Ui, glyph: Option<Glyph>, label: &str, text: &str, tone: Tone) -> egui::Response {
    let shown = text;
    let text = theme::line(ui.painter(), shown, 15.0, Weight::Semibold, Color32::WHITE, f32::INFINITY).size().x;
    let icon = if glyph.is_some() { 26.0 } else { 0.0 };
    let width = (text + icon + 30.0).max(TARGET).min(ui.available_width().max(TARGET));
    filled(ui, glyph, label, shown, tone, vec2(width, TARGET))
}

/// A small icon button at the right end of `row` (made with [`End::Room`]). True when tapped.
pub(crate) fn row_button(ui: &egui::Ui, row: &egui::Response, glyph: Glyph, label: &str) -> bool {
    let p = Palette::get();
    let spot = Rect::from_center_size(pos2(row.rect.max.x - 28.0, row.rect.center().y), Vec2::splat(TARGET));
    let response = ui.interact(spot, row.id.with("button"), Sense::click());
    if response.is_pointer_button_down_on() {
        ui.painter().circle_filled(spot.center(), 18.0, p.press);
    }
    glyphs::paint(ui.painter(), spot.center(), 21.0, glyph, p.text_dim);
    describe_control(ui, &response, label, None, false);
    response.clicked()
}

/// A row with a number and buttons to step it down and up, from 0 to `most`. Returns which was
/// tapped.
pub(crate) fn stepper(ui: &mut egui::Ui, label: &str, value: usize, most: usize) -> (bool, bool) {
    let p = Palette::get();
    let row = Row::new(label).end(End::Room).show(ui);
    let mid = row.rect.center().y;
    let number = theme::line(ui.painter(), &value.to_string(), 16.5, Weight::Semibold, p.text, 30.0);
    ui.painter().galley(pos2(row.rect.max.x - 74.0 - number.size().x / 2.0, mid - number.size().y / 2.0), number, p.text);
    let step = |x: f32, glyph: Glyph, name: &str, enabled: bool| {
        let spot = Rect::from_center_size(pos2(row.rect.max.x - x, mid), Vec2::splat(TARGET));
        let response = ui.interact(spot, row.id.with(name), if enabled { Sense::click() } else { Sense::hover() });
        ui.painter().circle_filled(spot.center(), 16.0, if response.is_pointer_button_down_on() { p.press } else { p.fill });
        glyphs::paint(ui.painter(), spot.center(), 18.0, glyph, if enabled { p.tint } else { p.faint });
        describe_control(ui, &response, &format!("{}: {}", t(label), t(name)), None, false);
        response.clicked()
    };
    (step(118.0, Glyph::Minus, "Fewer", value > 0), step(30.0, Glyph::Plus, "More", value < most))
}

/// Rows on one rounded card, as in a settings list.
pub(crate) fn group<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = Palette::get();
    let fill = if ui.layer_id().order == egui::Order::Middle { p.card } else { p.sheet_card };
    egui::Frame::NONE
        .fill(fill)
        .corner_radius(RADIUS)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let top = ui.cursor().min.y;
            ui.data_mut(|d| d.insert_temp(group_top(), top));
            add(ui)
        })
        .inner
}

/// Where the group being drawn starts: its first row has no line above it.
fn group_top() -> egui::Id {
    egui::Id::unique("touch_group_top")
}

/// Text beside a card starts where the card's corner ends.
fn indented() -> egui::Frame {
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 0))
}

/// A small heading over a group.
pub(crate) fn heading(ui: &mut egui::Ui, label: &str) {
    ui.add_space(8.0);
    indented().show(ui, |ui| ui.label(theme::text(t(label), 14.0, Weight::Semibold, Palette::get().text_dim)));
}

/// Secondary text under a group or a field.
pub(crate) fn note(ui: &mut egui::Ui, text: &str) {
    let text = theme::text(text, 13.5, Weight::Regular, Palette::get().text_dim);
    indented().show(ui, |ui| ui.add(egui::Label::new(text).wrap()));
}

/// What sits at the right end of a [`Row`].
pub(crate) enum End {
    Nothing,
    /// Left free for a button the caller puts there.
    Room,
    /// It opens something.
    Forward,
    /// The current one of several choices.
    Check(bool),
    Switch(bool),
}

/// One tappable row of a [`group`].
pub(crate) struct Row<'a> {
    glyph: Option<Glyph>,
    /// The name for assistive technology, and the key of a translated label.
    key: &'a str,
    label: String,
    detail: Option<String>,
    value: Option<String>,
    end: End,
    danger: bool,
}

impl<'a> Row<'a> {
    /// A row labelled with an interface string.
    pub fn new(key: &'a str) -> Self {
        Self { glyph: None, key, label: t(key).to_owned(), detail: None, value: None, end: End::Nothing, danger: false }
    }

    /// A row labelled with the user's own text (a layer, a file), shown as it is.
    pub fn named(name: &'a str) -> Self {
        Self { label: name.to_owned(), ..Self::new(name) }
    }

    pub fn glyph(self, glyph: Glyph) -> Self {
        Self { glyph: Some(glyph), ..self }
    }

    pub fn detail(self, detail: impl Into<String>) -> Self {
        Self { detail: Some(detail.into()), ..self }
    }

    pub fn value(self, value: impl Into<String>) -> Self {
        Self { value: Some(value.into()), ..self }
    }

    pub fn end(self, end: End) -> Self {
        Self { end, ..self }
    }

    pub fn danger(self) -> Self {
        Self { danger: true, ..self }
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let p = Palette::get();
        let height = if self.detail.is_some() { 62.0 } else { 52.0 };
        let left = if self.glyph.is_some() { 52.0 } else { 16.0 };
        let (rect, response) = plain_row(ui, height, left);
        let enabled = ui.is_enabled();
        let painter = ui.painter_at(rect);
        let ink = match (enabled, self.danger) {
            (false, _) => p.faint,
            (true, true) => p.danger,
            (true, false) => p.text,
        };
        if let Some(glyph) = self.glyph {
            let ink = if enabled && !self.danger { p.tint } else { ink };
            glyphs::paint(&painter, pos2(rect.min.x + 28.0, rect.center().y), 23.0, glyph, ink);
        }
        let mid = rect.center().y;
        let mut right = rect.max.x - 16.0;
        let on = match self.end {
            End::Nothing => None,
            End::Room => {
                right -= 40.0;
                None
            }
            End::Forward => {
                glyphs::paint(&painter, pos2(right - 5.0, mid), 18.0, Glyph::Forward, p.faint);
                right -= 20.0;
                None
            }
            End::Check(on) => {
                if on {
                    glyphs::paint(&painter, pos2(right - 10.0, mid), 22.0, Glyph::Check, p.tint);
                }
                right -= 30.0;
                Some(on)
            }
            End::Switch(on) => {
                switch(ui, &painter, response.id, Rect::from_center_size(pos2(right - 25.0, mid), vec2(50.0, 30.0)), on);
                right -= 60.0;
                Some(on)
            }
        };
        if let Some(value) = self.value {
            let room = (right - rect.min.x - left) * 0.6;
            let text = theme::line(&painter, &value, 16.0, Weight::Regular, p.text_dim, room);
            right -= text.size().x;
            painter.galley(pos2(right, mid - text.size().y / 2.0), text, p.text_dim);
            right -= 10.0;
        }
        let x = rect.min.x + left;
        let label = theme::line(&painter, &self.label, 16.5, Weight::Regular, ink, right - x);
        if let Some(detail) = self.detail {
            let detail = theme::line(&painter, &detail, 13.5, Weight::Regular, p.text_dim, right - x);
            painter.galley(pos2(x, mid - label.size().y - 0.5), label, ink);
            painter.galley(pos2(x, mid + 2.5), detail, p.text_dim);
        } else {
            painter.galley(pos2(x, mid - label.size().y / 2.0), label, ink);
        }
        describe_control(ui, &response, self.key, on, false);
        response
    }
}

/// A full-width tappable strip of a [`group`]: shows the press and the hairline above it, from
/// `inset`, unless it is the group's first. The caller paints and describes its content.
pub(crate) fn plain_row(ui: &mut egui::Ui, height: f32, inset: f32) -> (Rect, egui::Response) {
    let p = Palette::get();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let first = ui.data(|d| d.get_temp::<f32>(group_top())).is_some_and(|top| rect.min.y < top + 1.0);
    if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect.shrink(4.0), RADIUS - 4.0, p.press);
    }
    if !first {
        ui.painter().hline(rect.min.x + inset..=rect.max.x, rect.min.y, Stroke::new(1.0, p.line));
    }
    (rect, response)
}

fn switch(ui: &egui::Ui, painter: &egui::Painter, id: egui::Id, track: Rect, on: bool) {
    let p = Palette::get();
    let x = ui.ctx().animate_bool_with_time(id.with("switch"), on, ui.style().animation_time * 1.6);
    let off = egui::Rgba::from(p.fill);
    painter.rect_filled(track, 15.0, Color32::from(egui::lerp(off..=egui::Rgba::from(p.tint), x)));
    let knob = pos2(egui::lerp(track.min.x + 15.0..=track.max.x - 15.0, x), track.center().y);
    painter.circle_filled(knob + vec2(0.0, 1.0), 12.5, p.shadow);
    painter.circle_filled(knob, 12.5, Color32::WHITE);
}

/// A single-line text field on a rounded fill, named `label` for assistive technology.
pub(crate) fn field(ui: &mut egui::Ui, text: &mut String, label: &str, hint: &str) -> egui::Response {
    field_with(ui, None, text, label, hint)
}

/// [`field`] with an icon in front; a tap anywhere on it starts typing.
pub(crate) fn field_with(ui: &mut egui::Ui, glyph: Option<Glyph>, text: &mut String, label: &str, hint: &str) -> egui::Response {
    let p = Palette::get();
    let (rect, tap) = ui.allocate_exact_size(vec2(ui.available_width(), TARGET), Sense::click());
    ui.painter().rect_filled(rect, 14.0, p.fill);
    let mut inner = rect.shrink2(vec2(14.0, 0.0));
    if let Some(glyph) = glyph {
        glyphs::paint(ui.painter(), pos2(inner.min.x + 8.0, rect.center().y), 19.0, glyph, p.text_dim);
        inner.min.x += 25.0;
    }
    let clear = !text.is_empty() && glyph.is_some();
    if clear {
        inner.max.x -= 26.0;
    }
    let edit = egui::TextEdit::singleline(text)
        .hint_text(theme::text(t(hint), 16.5, Weight::Regular, p.text_dim))
        .font(egui::FontId::proportional(16.5))
        .text_color(p.text)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width())
        .align(egui::Align2([egui::Align::Min, egui::Align::Center]))
        .min_size(inner.size());
    let mut response = ui.put(inner, edit);
    let name = t(label).to_owned();
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(name));
    if tap.clicked() {
        response.request_focus();
    }
    if clear {
        let at = pos2(rect.max.x - 22.0, rect.center().y);
        let wipe = ui.interact(Rect::from_center_size(at, Vec2::splat(TARGET)), response.id.with("clear"), Sense::click());
        ui.painter().circle_filled(at, 9.0, p.faint);
        glyphs::paint(ui.painter(), at, 12.0, Glyph::Close, if cadcraft_ui_egui::theme::active() == egui::Theme::Dark { p.back } else { p.card });
        describe_control(ui, &wipe, "Clear", None, false);
        if wipe.clicked() {
            text.clear();
            response.mark_changed();
            response.request_focus();
        }
    }
    response
}

/// A line a screen reader says as soon as it appears (a result, an error).
pub(crate) fn announce(ui: &mut egui::Ui, message: &str, color: Color32) {
    if message.is_empty() {
        return;
    }
    let label = ui.add(egui::Label::new(theme::text(message, 14.0, Weight::Regular, color)).wrap());
    ui.ctx().accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Polite));
}

/// A message the user closes. `error` colours it as a problem. True when closed.
pub(crate) fn banner(ui: &mut egui::Ui, message: &str, error: bool) -> bool {
    let p = Palette::get();
    let mut closed = false;
    egui::Frame::NONE
        .fill(if error { p.warn_soft } else { p.tint_soft })
        .corner_radius(RADIUS)
        .inner_margin(egui::Margin { left: 14, right: 0, top: 4, bottom: 4 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width() - TARGET - 8.0, TARGET),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        announce(ui, message, p.text);
                    },
                );
                closed = icon_button(ui, Glyph::Close, "Dismiss").clicked();
            });
        });
    closed
}
