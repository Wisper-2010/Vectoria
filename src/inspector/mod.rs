//! Inspector: selecting a body and everything shown about it.
//!
//!   click on a body (mouse free)    - select
//!   E (mouse captured)              - select the body under the crosshair
//!   click on empty space / Esc      - deselect
//!
//!   panel.rs  - properties panel (egui): mass, v, a, p, energy
//!   labels.rs - labels at the body and vectors right in the scene
//!   graphs.rs - graphs of h, v, a, energy over time

mod forces;
pub mod graphs;
mod labels;
mod panel;

use bevy::{
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use bevy_egui::{EguiPrimaryContextPass, input::EguiWantsInput};
use bevy_rapier3d::prelude::*;

use crate::camera::{CameraInput, PointerClaimed, Spectator, is_captured};
use crate::sim::body::{BodyShape, BodyVisual, Kinematics, PhysicsBody};
use crate::sim::forces::ForceBreakdown;
use crate::sim::fracture::Wrecks;
use crate::sim::rewind::{Scrub, Timeline};
use crate::viz::ACCENT;

/// The selected body (physics entity).
#[derive(Resource, Default)]
pub struct Selected(pub Option<Entity>);

/// Acceleration and forces of the selected body, smoothed for display.
///
/// Contact forces "jitter" from step to step (Rapier's solver is iterative), and
/// numbers/arrows flicker. Exponential smoothing with a time constant removes
/// the jitter while an impact (a spike) is still visible.
/// Computed in REAL time, so on pause the values settle to the exact ones.
/// Affects display only: physics and the formula check use raw data.
#[derive(Resource, Default)]
pub struct Smoothed {
    pub entity: Option<Entity>,
    /// Which body we show (alive or already broken).
    pub body: Option<BodyInfo>,
    /// Exact position and velocity at the displayed moment.
    pub pos: Vec3,
    pub vel: Vec3,
    pub accel: Vec3,
    /// For arrows: fast smoothing, so an arrow is lively but does not twitch.
    pub forces: ForceBreakdown,
    /// Velocity for the arrow and label of the selected body.
    pub velocity: Vec3,
    /// For numbers: slow smoothing, so the digits can be read.
    pub text: ForceBreakdown,
    pub text_speed: f32,
    pub text_accel: Vec3,
}

/// Constant properties of the displayed body.
#[derive(Clone, Copy)]
pub struct BodyInfo {
    pub number: u32,
    pub shape: BodyShape,
    pub mass: f32,
    pub visual: Entity,
    /// The body is already broken: properties before the impact are shown.
    pub broken: bool,
}

impl BodyInfo {
    /// Half of the body's height, m.
    pub fn half_height(&self) -> f32 {
        match self.shape {
            BodyShape::Cube { size } => size / 2.0,
            BodyShape::Ball { radius } => radius,
        }
    }
}

impl Smoothed {
    /// The body, if it is visible in the scene now: a broken one only while rewinding.
    pub fn in_scene(&self, selected: &Selected, scrub: &Scrub) -> Option<BodyInfo> {
        self.body.filter(|b| self.entity == selected.0 && (!b.broken || scrub.previewing()))
    }
}

/// Arrows: 0.12 s damps contact jitter and the hand "spring", an impact stays visible.
const ARROW_TAU: f32 = 0.12;
/// Numbers: 0.35 s, no flicker, yet they approach the exact value quickly.
const TEXT_TAU: f32 = 0.35;
/// While rewinding, values follow the mouse almost without delay.
const SCRUB_TAU: f32 = 0.04;

/// Collect the selected body's quantities and smooth them for display.
/// There are three sources: a living body, the recorded past (rewind) or the last
/// moment before breaking. This does not change the physics.
fn smooth_selected(
    time: Res<Time<bevy::time::Real>>,
    selected: Res<Selected>,
    bodies: Query<(&PhysicsBody, &Transform, &Kinematics, &ForceBreakdown, &Velocity)>,
    wrecks: Res<Wrecks>,
    timeline: Res<Timeline>,
    scrub: Res<Scrub>,
    mut s: ResMut<Smoothed>,
) {
    let live = selected.0.and_then(|e| bodies.get(e).ok());
    let wreck = selected.0.and_then(|e| wrecks.find(e));
    let Some(entity) = selected.0.filter(|_| live.is_some() || wreck.is_some()) else {
        s.entity = None;
        s.body = None;
        return;
    };
    s.body = match (live, wreck) {
        (Some((b, ..)), _) => {
            Some(BodyInfo { number: b.number, shape: b.shape, mass: b.mass, visual: b.visual, broken: false })
        }
        (None, Some(w)) => {
            Some(BodyInfo { number: w.number, shape: w.shape, mass: w.mass, visual: w.ghost, broken: true })
        }
        _ => None,
    };
    // Rewind - values of that moment; a broken body - the last ones before the impact.
    let past = scrub.preview.and_then(|t| timeline.state_at(entity, t)).or(wreck.map(|w| w.last));
    let (pos, vel, accel, f) = match (past, live) {
        (Some(p), _) => (p.pos, p.linvel, p.accel, p.forces),
        (None, Some((_, tr, kin, f, v))) => (tr.translation, v.linear, kin.accel, *f),
        _ => return,
    };
    s.pos = pos;
    s.vel = vel;
    // New body: start from exact values, without "sliding in" from the old one.
    let fresh = s.entity != selected.0;
    let dt = time.delta_secs();
    let k = if fresh { 1.0 } else { 1.0 - (-dt / if past.is_some() { SCRUB_TAU } else { ARROW_TAU }).exp() };
    let kt = if fresh { 1.0 } else { 1.0 - (-dt / if past.is_some() { SCRUB_TAU } else { TEXT_TAU }).exp() };
    s.entity = selected.0;

    // The hand force appeared - show it in full at once (instead of growing from zero);
    // released - it disappears at once.
    let applied = |old: Vec3, k: f32| {
        if f.applied.length_squared() < 1e-6 || old.length_squared() < 1e-6 { f.applied } else { old.lerp(f.applied, k) }
    };
    let mix = |old: &ForceBreakdown, k: f32| ForceBreakdown {
        gravity: f.gravity, // constant, no smoothing
        normal: old.normal.lerp(f.normal, k),
        friction: old.friction.lerp(f.friction, k),
        applied: applied(old.applied, k),
        net: old.net.lerp(f.net, k),
        in_contact: f.in_contact,
    };
    s.forces = mix(&s.forces, k);
    s.text = mix(&s.text, kt);
    s.accel = s.accel.lerp(accel, k);
    s.text_accel = s.text_accel.lerp(accel, kt);
    s.velocity = s.velocity.lerp(vel, k);
    s.text_speed += (vel.length() - s.text_speed) * kt;
}

/// Registers everything about the selected body: picking, arrows, labels, card, graphs.
pub struct InspectorPlugin;

impl Plugin for InspectorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selected>()
            .init_resource::<Smoothed>()
            .init_resource::<graphs::History>()
            .init_gizmo_group::<graphs::TrailGizmos>()
            .init_gizmo_group::<SelectGizmos>()
            .add_systems(Startup, (graphs::configure_trail, configure_select))
            .add_systems(FixedUpdate, graphs::record.after(crate::sim::rewind::record))
            .add_systems(
                Update,
                (pick, drop_dead_selection, graphs::sync, smooth_selected)
                    .chain()
                    .before(CameraInput)
                    .run_if(crate::menu::in_game),
            )
            .add_systems(
                Update,
                toggle_follow.run_if(crate::ui::keyboard_free).run_if(crate::menu::in_game),
            )
            .add_systems(
                PostUpdate,
                (highlight, forces::draw_force_arrows, graphs::draw_trail)
                    .after(bevy::transform::TransformSystems::Propagate)
                    .run_if(crate::menu::in_game),
            )
            .add_systems(
                EguiPrimaryContextPass,
                (panel::inspector_panel.run_if(crate::ui::debug_screen::closed), graphs::graphs_panel, labels::draw_labels.run_if(crate::ui::debug_screen::closed), labels::crosshair)
                    .after(crate::ui::theme::setup_style)
                    .run_if(crate::ui::theme::ui_ready)
                    .run_if(crate::menu::in_game),
            );
    }
}

