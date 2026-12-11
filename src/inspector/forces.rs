//! Force vectors of the selected body.
//!
//! Scale: the mg arrow is always 1.5 m, the others are proportional
//! (length = |F| / (m·g) · 1.5 m). This makes arrows comparable for any
//! body: N as long as mg means N = mg.
//! Long spikes (impacts) are cut at 6 m, while the number in the label is exact.

use bevy::prelude::*;
use bevy_egui::egui;

use super::{Selected, Smoothed};
use crate::scene::Planet;
use crate::sim::body::BodyVisual;
use crate::sim::forces::ForceBreakdown;
use crate::viz::VizSettings;

/// Arrow length for a force equal to the body's weight, m. The rest are proportional.
const WEIGHT_ARROW_LEN: f32 = 1.5;
/// Length limit, m: an impact force hundreds of times the weight would leave the screen.
const MAX_ARROW_LEN: f32 = 6.0;
/// Forces below 2 % of the weight are not drawn: that is numerical contact noise.
const MIN_FRACTION_OF_WEIGHT: f32 = 0.02;

/// One force for display: symbol, vector in newtons, colour.
pub struct ForceView {
    pub name: &'static str,
    pub vec: Vec3,
    pub rgb: [u8; 3],
}

impl ForceView {
    /// Colour for the arrow in the 3D scene.
    pub fn color(&self) -> Color {
        Color::srgb_u8(self.rgb[0], self.rgb[1], self.rgb[2])
    }
    /// The same colour for labels and panels.
    pub fn egui_color(&self) -> egui::Color32 {
        egui::Color32::from_rgb(self.rgb[0], self.rgb[1], self.rgb[2])
    }
}

/// Symbol of the friction force: Fтр / Ff.
pub fn friction_name() -> &'static str {
    crate::i18n::tr("Fтр", "Ff")
}

/// List of forces to show: a single source for arrows, labels and the panel.
/// The applied force (thrust) is shown only while it acts.
/// In problem mode (`focus`) only the forces relevant to the problem.
pub fn force_views(f: &ForceBreakdown, focus: &crate::problem::Focus) -> Vec<ForceView> {
    let mut v = all_force_views(f);
    v.retain(|fv| focus.force(if fv.name == friction_name() { "Fтр" } else { fv.name }));
    v
}

/// All forces on the body: mg, N, friction, the applied F and their sum ΣF.
fn all_force_views(f: &ForceBreakdown) -> Vec<ForceView> {
    let mut v = vec![
        ForceView { name: "mg", vec: f.gravity, rgb: [77, 157, 255] },
        ForceView { name: "N", vec: f.normal, rgb: [61, 220, 132] },
        ForceView { name: friction_name(), vec: f.friction, rgb: [255, 77, 77] },
    ];
    if f.applied.length_squared() > 1e-6 {
        v.push(ForceView { name: "F", vec: f.applied, rgb: [196, 128, 255] });
    }
    v.push(ForceView { name: "ΣF", vec: f.net, rgb: [255, 212, 0] });
    v
}

/// Arrow scale: the body's weight. In zero gravity there is no weight, so Earth's
/// is used, otherwise the hand force or thrust would not be drawn there at all.
pub fn arrow_scale(mass: f32, g: f32) -> f32 {
    mass * if g < 0.5 { 9.81 } else { g }
}

/// Arrow vector in scene metres (scaled and clipped).
/// None - the force is too small to draw.
pub fn arrow_vector(force: Vec3, weight: f32) -> Option<Vec3> {
    let mag = force.length();
    if weight <= 0.0 || mag < MIN_FRACTION_OF_WEIGHT * weight {
        return None;
    }
    let len = (mag / weight * WEIGHT_ARROW_LEN).min(MAX_ARROW_LEN);
    Some(force / mag * len)
}

/// Arrow opacity: a small force fades in smoothly (2 -> 6 % of the weight)
/// instead of popping up when it crosses the threshold.
pub fn arrow_alpha(force: Vec3, weight: f32) -> f32 {
    let x = ((force.length() / weight - MIN_FRACTION_OF_WEIGHT) / 0.04).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Force arrows from the centre of the selected body, each in its own colour.
pub fn draw_force_arrows(
    selected: Res<Selected>,
    smoothed: Res<Smoothed>,
    viz: Res<VizSettings>,
    planet: Res<Planet>,
    visuals: Query<&GlobalTransform, With<BodyVisual>>,
    scrub: Res<crate::sim::rewind::Scrub>,
    focus: Res<crate::problem::Focus>,
    mut gizmos: Gizmos,
) {
    // The smoothed forces are still from the previous body (selection frame): do not draw.
    if !viz.forces {
        return;
    }
    let Some(body) = smoothed.in_scene(&selected, &scrub) else { return };
    let forces = &smoothed.forces;
    let Ok(gt) = visuals.get(body.visual) else { return };
    let center = gt.translation();
    // All arrows share one scale (fractions of the weight), so lengths can be compared by eye.
    let weight = arrow_scale(body.mass, planet.gravity);

    for force in force_views(forces, &focus) {
        if let Some(arrow) = arrow_vector(force.vec, weight) {
            let color = force.color().with_alpha(arrow_alpha(force.vec, weight));
            gizmos.arrow(center, center + arrow, color).with_tip_length(0.2);
        }
    }
}
