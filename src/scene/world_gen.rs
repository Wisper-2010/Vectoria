//! Infinite world: 40×40 m chunks appear around the camera as it flies.
//!
//! Each chunk is built deterministically from its index (ix, iz): fly away, come
//! back, and everything is the same. Objects are static colliders in the
//! "monochrome monolith" style: columns, slabs, slopes, boulders. You can drop,
//! roll and break bodies on them. Distant chunks are removed.
//!
//! Near the origin and in the problem "corridor" (along the X axis in front of the
//! camera) there are no objects: problem scenes are built there.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use super::Planet;

/// Side of a chunk, m.
pub const CHUNK: f32 = 40.0;
/// How many chunks in each direction from the camera (fog beyond that).
const RADIUS: i32 = 4;

/// Which world chunks are currently built.
#[derive(Resource, Default)]
struct Chunks {
    /// Chunk index along X and Z -> its root.
    loaded: HashMap<IVec2, Entity>,
    /// Generation was on last time (if turned off, remove everything).
    enabled: bool,
}

/// Shared meshes and materials of objects, the same for all chunks (cheaper to draw).
#[derive(Resource)]
struct PropAssets {
    cube: Handle<Mesh>,
    rock: Handle<Mesh>,
    shades: [Handle<StandardMaterial>; 3],
    accent: Handle<StandardMaterial>,
}

/// Chunk root (its children are the objects).
#[derive(Component)]
pub struct Chunk;

/// Registers the infinite world: chunks are built around the camera as it flies.
pub struct WorldGenPlugin;

impl Plugin for WorldGenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Chunks>()
            .add_systems(Startup, init_assets)
            .add_systems(Update, stream_chunks);
    }
}

/// Prepare the shared shapes and materials of objects.
fn init_assets(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let gray = |m: &mut Assets<StandardMaterial>, g: f32| {
        m.add(StandardMaterial { base_color: Color::srgb(g, g, g), perceptual_roughness: 0.8, ..default() })
    };
    commands.insert_resource(PropAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        rock: meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap()),
        shades: [gray(&mut mats, 0.30), gray(&mut mats, 0.45), gray(&mut mats, 0.62)],
        accent: mats.add(StandardMaterial {
            base_color: Color::srgb_u8(255, 140, 40),
            emissive: LinearRgba::rgb(3.0, 1.2, 0.3),
            ..default()
        }),
    });
}

/// A simple deterministic generator (splitmix64).
struct Rng(u64);

