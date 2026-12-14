//! Plain, flat, modern look in light and dark: white (or charcoal) surfaces, thin
//! borders, one blue accent for selection and the main action.

use eframe::egui::{
    self, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Response,
    Sense, Stroke, StrokeKind, TextStyle, Theme, Ui, Visuals,
};
use g13_core::model::ThemeMode;

pub const RED: Color32 = Color32::from_rgb(0xD9, 0x3F, 0x3F);
pub const AMBER: Color32 = Color32::from_rgb(0xC2, 0x7A, 0x0A);

/// Palette lookups that depend on the current theme.
#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
}

impl Pal {
    pub fn of(ui: &Ui) -> Pal {
        Pal { dark: ui.visuals().dark_mode }
    }
    pub fn of_ctx(ctx: &egui::Context) -> Pal {
        Pal { dark: ctx.style().visuals.dark_mode }
    }
    /// Window background.
    pub fn bg(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x17, 0x19, 0x1D) } else { Color32::from_rgb(0xF5, 0xF6, 0xF8) }
    }
    /// Bars, panels, cards, keys.
    pub fn surface(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x21, 0x24, 0x2A) } else { Color32::WHITE }
    }
    /// Subtle fill for hover rows and the device body.
    pub fn subtle(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x1C, 0x1F, 0x24) } else { Color32::from_rgb(0xEE, 0xF0, 0xF3) }
    }
    pub fn hover(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x2B, 0x2F, 0x36) } else { Color32::from_rgb(0xF0, 0xF2, 0xF5) }
    }
    pub fn border(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x33, 0x38, 0x40) } else { Color32::from_rgb(0xDD, 0xE1, 0xE6) }
    }
    pub fn border_strong(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x4A, 0x50, 0x5A) } else { Color32::from_rgb(0xB8, 0xBF, 0xC8) }
    }
    pub fn text(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0xE8, 0xEB, 0xEF) } else { Color32::from_rgb(0x1E, 0x22, 0x28) }
    }
    pub fn muted(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0xA0, 0xA7, 0xB1) } else { Color32::from_rgb(0x5B, 0x63, 0x6E) }
    }
    pub fn faint(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x6E, 0x75, 0x80) } else { Color32::from_rgb(0x93, 0x9A, 0xA4) }
    }
    pub fn accent(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x5B, 0x8D, 0xF6) } else { Color32::from_rgb(0x25, 0x63, 0xEB) }
    }
    /// Light accent wash for selected things.
    pub fn accent_bg(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x1F, 0x2D, 0x4A) } else { Color32::from_rgb(0xE6, 0xEE, 0xFD) }
    }
}

pub fn preference(mode: ThemeMode) -> egui::ThemePreference {
    match mode {
        ThemeMode::System => egui::ThemePreference::System,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::Dark => egui::ThemePreference::Dark,
    }
}

pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_theme(preference(mode));
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            let dark = theme == Theme::Dark;
            let pal = Pal { dark };
            style.text_styles = [
                (TextStyle::Heading, FontId::new(18.0, FontFamily::Proportional)),
                (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
                (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
                (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
                (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
            ]
            .into();
            style.spacing.item_spacing = vec2(8.0, 8.0);
            style.spacing.button_padding = vec2(12.0, 5.0);
            style.spacing.interact_size.y = 30.0;
            style.spacing.combo_width = 160.0;
            style.spacing.window_margin = egui::Margin::same(18);
            style.spacing.menu_margin = egui::Margin::same(6);

            let mut v = if dark { Visuals::dark() } else { Visuals::light() };
            let r = CornerRadius::same(6);
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(8);
            v.panel_fill = pal.bg();
            v.window_fill = pal.surface();
            v.window_stroke = Stroke::new(1.0, pal.border());
            v.window_shadow = egui::epaint::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(if dark { 110 } else { 40 }) };
            v.popup_shadow = egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(if dark { 100 } else { 30 }) };
            v.extreme_bg_color = pal.surface();
            v.text_edit_bg_color = Some(pal.surface());
            v.faint_bg_color = pal.subtle();
            v.code_bg_color = pal.subtle();
            v.override_text_color = None;
            v.weak_text_color = Some(pal.muted());
            v.selection.bg_fill = pal.accent_bg();
            v.selection.stroke = Stroke::new(1.0, pal.accent());
            v.hyperlink_color = pal.accent();

            v.widgets.noninteractive.bg_fill = pal.surface();
            v.widgets.noninteractive.weak_bg_fill = pal.surface();
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border());
            v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text());
            v.widgets.noninteractive.corner_radius = r;
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                w.corner_radius = r;
                w.expansion = 0.0;
                w.fg_stroke = Stroke::new(1.0, pal.text());
            }
            v.widgets.inactive.bg_fill = pal.subtle();
            v.widgets.inactive.weak_bg_fill = pal.surface();
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border());
            v.widgets.hovered.bg_fill = pal.hover();
            v.widgets.hovered.weak_bg_fill = pal.hover();
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.border_strong());
            v.widgets.active.bg_fill = pal.accent_bg();
            v.widgets.active.weak_bg_fill = pal.accent_bg();
            v.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent());
            v.widgets.open.bg_fill = pal.surface();
            v.widgets.open.weak_bg_fill = pal.surface();
            v.widgets.open.bg_stroke = Stroke::new(1.0, pal.accent());
            style.visuals = v;
        });
    }
}

// ------------------------------------------------------------------ helpers

/// The one accent-filled button for a view's main action.
pub fn primary(ui: &Ui, text: &str) -> egui::Button<'static> {
    let pal = Pal::of(ui);
    egui::Button::new(egui::RichText::new(text.to_string()).color(Color32::WHITE))
        .fill(pal.accent())
        .stroke(Stroke::NONE)
}

pub fn danger(text: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.to_string()).color(Color32::WHITE)).fill(RED).stroke(Stroke::NONE)
}

/// A flat card: surface, hairline border, rounded.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = Pal::of(ui);
    egui::Frame::new()
        .fill(pal.surface())
        .stroke(Stroke::new(1.0, pal.border()))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// A small caption above a group of controls.
pub fn section(ui: &mut Ui, text: &str) {
    let c = Pal::of(ui).muted();
    ui.label(egui::RichText::new(text).size(12.0).color(c).strong());
}

pub fn hint(ui: &mut Ui, text: &str) {
    let c = Pal::of(ui).muted();
    ui.label(egui::RichText::new(text).color(c).size(12.5));
}

/// A segmented control. Returns true when the value changed.
pub fn segmented<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let pal = Pal::of(ui);
    let font = FontId::proportional(13.0);
    let pad_x = 12.0;
    let h = 28.0;
    let galleys: Vec<_> = options.iter()
        .map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), pal.text()))
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + pad_x * 2.0).collect();
    let (rect, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>(), h), Sense::hover());
    let p = ui.painter();
    p.rect(rect, 6.0, pal.surface(), Stroke::new(1.0, pal.border()), StrokeKind::Inside);
    let mut changed = false;
    let mut x = rect.left();
    for (i, (val, label)) in options.iter().enumerate() {
        let seg = Rect::from_min_size(egui::pos2(x, rect.top()), vec2(widths[i], h));
        x += widths[i];
        let resp = ui.interact(seg, ui.id().with(("seg", *label, i)), Sense::click());
        let on = *value == *val;
        if on {
            p.rect(seg.shrink(2.0), 4.0, pal.accent_bg(), Stroke::NONE, StrokeKind::Inside);
        } else if resp.hovered() {
            p.rect(seg.shrink(2.0), 4.0, pal.hover(), Stroke::NONE, StrokeKind::Inside);
        }
        let c = if on { pal.accent() } else { pal.text() };
        p.text(seg.center(), Align2::CENTER_CENTER, label, font.clone(), c);
        if resp.clicked() && !on {
            *value = val.clone();
            changed = true;
        }
    }
    changed
}

