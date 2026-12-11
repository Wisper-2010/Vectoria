//! Starry sky.
//!
//! Stars are small glowing spheres on a large sphere around the camera.
//! The trick: every frame the whole sphere is moved to the camera position (without
//! rotation). However far you fly, you never reach the stars: they behave as
//! infinitely distant, just like the real sky.

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

/// Radius of the celestial sphere, m. Less than the camera's far plane (1000 m),
/// otherwise the stars would be clipped.
const SKY_RADIUS: f32 = 800.0;
/// Number of stars in the sky.
const STAR_COUNT: usize = 2200;

/// Root of all stars; `follow_camera` moves it along with the camera.
#[derive(Component)]
pub struct StarField;

/// Create the starry sky.
pub fn spawn_stars(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // All stars of one brightness are merged into ONE mesh (3 entities in total):
    // the sky follows the camera every frame, and with thousands of child entities the
    // engine would recompute a matrix and check the visibility of each one every frame.
    let base = Sphere::new(1.0).mesh().ico(1).unwrap();
    let base_pos: Vec<Vec3> = match base.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(p)) => p.iter().map(|&v| Vec3::from(v)).collect(),
        _ => return,
    };
    let base_idx: Vec<u32> = base.indices().map_or(Vec::new(), |i| i.iter().map(|i| i as u32).collect());
    // By brightness: positions, normals, indices.
    let mut parts: [(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>); 3] = Default::default();

    // Three brightness levels. unlit: a star is not lit by the sun, it glows itself.
    // Values > 1.0 are needed for bloom, which highlights only what is brighter than
    // "white". fog_enabled: false - otherwise the fog that hides the far edge of the
    // floor would hide the stars too (they are farther than any edge).
    let star_materials: Vec<_> = [1.5, 3.0, 8.0]
        .into_iter()
        .map(|b| {
            materials.add(StandardMaterial {
                base_color: Color::linear_rgb(b, b, b),
                unlit: true,
                fog_enabled: false,
                ..default()
            })
        })
        .collect();

    let mut rng = Lcg(0x5EED_1234);

    for _ in 0..STAR_COUNT {
        // A uniform point on a sphere: height y is uniform in [-1, 1], azimuth is uniform
        // in [0, 2π). (If both ANGLES were uniform, stars would crowd at the poles.)
        let y = rng.next_f32() * 2.0 - 1.0;
        // The lower hemisphere is hidden by the floor anyway.
        if y < -0.05 {
            continue;
        }
        let phi = rng.next_f32() * std::f32::consts::TAU;
        let r_xz = (1.0 - y * y).sqrt();
        let dir = Vec3::new(r_xz * phi.cos(), y, r_xz * phi.sin());

        // Many small ones, few large ones, as in the real sky.
        let size = 0.45 + rng.next_f32().powi(3) * 1.35;
        let (pos, nrm, idx) = &mut parts[(rng.next_f32() * 3.0) as usize % 3];
        let offset = pos.len() as u32;
        let center = dir * SKY_RADIUS;
        for &p in &base_pos {
            pos.push((center + p * size).to_array());
            nrm.push(p.to_array());
        }
        idx.extend(base_idx.iter().map(|i| i + offset));
    }

    commands
        .spawn((Name::new("StarField"), StarField, Transform::default(), Visibility::default()))
        .with_children(|sky| {
            for ((pos, nrm, idx), material) in parts.into_iter().zip(star_materials) {
                let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
                    .with_inserted_indices(Indices::U32(idx));
                sky.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material),
                    Transform::default(),
                    NotShadowCaster,
                ));
            }
        });
}

/// The sky follows the camera (position only, not rotation).
pub fn follow_camera(
    camera: Single<&Transform, (With<Camera3d>, Without<StarField>)>,
    mut sky: Single<&mut Transform, With<StarField>>,
) {
    sky.translation = camera.translation;
}

/// A tiny deterministic pseudo-random generator (LCG).
/// Enough to place stars, and it avoids an extra `rand` dependency.
/// The same seed gives the same sky on every launch.
struct Lcg(u64);

impl Lcg {
    /// The next number, uniform in [0, 1).
    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        // Upper 24 bits -> [0, 1)
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}
