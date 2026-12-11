//! Breaking of bodies under overload.
//!
//! At every physics step, from the already reconstructed forces (see forces.rs), we
//! compute the stress, i.e. force divided by the cross-section:
//!
//!   σ = max(|N + Ff|, |F|) / S,   S = a² (cube) or πr² (ball)
//!
//! If σ exceeds the strength of the material (the World panel), the body splits into
//! 8 fragments, each with m/8 and half the size. A fragment's velocity is that of its
//! point of the body (v + ω×r) plus a small symmetric scatter, so the total momentum
//! m·v is conserved exactly.
//!
//! An impact is a huge force over a short time (a = Δv/Δt per step), so a heavy body
//! breaks when it falls, under its own weight, and when another one falls on it.
//!
//! Rewinding on the graph brings a broken body back whole (see rewind.rs -> Wrecks).

use bevy::prelude::*;
use bevy_rapier3d::prelude::Velocity;

use super::body::{BodyShape, BodySpec, BodyVisual, DespawnBody, LastSpawned, PhysicsBody, PoseHistory, SpawnBody};
use super::forces::ForceBreakdown;
use super::rewind::{BodyState, Timeline};
use super::time_control::SimClock;
use crate::scene::Planet;

/// Below this size (cube edge / ball diameter, m) bodies no longer crumble,
/// otherwise fragments would split forever.
const MIN_SIZE: f32 = 0.4;
/// A body does not break right after it is born: fragments touch each other, and the
/// first contact step would give a false force spike.
const IMMUNE_S: f64 = 0.15;
/// Speed of the symmetric scatter of fragments, m/s (does not change the momentum).
const SPREAD: f32 = 1.2;

/// A broken body, kept so that rewinding can bring it back.
#[derive(Clone)]
pub(crate) struct Wreck {
    pub t: f64,
    pub old: Entity,
    pub shape: BodyShape,
    pub mass: f32,
    pub number: u32,
    pub born_at: f64,
    pub shade: f32,
    /// State at the last step BEFORE the impact; the body card shows it.
    pub last: BodyState,
    /// What broke the body: force, N, stress and limit, Pa.
    pub load: f32,
    pub stress: f32,
    pub strength: f32,
    /// Invisible copy of the body, shown by the rewind.
    pub ghost: Entity,
    /// The body was itself a fragment of another one.
    pub parent: Option<Entity>,
}

/// All broken bodies that can still be brought back by rewinding.
#[derive(Resource, Default)]
pub(crate) struct Wrecks(pub Vec<Wreck>);

impl Wrecks {
    /// Record of a broken body by its former entity.
    pub fn find(&self, e: Entity) -> Option<&Wreck> {
        self.0.iter().find(|w| w.old == e)
    }
}

/// A fragment remembers the body it broke off from.
#[derive(Component, Clone, Copy)]
pub struct FragmentOf(pub Entity);

/// Forget those broken earlier than the rewind remembers (except the selected one).
fn forget_old(
    mut commands: Commands,
    mut wrecks: ResMut<Wrecks>,
    timeline: Res<Timeline>,
    selected: Res<crate::inspector::Selected>,
) {
    let Some(start) = timeline.start() else { return };
    let old = |w: &Wreck| w.t < start && selected.0 != Some(w.old);
    if !wrecks.0.iter().any(old) {
        return;
    }
    wrecks.0.retain(|w| {
        if old(w) {
            commands.entity(w.ghost).try_despawn();
        }
        !old(w)
    });
}

/// Counter for the self-test and the log message.
#[derive(Resource, Default)]
pub struct FractureCount(pub u32);

/// Flash at the breaking point: purely visual, lives for BURST_S seconds.
struct Burst {
    pos: Vec3,
    size: f32,
    born: f32,
}

/// Flashes visible now.
#[derive(Resource, Default)]
struct Bursts(Vec<Burst>);

/// How long a flash lasts, s.
const BURST_S: f32 = 0.45;

/// Registers breaking of bodies.
pub struct FracturePlugin;

