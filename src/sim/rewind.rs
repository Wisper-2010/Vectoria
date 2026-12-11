//! Rewinding time.
//!
//! At every physics step the state of all bodies (pose, velocities, forces) is
//! recorded into `Timeline` for the last HISTORY seconds.
//!
//!   • LMB held on a graph (`Scrub::preview`) - the simulation pauses and bodies ON
//!     SCREEN are shown at that moment, including already broken ones. The physics
//!     is not touched.
//!   • Button released (`Scrub::commit`) - a real rollback: bodies, clock, graphs
//!     and the problem check move to that moment. It stays paused; time can then be
//!     started again (P / ▶) from that point.
//!
//! The recorded "future" is kept after a rollback while time stands still, so the
//! graph can be dragged forward again. The first new physics step erases it.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_rapier3d::prelude::{PhysicsSet, Velocity};

use super::body::{BodyVisual, Kinematics, PhysicsBody, PoseHistory, VisualSync};
use super::forces::ForceBreakdown;
use super::fracture::Wrecks;
use super::time_control::SimClock;

/// How many seconds of simulation we keep.
pub const HISTORY: f64 = 60.0;
/// …but no more than this many states (~40 MB): with hundreds of bodies the history is shorter.
const MAX_STATES: usize = 300_000;

/// State of one body at one moment.
#[derive(Clone, Copy)]
pub struct BodyState {
    pub entity: Entity,
    pub pos: Vec3,
    pub rot: Quat,
    pub linvel: Vec3,
    pub angvel: Vec3,
    pub accel: Vec3,
    pub forces: ForceBreakdown,
}

impl BodyState {
    /// In-between state of two steps, so that the rewind is smooth.
    fn mix(&self, b: &Self, k: f32) -> Self {
        let (f, g) = (&self.forces, &b.forces);
        Self {
            entity: self.entity,
            pos: self.pos.lerp(b.pos, k),
            rot: self.rot.slerp(b.rot, k),
            linvel: self.linvel.lerp(b.linvel, k),
            angvel: self.angvel.lerp(b.angvel, k),
            accel: self.accel.lerp(b.accel, k),
            forces: ForceBreakdown {
                gravity: f.gravity.lerp(g.gravity, k),
                normal: f.normal.lerp(g.normal, k),
                friction: f.friction.lerp(g.friction, k),
                applied: f.applied.lerp(g.applied, k),
                net: f.net.lerp(g.net, k),
                in_contact: if k < 0.5 { f.in_contact } else { g.in_contact },
            },
        }
    }
}

/// State of all bodies after one physics step.
struct Frame {
    t: f64,
    bodies: Vec<BodyState>,
}

impl Frame {
    /// State of the given body in this frame.
    fn find(&self, e: Entity) -> Option<&BodyState> {
        self.bodies.iter().find(|s| s.entity == e)
    }
}

/// Recording of the last seconds of the simulation, used to rewind the world.
#[derive(Resource, Default)]
pub struct Timeline {
    frames: VecDeque<Frame>,
    /// Total number of recorded states (for MAX_STATES).
    states: usize,
}

impl Timeline {
    /// The frame closest to moment t.
    fn nearest(&self, t: f64) -> Option<&Frame> {
        let (a, b, k) = self.around(t)?;
        Some(if k < 0.5 { a } else { b })
    }

    /// Two neighbouring frames around moment t and the fraction of the way between them.
    fn around(&self, t: f64) -> Option<(&Frame, &Frame, f32)> {
        let i = self.frames.partition_point(|f| f.t < t);
        let b = self.frames.get(i).or(self.frames.back())?;
        let a = self.frames.get(i.saturating_sub(1)).unwrap_or(b);
        let span = b.t - a.t;
        let k = if span > 1e-9 { ((t - a.t) / span).clamp(0.0, 1.0) as f32 } else { 0.0 };
        Some((a, b, k))
    }

    /// Since what moment there is a recording.
    pub fn start(&self) -> Option<f64> {
        self.frames.front().map(|f| f.t)
    }

    /// State of a body at moment t (None - it did not exist then).
    pub fn state_at(&self, e: Entity, t: f64) -> Option<BodyState> {
        let (a, b, k) = self.around(t)?;
        match (a.find(e), b.find(e)) {
            (Some(x), Some(y)) => Some(x.mix(y, k)),
            (Some(x), None) => Some(*x),
            (None, Some(y)) if k > 0.5 => Some(*y),
            _ => None,
        }
    }

    /// The last recorded state of a body.
    pub fn last_state(&self, e: Entity) -> Option<BodyState> {
        self.frames.iter().rev().find_map(|f| f.find(e)).copied()
    }

    /// The whole recorded life of a body, in order.
    pub fn track(&self, e: Entity) -> impl Iterator<Item = (f64, &BodyState)> {
        self.frames.iter().filter_map(move |f| f.find(e).map(|s| (f.t, s)))
    }

