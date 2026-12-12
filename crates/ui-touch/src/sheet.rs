//! The bottom sheet and the alert. On a phone the sheet rises over the lower part of the screen
//! and follows the finger: drag its header up for the full height, down to close it. On a wide
//! screen (a tablet, a phone on its side) it is a panel at the right edge.

use cadcraft_ui_egui::i18n::t;
use egui::{Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::glyphs::Glyph;
use crate::theme::{self, Palette, Weight};
use crate::widgets;

/// From this width on the sheet is a side panel.
const WIDE: f32 = 640.0;
const HEADER: f32 = 58.0;
/// A bottom inset above this is the keyboard, not the home indicator.
pub(crate) const KEYBOARD: f32 = 60.0;
/// Seconds to rise and to fall.
const RISE: f64 = 0.28;
const FALL: f64 = 0.2;

/// How a sheet stands and moves, kept between frames.
#[derive(Clone, Copy)]
struct Motion {
    /// The frame it was last drawn in: a gap means it was closed and is now opening again.
    frame: u64,
    opened: f64,
    closing: Option<f64>,
    /// How far the finger has pulled it down (negative: up).
    drag: f32,
    tall: bool,
    /// Height of its content in the last frame, for a sheet that fits its content.
    content: f32,
}

pub(crate) struct Sheet<'a> {
    id: &'static str,
    title: &'a str,
    fits: bool,
    back: bool,
    see_through: bool,
}

/// What a sheet reports after drawing.
pub(crate) struct Shown {
    /// False once it has closed.
    pub open: bool,
    /// The header's back button was tapped.
    pub back: bool,
    pub rect: Rect,
}

impl<'a> Sheet<'a> {
    /// `title` is shown as given: translate an interface string first.
    pub fn new(id: &'static str, title: &'a str) -> Self {
        Self { id, title, fits: false, back: false, see_through: false }
    }

    /// Only as tall as its content.
    pub fn fits(self) -> Self {
        Self { fits: true, ..self }
    }

    /// Show a back button in the header (a page inside the sheet).
    pub fn back(self, back: bool) -> Self {
        Self { back, ..self }
    }

    /// Leave the drawing above it lit and usable (its changes show there at once).
    pub fn see_through(self) -> Self {
        Self { see_through: true, ..self }
    }

    fn key(id: &'static str) -> egui::Id {
        egui::Id::unique(id).with("motion")
    }

    /// Start closing the sheet `id` the way its close button does.
    pub fn dismiss(ctx: &egui::Context, id: &'static str) {
        let now = ctx.input(|i| i.time);
        ctx.data_mut(|d| {
            if let Some(mut m) = d.get_temp::<Motion>(Self::key(id)) {
                m.closing.get_or_insert(now);
                d.insert_temp(Self::key(id), m);
            }
        });
        ctx.request_repaint();
    }

