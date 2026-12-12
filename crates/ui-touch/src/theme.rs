//! The touch front end's look: a light and a dark palette around the app icon's teal and amber,
//! type sizes and weights, and the egui style its text fields and the app's own dialogs use.
//!
//! The same colours are handed to the shared app as its [`Tokens`] ([`install`]), so what it draws
//! itself ("Opening ...", selection, dialogs) matches.

use std::sync::Arc;

use cadcraft_ui_egui::theme::{self, Tokens};
use egui::{Color32, CornerRadius, FontId, Galley, RichText, Theme};

/// Colours by role. Text roles have at least 4.5:1 contrast on every surface they are used on,
/// except `faint`, which is for decoration only.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    /// Behind lists (the home screen).
    pub back: Color32,
    /// Grouped rows on `back`.
    pub card: Color32,
    /// Sheets and alerts.
    pub sheet: Color32,
    /// Grouped rows on `sheet`.
    pub sheet_card: Color32,
    /// Bars and panels floating over the drawing.
    pub float: Color32,
    /// Fields and quiet buttons, laid over any surface.
    pub fill: Color32,
    /// A row or button while a finger is on it.
    pub press: Color32,
    pub line: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub faint: Color32,
    pub tint: Color32,
    /// Behind a selected item that is drawn in `tint`.
    pub tint_soft: Color32,
    /// On `tint`.
    pub on_tint: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub warn_soft: Color32,
    pub shadow: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const fn over(hex: u32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, alpha)
}

/// The dark drawing background (a white one is the user's choice, `options {modelBackground}`).
const CANVAS: Color32 = rgb(0x10181f);

const LIGHT: Palette = Palette {
    back: rgb(0xf1f4f6),
    card: rgb(0xffffff),
    sheet: rgb(0xf4f6f8),
    sheet_card: rgb(0xffffff),
    float: over(0xffffff, 0xf7),
    fill: over(0x5b7482, 0x1f),
    press: over(0x3c5a6a, 0x24),
    line: over(0x1b3440, 0x1c),
    text: rgb(0x0d1c25),
    text_dim: rgb(0x566570),
    faint: rgb(0x9aa7b0),
    tint: rgb(0x0b7285),
    tint_soft: over(0x0b7285, 0x1f),
    on_tint: rgb(0xffffff),
    danger: rgb(0xc62b2b),
    danger_soft: over(0xc62b2b, 0x1a),
    warn_soft: over(0xe08a00, 0x2b),
    shadow: over(0x0a2230, 0x2e),
};

const DARK: Palette = Palette {
    back: rgb(0x0a1117),
    card: rgb(0x17212a),
    sheet: rgb(0x131c24),
    sheet_card: rgb(0x1f2b35),
    float: over(0x18232c, 0xf7),
    fill: over(0xa9c4d2, 0x24),
    press: over(0xa9c4d2, 0x33),
    line: over(0xc9dde6, 0x1e),
    text: rgb(0xf1f6f8),
    text_dim: rgb(0xa3b4be),
    faint: rgb(0x687a86),
    tint: rgb(0x4ecbdd),
    tint_soft: over(0x4ecbdd, 0x2e),
    on_tint: rgb(0x04232b),
    danger: rgb(0xff7b75),
    danger_soft: over(0xff7b75, 0x26),
    warn_soft: over(0xffb454, 0x2e),
    shadow: over(0x000000, 0x66),
};

impl Palette {
    pub fn get() -> Self {
        Self::of(theme::active())
    }

    fn of(theme: Theme) -> Self {
        match theme {
            Theme::Light => LIGHT,
            Theme::Dark => DARK,
        }
    }
}

/// Measured lines and points: amber, darker on a white drawing so it keeps its contrast there.
pub(crate) fn mark_ink() -> Color32 {
    if theme::luminance(Tokens::get().canvas) > 0.5 { rgb(0xc2560a) } else { rgb(0xffb454) }
}