/// Like `segmented`, but in equal cells wrapped onto rows of `cols`, filling the width.
pub fn choice_grid<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, options: &[(T, &str)], cols: usize) -> bool {
    let pal = Pal::of(ui);
    let font = FontId::proportional(13.0);
    let cols = cols.clamp(1, options.len().max(1));
    let rows = options.len().div_ceil(cols);
    let h = 28.0;
    // Leave room for a scroll bar on the right.
    let w = ui.available_width() - 10.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h * rows as f32), Sense::hover());
    let p = ui.painter();
    p.rect(rect, 6.0, pal.surface(), Stroke::new(1.0, pal.border()), StrokeKind::Inside);
    let cw = w / cols as f32;
    let mut changed = false;
    for (i, (val, label)) in options.iter().enumerate() {
        let (r, c) = (i / cols, i % cols);
        let seg = Rect::from_min_size(egui::pos2(rect.left() + c as f32 * cw, rect.top() + r as f32 * h), vec2(cw, h));
        let resp = ui.interact(seg, ui.id().with(("grid", *label, i)), Sense::click());
        let on = *value == *val;
        if on {
            p.rect(seg.shrink(2.0), 4.0, pal.accent_bg(), Stroke::NONE, StrokeKind::Inside);
        } else if resp.hovered() {
            p.rect(seg.shrink(2.0), 4.0, pal.hover(), Stroke::NONE, StrokeKind::Inside);
        }
        p.text(seg.center(), Align2::CENTER_CENTER, label, font.clone(), if on { pal.accent() } else { pal.text() });
        if resp.clicked() && !on {
            *value = val.clone();
            changed = true;
        }
    }
    changed
}

// ------------------------------------------------------------------ icons

#[derive(Clone, Copy)]
pub enum Icon {
    Up,
    Down,
    Close,
}

fn paint_icon(p: &Painter, icon: Icon, c: Pos2, s: f32, color: Color32) {
    let st = Stroke::new(1.6, color);
    let pt = |x: f32, y: f32| egui::pos2(c.x + x * s, c.y + y * s);
    match icon {
        Icon::Up => { p.line_segment([pt(-0.45, 0.2), pt(0.0, -0.25)], st); p.line_segment([pt(0.0, -0.25), pt(0.45, 0.2)], st); }
        Icon::Down => { p.line_segment([pt(-0.45, -0.2), pt(0.0, 0.25)], st); p.line_segment([pt(0.0, 0.25), pt(0.45, -0.2)], st); }
        Icon::Close => { p.line_segment([pt(-0.35, -0.35), pt(0.35, 0.35)], st); p.line_segment([pt(0.35, -0.35), pt(-0.35, 0.35)], st); }
    }
}

/// A square, borderless icon button with a hover background.
pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str) -> Response {
    let pal = Pal::of(ui);
    let size = if ui.spacing().interact_size.y < 26.0 { 22.0 } else { 28.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hovered = resp.hovered() && ui.is_enabled();
    if hovered {
        ui.painter().rect_filled(rect, 6.0, pal.hover());
    }
    let color = if !ui.is_enabled() { pal.faint() } else if hovered { pal.text() } else { pal.muted() };
    paint_icon(ui.painter(), icon, rect.center(), size * 0.5, color);
    resp.on_hover_text(tip)
}

/// Same, drawn smaller for dense rows.
pub fn small_icon_button(ui: &mut Ui, icon: Icon, tip: &str) -> Response {
    let pal = Pal::of(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 5.0, pal.hover());
    }
    let color = if resp.hovered() { pal.text() } else { pal.muted() };
    paint_icon(ui.painter(), icon, rect.center(), 11.0, color);
    resp.on_hover_text(tip)
}
