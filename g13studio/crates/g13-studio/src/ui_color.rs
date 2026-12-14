//! The backlight colour picker: hue ring, hue / saturation / brightness sliders,
//! hex field, presets and a lit preview.

use crate::theme::{self, Pal};
use eframe::egui::{self, pos2, vec2, Color32, Mesh, Rect, Sense, Stroke, Ui};

const PRESETS: [[u8; 3]; 8] = [
    [0x00, 0xD4, 0xFF], [0x1E, 0x5B, 0xFF], [0x22, 0xDD, 0x22], [0xFF, 0x8A, 0x00],
    [0xFF, 0x1F, 0xA0], [0x9B, 0x30, 0xFF], [0xFF, 0xFF, 0xFF], [0xFF, 0x20, 0x20],
];

fn rgb_to_hsv(c: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    [h, if max == 0.0 { 0.0 } else { d / max }, max]
}

fn hsv_to_rgb([h, s, v]: [f32; 3]) -> [u8; 3] {
    let i = (h.rem_euclid(1.0) * 6.0).floor();
    let f = h.rem_euclid(1.0) * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    let (r, g, b) = match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r, g, b].map(|x| (x * 255.0).round().clamp(0.0, 255.0) as u8)
}

fn c32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A horizontal gradient track with a round handle at `t` (0..1). Returns the new t
/// while dragged.
fn gradient_slider(ui: &mut Ui, id: &str, t: f32, colors: &dyn Fn(f32) -> Color32, handle: Color32) -> Option<f32> {
    let h = 22.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 4.0, h), Sense::click_and_drag());
    let _ = id;
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - h, 10.0));
    let mut mesh = Mesh::default();
    let n = 48;
    for i in 0..=n {
        let f = i as f32 / n as f32;
        let x = track.left() + f * track.width();
        let c = colors(f);
        mesh.colored_vertex(pos2(x, track.top()), c);
        mesh.colored_vertex(pos2(x, track.bottom()), c);
        if i > 0 {
            let k = (i * 2) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    let p = ui.painter();
    // Round ends in the end colours.
    p.circle_filled(pos2(track.left(), track.center().y), 5.0, colors(0.0));
    p.circle_filled(pos2(track.right(), track.center().y), 5.0, colors(1.0));
    p.add(mesh);
    let hx = track.left() + t.clamp(0.0, 1.0) * track.width();
    p.circle(pos2(hx, track.center().y), 9.0, handle, Stroke::new(2.5, Color32::WHITE));
    (resp.dragged() || resp.clicked())
        .then(|| resp.interact_pointer_pos())
        .flatten()
        .map(|pos| ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0))
}