/// The app's shared tokens in this palette.
fn tokens(theme: Theme) -> Tokens {
    let p = Palette::of(theme);
    let base = match theme {
        Theme::Dark => Tokens::DARK,
        Theme::Light => Tokens::LIGHT,
    };
    let solid = |c: Color32| Color32::from_rgb(c.r(), c.g(), c.b());
    Tokens {
        chrome: p.sheet,
        chrome_dark: p.back,
        panel: p.sheet,
        control: if theme == Theme::Dark { rgb(0x2a3842) } else { rgb(0xdfe6ea) },
        control_hover: if theme == Theme::Dark { rgb(0x34444f) } else { rgb(0xd0dae0) },
        border: if theme == Theme::Dark { rgb(0x2a3842) } else { rgb(0xd4dce1) },
        text: p.text,
        text_dim: p.text_dim,
        accent: solid(p.tint),
        toggle_on: solid(p.tint),
        field: p.sheet_card,
        ..base
    }
    .with_model_background(CANVAS)
}

/// Use this palette for what the shared app draws.
pub(crate) fn install() {
    theme::set_chrome(tokens);
}

/// Finger-sized controls and readable text for egui's own widgets. The shared app installs its
/// desktop style whenever the theme changes, so this runs every frame and puts it back when needed.
pub(crate) fn style(ctx: &egui::Context) {
    if ctx.global_style().spacing.interact_size.y >= crate::TARGET {
        return;
    }
    for theme in [Theme::Light, Theme::Dark] {
        let p = Palette::of(theme);
        ctx.style_mut_of(theme, |s| {
            s.spacing.interact_size.y = crate::TARGET;
            s.spacing.button_padding = egui::vec2(14.0, 8.0);
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            for style in [egui::TextStyle::Body, egui::TextStyle::Button] {
                s.text_styles.insert(style, FontId::proportional(16.0));
            }
            s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(13.0));
            let v = &mut s.visuals;
            v.window_corner_radius = CornerRadius::same(22);
            v.menu_corner_radius = CornerRadius::same(14);
            v.selection.bg_fill = p.tint_soft;
            v.text_cursor.stroke.color = p.tint;
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                w.corner_radius = CornerRadius::same(12);
            }
            // As on the system: a thin bar over the content, only while it scrolls.
            let mut scroll = egui::style::ScrollStyle::floating();
            scroll.bar_width = 3.0;
            scroll.floating_width = 3.0;
            scroll.floating_allocated_width = 0.0;
            s.spacing.scroll = scroll;
        });
    }
}

/// Type weights of the system font (a variable font; the bundled fallback has one weight).
#[derive(Clone, Copy)]
pub(crate) enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

impl Weight {
    fn axis(self) -> f32 {
        match self {
            Self::Regular => 400.0,
            Self::Medium => 510.0,
            Self::Semibold => 600.0,
            Self::Bold => 700.0,
        }
    }
}

/// The system font has a drawing for small text and one for titles, joined by this axis.
fn optical(size: f32) -> f32 {
    size.clamp(17.0, 28.0)
}

pub(crate) fn text(text: impl Into<String>, size: f32, weight: Weight, color: Color32) -> RichText {
    RichText::new(text).size(size).color(color).variation(b"wght", weight.axis()).variation(b"opsz", optical(size))
}

/// One line of text of at most `width`, ending in "…" when it doesn't fit.
pub(crate) fn line(painter: &egui::Painter, text: &str, size: f32, weight: Weight, color: Color32, width: f32) -> Arc<Galley> {
    painter.layout_job(job(text, size, weight, color, width))
}

/// [`line`] in at most two centred lines, to be painted from its top centre.
pub(crate) fn two_lines(painter: &egui::Painter, text: &str, size: f32, weight: Weight, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = job(text, size, weight, color, width);
    (job.wrap.max_rows, job.wrap.break_anywhere, job.halign) = (2, false, egui::Align::Center);
    painter.layout_job(job)
}

fn job(text: &str, size: f32, weight: Weight, color: Color32, width: f32) -> egui::text::LayoutJob {
    let mut format = egui::TextFormat::simple(FontId::proportional(size), color);
    format.coords.push(b"wght", weight.axis());
    format.coords.push(b"opsz", optical(size));
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), format);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative contrast of two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |c: Color32| {
            let f = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn text_is_readable_on_every_surface_in_both_themes() {
        for p in [LIGHT, DARK] {
            for surface in [p.back, p.card, p.sheet, p.sheet_card] {
                for ink in [p.text, p.text_dim, p.tint, p.danger] {
                    assert!(contrast(ink, surface) >= 4.5, "{ink:?} on {surface:?}: {}", contrast(ink, surface));
                }
            }
            assert!(contrast(p.on_tint, p.tint) >= 4.5);
        }
    }
}
