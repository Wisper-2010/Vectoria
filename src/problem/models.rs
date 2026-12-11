//! 3D models of objects from the statement: scooter, car, sled, puck, ball, stone.
//!
//! The physics does not change: the problem's body is still a 1 m cube or a ball,
//! and that is what is compared with the formulas. Only the drawing changes: instead
//! of a cube the visual entity gets child parts made of simple shapes, in the
//! monochrome "Animation vs. Physics" style with orange accents.
//! Wheels spin at the speed of the body (ω = v / r).

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use bevy_rapier3d::prelude::Velocity;

use super::parse::ObjectKind;
use crate::sim::body::PhysicsBody;

/// Registers models of objects from the statement (car, scooter, sled…).
pub struct ModelsPlugin;

impl Plugin for ModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, spin_wheels.run_if(crate::menu::in_game));
    }
}

/// The body is drawn as a model: it needs no cube-shaped selection frame.
#[derive(Component)]
pub struct Dressed;

/// A wheel: spins around its axis at the speed of the body.
#[derive(Component)]
struct Wheel {
    /// Radius, m.
    radius: f32,
    angle: f32,
    /// Rotation that lays the cylinder (Y axis) across the direction of motion (Z axis).
    base: Quat,
    body: Entity,
}

/// Assembly helper: attaches the model to the body part by part.
struct Kit<'a> {
    world: &'a mut World,
    parent: Entity,
    /// Body size, m; the model is defined in fractions of it.
    scale: f32,
    body: Entity,
}

impl Kit<'_> {
    /// Grey matte material of brightness g.
    fn gray(&mut self, g: f32) -> Handle<StandardMaterial> {
        self.world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color: Color::srgb(g, g, g),
            perceptual_roughness: 0.55,
            ..default()
        })
    }

    /// Orange glowing material.
    fn accent(&mut self) -> Handle<StandardMaterial> {
        self.world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color: Color::srgb_u8(255, 140, 40),
            emissive: LinearRgba::rgb(2.5, 1.0, 0.25),
            ..default()
        })
    }

    /// Add a part: shape, material, place relative to the body.
    fn part(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, tr: Transform) -> Entity {
        let mesh = self.world.resource_mut::<Assets<Mesh>>().add(mesh.into());
        let e = self.world.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), tr)).id();
        self.world.entity_mut(self.parent).add_child(e);
        e
    }

    /// A box part.
    fn cuboid(&mut self, size: Vec3, at: Vec3, mat: &Handle<StandardMaterial>) -> Entity {
        self.part(Cuboid::from_size(size), mat, Transform::from_translation(at))
    }

    /// A wheel of radius r and width w; its axis is across the motion.
    fn wheel(&mut self, r: f32, w: f32, at: Vec3, tire: &Handle<StandardMaterial>, hub: &Handle<StandardMaterial>) {
        let base = Quat::from_rotation_x(FRAC_PI_2);
        let e = self.part(Cylinder::new(r, w), tire, Transform::from_translation(at).with_rotation(base));
        // A hub with a spoke, so that the rotation is visible.
        let spoke = self.world.resource_mut::<Assets<Mesh>>().add(Cuboid::new(r * 1.6, w * 1.08, r * 0.18));
        let s = self.world.spawn((Mesh3d(spoke), MeshMaterial3d(hub.clone()), Transform::IDENTITY)).id();
        self.world.entity_mut(e).add_child(s);
        let body = self.body;
        self.world.entity_mut(e).insert(Wheel { radius: r * self.scale, angle: 0.0, base, body });
    }
}

