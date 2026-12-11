//! Sandbox: the starting scene and the user's tools.
//!
//!   RMB (mouse captured)  - put a 1 m, 10 kg cube 4 m ahead
//!   Delete                - delete the selected body
//!   Backspace             - remove all bodies
//!
//! Bodies are created with the `SpawnBody` command, the same one problems use.

use bevy::{
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};

use crate::camera::{CameraInput, Spectator, is_captured};
use crate::sim::body::{BodyShape, BodySpec, DespawnBody, PhysicsBody, SpawnBody};

pub struct SandboxPlugin;

impl Plugin for SandboxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, spawn_demo)
            .add_systems(
                Update,
                (tools, clear_all.run_if(crate::ui::keyboard_free))
                    .before(CameraInput)
                    .run_if(crate::menu::in_game),
            );
    }
}

/// Starting scene: a small pyramid of cubes, so there is something to knock down.
fn spawn_demo(mut commands: Commands) {
    let size = 1.0;
    for layer in 0..3 {
        for i in 0..(3 - layer) {
            let x = (i as f32 - (2 - layer) as f32 / 2.0) * (size + 0.02);
            commands.queue(SpawnBody(BodySpec {
                shape: BodyShape::Cube { size },
                mass: 10.0,
                position: Vec3::new(x, size / 2.0 + layer as f32 * size, 0.0),
                velocity: Vec3::ZERO,
                shade: 0.55 + 0.15 * layer as f32,
            }));
        }
    }
}

fn tools(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    camera: Single<&Transform, With<Spectator>>,
) {
    // The mouse is not captured yet: the click goes to the camera, not to a tool.
    if !is_captured(&cursor) {
        return;
    }
    let forward = *camera.forward();

    // LMB does not throw balls: it selects the body under the crosshair (inspector).
    // A throw with given v₀ and angle is in the "+ Body" panel (N), by the formulas.
    if mouse.just_pressed(MouseButton::Right) {
        let mut p = camera.translation + forward * 4.0;
        p.y = p.y.max(0.5); // not below the floor
        commands.queue(SpawnBody(BodySpec {
            shape: BodyShape::Cube { size: 1.0 },
            mass: 10.0,
            position: p,
            velocity: Vec3::ZERO,
            shade: 0.7,
        }));
    }
}

fn clear_all(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    selected: Res<crate::inspector::Selected>,
    bodies: Query<Entity, With<PhysicsBody>>,
    ramps: Query<Entity, With<crate::ramp::Ramp>>,
) {
    if keys.just_pressed(KeyCode::Backspace) {
        for entity in &bodies {
            commands.queue(DespawnBody(entity));
        }
        for ramp in &ramps {
            commands.entity(ramp).despawn();
        }
    }
    if keys.just_pressed(KeyCode::Delete) {
        if let Some(e) = selected.0.filter(|e| bodies.contains(*e)) {
            commands.queue(DespawnBody(e));
        }
    }
}