    pub fn show(self, ctx: &egui::Context, trailing: impl FnOnce(&mut egui::Ui), content: impl FnOnce(&mut egui::Ui)) -> Shown {
        let key = Self::key(self.id);
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.05)));
        let frame = ctx.cumulative_frame_nr();
        let mut m = ctx.data(|d| d.get_temp::<Motion>(key)).filter(|m| frame.saturating_sub(m.frame) <= 1).unwrap_or(Motion {
            frame,
            opened: now,
            closing: None,
            drag: 0.0,
            tall: false,
            content: 320.0,
        });
        m.frame = frame;

        let (full, safe) = (ctx.viewport_rect(), ctx.content_rect());
        let wide = full.width() >= WIDE;
        let moves = ctx.global_style().animation_time > 0.0;
        let shown = match m.closing {
            _ if !moves => f32::from(m.closing.is_none()),
            Some(at) => 1.0 - ((now - at) / FALL).clamp(0.0, 1.0) as f32,
            None => ease(((now - m.opened) / RISE).clamp(0.0, 1.0) as f32),
        };
        if shown <= 0.0 && m.closing.is_some() {
            ctx.data_mut(|d| d.remove::<Motion>(key));
            ctx.request_repaint();
            return Shown { open: false, back: false, rect: Rect::NOTHING };
        }

        let rest = self.rest(ctx, full, safe, wide, &m);
        let slide =
            if wide { vec2((1.0 - shown) * (rest.width() + 24.0), 0.0) } else { vec2(0.0, (1.0 - shown) * rest.height() + m.drag.max(-40.0)) };
        let rect = rest.translate(slide);
        if shown < 1.0 || m.closing.is_some() {
            ctx.request_repaint();
        }

        let mut back = false;
        // A sheet on its way out lets touches through to what it uncovers.
        let live = m.closing.is_none();
        let mut close = !self.see_through && scrim(ctx, self.id, full, shown, live) || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        // The content scrolls above the keyboard, and past the home indicator without one.
        let typing = full.max.y - safe.max.y > KEYBOARD;
        let floor = if typing { safe.max.y.min(rect.max.y) } else { rect.max.y };
        let pad = if wide || typing { 14.0 } else { (full.max.y - safe.max.y).max(14.0) };
        let area = egui::Area::new(egui::Id::unique(self.id))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .constrain(false)
            .fade_in(false)
            .interactable(live);
        area.show(ctx, |ui| {
            ctx.move_to_top(ui.layer_id());
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            ui.set_clip_rect(full);
            paint(ui.painter(), rect, wide);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER));
            if !wide {
                self.follow(ui, header, rest.height(), &mut m, dt, &mut close);
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(header.shrink2(vec2(8.0, 0.0))), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if self.back {
                        back = widgets::icon_button(ui, Glyph::Back, "Back").clicked();
                    } else {
                        ui.add_space(10.0);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close |= widgets::close_button(ui, "Done").clicked();
                        trailing(ui);
                        let room = ui.available_width() - 4.0;
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let title = theme::text(self.title, 20.0, Weight::Bold, Palette::get().text);
                            ui.set_max_width(room);
                            ui.add(egui::Label::new(title).truncate());
                        });
                    });
                });
            });
            let body = Rect::from_min_max(pos2(rect.min.x + 16.0, header.max.y), pos2(rect.max.x - 16.0, floor.max(header.max.y)));
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(Rect::from_min_max(pos2(rect.min.x, header.max.y), pos2(rect.max.x, floor)).intersect(full));
                let out = egui::ScrollArea::vertical().id_salt(self.title).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(body.width());
                    content(ui);
                    ui.add_space(pad);
                });
                m.content = out.content_size.y;
            });
        });
        if close && m.closing.is_none() {
            m.closing = Some(now);
            ctx.request_repaint();
        }
        ctx.data_mut(|d| d.insert_temp(key, m));
        Shown { open: true, back, rect: if live { rect } else { Rect::NOTHING } }
    }

    /// Where the sheet stands when nothing moves it.
    fn rest(&self, ctx: &egui::Context, full: Rect, safe: Rect, wide: bool, m: &Motion) -> Rect {
        if wide {
            let width = (safe.width() * 0.5).clamp(340.0, 420.0);
            let room = safe.height() - 20.0;
            let height = if self.fits { (m.content + HEADER).min(room) } else { room };
            return Rect::from_min_size(pos2(safe.max.x - width - 12.0, safe.max.y - height - 10.0), vec2(width, height));
        }
        let most = full.max.y - safe.min.y - 8.0;
        let part = ((full.height() * 0.56).max(320.0) + (full.max.y - safe.max.y) * 0.5).min(most);
        let covered = full.max.y - safe.max.y;
        let target = match (self.fits, m.tall) {
            (true, _) if covered > KEYBOARD => (m.content + HEADER + covered).min(most),
            _ if covered > KEYBOARD => most,
            (true, _) => (m.content + HEADER).min(most),
            // No taller than its content needs.
            (false, tall) => (m.content + HEADER).clamp(240.0_f32.min(most), if tall { most } else { part }),
        };
        let height = ctx.animate_value_with_time(Self::key(self.id).with("height"), target, ctx.global_style().animation_time * 2.0);
        Rect::from_min_max(pos2(full.min.x, full.max.y - height), full.max)
    }

    /// Let a finger on the header move the sheet, and decide where it goes when it lifts.
    fn follow(&self, ui: &mut egui::Ui, header: Rect, height: f32, m: &mut Motion, dt: f32, close: &mut bool) {
        let handle = ui.interact(header, Self::key(self.id).with("drag"), Sense::drag());
        if handle.dragged() {
            m.drag += handle.drag_delta().y;
        } else if handle.drag_stopped() {
            let speed = ui.input(|i| i.pointer.velocity().y);
            let toward = m.drag + speed * 0.12;
            if toward > height * 0.3 && !m.tall || toward > height * 0.55 {
                *close = true;
            } else if toward > 80.0 && m.tall {
                m.tall = false;
            } else if toward < -60.0 && !self.fits {
                m.tall = true;
            }
        }
        if !handle.dragged() && m.drag != 0.0 && m.closing.is_none() && !*close {
            m.drag *= (-dt * 16.0).exp();
            if m.drag.abs() < 0.5 {
                m.drag = 0.0;
            }
            ui.ctx().request_repaint();
        }
    }
}

