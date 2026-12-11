//! The planet: what everything stands on.
//!
//! The world is infinite: the physical floor is a Rapier half-space (y ≤ 0, no
//! edges and infinitely thick, so a fast body cannot slip through), and the visible
//! floor is a large slab that follows the camera in 10 m steps (the grid appears
//! still, the edges drown in the fog).
//!
//! Preset planets (`PLANETS`) define g, μ, e and the surface tint.

use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use bevy_rapier3d::prelude::{Collider, Friction, Restitution};

/// Physical conditions of the world, changed in the World panel.
#[derive(Resource, Debug, Clone)]
pub struct Planet {
    /// Which preset planet is selected (None - parameters were edited by hand).
    pub preset: Option<usize>,
    /// Gravitational acceleration at the surface, m/s².
    pub gravity: f32,
    /// Friction coefficient μ, one for the whole world (floor and all bodies).
    /// Rapier averages the coefficients of two bodies; when they are equal, contact μ = μ.
    pub friction: f32,
    /// Coefficient of restitution e: 0 - no bounce, 1 - perfectly elastic.
    pub restitution: f32,
    /// Surface colour (linear RGB), set by the planet.
    pub ground: [f32; 3],
    /// Whether to generate terrain and objects while flying.
    pub props: bool,
    /// Whether bodies break when overloaded.
    pub fracture: bool,
    /// Strength of the bodies' material, Pa: a body breaks when the contact force
    /// divided by the cross-section exceeds this value (σ = F / S).
    pub strength: f32,
    /// Force limit of the "hand" (LMB), N. The hand cannot pull harder: it will not
    /// lift a heavy body, only drag it.
    pub hand_force: f32,
}

impl Planet {
    /// Friction and restitution in the form Rapier understands.
    pub fn friction(&self) -> Friction {
        Friction::coefficient(self.friction)
    }
    pub fn restitution(&self) -> Restitution {
        Restitution::coefficient(self.restitution)
    }

    /// Select a preset planet: g, μ, e and the surface colour.
    pub fn apply_preset(&mut self, i: usize) {
        let p = &PLANETS[i];
        self.preset = Some(i);
        self.gravity = p.g;
        self.friction = p.mu;
        self.restitution = p.e;
        self.ground = p.ground;
    }
}

/// Preset planet.
pub struct PlanetPreset {
    pub ru: &'static str,
    pub en: &'static str,
    /// Gravitational acceleration, m/s²; friction μ; restitution e.
    pub g: f32,
    pub mu: f32,
    pub e: f32,
    /// Surface colour (sRGB 0…1).
    pub ground: [f32; 3],
    /// Description for the tooltip.
    pub about_ru: &'static str,
    pub about_en: &'static str,
}

/// Preset planets. g of Earth, the Moon, Mars and Jupiter is real; the other values
/// were chosen so that the conditions differ noticeably.
pub const PLANETS: [PlanetPreset; 7] = [
    PlanetPreset {
        ru: "Земля", en: "Earth", g: 9.81, mu: 0.5, e: 0.3, ground: [0.75, 0.75, 0.77],
        about_ru: "g = 9.81 м/с², обычный пол", about_en: "g = 9.81 m/s², ordinary floor",
    },
    PlanetPreset {
        ru: "Луна", en: "Moon", g: 1.62, mu: 0.6, e: 0.2, ground: [0.46, 0.46, 0.47],
        about_ru: "g в 6 раз меньше земного, пыльный реголит", about_en: "g is 6× lower, dusty regolith",
    },
    PlanetPreset {
        ru: "Марс", en: "Mars", g: 3.71, mu: 0.55, e: 0.25, ground: [0.62, 0.38, 0.27],
        about_ru: "g = 3.71 м/с², ржавый грунт", about_en: "g = 3.71 m/s², rusty soil",
    },
    PlanetPreset {
        ru: "Юпитер", en: "Jupiter", g: 24.79, mu: 0.5, e: 0.3, ground: [0.66, 0.55, 0.40],
        about_ru: "g в 2.5 раза больше земного (как будто есть твёрдая поверхность)",
        about_en: "g is 2.5× Earth's (as if it had a solid surface)",
    },
    PlanetPreset {
        ru: "Ледяная", en: "Ice", g: 9.81, mu: 0.05, e: 0.1, ground: [0.70, 0.80, 0.88],
        about_ru: "земное g, но лёд: μ = 0.05 — тела скользят далеко", about_en: "Earth g, but ice: μ = 0.05",
    },
    PlanetPreset {
        ru: "Батут", en: "Trampoline", g: 9.81, mu: 0.5, e: 0.95, ground: [0.78, 0.74, 0.82],
        about_ru: "e = 0.95 — удары почти без потерь энергии", about_en: "e = 0.95 — nearly lossless bounces",
    },
    PlanetPreset {
        ru: "Невесомость", en: "Zero g", g: 0.0, mu: 0.5, e: 0.3, ground: [0.85, 0.85, 0.87],
        about_ru: "g = 0 — тела летят по прямой (I закон Ньютона)", about_en: "g = 0 — bodies fly straight (Newton's 1st law)",
    },
];

