//! Physics bodies and their smooth drawing.
//!
//! Each body is TWO entities:
//!   • physical: RigidBody + Collider; Rapier writes its Transform once per step (60 Hz);
//!   • visual: a mesh; every FRAME we interpolate its Transform between the last
//!     two physical poses.
//!
//! Why: the frame rate differs from the physics step rate. Without interpolation a
//! body "stands still" for several frames and then jumps, which is especially
//! noticeable in ×0.25 slow motion, where one step spans ~4 frames.
//! Splitting the entities guarantees that our smooth pose never gets back
//! into the physics.

use bevy::{prelude::*, transform::TransformSystems};
use bevy_rapier3d::prelude::*;

use super::time_control::SimClock;

/// Body shape. Sizes in metres: cube side, ball radius.
#[derive(Clone, Copy, Debug)]
pub enum BodyShape {
    Cube { size: f32 },
    Ball { radius: f32 },
}

/// Description of a body to create (everything in SI).
#[derive(Clone, Debug)]
pub struct BodySpec {
    pub shape: BodyShape,
    pub mass: f32,
    pub position: Vec3,
    pub velocity: Vec3,
    /// Shade of grey 0…1.
    pub shade: f32,
}

/// Physics body. `visual` is the entity that draws it.
#[derive(Component)]
pub struct PhysicsBody {
    /// Sequential number, for the "Body #3" caption.
    pub number: u32,
    pub shape: BodyShape,
    pub mass: f32,
    pub visual: Entity,
    /// Creation time by the simulation clock, s. Needed for comparison with formulas
    /// (t in a formula = current time − birth time).
    pub born_at: f64,
}

impl PhysicsBody {
    /// Half of the body's height, used to place labels above it.
    pub fn shape_half_height(&self) -> f32 {
        match self.shape {
            BodyShape::Cube { size } => size / 2.0,
            BodyShape::Ball { radius } => radius,
        }
    }
}

/// Acceleration measured from the simulation itself: a = Δv / Δt over the last step.
/// Rapier stores only velocity, not acceleration, so we compute it ourselves.
/// This is the body's REAL acceleration: ≈ g in free fall, ≈ 0 when lying on the
/// floor, a short large spike at an impact (as it is physically).
#[derive(Component, Default)]
pub struct Kinematics {
    /// Acceleration, m/s².
    pub accel: Vec3,
    /// Velocity at the previous step, from which Δv is obtained.
    pub(crate) prev_vel: Vec3,
}

/// Counter for body numbers.
#[derive(Resource, Default)]
struct BodyCounter(u32);

/// The last two physical poses, for interpolation.
#[derive(Component)]
pub(crate) struct PoseHistory {
    pub(crate) prev: Isometry,
    pub(crate) curr: Isometry,
}

/// Pose of a body: position and rotation.
#[derive(Clone, Copy)]
pub(crate) struct Isometry {
    pub(crate) pos: Vec3,
    pub(crate) rot: Quat,
}

impl From<&Transform> for Isometry {
    fn from(t: &Transform) -> Self {
        Self { pos: t.translation, rot: t.rotation }
    }
}

/// The visual half of a body.
#[derive(Component)]
pub struct BodyVisual {
    pub body: Entity,
}

/// Shared meshes: a unit cube and ball, the size is set by scaling.
#[derive(Resource)]
struct BodyAssets {
    cube: Handle<Mesh>,
    ball: Handle<Mesh>,
    /// Stripes on the ball: without them you cannot see it roll and spin.
    ball_stripes: Handle<Image>,
}

/// Registers bodies: recording poses, measuring acceleration and forces, smooth drawing.
pub struct BodyPlugin;

impl Plugin for BodyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BodyCounter>()
            .init_resource::<LastSpawned>()
            .add_systems(Startup, init_assets)
            .add_systems(
                FixedUpdate,
                (record_poses, measure_acceleration, super::forces::compute_forces)
                    .chain()
                    .after(PhysicsSet::Writeback),
            )
            .add_systems(
                PostUpdate,
                interpolate_visuals.in_set(VisualSync).before(TransformSystems::Propagate),
            )
            .add_systems(
                FixedUpdate,
                super::forces::apply_forces.before(PhysicsSet::SyncBackend),
            )
            .add_systems(Update, despawn_fallen);
    }
}

