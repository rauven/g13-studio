//! The interactive G13 picture: the real device outline (traced from a line
//! drawing), live key presses, stick position, the LCD and every mapping.

use crate::g13_art::*;
use crate::theme::Pal;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind};
use g13_core::keys::G13Key::{self, *};
use g13_core::model::Profile;
use std::collections::HashSet;
use std::sync::OnceLock;

/// Space for the stick and thumb callouts to the right of the device.
const CALLOUT_X: f32 = ART_W + 24.0;
const CALLOUT_W: f32 = 210.0;
const CALLOUT_H: f32 = 32.0;
/// Size of the picture at scale 1.
pub const W: f32 = CALLOUT_X + CALLOUT_W;
pub const H: f32 = ART_H;

pub struct PictureInput<'a> {
    pub profile: &'a Profile,
    pub bank: usize,
    /// Bank in use on the G13, when this profile is the active one.
    pub live_bank: Option<usize>,
    pub pressed: &'a HashSet<G13Key>,
    pub stick: (u8, u8),
    pub stick_center: Option<(u8, u8)>,
    pub selected: Option<G13Key>,
    /// A key hovered elsewhere (the key list), drawn as if hovered here.
    pub highlight: Option<G13Key>,
}

#[derive(Default)]
pub struct PictureOutput {
    pub clicked: Option<G13Key>,
    pub double_clicked: Option<G13Key>,
    pub hovered: Option<G13Key>,
}

