//! ScenePlugin: the surroundings in the "black space + light floor" style.
//!
//!   planet.rs    - planet (parameters + surface)
//!   sky.rs       - starry sky
//!   world_gen.rs - infinite generated world

mod planet;
mod sky;
pub mod world_gen;

pub use planet::{PLANETS, Planet};

use bevy::prelude::*;

/// Registers the scene: floor, sky, light, infinite world.
pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "grid.wesl");
        app.add_plugins(MaterialPlugin::<planet::Ground>::default())
            .insert_resource(ClearColor(Color::BLACK)) // space
            // Weak ambient light: the shadowed sides of bodies do not sink into pure black,
            // but are not "overexposed" either.
            .insert_resource(GlobalAmbientLight {
                color: Color::WHITE,
                brightness: 90.0,
                ..default()
            })
            .init_resource::<Planet>()
            .add_systems(
                Startup,
                (planet::spawn_planet, sky::spawn_stars, spawn_light),
            )
            .add_plugins(world_gen::WorldGenPlugin)
            .add_systems(
                Update,
                (sky::follow_camera, planet::follow_surface, planet::apply_planet_changes),
            );
    }
}

/// Fill light: never casts shadows, the settings do not touch it.
#[derive(Component)]
pub struct Fill;

/// Create the lights: a fill light on one side and the sun with shadows on the other.
fn spawn_light(mut commands: Commands) {
    // Fill light from the other side: weak, cold and without shadows.
    // Faces turned away from the sun differ from each other instead of merging.
    commands.spawn((
        Name::new("Fill"),
        Fill,
        DirectionalLight {
            illuminance: 900.0,
            color: Color::srgb(0.72, 0.82, 1.0),
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-35.0, 14.0, 30.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // Directional light with shadows. Shadows matter: they tell the eye whether a
    // body hangs in the air or stands on the ground.
    commands.spawn((
        Name::new("Sun"),
        DirectionalLight {
            illuminance: 8_200.0,
            color: Color::srgb(1.0, 0.975, 0.94),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(30.0, 50.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y),
        // Two shadow maps instead of four and only up to 60 m: farther shadows are small
        // and drown in the fog anyway, while an integrated GPU has half the work.
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 15.0,
            maximum_distance: 60.0,
            ..default()
        }
        .build(),
    ));
}
