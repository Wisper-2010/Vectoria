//! Labels in the scene, as in "Animation vs. Physics": mass next to the body,
//! values of speed and forces at the arrow tips. Only for the selected body,
//! to keep the picture clean.
//!
//! Drawn with egui on the background layer: world point -> screen pixel
//! (`world_to_viewport`) -> a "pill" with text.
//!
//! To keep everything from twitching:
//!   * arrow tips come from the smoothed forces (`Smoothed::forces`);
//!   * numbers come from the slowly smoothed ones (`Smoothed::text`) with
//!     hysteresis: a digit changes only when the value has moved noticeably;
//!   * labels do not overlap: they are spread vertically, and the shift itself
//!     is smooth (no jumps when two arrows come close).

use std::collections::HashMap;

use bevy::{
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use bevy_egui::{EguiContexts, egui};

use super::forces::{arrow_alpha, arrow_scale, arrow_vector, force_views};
use super::{Selected, Smoothed};
use crate::camera::{Spectator, is_captured};
use crate::i18n::unit;
use crate::scene::Planet;
use crate::sim::body::BodyVisual;
use crate::viz::{VELOCITY_ARROW_SECS, VizSettings};

/// Colour of speed, the same as its arrow.
const ORANGE: egui::Color32 = egui::Color32::from_rgb(255, 122, 13);
/// Label background: dark, translucent.
const BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(13, 13, 17, 224);
/// Colour of numbers.
const VALUE: egui::Color32 = egui::Color32::from_rgb(236, 236, 240);
/// Smoothness of spreading labels apart, s.
const OFFSET_TAU: f32 = 0.12;
/// Gap between labels, px.
const GAP: f32 = 4.0;

/// Label state between frames.
#[derive(Default)]
pub struct LabelState {
    /// Whose labels these are: selecting another body resets the state.
    body: Option<Entity>,
    /// When the body was selected; labels fade in over 0.25 s.
    since: f32,
    /// Shown numbers: (value, since when the exact one has differed from it).
    shown: HashMap<&'static str, (f32, Option<f32>)>,
    /// Smooth shift of a label from its anchor (spreading).
    offset: HashMap<&'static str, egui::Vec2>,
}

impl LabelState {
    /// The number to show. Moved noticeably (> 0.6 %, at least `eps`) - changes at once;
    /// a small difference is held for 0.4 s and only then pulled to the exact value, so
    /// jitter does not flicker and an "almost right" number never gets stuck.
    fn steady(&mut self, key: &'static str, value: f32, eps: f32, now: f32) -> f32 {
        let (shown, since) = self.shown.entry(key).or_insert((value, None));
        if (value - *shown).abs() > (shown.abs() * 0.006).max(eps) {
            *shown = value;
            *since = None;
        } else if num(value) != num(*shown) {
            let t0 = *since.get_or_insert(now);
            if now - t0 > 0.4 {
                *shown = value;
                *since = None;
            }
        } else {
            *since = None;
        }
        *shown
    }
}

/// One label: which screen point it is attached to and what it says.
struct Label {
    /// Permanent name, used to find the label's state in the next frame.
    key: &'static str,
    /// Screen point the label stands at (arrow tip, top of the body).
    anchor: egui::Pos2,
    /// Which edge of the label touches that point.
    align: egui::Align2,
    /// Symbol of the quantity; None - just the number (mass).
    name: Option<&'static str>,
    value: String,
    color: egui::Color32,
    /// Opacity: smooth appearance.
    alpha: f32,
}

/// Labels of the selected body: mass, speed and forces.
/// Positions come from the 3D scene, text is drawn in 2D, so its size is constant.
pub fn draw_labels(
    mut contexts: EguiContexts,
    time: Res<Time<bevy::time::Real>>,
    selected: Res<Selected>,
    viz: Res<VizSettings>,
    camera: Single<(&Camera, &GlobalTransform), With<Spectator>>,
    planet: Res<Planet>,
    smoothed: Res<Smoothed>,
    visuals: Query<&GlobalTransform, With<BodyVisual>>,
    scrub: Res<crate::sim::rewind::Scrub>,
    focus: Res<crate::problem::Focus>,
    mut st: Local<LabelState>,
) -> Result {
    let Some(body) = smoothed.in_scene(&selected, &scrub) else { return Ok(()) };
    if st.body != selected.0 {
        *st = LabelState { body: selected.0, since: time.elapsed_secs(), ..default() };
    }
    let Ok(visual) = visuals.get(body.visual) else { return Ok(()) };
    let (camera, cam_gt) = *camera;
    let ctx = contexts.ctx_mut()?;
    let painter = ctx.layer_painter(egui::LayerId::background());

    let center = visual.translation();
    // Scene point -> screen point (None - it is behind the camera).
    let to_screen = |p: Vec3| camera.world_to_viewport(cam_gt, p).ok().map(|s| egui::pos2(s.x, s.y));

    let mut labels = Vec::new();
    let now = time.elapsed_secs();
    let fade = ((now - st.since) / 0.25).clamp(0.0, 1.0);

    // Mass - above the body.
    let top = center + Vec3::Y * (body.half_height() + 0.35);
    if let Some(anchor) = to_screen(top) {
        labels.push(Label {
            key: "m",
            anchor,
            align: egui::Align2::CENTER_BOTTOM,
            name: None,
            value: format_mass(body.mass),
            color: VALUE,
            alpha: fade,
        });
    }

    // |v| - at the tip of the velocity arrow.
    let v = smoothed.velocity;
    if viz.velocity && v.length() > 0.05 {
        if let Some(anchor) = to_screen(center + v * VELOCITY_ARROW_SECS) {
            let speed = st.steady("v", smoothed.text_speed, 0.01, now);
            labels.push(Label {
                key: "v",
                anchor: anchor + egui::vec2(8.0, -6.0),
                align: egui::Align2::LEFT_BOTTOM,
                name: Some("v"),
                value: format!("{} {}", num(speed), unit::mps()),
                color: ORANGE,
                alpha: fade * ((v.length() - 0.05) / 0.25).clamp(0.0, 1.0),
            });
        }
    }

    // Forces - at the tips of their arrows, in their own colours.
    if viz.forces {
        let weight = arrow_scale(body.mass, planet.gravity);
        let text = force_views(&smoothed.text, &focus);
        for force in force_views(&smoothed.forces, &focus) {
            let Some(arrow) = arrow_vector(force.vec, weight) else { continue };
            let Some(anchor) = to_screen(center + arrow) else { continue };
            let mag = text.iter().find(|t| t.name == force.name).map_or(force.vec.length(), |t| t.vec.length());
            let mag = st.steady(force.name, mag, 0.05, now);
            labels.push(Label {
                key: force.name,
                anchor: anchor + egui::vec2(8.0, 0.0),
                align: egui::Align2::LEFT_CENTER,
                name: Some(force.name),
                value: format!("{} {}", num(mag), unit::n()),
                color: force.egui_color(),
                alpha: fade * arrow_alpha(force.vec, weight),
            });
        }
    }

    // Invisible labels take no space and do not push their neighbours. If the body has
    // left the screen, so do its labels, instead of piling up at the edge.
    let on_screen = painter.clip_rect().expand(12.0);
    labels.retain(|l| l.alpha > 0.01 && on_screen.contains(l.anchor));

    // Layout: labels from top to bottom, an overlapping one moves down.
    let font = egui::FontId::monospace(14.0);
    let pad = egui::vec2(7.0, 3.0);
    let mut placed: Vec<(usize, egui::Rect, egui::Rect)> = Vec::new(); // (index, target, original)
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by(|&a, &b| labels[a].anchor.y.total_cmp(&labels[b].anchor.y));
    for i in order {
        let l = &labels[i];
        let size = label_size(&painter, l, &font) + pad * 2.0;
        let base = l.align.anchor_size(l.anchor, size);
        let mut rect = base;
        for _ in 0..6 {
            let hit = placed.iter().find(|(_, r, _)| r.expand(GAP / 2.0).intersects(rect.expand(GAP / 2.0)));
            match hit {
                Some((_, r, _)) => rect = rect.translate(egui::vec2(0.0, r.bottom() + GAP - rect.top())),
                None => break,
            }
        }
        placed.push((i, rect, base));
    }

    // Smooth shift and drawing.
    let k = 1.0 - (-time.delta_secs() / OFFSET_TAU).exp();
    let screen = painter.clip_rect().shrink(4.0);
    for (i, target, base) in placed {
        let l = &labels[i];
        if l.alpha <= 0.01 {
            continue;
        }
        let mut painter = painter.clone();
        painter.set_opacity(l.alpha);
        let want = target.min - base.min;
        let off = st.offset.entry(l.key).or_insert(want);
        *off += (want - *off) * k;
        let mut rect = base.translate(*off);
        // Keep the label from leaving the screen.
        rect = rect.translate(egui::vec2(
            (screen.left() - rect.left()).max(0.0) + (screen.right() - rect.right()).min(0.0),
            (screen.top() - rect.top()).max(0.0) + (screen.bottom() - rect.bottom()).min(0.0),
        ));
        // The label was moved away from its arrow: a thin leader line to the arrow tip.
        if off.length() > 6.0 {
            let to = egui::pos2(l.anchor.x.clamp(rect.left(), rect.right()), l.anchor.y.clamp(rect.top(), rect.bottom()));
            painter.line_segment([l.anchor, to], egui::Stroke::new(1.0, l.color.gamma_multiply(0.5)));
        }
        draw_tag(&painter, rect, pad, l, &font);
    }
    Ok(())
}

/// Size of the label text (without padding).
fn label_size(painter: &egui::Painter, l: &Label, font: &egui::FontId) -> egui::Vec2 {
    painter.layout_no_wrap(text_of(l), font.clone(), VALUE).size()
}

/// The whole label text as one string; its width is measured from it.
fn text_of(l: &Label) -> String {
    match l.name {
        Some(n) => format!("{n} {}", l.value),
        None => l.value.clone(),
    }
}

/// A "pill": dark, translucent, with a coloured bar on the left. The name is in the
/// quantity's colour, the number is light, so the eye finds what it needs at once.
fn draw_tag(painter: &egui::Painter, rect: egui::Rect, pad: egui::Vec2, l: &Label, font: &egui::FontId) {
    let radius = egui::CornerRadius::same(6);
    painter.rect_filled(rect, radius, BG);
    painter.rect_stroke(rect, radius, egui::Stroke::new(1.0, l.color.gamma_multiply(0.35)), egui::StrokeKind::Inside);
    if l.name.is_some() {
        let bar = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 4.0), egui::vec2(2.5, rect.height() - 8.0));
        painter.rect_filled(bar, 1.0, l.color);
    }
    let mut job = egui::text::LayoutJob::default();
    let fmt = |c| egui::TextFormat { font_id: font.clone(), color: c, ..default() };
    match l.name {
        Some(n) => {
            job.append(n, 0.0, fmt(l.color));
            job.append(&format!(" {}", l.value), 0.0, fmt(VALUE));
        }
        None => job.append(&l.value, 0.0, fmt(l.color)),
    }
    let galley = painter.layout_job(job);
    painter.galley(rect.min + pad, galley, VALUE);
}

/// Three significant digits: 0.123, 1.23, 12.3, 123, 1230.
fn num(x: f32) -> String {
    let a = x.abs();
    if a >= 100.0 {
        format!("{x:.0}")
    } else if a >= 10.0 {
        format!("{x:.1}")
    } else if a >= 1.0 {
        format!("{x:.2}")
    } else {
        format!("{x:.3}")
    }
}

/// Mass: no decimals from 100 kg up.
fn format_mass(m: f32) -> String {
    if m >= 100.0 { format!("{m:.0} {}", unit::kg()) } else { format!("{m:.1} {}", unit::kg()) }
}

/// Crosshair in the centre of the screen while the mouse is captured.
pub fn crosshair(
    mut contexts: EguiContexts,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
) -> Result {
    if !is_captured(&cursor) {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    let center = ctx.content_rect().center();
    ctx.layer_painter(egui::LayerId::background()).circle_filled(
        center,
        2.5,
        egui::Color32::from_white_alpha(200),
    );
    Ok(())
}
