//! Language choice: a row of small flags. Drawn with egui shapes: sharp at any
//! scale, no images.

use bevy_egui::egui::{self, Color32, Pos2, Rect, Shape, Stroke, pos2, vec2};

use super::theme::ACCENT;
use crate::i18n::{LANGS, Lang};

/// Flag size, px.
const SIZE: egui::Vec2 = egui::vec2(30.0, 20.0);

/// A row of flags. true - another language was selected.
pub fn flag_row(ui: &mut egui::Ui, lang: &mut Lang) -> bool {
    let before = *lang;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 9.0;
        for l in LANGS {
            let (rect, resp) = ui.allocate_exact_size(SIZE, egui::Sense::click());
            let on = *lang == l;
            let k = ui.ctx().animate_bool_with_time(resp.id, on || resp.hovered(), 0.12);
            draw(ui.painter(), rect, l);
            // Unselected ones are dimmed, so the selected one stands out.
            ui.painter().rect_filled(rect, 3.0, Color32::from_black_alpha((110.0 * (1.0 - k)) as u8));
            let edge = if on { Stroke::new(2.0, ACCENT) } else { Stroke::new(1.0, Color32::from_white_alpha(40)) };
            ui.painter().rect_stroke(rect.expand(if on { 2.0 } else { 0.0 }), 3.0, edge, egui::StrokeKind::Outside);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(l.name()).clicked() {
                *lang = l;
            }
        }
    });
    *lang != before
}

/// Draw the flag for the language.
fn draw(painter: &egui::Painter, r: Rect, lang: Lang) {
    let p = painter.with_clip_rect(r.intersect(painter.clip_rect()));
    let rgb = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    // A point in fractions of the flag.
    let at = |x: f32, y: f32| pos2(r.left() + r.width() * x, r.top() + r.height() * y);
    let part = |x0: f32, y0: f32, x1: f32, y1: f32, c: u32| p.rect_filled(Rect::from_min_max(at(x0, y0), at(x1, y1)), 0.0, rgb(c));
    match lang {
        Lang::Fr => {
            part(0.0, 0.0, 0.34, 1.0, 0x0055A4);
            part(0.333, 0.0, 0.667, 1.0, 0xFFFFFF);
            part(0.667, 0.0, 1.0, 1.0, 0xEF4135);
        }
        Lang::Ru => {
            part(0.0, 0.0, 1.0, 0.34, 0xFFFFFF);
            part(0.0, 0.333, 1.0, 0.667, 0x0039A6);
            part(0.0, 0.667, 1.0, 1.0, 0xD52B1E);
        }
        Lang::Hy => {
            part(0.0, 0.0, 1.0, 0.34, 0xD90012);
            part(0.0, 0.333, 1.0, 0.667, 0x0033A0);
            part(0.0, 0.667, 1.0, 1.0, 0xF2A800);
        }
        Lang::Ja => {
            part(0.0, 0.0, 1.0, 1.0, 0xFFFFFF);
            p.circle_filled(r.center(), r.height() * 0.3, rgb(0xBC002D));
        }
        Lang::Zh => {
            part(0.0, 0.0, 1.0, 1.0, 0xEE1C25);
            let yellow = rgb(0xFFFF00);
            star(&p, at(1.0 / 6.0, 0.25), r.height() * 0.16, -90.0, yellow);
            for (x, y) in [(0.333, 0.1), (0.4, 0.2), (0.4, 0.35), (0.333, 0.45)] {
                let c = at(x, y);
                let to_big = at(1.0 / 6.0, 0.25) - c;
                star(&p, c, r.height() * 0.06, to_big.angle().to_degrees(), yellow);
            }
        }
        Lang::Ko => {
            part(0.0, 0.0, 1.0, 1.0, 0xFFFFFF);
            taegeuk(&p, r.center(), r.height() * 0.26, rgb(0xCD2E3A), rgb(0x0047A0));
            // Trigrams: 1 - solid bar, 0 - broken bar (from the centre outwards and back).
            for (x, y, bars) in [(0.2, 0.22, [1, 1, 1]), (0.8, 0.22, [0, 1, 0]), (0.2, 0.78, [1, 0, 1]), (0.8, 0.78, [0, 0, 0])] {
                let c = at(x, y);
                let out = (c - r.center()).normalized();
                let side = vec2(-out.y, out.x) * r.height() * 0.125;
                for (i, solid) in bars.into_iter().enumerate() {
                    let m = c + out * (i as f32 - 1.0) * r.height() * 0.085;
                    let ink = Stroke::new(r.height() * 0.05, Color32::BLACK);
                    if solid == 1 {
                        p.line_segment([m - side, m + side], ink);
                    } else {
                        p.line_segment([m - side, m - side * 0.15], ink);
                        p.line_segment([m + side * 0.15, m + side], ink);
                    }
                }
            }
        }
        Lang::En => {
            part(0.0, 0.0, 1.0, 1.0, 0x012169);
            let h = r.height();
            let (white, red) = (rgb(0xFFFFFF), rgb(0xC8102E));
            for (a, b) in [(at(0.0, 0.0), at(1.0, 1.0)), (at(1.0, 0.0), at(0.0, 1.0))] {
                let d = (b - a).normalized();
                let (a, b) = (a - d * 4.0, b + d * 4.0);
                p.line_segment([a, b], Stroke::new(h * 0.2, white));
                p.line_segment([a, b], Stroke::new(h * 0.07, red));
            }
            let c = r.center();
            for (w, color) in [(h / 3.0, white), (h / 5.0, red)] {
                p.rect_filled(Rect::from_center_size(c, vec2(r.width(), w)), 0.0, color);
                p.rect_filled(Rect::from_center_size(c, vec2(w, h)), 0.0, color);
            }
        }
    }
}

/// Five-pointed star; `up` - where a ray points, °.
fn star(p: &egui::Painter, c: Pos2, radius: f32, up: f32, color: Color32) {
    let v = |k: usize, len: f32| {
        let a = (up + 36.0 * k as f32).to_radians();
        c + vec2(a.cos(), a.sin()) * len
    };
    // A star is not convex: build it from five ray triangles and the middle.
    let inner = radius * 0.382;
    for k in 0..5 {
        p.add(Shape::convex_polygon(vec![v(2 * k, radius), v(2 * k + 1, inner), c, v(2 * k + 9, inner)], color, Stroke::NONE));
    }
}

/// The red and blue circle of the Korean flag.
fn taegeuk(p: &egui::Painter, c: Pos2, r: f32, red: Color32, blue: Color32) {
    p.circle_filled(c, r, blue);
    // The circle's axis is tilted along the flag's diagonal (atan 2/3).
    let tilt = (2.0f32 / 3.0).atan();
    let dir = |a: f32| vec2(a.cos(), a.sin());
    let half: Vec<Pos2> = (0..=24).map(|i| c + dir(tilt + std::f32::consts::PI * (1.0 + i as f32 / 24.0)) * r).collect();
    p.add(Shape::convex_polygon(half, red, Stroke::NONE));
    p.circle_filled(c - dir(tilt) * r / 2.0, r / 2.0, red);
    p.circle_filled(c + dir(tilt) * r / 2.0, r / 2.0, blue);
}