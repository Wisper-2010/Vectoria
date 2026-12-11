//! Visualisation of physical quantities.
//!
//!   V - show/hide velocity vectors
//!   F - show/hide forces of the selected body
//!   G - show/hide graphs of the selected body
//!   T - show/hide the trajectory trail of the selected body
//!
//! The orange accent is the only colour in a monochrome world, so physical
//! quantities stand out and are readable both against the black sky and on the
//! light floor (a white arrow got lost on a white floor).
//!
//! The velocity vector is an arrow from the centre of the body. Its length is the
//! path the body covers in VELOCITY_ARROW_SECS at this speed (i.e. the arrow is
//! |v|·t in metres, directly readable at the scale of the scene).

use bevy::prelude::*;
use bevy_rapier3d::prelude::Velocity;

use crate::sim::body::{BodyVisual, PhysicsBody};

/// The velocity arrow shows the path covered in this many seconds: 4 m/s -> 1 m.
pub const VELOCITY_ARROW_SECS: f32 = 0.25;
/// The orange colour of arrows and selection.
pub const ACCENT: Color = Color::srgb(1.0, 0.48, 0.05);
/// Below this speed no arrow is drawn, so a body at rest does not "twitch" with arrows.
const MIN_SPEED: f32 = 0.05;

/// What to draw in the scene on top of bodies.
#[derive(Resource)]
pub struct VizSettings {
    /// Velocity vectors of all bodies.
    pub velocity: bool,
    /// Forces of the selected body (drawn by the inspector).
    pub forces: bool,
    /// Graphs of the selected body (drawn by the inspector).
    pub graphs: bool,
    /// Trajectory trail of the selected body.
    pub trail: bool,
}

/// Registers the vectors in the scene.
pub struct VizPlugin;

impl Plugin for VizPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(VizSettings { velocity: true, forces: true, graphs: true, trail: true })
            .add_systems(Startup, configure_gizmos)
            .add_systems(
                Update,
                toggle_keys.run_if(crate::ui::keyboard_free).run_if(crate::menu::in_game),
            )
            // After interpolation: the arrow starts where the body is drawn.
            .add_systems(
                PostUpdate,
                draw_velocity
                    .after(bevy::transform::TransformSystems::Propagate)
                    .run_if(crate::menu::in_game),
            );
    }
}

/// Thicker lines (3 px instead of 2) on top of geometry: depth_bias = −1, so a vector
/// that goes into a neighbouring body is still fully visible.
fn configure_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<DefaultGizmoConfigGroup>();
    config.line.width = 3.0;
    config.depth_bias = -1.0;
}

/// V - velocity, F - forces, G - graphs, T - trail.
fn toggle_keys(keys: Res<ButtonInput<KeyCode>>, mut settings: ResMut<VizSettings>) {
    if keys.just_pressed(KeyCode::KeyV) {
        settings.velocity = !settings.velocity;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        settings.forces = !settings.forces;
    }
    if keys.just_pressed(KeyCode::KeyG) {
        settings.graphs = !settings.graphs;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        settings.trail = !settings.trail;
    }
}

/// An orange velocity arrow for every moving body.
fn draw_velocity(
    settings: Res<VizSettings>,
    mut gizmos: Gizmos,
    bodies: Query<&Velocity, With<PhysicsBody>>,
    visuals: Query<(&BodyVisual, &Transform)>,
    scrub: Res<crate::sim::rewind::Scrub>,
    smoothed: Res<crate::inspector::Smoothed>,
) {
    if !settings.velocity {
        return;
    }
    for (visual, transform) in &visuals {
        // For the selected body it is smoothed: the label is attached to the arrow tip.
        // While rewinding, only its velocity at that moment is known.
        let broken = smoothed.body.is_some_and(|b| b.broken);
        let v = if smoothed.entity == Some(visual.body) && (!broken || scrub.previewing()) {
            smoothed.velocity
        } else if scrub.previewing() {
            continue;
        } else if let Ok(velocity) = bodies.get(visual.body) {
            velocity.linear
        } else {
            continue;
        };
        if v.length() < MIN_SPEED {
            continue;
        }
        let from = transform.translation;
        gizmos
            .arrow(from, from + v * VELOCITY_ARROW_SECS, ACCENT)
            .with_tip_length(0.25);
    }
}
