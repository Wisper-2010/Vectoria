//! Problems: text -> quantities -> solution by formulas -> scene -> check.
//!
//!   parse.rs - text into SI quantities by rules (ai.rs does it with an LLM)
//!   solve.rs - motion model, solution steps, answer, scene and "theory"
//!   panel.rs - the Problem panel: input, Given / Solution / Answer / Check
//!
//! Flow: panel -> BuildProblem(text), a single command that clears the scene, sets
//! up the world, creates the body, places the camera and stores ActiveProblem.
//! After check_t seconds of simulation `check` records what the simulation gave,
//! and the panel compares it with the formulas.

pub mod ai;
pub mod models;
pub mod panel;
pub mod parse;
pub mod solve;

use bevy::prelude::*;
use bevy_rapier3d::prelude::{Collider, ExternalForce, RapierConfiguration, Sleeping, Velocity};

use crate::camera::{Follow, Spectator};
use crate::inspector::Selected;
use crate::scene::Planet;
use crate::sim::body::{BodySpec, DespawnBody, LastSpawned, PhysicsBody, SpawnBody};
use crate::sim::forces::AppliedForce;
use crate::sim::time_control::SimClock;
use solve::Scenario;

/// Registers problems: text -> quantities -> solution -> scene -> comparison with formulas.
pub struct ProblemPlugin;

impl Plugin for ProblemPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((models::ModelsPlugin, ai::AiPlugin))
            .init_resource::<ActiveProblem>()
            .init_resource::<ProblemText>()
            .add_systems(
                FixedUpdate,
                check.after(crate::sim::forces::compute_forces),
            )
            .init_resource::<Focus>()
            .add_systems(Update, (forget_removed, update_focus).chain());
    }
}

