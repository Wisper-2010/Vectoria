//! Time control.
//!
//!   P        - pause / resume
//!   1…5      - speed ×0.25 ×0.5 ×1 ×2 ×4
//!   .        - on pause: exactly one physics step (1/60 s)
//!
//! Nothing is reinvented here: pause and speed are Bevy's built-in virtual time.
//! Physics (FixedUpdate) draws its steps from it.

use bevy::prelude::*;

/// Available time speeds (how many times faster than real time).
pub const SPEEDS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
/// Keys 1-5, in the order of SPEEDS.
const SPEED_KEYS: [KeyCode; 5] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
];

/// Simulation clock: how many seconds the world has lived. It grows by exactly dt
/// per physics step, so it matches the time in the formulas.
#[derive(Resource, Default)]
pub struct SimClock {
    pub t: f64,
}

/// Registers the simulation clock and the time keys.
pub struct TimeControlPlugin;

impl Plugin for TimeControlPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SimClock>()
            // The clock ticks AFTER the physics step: during the step clock.t = its start
            // (which decides whether the thrust still acts), afterwards - its end.
            .add_systems(
                FixedUpdate,
                tick_clock
                    .after(bevy_rapier3d::prelude::PhysicsSet::Writeback)
                    .before(super::forces::compute_forces),
            )
            .add_systems(
                Update,
                time_keys.run_if(crate::ui::keyboard_free).run_if(crate::menu::in_game),
            );
    }
}

/// Advance the clock by one physics step.
fn tick_clock(mut clock: ResMut<SimClock>, time: Res<Time<Fixed>>) {
    clock.t += time.delta_secs_f64();
}

/// P - pause, 1-5 - time speed, period - a single step while paused.
/// The length of a physics step does not change, so the accuracy is the same.
fn time_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut virt: ResMut<Time<Virtual>>,
    mut fixed: ResMut<Time<Fixed>>,
) {
    if keys.just_pressed(KeyCode::KeyP) {
        if virt.is_paused() {
            virt.unpause();
        } else {
            virt.pause();
        }
    }

    for (key, speed) in SPEED_KEYS.iter().zip(SPEEDS) {
        if keys.just_pressed(*key) {
            virt.set_relative_speed_f64(speed);
        }
    }

    // A single step on pause: put exactly one step into the fixed-time "accumulator",
    // and Bevy will run FixedUpdate once in the next frame.
    if keys.just_pressed(KeyCode::Period) && virt.is_paused() {
        let step = fixed.timestep();
        fixed.accumulate_overstep(step);
    }
}