/// Draw the problem's body as the object from the statement.
/// Models use units of the body size (1 m cube: floor at y = −0.5; ball: radius 1).
pub fn dress(world: &mut World, body: Entity, kind: ObjectKind) {
    if kind == ObjectKind::Block {
        return;
    }
    let Some(visual) = world.get::<PhysicsBody>(body).map(|b| b.visual) else { return };
    world.entity_mut(visual).remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();
    world.entity_mut(body).insert(Dressed);
    // The model is larger than the cube collider, at a recognisable scale (a car is ~3 m).
    // It still stands on the floor: the model root is raised by 0.5·(k − 1).
    let k_size = match kind {
        ObjectKind::Car => 3.2,
        ObjectKind::Scooter => 1.4,
        ObjectKind::Sled => 1.3,
        _ => 1.0,
    };
    let lift = if matches!(kind, ObjectKind::Ball | ObjectKind::Stone) { 0.0 } else { 0.5 * (k_size - 1.0) };
    let root = world
        .spawn((Transform::from_xyz(0.0, lift, 0.0).with_scale(Vec3::splat(k_size)), Visibility::default()))
        .id();
    world.entity_mut(visual).add_child(root);
    // Visual scale = body size; the model has relative sizes.
    // Wheels need their radius in metres for ω = v / r.
    let scale = world.get::<Transform>(visual).map_or(1.0, |t| t.scale.x) * k_size;
    let mut k = Kit { world, parent: root, scale, body };
    let dark = k.gray(0.12);
    let mid = k.gray(0.45);
    let light = k.gray(0.85);
    let accent = k.accent();
    match kind {
        ObjectKind::Scooter => {
            // Deck, two wheels, steering column, handlebar, headlight.
            k.cuboid(Vec3::new(0.86, 0.06, 0.22), Vec3::new(0.0, -0.33, 0.0), &light);
            k.wheel(0.13, 0.07, Vec3::new(0.42, -0.37, 0.0), &dark, &mid);
            k.wheel(0.13, 0.07, Vec3::new(-0.42, -0.37, 0.0), &dark, &mid);
            k.part(
                Cuboid::new(0.05, 0.8, 0.05),
                &mid,
                Transform::from_xyz(0.38, 0.06, 0.0).with_rotation(Quat::from_rotation_z(-0.12)),
            );
            k.cuboid(Vec3::new(0.05, 0.05, 0.52), Vec3::new(0.33, 0.45, 0.0), &mid);
            k.cuboid(Vec3::new(0.04, 0.06, 0.1), Vec3::new(0.43, 0.25, 0.0), &accent);
            k.cuboid(Vec3::new(0.1, 0.05, 0.06), Vec3::new(-0.47, -0.27, 0.0), &accent);
        }
        ObjectKind::Car => {
            k.cuboid(Vec3::new(1.0, 0.3, 0.56), Vec3::new(0.0, -0.17, 0.0), &light);
            k.cuboid(Vec3::new(0.56, 0.24, 0.5), Vec3::new(-0.06, 0.1, 0.0), &mid);
            k.cuboid(Vec3::new(0.5, 0.18, 0.51), Vec3::new(-0.06, 0.1, 0.0), &dark); // windows
            for x in [0.32, -0.32] {
                for z in [0.28, -0.28] {
                    k.wheel(0.16, 0.09, Vec3::new(x, -0.34, z), &dark, &mid);
                }
            }
            for z in [0.18, -0.18] {
                k.cuboid(Vec3::new(0.03, 0.06, 0.1), Vec3::new(0.5, -0.12, z), &accent);
            }
        }
        ObjectKind::Sled => {
            for z in [0.2, -0.2] {
                k.cuboid(Vec3::new(0.95, 0.04, 0.04), Vec3::new(0.0, -0.48, z), &mid);
                k.part(
                    Cuboid::new(0.2, 0.04, 0.04),
                    &mid,
                    Transform::from_xyz(0.53, -0.42, z).with_rotation(Quat::from_rotation_z(0.7)),
                );
                for x in [0.3, -0.3] {
                    k.cuboid(Vec3::new(0.04, 0.16, 0.04), Vec3::new(x, -0.38, z), &mid);
                }
            }
            k.cuboid(Vec3::new(0.8, 0.05, 0.5), Vec3::new(0.0, -0.28, 0.0), &light);
            k.cuboid(Vec3::new(0.06, 0.06, 0.5), Vec3::new(0.62, -0.38, 0.0), &accent);
        }
        ObjectKind::Puck => {
            k.part(Cylinder::new(0.4, 0.22), &dark, Transform::from_xyz(0.0, -0.39, 0.0));
            k.part(Cylinder::new(0.41, 0.03), &accent, Transform::from_xyz(0.0, -0.39, 0.0));
        }
        ObjectKind::Ball => {
            k.part(Sphere::new(1.0).mesh().ico(4).unwrap(), &light, Transform::IDENTITY);
            k.part(Torus::new(0.96, 1.04), &accent, Transform::IDENTITY);
        }
        ObjectKind::Stone => {
            k.part(
                Sphere::new(1.0).mesh().ico(1).unwrap(),
                &mid,
                Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, 0.4, 0.9, 0.2))
                    .with_scale(Vec3::new(1.05, 0.82, 0.93)),
            );
        }
        ObjectKind::Block => {}
    }
}

/// ω = v / r: the wheel angle grows with the distance travelled (along the model's X axis).
fn spin_wheels(
    time: Res<Time>,
    bodies: Query<(&Velocity, &Transform), With<PhysicsBody>>,
    mut wheels: Query<(&mut Wheel, &mut Transform), Without<PhysicsBody>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (mut w, mut tr) in &mut wheels {
        let Ok((vel, body_tr)) = bodies.get(w.body) else { continue };
        let vx = (body_tr.rotation.inverse() * vel.linear).x;
        w.angle -= vx * dt / w.radius.max(1e-3);
        tr.rotation = Quat::from_rotation_z(w.angle) * w.base;
    }
}