impl Plugin for FracturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wrecks>()
            .init_resource::<FractureCount>()
            .init_resource::<Bursts>()
            .add_systems(
                FixedUpdate,
                detect
                    .after(super::forces::compute_forces)
                    .before(super::rewind::record),
            )
            .add_systems(Update, forget_old)
            .add_systems(Update, draw_bursts.run_if(crate::menu::in_game));
    }
}

/// An expanding orange ring and short rays: a "crack" in the style of
/// Animation vs. Physics. Real time, so it is visible even on pause after the impact.
fn draw_bursts(time: Res<Time<Real>>, mut bursts: ResMut<Bursts>, mut gizmos: Gizmos) {
    let now = time.elapsed_secs();
    bursts.0.retain(|b| now - b.born < BURST_S);
    for b in &bursts.0 {
        let k = (now - b.born) / BURST_S; // 0 → 1
        let ease = 1.0 - (1.0 - k).powi(3);
        let color = Color::srgb_u8(255, 140, 40).with_alpha(1.0 - k);
        let r = b.size * (0.5 + 1.5 * ease);
        gizmos.sphere(Isometry3d::from_translation(b.pos), r, color);
        // 12 rays over the sphere (golden angle), from the body's edge outwards.
        for i in 0..12 {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / 12.0;
            let phi = i as f32 * 2.399_963;
            let rr = (1.0 - y * y).sqrt();
            let dir = Vec3::new(rr * phi.cos(), y, rr * phi.sin());
            let inner = b.size * (0.6 + 1.2 * ease);
            gizmos.line(b.pos + dir * inner, b.pos + dir * (inner + b.size * 0.5 * (1.0 - k)), color);
        }
    }
}

/// Diameter of the body, m.
fn size_of(shape: BodyShape) -> f32 {
    match shape {
        BodyShape::Cube { size } => size,
        BodyShape::Ball { radius } => 2.0 * radius,
    }
}

/// Cross-section area of the body, m², for σ = F / S.
pub fn section(shape: BodyShape) -> f32 {
    match shape {
        BodyShape::Cube { size } => size * size,
        BodyShape::Ball { radius } => std::f32::consts::PI * radius * radius,
    }
}

/// After every step: the load exceeded the strength (F / S > σ), so the body breaks.
fn detect(
    mut commands: Commands,
    planet: Res<Planet>,
    clock: Res<SimClock>,
    problem: Res<crate::problem::ActiveProblem>,
    bodies: Query<(Entity, &PhysicsBody, &ForceBreakdown)>,
) {
    if !planet.fracture {
        return;
    }
    // A problem's body does not break: it is compared with the formulas.
    let protected = |e: Entity| problem.0.as_ref().is_some_and(|p| p.body == e || p.second == Some(e));
    for (e, body, f) in &bodies {
        if protected(e)
            || size_of(body.shape) < MIN_SIZE
            || clock.t - body.born_at < IMMUNE_S
        {
            continue;
        }
        if load(f) / section(body.shape) > planet.strength {
            commands.queue(Fracture(e));
        }
    }
}

/// Load on the body: the contact force or the hand force, whichever is larger, N.
pub fn load(f: &ForceBreakdown) -> f32 {
    (f.normal + f.friction).length().max(f.applied.length())
}

/// Split a body into 8 fragments. It is a command, so a problem or an AI can issue it too.
pub struct Fracture(pub Entity);

impl Command for Fracture {
    type Out = ();