/// C - the camera follows the selected body / stops.
fn toggle_follow(
    keys: Res<ButtonInput<KeyCode>>,
    selected: Res<Selected>,
    bodies: Query<&PhysicsBody>,
    mut follow: ResMut<crate::camera::Follow>,
) {
    if !keys.just_pressed(KeyCode::KeyC) {
        return;
    }
    if follow.target().is_some() {
        follow.set(None);
    } else if let Some(body) = selected.0.and_then(|e| bodies.get(e).ok()) {
        follow.set(Some(body.visual));
    }
}

/// A ray from the camera -> the first dynamic body on its way.
fn raycast(context: &ReadRapierContext, origin: Vec3, dir: Vec3) -> Option<Entity> {
    let context = context.single().ok()?;
    context.with_query_pipeline(QueryFilter::only_dynamic(), |q| {
        q.cast_ray(origin, dir, 500.0, true).map(|(entity, _)| entity)
    })
}

/// Picking a body: mouse free - click on it, captured - crosshair and E / LMB.
#[allow(clippy::too_many_arguments)]
fn pick(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<(&Window, &CursorOptions), With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Spectator>>,
    egui_input: Res<EguiWantsInput>,
    rapier: ReadRapierContext,
    bodies: Query<(), With<PhysicsBody>>,
    mut selected: ResMut<Selected>,
    mut claimed: ResMut<PointerClaimed>,
) {
    let (window, cursor) = *window;
    let (camera, cam_gt) = *camera;

    // A click on a panel is a click on the panel, not on the world.
    if egui_input.wants_any_pointer_input() {
        if mouse.just_pressed(MouseButton::Left) {
            claimed.0 = true;
        }
        return;
    }

    if is_captured(cursor) {
        // The crosshair is the screen centre, i.e. the camera's view direction.
        // E - select what is under the crosshair (or deselect if nothing is there);
        // LMB - select the body under the crosshair (a miss keeps the selection).
        let hit = || raycast(&rapier, cam_gt.translation(), *cam_gt.forward()).filter(|e| bodies.contains(*e));
        if keys.just_pressed(KeyCode::KeyE) {
            selected.0 = hit();
        } else if mouse.just_pressed(MouseButton::Left) {
            if let Some(e) = hit() {
                selected.0 = Some(e);
            }
        }
        return;
    }

    if keys.just_pressed(KeyCode::Escape) {
        selected.0 = None;
    }

    if mouse.just_pressed(MouseButton::Left) {
        let Some(cursor_pos) = window.cursor_position() else { return };
        let Ok(ray) = camera.viewport_to_world(cam_gt, cursor_pos) else { return };
        match raycast(&rapier, ray.origin, *ray.direction).filter(|e| bodies.contains(*e)) {
            Some(entity) => {
                selected.0 = Some(entity);
                claimed.0 = true; // a click on a body does not capture the camera
            }
            None => selected.0 = None, // a click on empty space: deselect and capture the mouse
        }
    }
}

