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
    /// Window background (the canvas behind the G13).
    pub fn bg(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x0B, 0x10, 0x16) } else { Color32::from_rgb(0xF2, 0xF5, 0xF8) }
    }
    /// Bars and panels.
    pub fn surface(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x11, 0x17, 0x1F) } else { Color32::WHITE }
    }
    /// Cards inside panels, rows, inputs.
    pub fn card(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x16, 0x1D, 0x27) } else { Color32::from_rgb(0xF7, 0xF9, 0xFB) }
    }
    /// Subtle fill for tracks and the device body.
    pub fn subtle(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x1B, 0x23, 0x2E) } else { Color32::from_rgb(0xE9, 0xEE, 0xF3) }
    }
    pub fn hover(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x20, 0x2A, 0x37) } else { Color32::from_rgb(0xEC, 0xF1, 0xF6) }
    }
    pub fn border(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x24, 0x2E, 0x3B) } else { Color32::from_rgb(0xD9, 0xE0, 0xE7) }
    }
    pub fn border_strong(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x36, 0x43, 0x53) } else { Color32::from_rgb(0xB5, 0xC0, 0xCC) }
    }
    pub fn text(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0xE6, 0xEC, 0xF3) } else { Color32::from_rgb(0x15, 0x1B, 0x23) }
    }
    pub fn muted(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x8D, 0x9A, 0xAA) } else { Color32::from_rgb(0x56, 0x62, 0x70) }
    }
    pub fn faint(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x5A, 0x66, 0x75) } else { Color32::from_rgb(0x95, 0x9F, 0xAB) }
    }
    /// Cyan: selection, the active tab, values.
    pub fn accent(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x22, 0xC8, 0xEE) } else { Color32::from_rgb(0x08, 0x8F, 0xB4) }
    }
    /// Dark cyan wash for selected things.
    pub fn accent_bg(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x0C, 0x2A, 0x36) } else { Color32::from_rgb(0xDD, 0xF4, 0xFA) }
    }
    /// Blue fill of the one main-action button.
    pub fn primary(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x1E, 0x88, 0xF5) } else { Color32::from_rgb(0x15, 0x74, 0xE0) }
    }
    pub fn good(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x3D, 0xD6, 0x8C) } else { Color32::from_rgb(0x12, 0x8A, 0x50) }
    }
}

/// Segoe UI (regular and semibold) from Windows, or Helvetica Neue from macOS, with egui's fonts as fallback for
/// symbols. Without them egui's built-in font is used.
pub fn install_fonts(ctx: &egui::Context) {
    let (regular, bold) = system_fonts();
    let mut fonts = egui::FontDefinitions::default();
    if let Some(regular) = regular {
        fonts.font_data.insert("system".into(), std::sync::Arc::new(regular));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "system".into());
    }
    let mut semi = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some(bold) = bold {
        fonts.font_data.insert("system-semibold".into(), std::sync::Arc::new(bold));
        semi.insert(0, "system-semibold".into());
    }
    fonts.families.insert(FontFamily::Name("semibold".into()), semi);
    ctx.set_fonts(fonts);
}

/// The system's regular and semibold fonts, if found.
#[cfg(not(target_os = "macos"))]
fn system_fonts() -> (Option<egui::FontData>, Option<egui::FontData>) {
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let load = |f: &str| std::fs::read(format!("{dir}\\Fonts\\{f}")).ok().map(egui::FontData::from_owned);
    (load("segoeui.ttf"), load("seguisb.ttf"))
}

/// The system's regular and medium/bold fonts, if found. Helvetica Neue keeps all its
/// styles in one file, in no documented order, so look for the right ones.
#[cfg(target_os = "macos")]
fn system_fonts() -> (Option<egui::FontData>, Option<egui::FontData>) {
    use ttf_parser::{Face, Weight, Width};
    let dir = "/System/Library/Fonts";
    let arial = |f: &str| std::fs::read(format!("{dir}/Supplemental/{f}")).ok().map(egui::FontData::from_owned);
    let neue = std::fs::read(format!("{dir}/HelveticaNeue.ttc")).ok();
    let style = |weights: &[Weight]| {
        let bytes = neue.as_ref()?;
        let faces = ttf_parser::fonts_in_collection(bytes).unwrap_or(1);
        let index = weights.iter().find_map(|w| (0..faces).find(|i| {
            Face::parse(bytes, *i).is_ok_and(|f| f.weight() == *w && f.width() == Width::Normal && !f.is_italic())
        }))?;
        let mut data = egui::FontData::from_owned(bytes.clone());
        data.index = index;
        Some(data)
    };
    (style(&[Weight::Normal]).or_else(|| arial("Arial.ttf")),
     style(&[Weight::Medium, Weight::SemiBold, Weight::Bold]).or_else(|| arial("Arial Bold.ttf")))
}

/// The semibold font at `size`.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Uppercase, semibold, slightly spaced text for titles and tabs.
pub fn caps(text: &str, size: f32, color: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(&text.to_uppercase(), 0.0, egui::TextFormat {
        font_id: bold(size),
        color,
        extra_letter_spacing: 0.6,
        ..Default::default()
    });
    job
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
            style.spacing.button_padding = vec2(12.0, 5.0 + TOUCH / 2.0);
            style.spacing.interact_size.y = 30.0 + TOUCH;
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
            v.extreme_bg_color = pal.card();
            v.text_edit_bg_color = Some(pal.card());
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
            v.widgets.inactive.weak_bg_fill = pal.card();
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border());
            v.widgets.hovered.bg_fill = pal.hover();
            v.widgets.hovered.weak_bg_fill = pal.hover();
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.border_strong());
            v.widgets.active.bg_fill = pal.accent_bg();
            v.widgets.active.weak_bg_fill = pal.accent_bg();
            v.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent());
            v.widgets.open.bg_fill = pal.card();
            v.widgets.open.weak_bg_fill = pal.card();
            v.widgets.open.bg_stroke = Stroke::new(1.0, pal.accent());
            style.visuals = v;
        });
    }
}