    fn apply(self, world: &mut World) {
        let e = self.0;
        let Some(body) = world.get::<PhysicsBody>(e) else { return };
        let (shape, mass, number, born_at, visual) =
            (body.shape, body.mass, body.number, body.born_at, body.visual);
        let Some(tr) = world.get::<Transform>(e).copied() else { return };
        let vel = world.get::<Velocity>(e).copied().unwrap_or_default();
        let shade = world
            .get::<MeshMaterial3d<StandardMaterial>>(visual)
            .and_then(|m| world.resource::<Assets<StandardMaterial>>().get(&m.0))
            .map_or(0.7, |m| m.base_color.to_srgba().red);
        let t = world.resource::<SimClock>().t;

        let forces = world.get::<ForceBreakdown>(e).copied().unwrap_or_default();
        let last = world.resource::<Timeline>().last_state(e).unwrap_or(BodyState {
            entity: e,
            pos: tr.translation,
            rot: tr.rotation,
            linvel: vel.linear,
            angvel: vel.angular,
            accel: Vec3::ZERO,
            forces,
        });
        let ghost = world.spawn((Name::new("Ghost"), BodyVisual { body: e }, Visibility::Hidden)).id();
        if let (Some(mesh), Some(mat), Some(pose)) = (
            world.get::<Mesh3d>(visual).cloned(),
            world.get::<MeshMaterial3d<StandardMaterial>>(visual).cloned(),
            world.get::<Transform>(visual).copied(),
        ) {
            world.entity_mut(ghost).insert((mesh, mat, pose));
        }
        let parent = world.get::<FragmentOf>(e).map(|f| f.0);
        let (load, strength) = (load(&forces), world.resource::<Planet>().strength);
        world.resource_mut::<Wrecks>().0.push(Wreck {
            t,
            old: e,
            shape,
            mass,
            number,
            born_at,
            shade,
            last,
            load,
            stress: load / section(shape),
            strength,
            ghost,
            parent,
        });
        world.resource_mut::<FractureCount>().0 += 1;
        let now = world.resource::<Time<Real>>().elapsed_secs();
        world.resource_mut::<Bursts>().0.push(Burst {
            pos: tr.translation,
            size: size_of(shape),
            born: now,
        });
        DespawnBody(e).apply(world);

        // Fragments: octants of the body. Cubes fill the original volume exactly (with a 2 % gap).
        let (step, piece) = match shape {
            BodyShape::Cube { size } => (size / 4.0, BodyShape::Cube { size: size / 2.0 * 0.98 }),
            BodyShape::Ball { radius } => (radius / 2.0, BodyShape::Ball { radius: radius / 2.0 * 0.98 }),
        };
        let last = world.resource::<LastSpawned>().0;
        let mut p_frag = Vec3::ZERO;
        for i in 0..8 {
            let sign = |bit: i32| if i & bit == 0 { -1.0 } else { 1.0 };
            let local = Vec3::new(sign(1), sign(2), sign(4)) * step;
            let r = tr.rotation * local;
            // Velocity of a point of a rotating body: v + ω × r. Plus a small scatter:
            // over the eight fragments it sums to zero, so momentum is conserved.
            let v = vel.linear + vel.angular.cross(r) + r.normalize() * SPREAD;
            p_frag += mass / 8.0 * v;
            SpawnBody(BodySpec {
                shape: piece,
                mass: mass / 8.0,
                position: tr.translation + r,
                velocity: v,
                shade: (shade + 0.04 * (i % 3) as f32).min(1.0),
            })
            .apply(world);
            let Some(frag) = world.resource::<LastSpawned>().0 else { continue };
            let mut ent = world.entity_mut(frag);
            ent.insert(FragmentOf(e));
            if let Some(mut ftr) = ent.get_mut::<Transform>() {
                ftr.rotation = tr.rotation;
            }
            if let Some(mut h) = ent.get_mut::<PoseHistory>() {
                h.prev.rot = tr.rotation;
                h.curr.rot = tr.rotation;
            }
            if let Some(mut fv) = ent.get_mut::<Velocity>() {
                fv.angular = vel.angular;
            }
        }
        // Fragments are not "the body the user has just created".
        world.resource_mut::<LastSpawned>().0 = last;
        info!(
            "тело #{number} ({mass} кг) разрушено: 8 осколков по {} кг; импульс до {:.3} / после {:.3} кг·м/с",
            mass / 8.0,
            mass * vel.linear,
            p_frag
        );
    }
}
