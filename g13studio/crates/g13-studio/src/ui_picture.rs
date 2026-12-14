//! The interactive G13 picture: live key presses, stick position, mappings.

use crate::theme::Pal;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind};
use g13_core::keys::G13Key::{self, *};
use g13_core::model::Profile;
use std::collections::HashSet;

/// Size of the picture at scale 1.
pub const W: f32 = 634.0;
pub const H: f32 = 452.0;
/// The stick cluster sits right against the keypad: its left column starts just past
/// G22 and below G19.
const STICK: (f32, f32) = (476.0, 346.0);
const STICK_R: f32 = 34.0;
/// Size of the labelled boxes around the stick.
const TAG_W: f32 = 88.0;
const TAG_H: f32 = 24.0;

/// Key rectangles in design units (x, y, w, h) and their short label.
fn layout() -> Vec<(G13Key, [f32; 4], &'static str)> {
    let mut v = Vec::new();
    let rows: [(&[G13Key], f32); 4] = [
        (&[G1, G2, G3, G4, G5, G6, G7], 0.0),
        (&[G8, G9, G10, G11, G12, G13, G14], 0.0),
        (&[G15, G16, G17, G18, G19], 1.0),
        (&[G20, G21, G22], 2.0),
    ];
    for (r, (keys, off)) in rows.iter().enumerate() {
        for (c, k) in keys.iter().enumerate() {
            v.push((*k, [24.0 + (c as f32 + off) * 62.0, 166.0 + r as f32 * 56.0, 56.0, 50.0], k.name()));
        }
    }
    v.push((BD, [104.0, 92.0, 46.0, 24.0], "BD"));
    for (i, k) in [L1, L2, L3, L4].iter().enumerate() {
        v.push((*k, [162.0 + i as f32 * 60.0, 92.0, 54.0, 24.0], k.name()));
    }
    for (i, k) in [M1, M2, M3, MR].iter().enumerate() {
        v.push((*k, [162.0 + i as f32 * 60.0, 124.0, 54.0, 28.0], k.name()));
    }
    // Around the stick, like callouts: each direction, the press and both thumb buttons
    // get a box showing what they do.
    let (sx, sy) = STICK;
    // Three columns of boxes: left, centre (over and under the stick) and right.
    let (r, gap) = (STICK_R, 6.0);
    let mid = sx - TAG_W / 2.0;
    let left = mid - gap - TAG_W;
    let right = mid + TAG_W + gap;
    v.push((StickUp, [mid, sy - r - gap - TAG_H, TAG_W, TAG_H], "Up"));
    v.push((StickDown, [mid, sy + r + gap, TAG_W, TAG_H], "Down"));
    v.push((StickLeft, [left, sy - TAG_H / 2.0, TAG_W, TAG_H], "Left"));
    v.push((StickRight, [right, sy - TAG_H / 2.0, TAG_W, TAG_H], "Right"));
    v.push((StickPress, [right, sy - r - gap - TAG_H, TAG_W, TAG_H], "Press"));
    v.push((ThumbLeft, [left, sy + r + gap, TAG_W, TAG_H], "Thumb"));
    v.push((ThumbDown, [mid, sy + r + gap * 2.0 + TAG_H, TAG_W, TAG_H], "Thumb"));
    v
}

pub struct PictureInput<'a> {
    pub profile: &'a Profile,
    pub bank: usize,
    /// Bank in use on the G13, when this profile is the active one.
    pub live_bank: Option<usize>,
    pub pressed: &'a HashSet<G13Key>,
    pub stick: (u8, u8),
    pub stick_center: Option<(u8, u8)>,
    pub selected: Option<G13Key>,
}

#[derive(Default)]
pub struct PictureOutput {
    pub clicked: Option<G13Key>,
    pub double_clicked: Option<G13Key>,
}