/// The callouts: which key, its tag, and the point on the device it points to.
fn callouts() -> [(G13Key, &'static str, (f32, f32)); 7] {
    let ring = STICK_RING_RECT;
    let (cx, cy) = (ring[0] + ring[2] / 2.0, ring[1] + ring[3] / 2.0);
    let centroid = |k: G13Key| {
        let pts = FACES.iter().find(|(f, _)| *f == k).map(|(_, p)| *p).unwrap_or(&[]);
        let n = pts.len().max(1) as f32;
        (pts.iter().map(|p| p.0).sum::<f32>() / n, pts.iter().map(|p| p.1).sum::<f32>() / n)
    };
    [
        (StickUp, "Up", (cx, ring[1] + 4.0)),
        (StickPress, "Press", (cx, cy)),
        (StickLeft, "Left", (ring[0] + 4.0, cy)),
        (StickRight, "Right", (ring[0] + ring[2] - 4.0, cy)),
        (ThumbLeft, "Thumb", centroid(ThumbLeft)),
        (StickDown, "Down", (cx, ring[1] + ring[3] - 4.0)),
        (ThumbDown, "Thumb", centroid(ThumbDown)),
    ]
}

/// Draws the picture, scaled to fit the space it's given.
pub fn picture(ui: &mut egui::Ui, inp: &PictureInput) -> PictureOutput {
    let pal = Pal::of(ui);
    let avail = ui.available_size();
    let scale = (avail.x / W).min(avail.y / H).clamp(0.2, 2.0);
    let size = vec2(W * scale, H * scale);
    let (outer, _) = ui.allocate_exact_size(vec2(avail.x, avail.y.max(size.y)), Sense::hover());
    let o = outer.center() - size / 2.0;
    let painter = ui.painter_at(outer.expand(4.0));
    let at = |x: f32, y: f32| pos2(o.x + x * scale, o.y + y * scale);
    let rect = |r: [f32; 4]| Rect::from_min_size(at(r[0], r[1]), vec2(r[2] * scale, r[3] * scale));
    let mut out = PictureOutput::default();

    // The device itself.
    let art = art_texture(ui.ctx(), pal);
    painter.image(art.id(), Rect::from_min_size(o, vec2(ART_W, ART_H) * scale),
                  Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

    // LCD: what the G13's screen shows, in this bank's backlight colour.
    let lcd = rect(LCD_RECT).shrink(1.5 * scale);
    let (tex, back) = lcd_texture(ui.ctx(), &inp.profile.name, inp.bank, inp.profile.colors[inp.bank.min(2)]);
    painter.rect_filled(lcd, 2.0 * scale, back);
    let img_h = lcd.width() * 43.0 / 160.0;
    let img = Rect::from_center_size(lcd.center(), vec2(lcd.width(), img_h.min(lcd.height())));
    painter.image(tex.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

    let names = scale >= 0.45;
    let interact = |r: Rect, key: G13Key, salt: &str, out: &mut PictureOutput| {
        let resp = ui.interact(r, ui.id().with(("g13key", key, salt)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            out.clicked = Some(key);
        }
        if resp.double_clicked() || resp.secondary_clicked() {
            out.double_clicked = Some(key);
        }
        if resp.hovered() {
            out.hovered = Some(key);
        }
        if let Some(m) = inp.profile.mapping(inp.bank, key) {
            resp.clone().on_hover_text(format!("{} — {}", key.name(), m.display_name()));
        }
        resp
    };

    // G-keys and thumb buttons: their top faces, with the mapping written on them.
    for (key, pts) in FACES {
        let poly: Vec<Pos2> = pts.iter().map(|p| at(p.0, p.1)).collect();
        let bb = Rect::from_points(&poly);
        let resp = interact(bb.expand(4.0 * scale), *key, "face", &mut out);
        let pressed = inp.pressed.contains(key);
        let selected = inp.selected == Some(*key);
        let mapping = inp.profile.mapping(inp.bank, *key);
        let c = bb.center();
        let grow = |f: f32| poly.iter().map(|p| c + (*p - c) * f).collect::<Vec<_>>();
        if selected && !pressed {
            for (i, a) in [(1.10, 70u8), (1.16, 34), (1.22, 14)] {
                let ac = pal.accent();
                painter.add(egui::Shape::closed_line(grow(i), Stroke::new(2.0 * scale.max(0.6),
                    Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), a))));
            }
        }
        let fill = if pressed {
            pal.accent()
        } else if selected {
            pal.accent_bg()
        } else if resp.hovered() || inp.highlight == Some(*key) {
            pal.hover()
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if selected {
            Stroke::new(1.5, pal.accent())
        } else if inp.highlight == Some(*key) || resp.hovered() {
            Stroke::new(1.0, pal.border_strong())
        } else {
            Stroke::NONE
        };
        painter.add(egui::Shape::convex_polygon(poly.clone(), fill, stroke));
        let name_c = if pressed {
            Color32::WHITE
        } else if selected {
            pal.accent()
        } else if mapping.is_some() {
            pal.text()
        } else {
            pal.faint()
        };
        let tag_c = if pressed { Color32::WHITE } else { pal.muted() };
        let inner = bb.shrink(3.0 * scale);
        let thumb = matches!(key, ThumbLeft | ThumbDown);
        match mapping {
            _ if thumb => {}
            Some(m) if names => {
                let tag = ui.painter().layout_no_wrap(short(*key).to_string(), FontId::proportional((8.5 * scale).max(7.0)), tag_c);
                let tag_h = tag.size().y;
                painter.galley(inner.left_top(), tag, tag_c);
                let area = Rect::from_min_max(pos2(inner.left(), inner.top() + tag_h - 1.0), inner.max);
                fit_text(ui, &painter, &m.display_name(), area, (13.5 * scale).max(8.0), name_c);
            }
            _ => {
                painter.text(c, Align2::CENTER_CENTER, short(*key), FontId::proportional((11.0 * scale).max(7.5)), name_c);
            }
        }
    }

    // Small buttons above the keys.
    let small = [(BD, BD_RECT), (L1, L1_RECT), (L2, L2_RECT), (L3, L3_RECT), (L4, L4_RECT),
                 (M1, M1_RECT), (M2, M2_RECT), (M3, M3_RECT), (MR, MR_RECT)];
    for (key, r) in small {
        let kr = rect(r);
        let resp = interact(kr.expand(3.0 * scale), key, "button", &mut out);
        let pressed = inp.pressed.contains(&key);
        let selected = inp.selected == Some(key);
        let is_edit_bank = key.bank_index() == Some(inp.bank);
        let is_live_bank = key.bank_index().is_some() && key.bank_index() == inp.live_bank;
        let mapped = inp.profile.mapping(inp.bank, key).is_some() || key.bank_index().is_some();
        let round = key == BD;
        let rad = if round { kr.width() / 2.0 } else { 3.0 * scale };
        let (fill, stroke) = if pressed {
            (pal.accent(), Stroke::NONE)
        } else if selected {
            (pal.accent_bg(), Stroke::new(1.5, pal.accent()))
        } else if is_edit_bank {
            (pal.accent_bg(), Stroke::new(1.0, pal.accent()))
        } else if resp.hovered() || inp.highlight == Some(key) {
            (pal.hover(), Stroke::new(1.0, pal.border_strong()))
        } else {
            (Color32::TRANSPARENT, Stroke::NONE)
        };
        painter.rect(kr, rad, fill, stroke, StrokeKind::Inside);
        let c = if pressed { Color32::WHITE } else if selected || is_edit_bank { pal.accent() } else if mapped { pal.text() } else { pal.faint() };
        if !round {
            painter.text(kr.center(), Align2::CENTER_CENTER, key.name(), FontId::proportional((kr.height() * 0.72).max(7.0)), c);
        }
        if is_live_bank && !pressed {
            let bar = Rect::from_min_size(pos2(kr.left() + kr.width() * 0.3, kr.bottom() + 2.0 * scale), vec2(kr.width() * 0.4, 2.0 * scale));
            painter.rect_filled(bar, 1.0, pal.accent());
        }
    }

    // Stick: live position and the deadzone.
    let ring = rect(STICK_RING_RECT);
    let sc = rect(STICK_RECT).center();
    let sr = ring.width().min(ring.height()) / 2.0;
    let sresp = interact(Rect::from_center_size(sc, vec2(sr * 2.0, sr * 2.0)), StickPress, "stick", &mut out);
    let pressed = inp.pressed.contains(&StickPress);
    if inp.selected == Some(StickPress) || sresp.hovered() || inp.highlight == Some(StickPress) {
        painter.circle_stroke(sc, sr * 0.95, Stroke::new(1.5, if inp.selected == Some(StickPress) { pal.accent() } else { pal.border_strong() }));
    }
    if pressed {
        painter.circle(sc, sr * 0.45, pal.accent(), Stroke::NONE);
    }

    // Callouts for the stick directions and thumb buttons, like Logitech's software.
    let list: Vec<_> = callouts().into_iter().filter(|(k, _, _)| inp.profile.has_key(*k)).collect();
    let total = list.len() as f32 * (CALLOUT_H + 10.0) - 10.0;
    let top = (sc.y - o.y) / scale - total / 2.0;
    for (i, (key, tag, target)) in list.into_iter().enumerate() {
        let r = [CALLOUT_X, top + i as f32 * (CALLOUT_H + 10.0), CALLOUT_W, CALLOUT_H];
        let kr = rect(r);
        let resp = interact(kr, key, "callout", &mut out);
        let pressed = inp.pressed.contains(&key);
        let selected = inp.selected == Some(key);
        let mapping = inp.profile.mapping(inp.bank, key);
        let line_c = if selected || pressed { pal.accent() } else { pal.border_strong() };
        let from = pos2(kr.left(), kr.center().y);
        let elbow = pos2(at(ART_W + 6.0, 0.0).x, from.y);
        painter.line_segment([from, elbow], Stroke::new(1.0, line_c));
        painter.line_segment([elbow, at(target.0, target.1)], Stroke::new(1.0, line_c));
        let (fill, stroke) = if pressed {
            (pal.accent(), Stroke::new(1.0, pal.accent()))
        } else if selected {
            (pal.accent_bg(), Stroke::new(1.5, pal.accent()))
        } else if resp.hovered() || inp.highlight == Some(key) {
            (pal.hover(), Stroke::new(1.0, pal.border_strong()))
        } else {
            (pal.card(), Stroke::new(1.0, if mapping.is_some() { pal.border_strong() } else { pal.border() }))
        };
        painter.rect(kr, 6.0 * scale, fill, stroke, StrokeKind::Inside);
        let tag_c = if pressed { Color32::WHITE } else { pal.muted() };
        let name_c = if pressed { Color32::WHITE } else if selected { pal.accent() } else if mapping.is_some() { pal.text() } else { pal.faint() };
        let mut x = kr.left() + 9.0 * scale;
        if key.is_stick_direction() && inp.profile.stick_use(key).is_none() {
            let c = pos2(x + 4.0 * scale, kr.center().y);
            let s = 4.5 * scale;
            let pts = match key {
                StickUp => [c + vec2(0.0, -s), c + vec2(-s, s * 0.7), c + vec2(s, s * 0.7)],
                StickDown => [c + vec2(0.0, s), c + vec2(-s, -s * 0.7), c + vec2(s, -s * 0.7)],
                StickLeft => [c + vec2(-s, 0.0), c + vec2(s * 0.7, -s), c + vec2(s * 0.7, s)],
                _ => [c + vec2(s, 0.0), c + vec2(-s * 0.7, -s), c + vec2(-s * 0.7, s)],
            };
            painter.add(egui::Shape::convex_polygon(pts.to_vec(), tag_c, Stroke::NONE));
            x += 16.0 * scale;
        } else {
            let tag = if key == StickUp { "Stick" } else { tag };
            let g = ui.painter().layout_no_wrap(tag.to_string(), FontId::proportional((10.5 * scale).max(8.0)), tag_c);
            let w = g.size().x;
            painter.galley(pos2(x, kr.center().y - g.size().y / 2.0), g, tag_c);
            x += w + 8.0 * scale;
        }
        let text = mapping.map(|m| m.display_name()).unwrap_or_else(|| if key.is_stick_direction() { tag.to_string() } else { String::new() });
        let text = inp.profile.stick_use(key).map_or(text, String::from);
        let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional((13.0 * scale).max(8.5)), name_c);
        job.wrap.max_width = (kr.right() - 8.0 * scale - x).max(8.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        let g = ui.painter().layout_job(job);
        painter.galley(pos2(x, kr.center().y - g.size().y / 2.0), g, name_c);
    }

    // Live stick under the callouts: where the stick is, the deadzone it must leave,
    // and which directions are on.
    let area_top = top + total + 22.0;
    let r = ((H - 8.0 - area_top) / 2.0).min(CALLOUT_W / 2.0 - 4.0);
    if r > 30.0 {
        let c = at(CALLOUT_X + CALLOUT_W / 2.0, area_top + r);
        let rr = r * scale;
        painter.circle(c, rr, pal.card(), Stroke::new(1.0, pal.border_strong()));
        let faint = Stroke::new(1.0, pal.border());
        // Every section of the stick, clockwise from up.
        let around = [StickUp, StickUpRight, StickRight, StickDownRight, StickDown, StickDownLeft, StickLeft, StickUpLeft];
        let buttons = inp.profile.stick() == g13_core::model::StickMode::Buttons;
        let half = if inp.profile.has_key(StickUpRight) { 22.5f32 } else { 45.0 };
        for (i, key) in around.into_iter().enumerate().filter(|(_, k)| buttons && inp.profile.has_key(*k)) {
            let turned = |degrees: f32| {
                let a = (i as f32 * 45.0 + degrees).to_radians();
                vec2(a.sin(), -a.cos())
            };
            painter.line_segment([c, c + turned(half) * rr], faint);
            // A wedge at the rim, lit while the section is pressed; click it to edit.
            let dir = turned(0.0);
            let resp = interact(Rect::from_center_size(c + dir * (rr - 12.0 * scale), vec2(30.0, 30.0) * scale), key, "section", &mut out);
            let side = vec2(-dir.y, dir.x);
            let base = c + dir * (rr - 14.0 * scale);
            let pts = vec![c + dir * (rr - 4.0 * scale), base + side * 7.0 * scale, base - side * 7.0 * scale];
            let lit = inp.pressed.contains(&key) || inp.selected == Some(key) || resp.hovered();
            painter.add(egui::Shape::convex_polygon(pts, if lit { pal.accent() } else { pal.border_strong() }, Stroke::NONE));
        }
        let (cx, cy) = inp.stick_center.unwrap_or((128, 128));
        let dz = inp.profile.deadzone() as f32 / 128.0 * rr;
        let ac = pal.accent();
        painter.circle(c, dz, Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 22), Stroke::new(1.0, pal.accent()));
        let mut pos = vec2(inp.stick.0 as f32 - cx as f32, inp.stick.1 as f32 - cy as f32) / 128.0 * rr;
        if pos.length() > rr - 10.0 * scale {
            pos = pos.normalized() * (rr - 10.0 * scale);
        }
        let outside = pos.length() > dz;
        let press = inp.pressed.contains(&StickPress);
        let head = if press || outside { pal.accent() } else { pal.text() };
        painter.line_segment([c, c + pos], Stroke::new(1.5, head));
        painter.circle(c + pos, 9.0 * scale, if press { pal.accent() } else { pal.surface() }, Stroke::new(2.0, head));
    }
    out
}

fn short(k: G13Key) -> &'static str {
    match k {
        ThumbLeft | ThumbDown => "",
        k => k.name(),
    }
}

/// Write `text` centred in `area` on up to two lines, as large as fits without
/// splitting a word (down to 70 %), shortened with "…" if it still doesn't fit.
fn fit_text(ui: &egui::Ui, painter: &egui::Painter, text: &str, area: Rect, base: f32, color: Color32) {
    let wrap_w = area.width();
    let layout = |size: f32| {
        let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(size), color, wrap_w);
        job.wrap.max_rows = 2;
        job.wrap.overflow_character = Some('…');
        job.halign = egui::Align::Center;
        ui.painter().layout_job(job)
    };
    let fits_words = |size: f32| text.split_whitespace()
        .all(|w| ui.painter().layout_no_wrap(w.to_string(), FontId::proportional(size), color).size().x <= wrap_w);
    let mut g = None;
    for f in [1.0, 0.9, 0.8, 0.7] {
        let s = base * f;
        if fits_words(s) {
            let gl = layout(s);
            if !gl.elided && gl.size().y <= area.height() + 2.0 {
                g = Some(gl);
                break;
            }
        }
    }
    let g = g.unwrap_or_else(|| layout(base * 0.7));
    let top = area.center().y - g.size().y / 2.0;
    painter.galley(pos2(area.center().x, top), g, color);
}

