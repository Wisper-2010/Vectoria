//! Inclined plane: a fixed wedge with angle α.
//!
//! A classic: a body on an inclined plane. The wedge is a static convex Rapier
//! collider; μ and e are shared by the whole world (the World panel), so N, Ff and
//! Ff/N work on the wedge just as on the floor:
//!   • tan α < μ - the body stays (held by static friction),
//!   • tan α > μ - it slides with a = g(sin α − μ cos α).
//!
//! Created by the `SpawnRamp` command, which a problem or an AI can issue too.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use bevy_rapier3d::prelude::*;

/// Width of the wedge across the slope, m.
const WIDTH: f32 = 3.0;

/// Parameters are kept for a future command layer (an AI reading the scene).
#[derive(Component)]
#[allow(dead_code)]
pub struct Ramp {
    pub angle_deg: f32,
    pub length: f32,
}

/// Place a wedge: a base of `length` (horizontally), angle `angle_deg`.
/// `position` is the middle of the base on the floor; the slope descends towards `facing`.
pub struct SpawnRamp {
    pub angle_deg: f32,
    pub length: f32,
    pub position: Vec3,
    pub facing: Vec3,
}

impl Command for SpawnRamp {
    type Out = ();

    fn apply(self, world: &mut World) {
        let l = self.length.max(0.5);
        let Some((mesh, collider)) = wedge(self.angle_deg, l, WIDTH) else { return };
        let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color: Color::srgb(0.42, 0.42, 0.44),
            perceptual_roughness: 0.8,
            ..default()
        });
        let (friction, restitution) = {
            let p = world.resource::<crate::scene::Planet>();
            (p.friction(), p.restitution())
        };
        let dir = Vec3::new(self.facing.x, 0.0, self.facing.z).normalize_or(Vec3::Z);
        let rotation = Quat::from_rotation_arc(Vec3::Z, dir);
        world.spawn((
            Name::new("Ramp"),
            Ramp { angle_deg: self.angle_deg, length: l },
            RigidBody::Fixed,
            collider,
            friction,
            restitution,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_translation(Vec3::new(self.position.x, 0.0, self.position.z)).with_rotation(rotation),
        ));
    }
}

/// Wedge: base `length` × `width`, angle `angle_deg`; the high edge is at −Z.
/// The origin is the middle of the base on the floor.
pub fn wedge(angle_deg: f32, length: f32, width: f32) -> Option<(Mesh, Collider)> {
    let a = angle_deg.clamp(1.0, 80.0).to_radians();
    let h = length * a.tan();
    let (hw, hl) = (width / 2.0, length / 2.0);
    let pts = [
        Vec3::new(-hw, 0.0, -hl),
        Vec3::new(hw, 0.0, -hl),
        Vec3::new(-hw, 0.0, hl),
        Vec3::new(hw, 0.0, hl),
        Vec3::new(-hw, h, -hl),
        Vec3::new(hw, h, -hl),
    ];
    let collider = Collider::convex_hull(&pts)?;
    Some((wedge_mesh(&pts), collider))
}

/// Flat-shaded wedge: every face has its own vertices and normal.
fn wedge_mesh(p: &[Vec3; 6]) -> Mesh {
    let center = p.iter().copied().sum::<Vec3>() / 6.0;
    let faces: [&[usize]; 5] = [
        &[0, 1, 3, 2], // bottom
        &[0, 1, 5, 4], // back wall
        &[4, 5, 3, 2], // slope
        &[0, 2, 4],    // side −X
        &[1, 3, 5],    // side +X
    ];
    let (mut pos, mut nor, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for face in faces {
        let v: Vec<Vec3> = face.iter().map(|&i| p[i]).collect();
        let mut n = (v[1] - v[0]).cross(v[2] - v[0]).normalize();
        let fc = v.iter().copied().sum::<Vec3>() / v.len() as f32;
        let flip = n.dot(fc - center) < 0.0;
        if flip {
            n = -n;
        }
        let base = pos.len() as u32;
        for q in &v {
            pos.push(q.to_array());
            nor.push(n.to_array());
        }
        for k in 1..(v.len() as u32 - 1) {
            if flip {
                idx.extend([base, base + k + 1, base + k]);
            } else {
                idx.extend([base, base + k, base + k + 1]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_indices(Indices::U32(idx))
}

/// Acceleration of a body on the slope by the formulas (no rotation), m/s²: 0 - it stays.
pub fn slide_accel(angle_deg: f32, mu: f32, g: f32) -> f32 {
    let a = angle_deg.to_radians();
    (g * (a.sin() - mu * a.cos())).max(0.0)
}