/// Draws the picture, scaled to fit the space it's given.
pub fn picture(ui: &mut egui::Ui, inp: &PictureInput) -> PictureOutput {
    let pal = Pal::of(ui);
    let avail = ui.available_size();
    let scale = (avail.x / W).min(avail.y / H).clamp(0.25, 1.9);
    let size = vec2(W * scale, H * scale);
    let (outer, _) = ui.allocate_exact_size(vec2(avail.x, avail.y.max(size.y)), Sense::hover());
    let o = outer.center() - size / 2.0;
    let body = Rect::from_min_size(o, size);
    let painter = ui.painter_at(outer.expand(4.0));
    let rect = |r: [f32; 4]| Rect::from_min_size(pos2(o.x + r[0] * scale, o.y + r[1] * scale), vec2(r[2] * scale, r[3] * scale));
    let font = |s: f32| FontId::proportional(s * scale.min(1.25));
    let mut out = PictureOutput::default();

    // Body: the LCD housing on top, the keypad, and the stick wing, drawn as one shape.
    let _ = body;
    let shell = if pal.dark { Color32::from_rgb(0x16, 0x1D, 0x26) } else { Color32::from_rgb(0xE2, 0xE8, 0xEF) };
    let at = |x: f32, y: f32| pos2(o.x + x * scale, o.y + y * scale);
    // The LCD housing widens towards the keypad, like the real one.
    painter.add(egui::Shape::convex_polygon(
        vec![at(152.0, 24.0), at(436.0, 24.0), at(446.0, 160.0), at(112.0, 160.0)], shell, Stroke::NONE));
    painter.rect_filled(rect([152.0, 0.0, 284.0, 56.0]), 24.0 * scale, shell);
    let keypad = [0.0, 150.0, 470.0, 248.0];
    let wing = [204.0, 268.0, 430.0, 184.0];
    painter.rect_filled(rect(keypad), 26.0 * scale, shell);
    painter.rect_filled(rect(wing), 26.0 * scale, shell);
    // Round the inside corners where the parts meet.
    let bg = pal.bg();
    let fillet = |p: Pos2, dx: f32, dy: f32| {
        let r = 18.0 * scale;
        let q = p + vec2(dx * r, dy * r);
        painter.rect_filled(Rect::from_two_pos(p, q), 0.0, shell);
        painter.circle_filled(q, r, bg);
    };
    fillet(at(keypad[0] + keypad[2], wing[1]), 1.0, -1.0);
    fillet(at(wing[0], keypad[1] + keypad[3]), -1.0, 1.0);
    // LCD: what the G13's screen shows, tinted by this bank's backlight colour.
    let lcd = rect([168.0, 16.0, 240.0, 64.5]);
    let bezel = lcd.expand(5.0 * scale);
    painter.rect(bezel, 8.0 * scale, if pal.dark { Color32::from_rgb(0x0A, 0x0E, 0x13) } else { Color32::from_rgb(0x2A, 0x31, 0x3A) },
                 Stroke::NONE, StrokeKind::Inside);
    let tex = lcd_texture(ui.ctx(), &inp.profile.name, inp.bank, inp.profile.colors[inp.bank.min(2)]);
    painter.image(tex.id(), lcd, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    // Too small to read names on the keys: show just the key, names stay in tooltips.
    // Names need some room; below this the key shows only its own name (tooltips still tell).
    let show_names = scale >= 0.5;
    let min_font = |s: f32, min: f32| FontId::proportional((s * scale.min(1.25)).max(min));

    for (key, r, label) in layout() {
        let kr = rect(r);
        let resp = ui.interact(kr, ui.id().with(("g13key", key)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            out.clicked = Some(key);
        }
        if resp.double_clicked() || resp.secondary_clicked() {
            out.double_clicked = Some(key);
        }
        let pressed = inp.pressed.contains(&key);
        let selected = Some(key) == inp.selected;
        let is_live_bank = key.bank_index().is_some() && key.bank_index() == inp.live_bank;
        let is_edit_bank = key.bank_index() == Some(inp.bank);
        let mapping = inp.profile.mapping(inp.bank, key);
        let mapped = mapping.is_some() || key.bank_index().is_some();

        let (fill, stroke) = if pressed {
            (pal.accent(), Stroke::new(1.0, pal.accent()))
        } else if selected {
            (pal.accent_bg(), Stroke::new(2.0, pal.accent()))
        } else if is_edit_bank {
            (pal.accent_bg(), Stroke::new(1.0, pal.border_strong()))
        } else if resp.hovered() {
            (pal.hover(), Stroke::new(1.0, pal.border_strong()))
        } else {
            (keycap(pal), Stroke::new(1.0, if mapped { pal.border_strong() } else { pal.border() }))
        };
        if selected && !pressed {
            // A soft glow around the selected key.
            for (i, a) in [(3.0, 50u8), (6.0, 26), (9.0, 12)] {
                let c = pal.accent();
                painter.rect(kr.expand(i * scale * 0.6), (7.0 + i) * scale, Color32::TRANSPARENT,
                             Stroke::new(2.0 * scale, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)), StrokeKind::Outside);
            }
        }
        painter.rect(kr, 7.0 * scale, fill, stroke, StrokeKind::Inside);

        // Mapped keys read in full text colour; unmapped keys are faint.
        let name_c = if pressed {
            Color32::WHITE
        } else if selected || is_edit_bank {
            pal.accent()
        } else if mapped {
            pal.text()
        } else {
            pal.faint()
        };
        let big = r[2] >= 50.0 && r[3] >= 40.0;
        if big {
            match mapping {
                Some(m) if show_names => {
                    painter.text(kr.left_top() + vec2(6.0, 3.0) * scale, Align2::LEFT_TOP, label, min_font(10.0, 8.5),
                                 if pressed { Color32::WHITE } else { pal.muted() });
                    // The name, centred on up to two lines: use the largest size where it fits
                    // without splitting a word, else the smallest size, shortened with "…".
                    let name = m.display_name();
                    let wrap_w = kr.width() - 8.0 * scale;
                    let base = 12.0 * scale.min(1.25);
                    let layout = |size: f32| {
                        let mut job = egui::text::LayoutJob::simple(name.clone(), FontId::proportional(size), name_c, wrap_w);
                        job.wrap.max_rows = 2;
                        job.wrap.overflow_character = Some('…');
                        job.halign = egui::Align::Center;
                        ui.painter().layout_job(job)
                    };
                    let fits = |size: f32| {
                        name.split_whitespace().all(|w| {
                            ui.painter().layout_no_wrap(w.to_string(), FontId::proportional(size), name_c).size().x <= wrap_w
                        })
                    };
                    let mut g = None;
                    for f in [1.0, 0.92, 0.84, 0.76] {
                        let size = base * f;
                        if fits(size) {
                            let gl = layout(size);
                            if !gl.elided {
                                g = Some(gl);
                                break;
                            }
                        }
                    }
                    let g = g.unwrap_or_else(|| layout(base * 0.76));
                    // Under the key's own name, centred in the space left.
                    let room_top = kr.top() + 16.0 * scale;
                    let top = (room_top + (kr.bottom() - room_top - g.size().y) / 2.0).max(room_top - 2.0 * scale);
                    painter.galley(pos2(kr.center().x, top), g, name_c);
                }
                _ => {
                    painter.text(kr.center(), Align2::CENTER_CENTER, label, font(12.5), name_c);
                }
            }
        } else if r[2] == TAG_W && r[3] == TAG_H {
            // Stick and thumb boxes: what it's for on the left, its mapping filling the rest.
            let tag_c = if pressed { Color32::WHITE } else { pal.muted() };
            let mut x = kr.left() + 7.0 * scale;
            if key.is_stick_direction() {
                let c = pos2(x + 4.0 * scale, kr.center().y);
                let s = 4.0 * scale;
                let pts = match key {
                    StickUp => [c + vec2(0.0, -s), c + vec2(-s, s * 0.7), c + vec2(s, s * 0.7)],
                    StickDown => [c + vec2(0.0, s), c + vec2(-s, -s * 0.7), c + vec2(s, -s * 0.7)],
                    StickLeft => [c + vec2(-s, 0.0), c + vec2(s * 0.7, -s), c + vec2(s * 0.7, s)],
                    _ => [c + vec2(s, 0.0), c + vec2(-s * 0.7, -s), c + vec2(-s * 0.7, s)],
                };
                painter.add(egui::Shape::convex_polygon(pts.to_vec(), tag_c, Stroke::NONE));
                x += 14.0 * scale;
            }
            match mapping {
                Some(m) if show_names => {
                    if !key.is_stick_direction() {
                        let g = ui.painter().layout_no_wrap(label.to_string(), min_font(9.5, 8.0), tag_c);
                        let w = g.size().x;
                        painter.galley(pos2(x, kr.center().y - g.size().y / 2.0), g, tag_c);
                        x += w + 5.0 * scale;
                    }
                    let avail = kr.right() - 5.0 * scale - x;
                    let mut job = egui::text::LayoutJob::simple_singleline(m.display_name(), min_font(11.5, 9.5), name_c);
                    job.wrap.max_width = avail.max(8.0);
                    job.wrap.max_rows = 1;
                    job.wrap.break_anywhere = true;
                    job.wrap.overflow_character = Some('…');
                    let g = ui.painter().layout_job(job);
                    let cx = x + avail / 2.0;
                    painter.galley(pos2(cx - g.size().x / 2.0, kr.center().y - g.size().y / 2.0), g, name_c);
                }
                _ => {
                    let cx = (x + kr.right() - 5.0 * scale) / 2.0;
                    painter.text(pos2(cx, kr.center().y), Align2::CENTER_CENTER, label, min_font(11.0, 9.0), name_c);
                }
            }
        } else {
            painter.text(kr.center(), Align2::CENTER_CENTER, label, font(11.5), name_c);
        }
        if is_live_bank && !pressed {
            // A short bar under the bank key that's in use on the G13.
            let bar = Rect::from_min_size(kr.left_bottom() + vec2(kr.width() * 0.3, -4.0 * scale),
                                          vec2(kr.width() * 0.4, 2.0 * scale));
            painter.rect_filled(bar, 1.0, pal.accent());
        }
        if let Some(m) = mapping {
            resp.on_hover_text(format!("{} — {}", key.name(), m.display_name()));
        }
    }

    // Stick.
    let c = pos2(o.x + STICK.0 * scale, o.y + STICK.1 * scale);
    let r = STICK_R * scale;
    let sresp = ui.interact(Rect::from_center_size(c, vec2(r * 2.0, r * 2.0)), ui.id().with("g13stick"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if sresp.clicked() {
        out.clicked = Some(StickPress);
    }
    if sresp.double_clicked() || sresp.secondary_clicked() {
        out.double_clicked = Some(StickPress);
    }
    let pressed = inp.pressed.contains(&StickPress);
    let selected = inp.selected == Some(StickPress);
    let ring = if selected { Stroke::new(2.0, pal.accent()) } else { Stroke::new(1.0, pal.border_strong()) };
    painter.circle(c, r, if selected { pal.accent_bg() } else { keycap(pal) }, ring);
    // The deadzone: the stick must leave this circle before a direction counts.
    let dz = inp.profile.stick_deadzone as f32 / 128.0 * r;
    let (cx, cy) = inp.stick_center.unwrap_or((128, 128));
    let center_off = vec2((cx as f32 - 128.0) / 128.0, (cy as f32 - 128.0) / 128.0) * r;
    painter.circle_stroke(c + center_off, dz, Stroke::new(1.0, pal.border()));
    let pos = vec2((inp.stick.0 as f32 - 128.0) / 128.0, (inp.stick.1 as f32 - 128.0) / 128.0) * (r - 13.0 * scale);
    let knob = if pal.dark { Color32::from_rgb(0x3A, 0x45, 0x53) } else { Color32::from_rgb(0x9A, 0xA6, 0xB3) };
    painter.circle(c + pos, 12.0 * scale, if pressed { pal.accent() } else { knob },
                   Stroke::new(1.0, if pressed { pal.accent() } else { pal.border_strong() }));
    painter.circle_stroke(c + pos, 7.0 * scale, Stroke::new(1.0, if pressed { Color32::WHITE } else { pal.border_strong() }));
    if let Some(m) = inp.profile.mapping(inp.bank, StickPress) {
        sresp.on_hover_text(format!("Stick press — {}", m.display_name()));
    }
    out
}

/// Key cap fill.
fn keycap(pal: Pal) -> Color32 {
    if pal.dark { Color32::from_rgb(0x1C, 0x23, 0x2D) } else { Color32::WHITE }
}

/// The LCD as the G13 shows it, as a texture: dark pixels on the backlight colour.
/// Cached until the name, bank or colour changes.
fn lcd_texture(ctx: &egui::Context, name: &str, bank: usize, color: [u8; 3]) -> egui::TextureHandle {
    type Cached = (String, usize, [u8; 3], egui::TextureHandle);
    let id = egui::Id::new("lcd-preview");
    if let Some((n, b, c, t)) = ctx.data(|d| d.get_temp::<Cached>(id)) {
        if n == name && b == bank && c == color {
            return t;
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
    ctx.data_mut(|d| d.insert_temp::<Cached>(id, (name.to_string(), bank, color, tex.clone())));
    tex
}