/// Text in the input field.
#[derive(Resource)]
pub struct ProblemText {
    pub text: String,
    /// Parsing error of the last text.
    pub error: Option<String>,
    /// Who parsed the statement (the LLM / LLM error -> rules).
    pub note: Option<String>,
    /// The LLM is reading the statement now (provider name).
    pub thinking: Option<&'static str>,
    /// Instant rule-based answer while the text is being typed: (text, model, answer).
    pub quick: Option<(String, Option<(&'static str, String)>)>,
}

impl Default for ProblemText {
    fn default() -> Self {
        Self { text: panel::EXAMPLES[0].1.into(), error: None, note: None, thinking: None, quick: None }
    }
}

/// What the simulation gave at the moment of the check.
#[derive(Clone, Copy, Debug)]
pub struct CheckResult {
    /// Actual time since the start (a multiple of the physics step), s.
    pub elapsed: f32,
    /// Where the body ended up and at what velocity, according to the simulation.
    pub pos: Vec3,
    pub vel: Vec3,
}

/// The problem whose scene is currently built.
pub struct Problem {
    pub scenario: Scenario,
    pub body: Entity,
    /// The second body of the problem (collision).
    pub second: Option<Entity>,
    /// Start time by the simulation clock, s: t in the formulas = now − this.
    pub born_at: f64,
    /// Result of the check; None - its moment has not come yet.
    pub result: Option<CheckResult>,
}

/// Current problem (None - free sandbox).
#[derive(Resource, Default)]
pub struct ActiveProblem(pub Option<Problem>);

/// Problem mode: what to show for the problem's selected body (the rest is hidden).
/// `None` - the body is not from a problem or "show all" is on.
#[derive(Resource, Default)]
pub struct Focus {
    pub show: Option<solve::Show>,
    /// The user asked to show all quantities.
    pub all: bool,
}

impl Focus {
    /// Whether to show this force, card row, graph (outside problem mode - everything).
    pub fn force(&self, key: &str) -> bool {
        self.show.as_ref().is_none_or(|s| s.forces.contains(&key))
    }
    pub fn row(&self, key: &str) -> bool {
        self.show.as_ref().is_none_or(|s| s.rows.contains(&key))
    }
    pub fn plot(&self, id: &str) -> bool {
        self.show.as_ref().is_none_or(|s| s.plots.contains(&id))
    }
}

/// The problem's body is selected: keep only what is relevant to it on the screen.
fn update_focus(active: Res<ActiveProblem>, selected: Res<Selected>, mut focus: ResMut<Focus>) {
    let show = active
        .0
        .as_ref()
        .filter(|p| !focus.all && Some(p.body) == selected.0)
        .map(|p| p.scenario.show.clone());
    let same = match (&show, &focus.show) {
        (None, None) => true,
        (Some(a), Some(b)) => a.forces == b.forces && a.plots == b.plots && a.rows == b.rows,
        _ => false,
    };
    if !same {
        focus.show = show;
    }
}

/// Build the scene of a problem from its text, parsed by rules.
pub struct BuildProblem(pub String);

impl Command for BuildProblem {
    type Out = ();

    fn apply(self, world: &mut World) {
        BuildFromQuantities(parse::parse(&self.0)).apply(world);
    }
}

/// Build the scene from already parsed quantities (by rules or by the LLM).
pub struct BuildFromQuantities(pub parse::Quantities);

impl Command for BuildFromQuantities {
    type Out = ();

    fn apply(self, world: &mut World) {
        let q = self.0;
        let sc = match solve::solve(&q) {
            Ok(sc) => sc,
            Err(e) => {
                world.resource_mut::<ProblemText>().error = Some(e);
                return;
            }
        };
        world.resource_mut::<ProblemText>().error = None;
        world.resource_mut::<Focus>().all = false;

        // 1. A clean scene.
        let old: Vec<Entity> = world.query_filtered::<Entity, With<PhysicsBody>>().iter(world).collect();
        for e in old {
            DespawnBody(e).apply(world);
        }
        let ramps: Vec<Entity> = world.query_filtered::<Entity, With<crate::ramp::Ramp>>().iter(world).collect();
        for e in ramps {
            world.despawn(e);
        }

        // 2. The world for the problem: g, μ. A problem "on the Moon" gets a lunar surface too.
        {
            let mut planet = world.resource_mut::<Planet>();
            if let Some(i) = crate::scene::PLANETS.iter().position(|p| (p.g - sc.gravity).abs() < 0.01) {
                planet.ground = crate::scene::PLANETS[i].ground;
                planet.preset = Some(i);
            } else {
                planet.preset = None;
            }
            planet.gravity = sc.gravity;
            if let Some(mu) = sc.friction {
                planet.friction = mu;
            }
            if let Some(e) = sc.restitution {
                planet.restitution = e;
            }
            if planet.preset.is_some_and(|i| crate::scene::PLANETS[i].mu != planet.friction || crate::scene::PLANETS[i].e != planet.restitution) {
                planet.preset = None;
            }
        }

        // Pass g and μ/e to Rapier right away. The usual sync systems would do it one
        // frame later, and the first steps would be computed with the old world (on the
        // "Moon" the body had time to speed up with Earth's g).
        let (friction, restitution) = {
            let p = world.resource::<Planet>();
            (p.friction(), p.restitution())
        };
        let mut configs = world.query::<&mut RapierConfiguration>();
        for mut c in configs.iter_mut(world) {
            c.gravity = Vec3::NEG_Y * sc.gravity;
        }
        let colliders: Vec<Entity> = world.query_filtered::<Entity, With<Collider>>().iter(world).collect();
        for e in colliders {
            world.entity_mut(e).insert((friction, restitution));
        }

        // 3. The inclined plane (if the problem is about a slope) and the body.
        if let Some((angle_deg, length)) = sc.ramp {
            crate::ramp::SpawnRamp { angle_deg, length, position: Vec3::ZERO, facing: Vec3::X }.apply(world);
        }
        SpawnBody(BodySpec {
            shape: sc.shape,
            mass: sc.mass,
            position: sc.start,
            velocity: sc.v0,
            shade: 0.9,
        })
        .apply(world);
        let Some(body) = world.resource::<LastSpawned>().0 else { return };
        if let Some(mut t) = world.get_mut::<Transform>(body) {
            t.rotation = sc.rotation;
        }
        let born_at = world.resource::<SimClock>().t;
        // The problem's body never "sleeps": Rapier puts resting bodies to sleep, and a
        // sleeping body would not react to the applied force.
        world.entity_mut(body).insert(Sleeping::disabled());
        models::dress(world, body, sc.object);
        if let Some((force, duration)) = sc.applied {
            world
                .entity_mut(body)
                .insert((
                    AppliedForce { force, until: born_at + duration as f64 },
                    ExternalForce { force, ..default() },
                ));
        }
        // The second body (collision).
        let second = sc.second.and_then(|(shape, mass, position, velocity)| {
            SpawnBody(BodySpec { shape, mass, position, velocity, shade: 0.55 }).apply(world);
            let e = world.resource::<LastSpawned>().0?;
            world.entity_mut(e).insert(Sleeping::disabled());
            // The same object as the first body (two pucks, two carts).
            models::dress(world, e, sc.object);
            Some(e)
        });
        world.resource_mut::<Selected>().0 = Some(body);

        // 4. Time: normal speed, no pause.
        {
            let mut virt = world.resource_mut::<Time<Virtual>>();
            virt.set_relative_speed_f64(1.0);
            virt.unpause();
        }

        // 5. Camera: a long path - follow the body, otherwise a wide shot from the side.
        let visual = world.get::<PhysicsBody>(body).map(|b| b.visual);
        let (eye, target, follow) = if sc.follow {
            (sc.start + Vec3::new(0.0, 2.5, 14.0), sc.start, visual)
        } else {
            // Default field of view: 45° vertically, 16:9 frame.
            let half_w = sc.frame_size.x / 2.0 / (22.5f32.to_radians().tan() * 16.0 / 9.0);
            let half_h = sc.frame_size.y / 2.0 / 22.5f32.to_radians().tan();
            let d = half_w.max(half_h) * 1.15 + 3.0;
            let eye = sc.frame_center + Vec3::new(0.0, 1.0 + sc.frame_size.y * 0.1, d);
            (eye, sc.frame_center, None)
        };
        world.resource_mut::<Follow>().set(follow);
        let mut q = world.query::<(&mut Transform, &mut Spectator)>();
        if let Ok((mut transform, mut spectator)) = q.single_mut(world) {
            spectator.place(&mut transform, eye, target);
        }

        world.resource_mut::<ActiveProblem>().0 = Some(Problem { scenario: sc, body, second, born_at, result: None });
    }
}

/// After check_t seconds of simulation, record the result.
fn check(
    clock: Res<SimClock>,
    mut active: ResMut<ActiveProblem>,
    bodies: Query<(&Transform, &Velocity)>,
) {
    let Some(p) = active.0.as_mut() else { return };
    if p.result.is_some() {
        return;
    }
    // The last step NOT LATER than the check moment: in a fall the next step would
    // already be after hitting the floor (a bounce), with nothing to compare.
    let elapsed = (clock.t - p.born_at) as f32;
    let dt = (1.0 / crate::sim::PHYSICS_HZ) as f32;
    if elapsed + dt <= p.scenario.check_t + 1e-4 {
        return;
    }
    if let Ok((transform, velocity)) = bodies.get(p.body) {
        p.result = Some(CheckResult { elapsed, pos: transform.translation, vel: velocity.linear });
    }
}

/// The problem's body was deleted (Backspace, "Delete"): the problem is no longer active.
fn forget_removed(mut active: ResMut<ActiveProblem>, bodies: Query<(), With<PhysicsBody>>) {
    if active.0.as_ref().is_some_and(|p| bodies.get(p.body).is_err()) {
        active.0 = None;
    }
}