// ------------------------------------------------------------------ helpers

/// The one accent-filled button for a view's main action.
pub fn primary(ui: &Ui, text: &str) -> egui::Button<'static> {
    let pal = Pal::of(ui);
    egui::Button::new(egui::RichText::new(text.to_string()).color(Color32::WHITE).font(bold(14.0)))
        .fill(pal.primary())
        .stroke(Stroke::NONE)
}

pub fn danger(text: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.to_string()).color(Color32::WHITE)).fill(RED).stroke(Stroke::NONE)
}

/// A flat card: surface, hairline border, rounded.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = Pal::of(ui);
    egui::Frame::new()
        .fill(pal.card())
        .stroke(Stroke::new(1.0, pal.border()))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Fill the rest of `ui` without letting content that is too wide resize it: a side
/// panel remembers its content's width, so it would grow a little every frame.
pub fn keep_size(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let rect = ui.available_rect_before_wrap();
    add(&mut ui.new_child(egui::UiBuilder::new().max_rect(rect)));
    ui.advance_cursor_after_rect(rect);
}

/// A small caption above a group of controls.
pub fn section(ui: &mut Ui, text: &str) {
    let c = Pal::of(ui).muted();
    ui.label(caps(text, 11.5, c));
}

/// Extra height of things to press, for fingers.
pub const TOUCH: f32 = if cfg!(target_os = "android") { 10.0 } else { 0.0 };

/// Underlined uppercase tabs across the full width, like browser-less app tabs.
/// Returns true when the value changed.
pub fn tabs<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let pal = Pal::of(ui);
    let h = 38.0;
    let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter().clone();
    p.hline(full.x_range(), full.bottom() - 0.5, Stroke::new(1.0, pal.border()));
    let mut x = full.left();
    let mut changed = false;
    for (i, (val, label)) in options.iter().enumerate() {
        let on = *value == *val;
        let g = ui.painter().layout_job(caps(label, 12.5, if on { pal.text() } else { pal.muted() }));
        let w = g.size().x + 28.0;
        let r = Rect::from_min_size(egui::pos2(x, full.top()), vec2(w, h));
        x += w;
        let resp = ui.interact(r, ui.id().with(("tab", *label, i)), Sense::click());
        let color = if on { pal.text() } else if resp.hovered() { pal.text() } else { pal.muted() };
        let g = ui.painter().layout_job(caps(label, 12.5, color));
        p.galley(egui::pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, color);
        if on {
            let bar = Rect::from_min_max(egui::pos2(r.left() + 6.0, r.bottom() - 2.0), egui::pos2(r.right() - 6.0, r.bottom()));
            p.rect_filled(bar, 1.0, pal.accent());
        }
        if resp.clicked() && !on {
            *value = val.clone();
            changed = true;
        }
    }
    changed
}

/// An on/off switch with a label to its right. Returns the response of the whole row.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let pal = Pal::of(ui);
    let g = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(14.0), pal.text());
    let sw = vec2(36.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(sw.x + 8.0 + g.size().x, 24.0 + TOUCH), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let track = Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - sw.y / 2.0), sw);
    let off_fill = if resp.hovered() { pal.border_strong() } else { pal.border() };
    let fill = lerp_color(off_fill, pal.accent(), t);
    let p = ui.painter();
    p.rect_filled(track, sw.y / 2.0, fill);
    let knob_x = egui::lerp(track.left() + 10.0..=track.right() - 10.0, t);
    p.circle_filled(egui::pos2(knob_x, track.center().y), 7.0, Color32::WHITE);
    p.galley(egui::pos2(track.right() + 8.0, rect.center().y - g.size().y / 2.0), g, pal.text());
    resp
}

/// A small sun, for brightness.
pub fn sun_icon(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
    let c = r.center();
    let p = ui.painter();
    p.circle_stroke(c, 4.0, Stroke::new(1.5, color));
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c + d * 6.5, c + d * 9.5], Stroke::new(1.5, color));
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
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
    let h = 28.0 + TOUCH;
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
    let h = 28.0 + TOUCH;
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
    Back,
    Up,
    Down,
    Close,
}

fn paint_icon(p: &Painter, icon: Icon, c: Pos2, s: f32, color: Color32) {
    let st = Stroke::new(1.6, color);
    let pt = |x: f32, y: f32| egui::pos2(c.x + x * s, c.y + y * s);
    match icon {
        Icon::Back => { p.line_segment([pt(0.2, -0.45), pt(-0.25, 0.0)], st); p.line_segment([pt(-0.25, 0.0), pt(0.2, 0.45)], st); }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_content_does_not_grow_a_panel() {
        let ctx = egui::Context::default();
        let mut widths = Vec::new();
        for _ in 0..5 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                let r = egui::SidePanel::right("p").default_width(460.0).show(ctx, |ui| keep_size(ui, |ui| {
                    ui.allocate_space(vec2(ui.available_width() + 50.0, 10.0));
                }));
                widths.push(r.response.rect.width());
            });
        }
        assert!(widths.iter().all(|w| (w - widths[0]).abs() < 0.5), "{widths:?}");
    }
}