    /// Drop frames starting from moment t.
    fn cut_from(&mut self, t: f64) {
        while self.frames.back().is_some_and(|f| f.t >= t - 1e-6) {
            self.states -= self.frames.pop_back().map_or(0, |f| f.bodies.len());
        }
    }
}

/// Rewind requests from the interface (graphs).
#[derive(Resource, Default)]
pub struct Scrub {
    /// Show moment t while the graph is held with the mouse.
    pub preview: Option<f64>,
    /// Roll the simulation back to moment t.
    pub commit: Option<f64>,
    /// The preview set the pause, so it also lifts it if there was no rollback.
    paused_by_scrub: bool,
}

impl Scrub {
    /// The past is being shown now, not the present.
    pub fn previewing(&self) -> bool {
        self.preview.is_some()
    }
}

/// Registers history recording and the rewind.
pub struct RewindPlugin;

impl Plugin for RewindPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Timeline>()
            .init_resource::<Scrub>()
            .add_systems(
                FixedUpdate,
                record
                    .after(PhysicsSet::Writeback)
                    .after(super::forces::compute_forces),
            )
            .add_systems(Update, apply_scrub.run_if(crate::menu::in_game))
            .add_systems(
                PostUpdate,
                show_preview
                    .in_set(VisualSync)
                    .after(super::body::interpolate_visuals)
                    .before(bevy::transform::TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}

/// After every physics step record the state of all bodies;
/// frames that are too old are removed so that memory does not grow.
pub(crate) fn record(
    clock: Res<SimClock>,
    mut timeline: ResMut<Timeline>,
    bodies: Query<(Entity, &Transform, &Velocity, &Kinematics, &ForceBreakdown), With<PhysicsBody>>,
) {
    // Time runs again after a rollback: the former "future" will never happen.
    timeline.cut_from(clock.t);
    let bodies: Vec<BodyState> = bodies
        .iter()
        .map(|(entity, tr, vel, kin, forces)| BodyState {
            entity,
            pos: tr.translation,
            rot: tr.rotation,
            linvel: vel.linear,
            angvel: vel.angular,
            accel: kin.accel,
            forces: *forces,
        })
        .collect();
    timeline.states += bodies.len();
    timeline.frames.push_back(Frame { t: clock.t, bodies });
    while timeline.frames.front().is_some_and(|f| f.t < clock.t - HISTORY)
        || (timeline.states > MAX_STATES && timeline.frames.len() > 600)
    {
        let n = timeline.frames.pop_front().map_or(0, |f| f.bodies.len());
        timeline.states -= n;
    }
}
/// Pause during the preview; roll back when the graph is released.
fn apply_scrub(mut commands: Commands, mut scrub: ResMut<Scrub>, mut virt: ResMut<Time<Virtual>>) {
    if let Some(t) = scrub.commit.take() {
        commands.queue(move |world: &mut World| rewind(world, t));
        // After a rollback stay paused even when the mouse leaves the graph.
        virt.pause();
        scrub.paused_by_scrub = false;
        return;
    }
    match (scrub.preview.is_some(), scrub.paused_by_scrub) {
        (true, false) if !virt.is_paused() => {
            virt.pause();
            scrub.paused_by_scrub = true;
        }
        (false, true) => {
            virt.unpause();
            scrub.paused_by_scrub = false;
        }
        _ => {}
    }
}

/// While the graph is held, bodies on screen stand where they were at that moment:
/// broken ones are shown whole, and those that appeared later are hidden.
fn show_preview(
    scrub: Res<Scrub>,
    timeline: Res<Timeline>,
    wrecks: Res<Wrecks>,
    bodies: Query<&PhysicsBody>,
    mut visuals: Query<(&BodyVisual, &mut Transform, &mut Visibility)>,
    mut hidden: Local<Vec<Entity>>,
    mut ghosts: Local<Vec<Entity>>,
) {
    let mut set = |e: Entity, v: Visibility| {
        if let Ok((_, _, mut vis)) = visuals.get_mut(e) {
            vis.set_if_neq(v);
        }
    };
    for e in hidden.drain(..) {
        set(e, Visibility::Inherited);
    }
    for e in ghosts.drain(..) {
        set(e, Visibility::Hidden);
    }
    let Some((a, b, k)) = scrub.preview.and_then(|t| timeline.around(t)) else { return };
    for st in &a.bodies {
        // Neighbouring frames almost always contain the same bodies, but do not have to.
        let st = b.find(st.entity).map_or(*st, |next| st.mix(next, k));
        let wreck = wrecks.find(st.entity);
        let Some(visual) = bodies.get(st.entity).map(|b| b.visual).ok().or(wreck.map(|w| w.ghost)) else { continue };
        let Ok((_, mut tr, mut vis)) = visuals.get_mut(visual) else { continue };
        tr.translation = st.pos;
        tr.rotation = st.rot;
        if wreck.is_some() {
            *vis = Visibility::Inherited;
            ghosts.push(visual);
        }
    }
    for body in &bodies {
        let Ok((owner, _, mut vis)) = visuals.get_mut(body.visual) else { continue };
        if a.find(owner.body).is_none() && *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
            hidden.push(body.visual);
        }
    }
}
/// A real rollback of the world to moment t.
fn rewind(world: &mut World, t: f64) {
    let Some(frame) = world.resource::<Timeline>().nearest(t) else { return };
    let (t, mut states) = (frame.t, frame.bodies.clone());

    // Bodies broken after this moment are brought back whole (a new entity), and the old
    // entity is replaced by the new one in the history. The latest ones go first, so that
    // a fragment that broke again does not get in the way of restoring its parent.
    let mut wrecks = std::mem::take(&mut world.resource_mut::<super::fracture::Wrecks>().0);
    let (revive, keep): (Vec<_>, Vec<_>) = wrecks.drain(..).partition(|w| w.t > t + 1e-9);
    world.resource_mut::<super::fracture::Wrecks>().0 = keep;
    let saved_last = world.resource::<super::body::LastSpawned>().0;
    for w in revive.iter().rev() {
        world.despawn(w.ghost);
        let Some(st) = states.iter().find(|s| s.entity == w.old).copied() else { continue };
        super::body::SpawnBody(super::body::BodySpec {
            shape: w.shape,
            mass: w.mass,
            position: st.pos,
            velocity: st.linvel,
            shade: w.shade,
        })
        .apply(world);
        let Some(new) = world.resource::<super::body::LastSpawned>().0 else { continue };
        if let Some(mut b) = world.get_mut::<PhysicsBody>(new) {
            b.number = w.number;
            b.born_at = w.born_at;
        }
        for s in states.iter_mut().filter(|s| s.entity == w.old) {
            s.entity = new;
        }
        for f in world.resource_mut::<Timeline>().frames.iter_mut() {
            for s in f.bodies.iter_mut().filter(|s| s.entity == w.old) {
                s.entity = new;
            }
        }
        if let Some(parent) = w.parent {
            world.entity_mut(new).insert(super::fracture::FragmentOf(parent));
        }
        world.resource_mut::<crate::inspector::graphs::History>().remap(w.old, new);
        let mut sel = world.resource_mut::<crate::inspector::Selected>();
        if sel.0 == Some(w.old) {
            sel.0 = Some(new);
        }
    }
    world.resource_mut::<super::body::LastSpawned>().0 = saved_last;

    // Remove bodies created after this moment.
    let mut later = world.query_filtered::<Entity, With<PhysicsBody>>();
    let later: Vec<Entity> =
        later.iter(world).filter(|e| !states.iter().any(|s| s.entity == *e)).collect();
    for e in later {
        super::body::DespawnBody(e).apply(world);
    }

    for st in &states {
        let Ok(mut entity) = world.get_entity_mut(st.entity) else { continue };
        let mut tr = *entity.get::<Transform>().unwrap();
        tr.translation = st.pos;
        tr.rotation = st.rot;
        entity.insert((
            tr,
            // Rapier picks up the teleport from the GlobalTransform change.
            GlobalTransform::from(tr),
            Velocity { linear: st.linvel, angular: st.angvel },
        ));
        if let Some(mut kin) = entity.get_mut::<Kinematics>() {
            kin.accel = st.accel;
            kin.prev_vel = st.linvel;
        }
        if let Some(mut h) = entity.get_mut::<PoseHistory>() {
            h.prev.pos = st.pos;
            h.prev.rot = st.rot;
            h.curr = h.prev;
        }
        if let Some(mut f) = entity.get_mut::<ForceBreakdown>() {
            *f = st.forces;
        }
    }

    world.resource_mut::<SimClock>().t = t;
    // The "future" is valid while it has the same bodies; beyond that the set differs, so drop it.
    let mut timeline = world.resource_mut::<Timeline>();
    let same = |f: &Frame| {
        f.bodies.len() == states.len()
            && f.bodies.iter().zip(&states).all(|(a, b)| a.entity == b.entity || states.iter().any(|s| s.entity == a.entity))
    };
    let from = timeline.frames.partition_point(|f| f.t <= t + 1e-9);
    let cut = timeline.frames.range(from..).find(|f| !same(f)).map(|f| f.t);
    if let Some(cut) = cut {
        timeline.cut_from(cut);
        world.resource_mut::<crate::inspector::graphs::History>().cut_from(cut);
    }
    if let Some(p) = world.resource_mut::<crate::problem::ActiveProblem>().0.as_mut() {
        if t - p.born_at < p.scenario.check_t as f64 {
            p.result = None;
        }
    }
    // The remainder in the fixed-time "accumulator" belongs to a future that no longer exists.
    let mut fixed = world.resource_mut::<Time<Fixed>>();
    let over = fixed.overstep();
    fixed.discard_overstep(over);
}