/// The picker for one colour. Returns true when it changed.
pub fn backlight_picker(ui: &mut Ui, id: egui::Id, color: &mut [u8; 3]) -> bool {
    let pal = Pal::of(ui);
    // Keep hue and saturation across black and grey, where RGB loses them.
    let mut hsv = ui.data(|d| d.get_temp::<([u8; 3], [f32; 3])>(id))
        .filter(|(c, _)| c == color)
        .map(|(_, h)| h)
        .unwrap_or_else(|| rgb_to_hsv(*color));
    let before = hsv;

    ui.horizontal(|ui| {
        // Hue ring with the colour in the middle.
        let d = 140.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(d, d), Sense::click_and_drag());
        let c = rect.center();
        let (ro, ri) = (d / 2.0 - 2.0, d / 2.0 - 18.0);
        let mut mesh = Mesh::default();
        let n = 90;
        for i in 0..=n {
            let f = i as f32 / n as f32;
            let a = f * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let dir = vec2(a.cos(), a.sin());
            let col = c32(hsv_to_rgb([f, 1.0, 1.0]));
            mesh.colored_vertex(c + dir * ro, col);
            mesh.colored_vertex(c + dir * ri, col);
            if i > 0 {
                let k = (i * 2) as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        ui.painter().add(mesh);
        // The middle: the colour itself, lit from the top left.
        let core = ri - 10.0;
        let mut disc = Mesh::default();
        let lit = c32(hsv_to_rgb([hsv[0], hsv[1] * 0.55, (hsv[2] * 1.15).min(1.0)]));
        let dark = c32(hsv_to_rgb([hsv[0], hsv[1], hsv[2] * 0.35]));
        let hi = c + vec2(-core * 0.35, -core * 0.35);
        disc.colored_vertex(hi, lit);
        let m = 64;
        for i in 0..=m {
            let a = i as f32 / m as f32 * std::f32::consts::TAU;
            let p = c + vec2(a.cos(), a.sin()) * core;
            // Darker the further from the highlight.
            let t = ((p - hi).length() / (core * 1.9)).clamp(0.0, 1.0);
            disc.colored_vertex(p, lerp(lit, dark, t));
            if i > 0 {
                disc.add_triangle(0, i as u32, i as u32 + 1);
            }
        }
        ui.painter().add(disc);
        let a = hsv[0] * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let hp = c + vec2(a.cos(), a.sin()) * (ro + ri) / 2.0;
        ui.painter().circle(hp, 9.0, c32(hsv_to_rgb([hsv[0], 1.0, 1.0])), Stroke::new(2.5, Color32::WHITE));
        if let Some(pos) = (resp.dragged() || resp.clicked()).then(|| resp.interact_pointer_pos()).flatten() {
            let v: egui::Vec2 = pos - c;
            if v.length() > 4.0 {
                hsv[0] = ((v.y.atan2(v.x) + std::f32::consts::FRAC_PI_2) / std::f32::consts::TAU).rem_euclid(1.0);
                if hsv[1] < 0.05 { hsv[1] = 1.0; }
                if hsv[2] < 0.05 { hsv[2] = 1.0; }
            }
        }

        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.add_space(4.0);
            let hue = hsv[0];
            if let Some(t) = gradient_slider(ui, "hue", hue, &|f| c32(hsv_to_rgb([f, 1.0, 1.0])), c32(hsv_to_rgb([hue, 1.0, 1.0]))) {
                hsv[0] = t;
            }
            let (h, v) = (hsv[0], hsv[2].max(0.25));
            if let Some(t) = gradient_slider(ui, "sat", hsv[1], &|f| c32(hsv_to_rgb([h, f, v])), c32(hsv_to_rgb([h, hsv[1], v]))) {
                hsv[1] = t;
            }
            ui.horizontal(|ui| {
                let (sw, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                ui.painter().circle(sw.center(), 12.0, c32(*color), Stroke::new(1.0, pal.border_strong()));
                let hex_id = id.with("hex");
                let mut hex = ui.data(|d| d.get_temp::<String>(hex_id))
                    .unwrap_or_else(|| format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]));
                let r = ui.add(egui::TextEdit::singleline(&mut hex).desired_width(86.0).font(egui::TextStyle::Monospace));
                if r.changed() {
                    let t = hex.trim().trim_start_matches('#');
                    if t.len() == 6 {
                        if let Ok(v) = u32::from_str_radix(t, 16) {
                            hsv = rgb_to_hsv([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
                        }
                    }
                }
                if r.has_focus() {
                    ui.data_mut(|d| d.insert_temp(hex_id, hex));
                } else {
                    ui.data_mut(|d| d.remove::<String>(hex_id));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for p in PRESETS {
                    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    let on = *color == p;
                    let ring = if on { Stroke::new(2.0, pal.text()) } else if resp.hovered() { Stroke::new(1.5, pal.border_strong()) } else { Stroke::NONE };
                    ui.painter().circle(r.center(), 11.0, c32(p), ring);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        hsv = rgb_to_hsv(p);
                    }
                }
            });
        });
    });

    // Lit preview and brightness.
    ui.add_space(14.0);
    let shown = c32(hsv_to_rgb(hsv));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 14.0, 78.0), Sense::hover());
    let r = rect.shrink(8.0);
    for (i, a) in [(8.0, 18u8), (5.0, 34), (2.5, 60)] {
        ui.painter().rect_filled(r.expand(i), 12.0 + i, Color32::from_rgba_unmultiplied(shown.r(), shown.g(), shown.b(), a));
    }
    ui.painter().rect_filled(r, 12.0, shown);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        theme::sun_icon(ui, pal.muted());
        let pct = format!("{:.0}%", hsv[2] * 100.0);
        let w = ui.available_width() - 56.0;
        ui.scope(|ui| {
            ui.set_width(w);
            let acc = pal.primary();
            let track = pal.border();
            let v = hsv[2];
            if let Some(t) = gradient_slider(ui, "val", v, &|f| if f <= v { acc } else { track }, Color32::WHITE) {
                hsv[2] = t;
            }
        });
        ui.label(egui::RichText::new(pct).color(pal.muted()));
    });

    let changed = hsv != before;
    if changed {
        *color = hsv_to_rgb(hsv);
    }
    ui.data_mut(|d| d.insert_temp(id, (*color, hsv)));
    changed
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}
