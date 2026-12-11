//! The "hand": hold LMB on a body (with the mouse captured) and drag it.
//!
//! The body is not teleported and its velocity is not overwritten: a real force F
//! is applied to it (like a damped spring towards a point in front of the camera):
//!
//!   a_wanted = ω²·(target − x) − 2ω·v    (critical damping, no oscillation)
//!   F        = m·a_wanted − m·g          (the hand also carries the weight)
//!
//! |F| never exceeds the "hand strength" limit from the World panel (2 kN by
//! default): the hand cannot lift a body heavier than ~200 kg.
//!
//! So F is visible as a purple arrow, it is part of ΣF = mg + N + Ff + F, and the
//! graphs show honest physics. Let go and the body flies on its own with the
//! velocity the hand gave it. Wheel - closer / farther.

use bevy::{
    input::mouse::AccumulatedMouseScroll,
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use bevy_rapier3d::prelude::*;

use crate::camera::{CameraInput, Spectator, is_captured};
use crate::scene::Planet;
use crate::sim::body::{BodyVisual, PhysicsBody};
use crate::sim::forces::AppliedForce;

/// Natural frequency of the "spring", rad/s: the body reaches the target in about 1/ω s.
const OMEGA: f32 = 9.0;
/// Limit on the acceleration from the hand, m/s²: a body does not jump off instantly.
const MAX_ACCEL: f32 = 60.0;

/// What the "hand" is holding now.
#[derive(Resource, Default)]
pub struct Hand {
    /// The held body; None - the hand is empty.
    entity: Option<Entity>,
    /// Distance from the camera to the hold point, m.
    dist: f32,
    /// The force the body had before it was grabbed (thrust from a problem); restored on release.
    saved: Option<AppliedForce>,
    /// The self-test holds the body itself: no mouse button is pressed, but do not let go.
    test_hold: bool,
}

impl Hand {
    /// Whether the hand is holding a body.
    pub fn active(&self) -> bool {
        self.entity.is_some()
    }

    /// For the self-test: grab a body without the mouse (and do not release it because no button is down).
    pub(crate) fn test_grab(&mut self, commands: &mut Commands, e: Entity, dist: f32) {
        self.entity = Some(e);
        self.dist = dist;
        self.saved = None;
        self.test_hold = true;
        commands.entity(e).try_insert((
            AppliedForce { force: Vec3::ZERO, until: f64::INFINITY },
            ExternalForce::default(),
            Sleeping::disabled(),
        ));
    }

    /// For the self-test: release the body.
    pub(crate) fn test_release(&mut self, commands: &mut Commands) {
        if let Some(e) = self.entity.take() {
            commands.entity(e).try_insert(AppliedForce { force: Vec3::ZERO, until: 0.0 });
        }
        self.test_hold = false;
    }

    /// Where the hand is pulling the body now.
    pub(crate) fn target_point(&self, camera: &Transform) -> Vec3 {
        target(camera, self.dist)
    }
}

/// Registers the "hand": dragging bodies with the mouse by means of a force.
pub struct HandPlugin;

impl Plugin for HandPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Hand>()
            .add_systems(Update, grab.before(CameraInput).run_if(crate::menu::in_game))
            .add_systems(
                FixedUpdate,
                hand_force.before(crate::sim::forces::apply_forces),
            )
            .add_systems(
                PostUpdate,
                draw_hand
                    .after(bevy::transform::TransformSystems::Propagate)
                    .run_if(crate::menu::in_game),
            );
    }
}

/// Hold point: on the line of sight, `dist` away from the camera.
fn target(camera: &Transform, dist: f32) -> Vec3 {
    let mut p = camera.translation + *camera.forward() * dist;
    p.y = p.y.max(0.05); // do not pull below the floor
    p
}

/// Grab the body under the crosshair (LMB), change the distance with the wheel, release.
#[allow(clippy::too_many_arguments)]
fn grab(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    camera: Single<&Transform, With<Spectator>>,
    rapier: ReadRapierContext,
    bodies: Query<Option<&AppliedForce>, With<PhysicsBody>>,
    mut hand: ResMut<Hand>,
) {
    let captured = is_captured(&cursor);
    if hand.test_hold {
        return;
    }

    // Button released, mouse released (Esc) or the body is gone: let go of it.
    if let Some(e) = hand.entity {
        let gone = !bodies.contains(e);
        if gone || !captured || !mouse.pressed(MouseButton::Left) {
            if !gone {
                let restore = hand.saved.unwrap_or(AppliedForce { force: Vec3::ZERO, until: 0.0 });
                commands.entity(e).try_insert(restore);
            }
            hand.entity = None;
            hand.saved = None;
            return;
        }
        if scroll.delta.y != 0.0 {
            hand.dist = (hand.dist * 1.15_f32.powf(scroll.delta.y)).clamp(1.5, 40.0);
        }
        return;
    }

    if !captured || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Ok(context) = rapier.single() else { return };
    let hit = context.with_query_pipeline(QueryFilter::only_dynamic(), |q| {
        q.cast_ray(camera.translation, *camera.forward(), 60.0, true)
    });
    let Some((e, dist)) = hit else { return };
    let Ok(prev) = bodies.get(e) else { return };
    hand.entity = Some(e);
    hand.dist = dist.clamp(1.5, 40.0);
    hand.saved = prev.copied();
    commands.entity(e).try_insert((
        AppliedForce { force: Vec3::ZERO, until: f64::INFINITY },
        ExternalForce::default(),
        // Rapier does not move a sleeping body until it is woken up.
        Sleeping::disabled(),
    ));
}

/// Every physics step: the hand force by the damped spring law.
fn hand_force(
    hand: Res<Hand>,
    planet: Res<Planet>,
    camera: Single<&Transform, (With<Spectator>, Without<PhysicsBody>)>,
    mut bodies: Query<(&PhysicsBody, &Transform, &Velocity, &mut AppliedForce)>,
) {
    let Some(e) = hand.entity else { return };
    let Ok((body, tr, vel, mut applied)) = bodies.get_mut(e) else { return };
    let to = target(&camera, hand.dist) - tr.translation;
    let a = (OMEGA * OMEGA * to - 2.0 * OMEGA * vel.linear).clamp_length_max(MAX_ACCEL);
    let g = Vec3::new(0.0, -planet.gravity, 0.0);
    // The hand is no stronger than its limit: a heavy body sags or stays on the
    // floor; then F hits the limit, and the arrow shows it.
    applied.force = (body.mass * (a - g)).clamp_length_max(planet.hand_force);
    applied.until = f64::INFINITY;
}

/// A thin line from the body to the hold point and a ring at that point.
fn draw_hand(
    hand: Res<Hand>,
    camera: Single<&Transform, With<Spectator>>,
    bodies: Query<&PhysicsBody>,
    visuals: Query<&GlobalTransform, With<BodyVisual>>,
    mut gizmos: Gizmos,
) {
    let Some(body) = hand.entity.and_then(|e| bodies.get(e).ok()) else { return };
    let Ok(gt) = visuals.get(body.visual) else { return };
    let color = Color::srgb_u8(196, 128, 255);
    let t = target(&camera, hand.dist);
    gizmos.line(gt.translation(), t, color.with_alpha(0.7));
    gizmos.sphere(Isometry3d::from_translation(t), 0.06, color);
}