impl Default for Planet {
    fn default() -> Self {
        let mut p = Self {
            preset: None,
            gravity: 9.81,
            friction: 0.5,
            restitution: 0.3,
            ground: [0.75, 0.75, 0.77],
            props: true,
            fracture: true,
            // 15 kPa: a 1 m, 10 kg cube breaks when dropped from ~20 m,
            // and a 1 m cube heavier than ~1.5 t breaks under its own weight.
            strength: 15_000.0,
            // ~2 kN: lifts up to ~200 kg.
            hand_force: 2_000.0,
        };
        p.apply_preset(0);
        p
    }
}

/// Floor markings: a regular material plus lines every 1 and 10 m (grid.wesl).
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct GridLines {}

impl MaterialExtension for GridLines {
    fn fragment_shader() -> ShaderRef {
        "embedded://vectoria/scene/grid.wesl".into()
    }
}

/// Floor material: the standard Bevy material + our grid.
pub type Ground = ExtendedMaterial<StandardMaterial, GridLines>;

/// The visible floor; follows the camera.
#[derive(Component)]
pub struct PlanetSurface;

/// Side of the visible slab, m. Fog dissolves everything beyond ~190 m.
const SURFACE: f32 = 1200.0;

/// Create the floor: the visible slab and the invisible infinite support for physics.
pub fn spawn_planet(
    mut commands: Commands,
    planet: Res<Planet>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Ground>>,
) {
    let [r, g, b] = planet.ground;
    // A "glowing" floor: its own emission is added to the sunlight. 0.12 - the floor
    // is light even in the shade, but shadows of bodies are still readable on it.
    let material = StandardMaterial {
        base_color: Color::srgb(r, g, b),
        emissive: LinearRgba::gray(0.12),
        perceptual_roughness: 0.35,
        reflectance: 0.6,
        ..default()
    };
    commands.spawn((
        Name::new("PlanetSurface"),
        PlanetSurface,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(SURFACE, SURFACE))),
        MeshMaterial3d(materials.add(Ground { base: material, extension: GridLines {} })),
        Transform::default(),
    ));
    // The physical floor: an infinite half-space y ≤ 0.
    commands.spawn((
        Name::new("Ground"),
        Collider::halfspace(Vec3::Y).expect("нормаль не нулевая"),
        planet.friction(),
        planet.restitution(),
        Transform::default(),
    ));
}

/// The floor slab follows the camera in 10 m steps, so the grid and floor "stand still".
pub fn follow_surface(
    camera: Single<&GlobalTransform, With<crate::camera::Spectator>>,
    mut surface: Single<&mut Transform, With<PlanetSurface>>,
) {
    let c = camera.translation();
    let snapped = Vec3::new((c.x / 10.0).round() * 10.0, 0.0, (c.z / 10.0).round() * 10.0);
    if surface.translation != snapped {
        surface.translation = snapped;
    }
}

/// μ or e changed - pass them to all colliders (floor, bodies, world objects);
/// the planet changed - repaint the floor.
pub fn apply_planet_changes(
    mut commands: Commands,
    planet: Res<Planet>,
    colliders: Query<Entity, With<Collider>>,
    surface: Query<&MeshMaterial3d<Ground>, With<PlanetSurface>>,
    mut materials: ResMut<Assets<Ground>>,
) {
    if !planet.is_changed() {
        return;
    }
    for e in &colliders {
        commands.entity(e).try_insert((planet.friction(), planet.restitution()));
    }
    let [r, g, b] = planet.ground;
    for m in &surface {
        if let Some(mut mat) = materials.get_mut(&m.0) {
            mat.base.base_color = Color::srgb(r, g, b);
        }
    }
}