/// The traced drawing (R: body, G: lines, B: palm rest) in this theme's colours.
fn art_texture(ctx: &egui::Context, pal: Pal) -> egui::TextureHandle {
    let id = egui::Id::new(("g13-art", pal.dark));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    static ART: OnceLock<image::RgbaImage> = OnceLock::new();
    let art = ART.get_or_init(|| {
        image::load_from_memory(include_bytes!("../assets/g13.png")).expect("bundled picture").to_rgba8()
    });
    let (shell, palm, line) = if pal.dark {
        ([0x18, 0x1F, 0x29], [0x13, 0x19, 0x21], [0x4A, 0x58, 0x69])
    } else {
        ([0xE6, 0xEB, 0xF1], [0xDC, 0xE2, 0xE9], [0x8E, 0x9A, 0xA8])
    };
    let mix = |a: [u8; 3], b: [u8; 3], t: f32| -> [f32; 3] {
        [0, 1, 2].map(|i| a[i] as f32 + (b[i] as f32 - a[i] as f32) * t)
    };
    let pixels = art.pixels().map(|p| {
        let [body, ln, pm, _] = p.0;
        let fill = mix(shell, palm, pm as f32 / 255.0);
        let fill = [fill[0] as u8, fill[1] as u8, fill[2] as u8];
        let c = mix(fill, line, ln as f32 / 255.0);
        Color32::from_rgba_unmultiplied(c[0] as u8, c[1] as u8, c[2] as u8, body)
    }).collect();
    let img = egui::ColorImage::new([art.width() as usize, art.height() as usize], pixels);
    let tex = ctx.load_texture("g13-art", img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// The LCD as the G13 shows it, as a texture: dark pixels on the backlight colour.
/// Also returns the backlight colour. Cached until the name, bank or colour changes.
fn lcd_texture(ctx: &egui::Context, name: &str, bank: usize, color: [u8; 3]) -> (egui::TextureHandle, Color32) {
    type Cached = (String, usize, [u8; 3], egui::TextureHandle, Color32);
    let id = egui::Id::new("lcd-preview");
    if let Some((n, b, c, t, bg)) = ctx.data(|d| d.get_temp::<Cached>(id)) {
        if n == name && b == bank && c == color {
            return (t, bg);
        }
    }
    let canvas = g13_platform::lcd::profile_screen(name, bank);
    // A backlight that is off or very dark still needs to read as a screen.
    let lum = color[0] as u32 * 3 + color[1] as u32 * 6 + color[2] as u32;
    let back = if lum < 600 { [0x8A, 0x96, 0xA4] } else { color };
    let bg = Color32::from_rgb(back[0], back[1], back[2]);
    let on = Color32::from_rgb(back[0] / 8, back[1] / 8, back[2] / 8);
    let (w, h) = (g13_platform::lcd::WIDTH, g13_platform::lcd::HEIGHT);
    let mut img = egui::ColorImage::new([w, h], vec![bg; w * h]);
    for y in 0..h {
        for x in 0..w {
            if canvas.get(x, y) {
                img.pixels[y * w + x] = on;
            }
        }
    }
    let tex = ctx.load_texture("lcd-preview", img, egui::TextureOptions::NEAREST);
    ctx.data_mut(|d| d.insert_temp::<Cached>(id, (name.to_string(), bank, color, tex.clone(), bg)));
    (tex, bg)
}