fn ease(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

/// Dim what is behind a sheet or an alert. True when it was tapped.
fn scrim(ctx: &egui::Context, id: &'static str, full: Rect, shown: f32, live: bool) -> bool {
    let area = egui::Area::new(egui::Id::unique(id).with("scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(full.min)
        .constrain(false)
        .fade_in(false)
        .interactable(live);
    area.show(ctx, |ui| {
        ui.set_clip_rect(full);
        let (rect, response) = ui.allocate_exact_size(full.size(), Sense::click());
        ui.painter().rect_filled(rect, 0.0, egui::Color32::from_black_alpha((shown * 95.0) as u8));
        response.clicked()
    })
    .inner
}

/// The sheet's surface and, on a phone, its grab handle.
fn paint(painter: &egui::Painter, rect: Rect, wide: bool) {
    let p = Palette::get();
    let radius = if wide { egui::CornerRadius::same(26) } else { egui::CornerRadius { nw: 28, ne: 28, sw: 0, se: 0 } };
    painter.add(egui::Shadow { offset: [0, 0], blur: 26, spread: 0, color: p.shadow }.as_shape(rect, radius));
    // On a phone the sheet ends where the screen does: no outline there.
    let edge = if wide { rect } else { Rect::from_min_max(pos2(rect.min.x - 1.0, rect.min.y), rect.max + vec2(1.0, 2.0)) };
    painter.rect(edge, radius, p.sheet, Stroke::new(1.0, p.line), StrokeKind::Inside);
    if !wide {
        let handle = Rect::from_center_size(pos2(rect.center().x, rect.min.y + 8.0), vec2(38.0, 5.0));
        painter.rect_filled(handle, 2.5, p.faint.gamma_multiply(0.6));
    }
}

/// A question in the middle of the screen. `content` adds its fields and buttons and returns true
/// to close it. Returns false once it is closed.
pub(crate) fn alert(ctx: &egui::Context, id: &'static str, title: &str, message: &str, content: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    let p = Palette::get();
    let safe = ctx.content_rect();
    scrim(ctx, id, ctx.viewport_rect(), 1.0, true);
    let width = (safe.width() - 64.0).clamp(1.0, 320.0);
    let area = egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(safe.center())
        .fade_in(false);
    let closed = area
        .show(ctx, |ui| {
            ctx.move_to_top(ui.layer_id());
            egui::Frame::NONE
                .fill(p.sheet)
                .stroke(Stroke::new(1.0, p.line))
                .shadow(egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: p.shadow })
                .corner_radius(28)
                .inner_margin(20)
                .show(ui, |ui| {
                    ui.set_width(width - 40.0);
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    let title = ui.add(egui::Label::new(theme::text(t(title), 19.0, Weight::Bold, p.text)).wrap());
                    ctx.accesskit_node_builder(title.id, |n| n.set_live(egui::accesskit::Live::Assertive));
                    if !message.is_empty() {
                        ui.add(egui::Label::new(theme::text(message, 15.0, Weight::Regular, p.text_dim)).wrap());
                    }
                    ui.add_space(6.0);
                    content(ui)
                })
                .inner
        })
        .inner;
    !closed && !ctx.input(|i| i.key_pressed(egui::Key::Escape))
}