impl Rng {
    /// The seed comes from the chunk index: fly away and back, and the world is the same.
    fn new(ix: i32, iz: i32) -> Self {
        Rng((ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (iz as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ 0x5EED)
    }
    /// The next pseudo-random number.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in [a, b).
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (self.next() >> 40) as f32 / (1u64 << 24) as f32 * (b - a)
    }
}

/// Problem scenes are built here, so no objects.
fn reserved(p: Vec2) -> bool {
    p.length() < 45.0 || (p.x.abs() < 140.0 && p.y > -25.0 && p.y < 130.0)
}

/// Keep the chunks around the camera built: remove distant ones, add missing ones.
fn stream_chunks(
    mut commands: Commands,
    planet: Res<Planet>,
    assets: Option<Res<PropAssets>>,
    camera: Single<&GlobalTransform, With<crate::camera::Spectator>>,
    mut chunks: ResMut<Chunks>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(assets) = assets else { return };
    // Generation was turned off: remove everything.
    if !planet.props {
        if chunks.enabled {
            for (_, e) in chunks.loaded.drain() {
                commands.entity(e).despawn();
            }
            chunks.enabled = false;
        }
        return;
    }
    chunks.enabled = true;

    let c = camera.translation();
    let here = IVec2::new((c.x / CHUNK).floor() as i32, (c.z / CHUNK).floor() as i32);

    // Remove distant ones (with a margin of one chunk, so they do not flicker at the border).
    let far: Vec<IVec2> = chunks
        .loaded
        .keys()
        .filter(|k| (**k - here).abs().max_element() > RADIUS + 1)
        .copied()
        .collect();
    for k in far {
        if let Some(e) = chunks.loaded.remove(&k) {
            commands.entity(e).despawn();
        }
    }

    // Build the missing ones. No more than 6 per frame: in fast flight the world
    // loads smoothly, without a hitch.
    let mut built = 0;
    for dz in -RADIUS..=RADIUS {
        for dx in -RADIUS..=RADIUS {
            let k = here + IVec2::new(dx, dz);
            if chunks.loaded.contains_key(&k) || built >= 6 {
                continue;
            }
            let e = build_chunk(&mut commands, &assets, &mut meshes, &planet, k);
            chunks.loaded.insert(k, e);
            built += 1;
        }
    }
}

/// Build one chunk. Returns its root.
fn build_chunk(
    commands: &mut Commands,
    a: &PropAssets,
    meshes: &mut Assets<Mesh>,
    planet: &Planet,
    k: IVec2,
) -> Entity {
    let origin = Vec2::new(k.x as f32, k.y as f32) * CHUNK;
    let root = commands
        .spawn((
            Name::new("Chunk"),
            Chunk,
            Transform::from_xyz(origin.x, 0.0, origin.y),
            Visibility::default(),
        ))
        .id();
    let mut rng = Rng::new(k.x, k.y);
    // 0-3 objects per chunk: the world is not empty, but not crowded either.
    let count = (rng.next() % 4) as usize;
    for _ in 0..count {
        let local = Vec2::new(rng.range(4.0, CHUNK - 4.0), rng.range(4.0, CHUNK - 4.0));
        if reserved(origin + local) {
            continue;
        }
        let yaw = Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU));
        let shade = a.shades[(rng.next() % 3) as usize].clone();
        let at = Vec3::new(local.x, 0.0, local.y);
        let kind = rng.next() % 10;
        let prop = match kind {
            // A monolith column, sometimes with an orange stripe.
            0..=2 => {
                let (w, h) = (rng.range(1.0, 3.0), rng.range(4.0, 18.0));
                let e = solid(commands, a, Vec3::new(w, h, w), at + Vec3::Y * h / 2.0, yaw, shade);
                if rng.next() % 3 == 0 {
                    let stripe = commands
                        .spawn((
                            Mesh3d(a.cube.clone()),
                            MeshMaterial3d(a.accent.clone()),
                            Transform::from_xyz(0.0, h * 0.3, 0.0).with_scale(Vec3::new(w * 1.02, 0.25, w * 1.02)),
                        ))
                        .id();
                    commands.entity(e).add_child(stripe);
                }
                e
            }
            // A low wide slab: a table to put bodies on.
            3..=4 => {
                let s = Vec3::new(rng.range(4.0, 10.0), rng.range(0.5, 2.5), rng.range(4.0, 10.0));
                solid(commands, a, s, at + Vec3::Y * s.y / 2.0, yaw, shade)
            }
            // A slope to roll and slide bodies on.
            5..=6 => {
                let (angle, len) = (rng.range(10.0, 35.0), rng.range(6.0, 16.0));
                match crate::ramp::wedge(angle, len, rng.range(3.0, 6.0)) {
                    Some((mesh, collider)) => commands
                        .spawn((
                            Mesh3d(meshes.add(mesh)),
                            MeshMaterial3d(shade),
                            collider,
                            RigidBody::Fixed,
                            Transform::from_translation(at).with_rotation(yaw),
                        ))
                        .id(),
                    None => continue,
                }
            }
            // A boulder.
            _ => {
                let r = rng.range(0.8, 3.0);
                commands
                    .spawn((
                        Mesh3d(a.rock.clone()),
                        MeshMaterial3d(shade),
                        Collider::ball(r),
                        RigidBody::Fixed,
                        Transform::from_translation(at + Vec3::Y * r * 0.6)
                            .with_rotation(yaw)
                            .with_scale(Vec3::splat(r)),
                    ))
                    .id()
            }
        };
        commands.entity(prop).insert((planet.friction(), planet.restitution()));
        commands.entity(root).add_child(prop);
    }
    root
}

/// A rectangular monolith: a collider of the exact size, the mesh is a scaled unit cube.
fn solid(
    commands: &mut Commands,
    a: &PropAssets,
    size: Vec3,
    center: Vec3,
    rot: Quat,
    mat: Handle<StandardMaterial>,
) -> Entity {
    let visual = commands
        .spawn((Mesh3d(a.cube.clone()), MeshMaterial3d(mat), Transform::from_scale(size)))
        .id();
    let e = commands
        .spawn((
            Collider::cuboid(size.x / 2.0, size.y / 2.0, size.z / 2.0),
            RigidBody::Fixed,
            Transform::from_translation(center).with_rotation(rot),
            Visibility::default(),
        ))
        .id();
    commands.entity(e).add_child(visual);
    e
}