/// The body was removed (Backspace, fell off the edge): deselect it.
/// A broken one stays selected: its properties and graphs before the impact are still available.
fn drop_dead_selection(mut selected: ResMut<Selected>, bodies: Query<(), With<PhysicsBody>>, wrecks: Res<Wrecks>) {
    if let Some(e) = selected.0 {
        if !bodies.contains(e) && wrecks.find(e).is_none() {
            selected.0 = None;
        }
    }
}

/// Outline of the selected body, drawn in its interpolated (visible) pose.
/// It has its own gizmo group: thinner than vectors and with normal depth (the back
/// edges are hidden by the body itself, so the frame does not turn into a tangle of
/// lines over the arrows).
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct SelectGizmos;

/// A thin line, slightly closer to the camera than the body, so it does not flicker on the faces.
fn configure_select(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<SelectGizmos>();
    config.line.width = 2.0;
    config.depth_bias = -0.0005;
}

/// A frame around the selected body and a mark on the floor below it.
fn highlight(
    selected: Res<Selected>,
    smoothed: Res<Smoothed>,
    scrub: Res<Scrub>,
    dressed: Query<(), With<crate::problem::models::Dressed>>,
    visuals: Query<&GlobalTransform, With<BodyVisual>>,
    mut gizmos: Gizmos<SelectGizmos>,
) {
    let Some(body) = smoothed.in_scene(&selected, &scrub) else { return };
    let dressed = selected.0.is_some_and(|e| dressed.contains(e));
    let Ok(gt) = visuals.get(body.visual) else { return };
    let t = gt.compute_transform();
    let half = body.half_height();
    // A model (scooter, car) gets no frame: it would cover the model.
    if !dressed {
        match body.shape {
            BodyShape::Cube { size } => {
                gizmos.cube(t.with_scale(Vec3::splat(size * 1.04)), ACCENT);
            }
            BodyShape::Ball { radius } => {
                gizmos.sphere(Isometry3d::new(t.translation, t.rotation), radius * 1.06, ACCENT);
            }
        }
    }
    // Mark on the floor below the body: a ring and dashes down to it show where the
    // body is above the ground and how high.
    let p = t.translation;
    let floor = Vec3::new(p.x, 0.02, p.z);
    let ring = Isometry3d::new(floor, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
    let faint = ACCENT.with_alpha(0.55);
    gizmos.circle(ring, (half * 0.9).max(0.3), faint).resolution(48);
    let bottom = p.y - half;
    if bottom > 0.3 {
        let n = (bottom / 0.25) as i32;
        for i in (0..n).step_by(2) {
            let a = bottom - i as f32 * 0.25;
            let b = (a - 0.25).max(0.02);
            gizmos.line(Vec3::new(p.x, a, p.z), Vec3::new(p.x, b, p.z), faint);
        }
    }
}