/// Prepare the shared cube and ball meshes.
fn init_assets(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(BodyAssets {
        cube: meshes.add(rounded_cube(0.025)),
        ball: meshes.add(Sphere::new(1.0).mesh().uv(48, 24)),
        ball_stripes: images.add(ball_stripes()),
    });
}

/// A unit cube with rounded edges: light plays on the bevels, and neighbouring cubes
/// do not merge into one blob. Collisions use the exact cube.
fn rounded_cube(r: f32) -> Mesh {
    use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology}};
    let inner = 0.5 - r;
    // Face grid: a flat middle and 3 steps per quarter of the rounding.
    let arc = [0.0f32, 0.268, 0.577, 1.0];
    let line: Vec<f32> =
        arc.iter().rev().map(|k| -inner - r * k).chain(arc.iter().map(|k| inner + r * k)).collect();
    let n = line.len();
    let (mut pos, mut nrm, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for axis in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
        let u = Vec3::new(axis.y, axis.z, axis.x);
        let v = axis.cross(u); // u × v = axis: outward winding
        let base = pos.len() as u32;
        for &b in &line {
            for &a in &line {
                let p = axis * 0.5 + u * a + v * b;
                let core = p.clamp(Vec3::splat(-inner), Vec3::splat(inner));
                let normal = (p - core).normalize();
                pos.push((core + normal * r).to_array());
                nrm.push(normal.to_array());
            }
        }
        for j in 0..n as u32 - 1 {
            for i in 0..n as u32 - 1 {
                let k = base + j * n as u32 + i;
                let up = k + n as u32;
                idx.extend([k, k + 1, up + 1, k, up + 1, up]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_indices(Indices::U32(idx))
}

/// Ball pattern: a dark belt and two meridians.
fn ball_stripes() -> Image {
    use bevy::{
        asset::RenderAssetUsages,
        render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    };
    // Image size: longitude has twice as many pixels as latitude.
    const W: usize = 512;
    const H: usize = 256;
    let mut data = Vec::with_capacity(W * H * 4);
    for y in 0..H {
        let lat = ((y as f32 + 0.5) / H as f32 - 0.5) * std::f32::consts::PI;
        for x in 0..W {
            let u = (x as f32 + 0.5) / W as f32;
            // Distance to the lines on the surface of a unit ball.
            let lon = ((u * 2.0).fract() - 0.5).abs() * std::f32::consts::PI;
            let d = lat.abs().min(lon * lat.cos());
            let line = 1.0 - ((d - 0.045) / 0.014).clamp(0.0, 1.0);
            let c = (255.0 * (1.0 - 0.62 * line)) as u8;
            data.extend([c, c, c, 255]);
        }
    }
    Image::new(
        Extent3d { width: W as u32, height: H as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Command that creates a body. It works through `Commands`, so any system can
/// issue it (tools, problems, lessons).
pub struct SpawnBody(pub BodySpec);

impl Command for SpawnBody {
    type Out = ();

    fn apply(self, world: &mut World) {
        let spec = self.0;
        let (mesh, scale, collider, texture) = {
            let assets = world.resource::<BodyAssets>();
            match spec.shape {
                BodyShape::Cube { size } => (
                    assets.cube.clone(),
                    Vec3::splat(size),
                    Collider::cuboid(size / 2.0, size / 2.0, size / 2.0),
                    None,
                ),
                BodyShape::Ball { radius } => {
                    let stripes = Some(assets.ball_stripes.clone());
                    (assets.ball.clone(), Vec3::splat(radius), Collider::ball(radius), stripes)
                }
            }
        };
        let material = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(spec.shade, spec.shade, spec.shade),
                base_color_texture: texture,
                perceptual_roughness: 0.5,
                ..default()
            });

        let born_at = world.resource::<SimClock>().t;
        let (friction, restitution) = {
            let planet = world.resource::<crate::scene::Planet>();
            (planet.friction(), planet.restitution())
        };
        let number = {
            let mut counter = world.resource_mut::<BodyCounter>();
            counter.0 += 1;
            counter.0
        };
        let pose = Transform::from_translation(spec.position);
        let visual = world
            .spawn((
                Name::new("BodyVisual"),
                Mesh3d(mesh),
                MeshMaterial3d(material),
                pose.with_scale(scale),
            ))
            .id();

        let mut body = world.spawn((
            Name::new("Body"),
            PhysicsBody { number, shape: spec.shape, mass: spec.mass, visual, born_at },
            Kinematics { accel: Vec3::ZERO, prev_vel: spec.velocity },
            super::forces::ForceBreakdown::default(),
            RigidBody::Dynamic,
            collider,
            // Mass is set explicitly. By default Rapier derives it from a density of 1, so
            // "400 kg" would silently turn into another number.
            ColliderMassProperties::Mass(spec.mass),
            Velocity::linear(spec.velocity),
            // The material is shared by the world (see Planet): μ and e are set in the World panel.
            restitution,
            friction,
            pose,
            PoseHistory { prev: (&pose).into(), curr: (&pose).into() },
        ));
        // Small fast bodies may "slip" through a thin object in one step.
        // CCD (continuous collision detection) catches that.
        if matches!(spec.shape, BodyShape::Ball { .. }) {
            body.insert(Ccd::enabled());
        }
        let body = body.id();
        world.entity_mut(visual).insert(BodyVisual { body });
        world.resource_mut::<LastSpawned>().0 = Some(body);
    }
}

/// Set: visual poses of bodies are updated for this frame (for the following camera).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct VisualSync;

/// The last created body, so that the interface can select it right away.
#[derive(Resource, Default)]
pub struct LastSpawned(pub Option<Entity>);

/// After every physics step shift the history: curr -> prev, new pose -> curr.
fn record_poses(mut bodies: Query<(&Transform, &mut PoseHistory)>) {
    for (transform, mut history) in &mut bodies {
        history.prev = history.curr;
        history.curr = transform.into();
    }
}

/// a = Δv / Δt for every body after a physics step.
fn measure_acceleration(time: Res<Time<Fixed>>, mut bodies: Query<(&Velocity, &mut Kinematics)>) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (velocity, mut kin) in &mut bodies {
        kin.accel = (velocity.linear - kin.prev_vel) / dt;
        kin.prev_vel = velocity.linear;
    }
}

/// Delete a body together with its visual part.
pub struct DespawnBody(pub Entity);

impl Command for DespawnBody {
    type Out = ();

    fn apply(self, world: &mut World) {
        let visual = world.get::<PhysicsBody>(self.0).map(|b| b.visual);
        if let Some(visual) = visual {
            world.despawn(visual);
        }
        world.despawn(self.0);
    }
}

/// Every frame: pose = a mix of prev and curr, weighted by "how much has passed from
/// the last step to the next one" (overstep_fraction ∈ [0, 1)).
/// On pause the fraction does not change, so the picture truly freezes.
pub(crate) fn interpolate_visuals(
    fixed: Res<Time<Fixed>>,
    bodies: Query<&PoseHistory>,
    mut visuals: Query<(&BodyVisual, &mut Transform)>,
) {
    let alpha = fixed.overstep_fraction();
    for (visual, mut transform) in &mut visuals {
        if let Ok(h) = bodies.get(visual.body) {
            transform.translation = h.prev.pos.lerp(h.curr.pos, alpha);
            transform.rotation = h.prev.rot.slerp(h.curr.rot, alpha);
        }
    }
}

/// Delete bodies that fell out of the world (together with the visual part).
fn despawn_fallen(mut commands: Commands, bodies: Query<(Entity, &Transform), With<PhysicsBody>>) {
    for (entity, transform) in &bodies {
        if transform.translation.y < -150.0 {
            commands.queue(DespawnBody(entity));
        }
    }
}
