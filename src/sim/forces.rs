//! Decomposition of the forces acting on a body, at every physics step.
//!
//! Rapier does not store a "normal force" or a "friction force": it solves contacts
//! with impulses. So we reconstruct the forces from Newton's second law:
//!
//!   ΣF = m·a                      (a is measured from the simulation, see Kinematics)
//!   F_contact = ΣF − m·g − F      (F is the applied thrust, if any)
//!   N  = projection of F_contact onto the contact normal (only "pushing", ≥ 0)
//!   Ff = F_contact − N            (the tangential part)
//!
//! By construction m·g + N + Ff + F = m·a holds exactly: this is the second law
//! that we show.

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use super::body::{Kinematics, PhysicsBody};
use super::time_control::SimClock;
use crate::scene::Planet;

/// Forces acting on a body, separately, N.
///
/// Rapier does not report forces, so they are reconstructed from Newton's second law:
/// ΣF = ma is measured from the motion, mg and the applied force are known, and the
/// rest, ΣF − mg − F, is the action of the support: its part along the normal is N,
/// the remainder is friction.
#[derive(Component, Default, Clone, Copy)]
pub struct ForceBreakdown {
    /// Gravity mg.
    pub gravity: Vec3,
    /// Normal force N (perpendicular to the surface).
    pub normal: Vec3,
    /// Friction force (along the surface).
    pub friction: Vec3,
    /// Applied force (engine thrust, a push, the hand).
    pub applied: Vec3,
    /// Net force ΣF = ma.
    pub net: Vec3,
    /// Whether there is an active contact (otherwise N and Ff are undefined: the body is in flight).
    pub in_contact: bool,
}

/// A constant force applied to the centre of mass while the simulation clock < until.
/// For example, a scooter's thrust during 10 s of acceleration.
#[derive(Component, Clone, Copy)]
pub struct AppliedForce {
    pub force: Vec3,
    /// Until what moment it acts (simulation clock), s.
    pub until: f64,
}

impl AppliedForce {
    /// The force at moment t.
    pub fn current(&self, t: f64) -> Vec3 {
        if t < self.until { self.force } else { Vec3::ZERO }
    }
}

/// Before a physics step: pass Rapier the force acting at this moment.
///
/// It is written EVERY step, even if the value is the same. bevy_rapier copies the
/// force into Rapier only when the component changes; if the change fell on the step
/// in which Rapier was still creating the body, it was lost, and a scooter with a
/// 600 N force did not move.
pub fn apply_forces(clock: Res<SimClock>, mut bodies: Query<(&AppliedForce, &mut ExternalForce)>) {
    for (applied, mut external) in &mut bodies {
        external.force = applied.current(clock.t);
    }
}

/// After a physics step: decompose the net force of every body.
pub fn compute_forces(
    planet: Res<Planet>,
    clock: Res<SimClock>,
    rapier: ReadRapierContext,
    mut bodies: Query<(Entity, &PhysicsBody, &Kinematics, &mut ForceBreakdown, Option<&AppliedForce>)>,
) {
    let Ok(context) = rapier.single() else { return };
    let g = Vec3::new(0.0, -planet.gravity, 0.0);

    for (entity, body, kin, mut forces, applied) in &mut bodies {
        let m = body.mass;
        let net = m * kin.accel;
        let gravity = m * g;
        // The force that acted during the step that has just passed. The clock has already
        // advanced by a step, so take the moment the step began.
        let dt = 1.0 / super::PHYSICS_HZ;
        let applied = applied.map_or(Vec3::ZERO, |a| a.current(clock.t - dt));
        // Whatever gravity and the applied force do not explain was created by the support.
        let contact = net - gravity - applied;

        // Average normal of all active contacts, directed INTO our body.
        // In Rapier the manifold normal points from collider1 to collider2.
        let mut n_sum = Vec3::ZERO;
        for pair in context.contact_pairs_with(entity) {
            if !pair.has_any_active_contact() {
                continue;
            }
            let into_us = if pair.collider1() == Some(entity) { -1.0 } else { 1.0 };
            for manifold in pair.manifolds() {
                if manifold.num_points() > 0 {
                    n_sum += into_us * manifold.normal();
                }
            }
        }

        let (normal, friction, in_contact) = if n_sum.length_squared() > 1e-6 {
            let n = n_sum.normalize();
            // A support only pushes and never pulls, hence max(0).
            let normal = n * contact.dot(n).max(0.0);
            (normal, contact - normal, true)
        } else {
            (Vec3::ZERO, Vec3::ZERO, false)
        };

        *forces = ForceBreakdown { gravity, normal, friction, applied, net, in_contact };
    }
}
