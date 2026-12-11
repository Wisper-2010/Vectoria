//! SimPlugin: everything that lives in SIMULATION time.
//!
//!   time_control.rs - pause, speed, single step, simulation clock
//!   body.rs         - physics bodies + smooth drawing (interpolation)
//!   forces.rs       - force decomposition: mg, N, Ff, ΣF = ma
//!   fracture.rs     - breaking of bodies under overload
//!   rewind.rs       - recording and rewinding time
//!
//! How time flows:
//!   real time -> Time<Virtual> (pause, ×speed) -> Time<Fixed> (1/60 s steps)
//!                                                   └-> Rapier makes exactly 1 step
//! Speeding up means MORE steps per second, not longer steps. So the numerical
//! error is the same at ×0.25 and at ×4.

pub mod body;
pub mod forces;
pub mod fracture;
pub mod rewind;
pub mod time_control;

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::scene::Planet;

/// Physics rate, steps per second of simulation time.
pub const PHYSICS_HZ: f64 = 60.0;

/// Substeps: Rapier splits every 1/60 s step into 4 of 1/240 s.
/// Rapier integrates with semi-implicit Euler; its systematic error in a fall is
/// ≈ g·dt·t/2. At dt = 1/60 that is 15 cm after 1.9 s: visible to the eye and
/// unacceptable for comparison with formulas. At 1/240 it is ~4 cm.
pub const PHYSICS_SUBSTEPS: usize = 4;

/// Registers the physics: Rapier, clock, bodies, forces, breaking, rewind.
pub struct SimPlugin;

impl Plugin for SimPlugin {
    fn build(&self, app: &mut App) {
        // Insert the resources BEFORE the Rapier plugin: it calls init_resource, i.e. it
        // will not overwrite an existing TimestepMode.
        app.insert_resource(Time::<Fixed>::from_hz(PHYSICS_HZ))
            .insert_resource(TimestepMode::Fixed {
                dt: (1.0 / PHYSICS_HZ) as f32,
                substeps: PHYSICS_SUBSTEPS,
            })
            .add_plugins(RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule())
            .add_plugins((time_control::TimeControlPlugin, body::BodyPlugin, rewind::RewindPlugin, fracture::FracturePlugin))
            .add_systems(Update, sync_gravity)
            .add_systems(
                FixedUpdate,
                drop_stale_mass_messages
                    .after(PhysicsSet::StepSimulation)
                    .before(PhysicsSet::Writeback),
            );
    }
}

/// Workaround for a bevy_rapier 0.37 bug: when a body is removed it sends "mass
/// changed" for the already removed entity, and its own writeback_mass_properties
/// then calls `expect` on it, which crashed the program (deleting a body, a new
/// problem, a rewind, Backspace). Before the writeback we drop messages about
/// entities that no longer exist in the Rapier world.
fn drop_stale_mass_messages(
    mut messages: ResMut<Messages<MassModifiedMessage>>,
    links: Query<(), With<RapierContextEntityLink>>,
) {
    if messages.is_empty() {
        return;
    }
    let all: Vec<MassModifiedMessage> = messages.drain().collect();
    messages.write_batch(all.into_iter().filter(|m| links.contains(m.0)));
}

/// Rapier gravity = planet gravity. The `Planet` resource is the source of truth:
/// change g anywhere (UI, a problem) and it reaches the physics here.
fn sync_gravity(planet: Res<Planet>, mut configs: Query<&mut RapierConfiguration>) {
    let g = Vec3::new(0.0, -planet.gravity, 0.0);
    for mut config in &mut configs {
        if config.gravity != g {
            config.gravity = g;
        }
    }
}
