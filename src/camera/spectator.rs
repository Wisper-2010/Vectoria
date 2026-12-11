//! Spectator camera in the spirit of Minecraft.
//!
//! Controls:
//!   LMB on the window - capture the mouse (look around as in Minecraft)
//!   Esc               - release the mouse (the cursor is free again)
//!   W/A/S/D           - forward/left/back/right along the view direction
//!   Space / LCtrl     - up / down along the world Y axis
//!   LShift            - speed boost
//!   Mouse wheel       - change the base flight speed
//!
//! Key decision: the camera lives in REAL time (`Time<Real>`), not in virtual
//! time. When the simulation is paused (virtual time stops), you can still
//! fly around the frozen scene.

use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    post_process::bloom::Bloom,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use std::f32::consts::FRAC_PI_2;

/// Registers the camera: spawning, mouse capture, rotation, flight, following a body.
pub struct SpectatorCameraPlugin;

impl Plugin for SpectatorCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PointerClaimed>()
            .init_resource::<Follow>()
            .add_systems(First, |mut claim: ResMut<PointerClaimed>| claim.0 = false)
            .add_systems(Startup, spawn_camera)
            // After the body is drawn in its new pose but before world matrices are
            // computed: camera and body move in the same frame, without jitter.
            .add_systems(
                PostUpdate,
                follow_target
                    .after(crate::sim::body::VisualSync)
                    .before(bevy::transform::TransformSystems::Propagate)
                    .run_if(crate::menu::in_game),
            )
            // In the main menu the camera is not controlled: it slowly orbits the scene.
            .configure_sets(Update, CameraInput.run_if(crate::menu::in_game))
            .add_systems(
            Update,
            // Order matters: rotate first, then move along the new view direction,
            // otherwise movement lags by one frame.
            (grab_cursor, look, adjust_speed, fly.run_if(crate::ui::keyboard_free))
                .chain()
                .in_set(CameraInput),
        );
    }
}

/// The camera rides along with a body: every frame it shifts by as much as the
/// body moved. Flying (WASD) and looking work as usual; only the point the
/// camera is "attached" to changes.
#[derive(Resource, Default)]
pub struct Follow {
    /// Who we follow (None - the camera is free).
    target: Option<Entity>,
    /// Where the target was last frame: camera shift = new position - this.
    last: Option<Vec3>,
}

impl Follow {
    /// The target is the body's VISUAL entity (smooth pose).
    pub fn set(&mut self, target: Option<Entity>) {
        self.target = target;
        self.last = None;
    }
    /// The body the camera is following now.
    pub fn target(&self) -> Option<Entity> {
        self.target
    }
}

/// Add the target's per-frame shift to the camera. Target gone - detach.
fn follow_target(
    mut follow: ResMut<Follow>,
    targets: Query<&Transform, Without<Spectator>>,
    mut camera: Single<&mut Transform, With<Spectator>>,
) {
    let Some(target) = follow.target else { return };
    let Ok(t) = targets.get(target) else {
        follow.set(None);
        return;
    };
    if let Some(last) = follow.last {
        camera.translation += t.translation - last;
    }
    follow.last = Some(t.translation);
}

/// Camera input systems. Other mouse systems (tools) run BEFORE this set, so
/// the click that captures the mouse does not also trigger a tool.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CameraInput;

/// "This click is already handled": set by systems that run before CameraInput
/// (body picking, UI panels). Then the camera does not capture the mouse.
/// Reset at the start of every frame.
#[derive(Resource, Default)]
pub struct PointerClaimed(pub bool);

/// Spectator state and settings. Stored as a component on the camera entity.
#[derive(Component)]
pub struct Spectator {
    /// Base speed, m/s.
    pub speed: f32,
    /// Speed multiplier while Shift is held.
    pub boost: f32,
    /// Radians of rotation per "pixel" of mouse movement.
    pub sensitivity: f32,
    /// Mouse up -> look down (as in flight simulators).
    pub invert_y: bool,
    /// Yaw (rotation around world Y), rad.
    yaw: f32,
    /// Pitch (up-down tilt), rad. Limited to ±89°.
    pitch: f32,
    /// Current camera velocity, m/s. Smoothly catches up with the "desired" one,
    /// so the camera accelerates and brakes instead of jerking.
    velocity: Vec3,
}

/// Time constant of camera acceleration/braking, s.
/// ~0.1 s: feels instant, but without jerks.
const FLY_SMOOTHING: f32 = 0.1;

impl Default for Spectator {
    fn default() -> Self {
        Self {
            speed: 8.0,
            boost: 4.0,
            sensitivity: 0.002,
            invert_y: false,
            yaw: 0.0,
            pitch: 0.0,
            velocity: Vec3::ZERO,
        }
    }
}

impl Spectator {
    /// Put the camera at `eye` looking at `target`
    /// (recomputing the angles, otherwise the first mouse turn would "jump").
    pub fn place(&mut self, transform: &mut Transform, eye: Vec3, target: Vec3) {
        *transform = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
        self.yaw = yaw;
        self.pitch = pitch;
        self.velocity = Vec3::ZERO;
    }
}

/// Spawn the camera with the starting view of the scene, bloom and fog.
fn spawn_camera(mut commands: Commands) {
    let transform = Transform::from_xyz(0.0, 4.0, 12.0).looking_at(Vec3::new(0.0, 0.5, 0.0), Vec3::Y);

    // Recover yaw/pitch from the starting orientation so that the first
    // mouse turn does not "jump" to zero angles.
    let (yaw, pitch, _roll) = transform.rotation.to_euler(EulerRot::YXZ);

    commands.spawn((
        Name::new("SpectatorCamera"),
        Camera3d::default(),
        transform,
        Spectator { yaw, pitch, ..default() },
        // Bloom: bright pixels (stars, floor) "bleed" into a halo.
        // It works in HDR: values above 1.0 are not clipped but produce glow.
        // Intensity is below the default: our floor is huge and bright, and at the
        // default strength its halo would turn the whole picture into haze.
        bloom(),
        // A tonemapper that turns overexposure into white, not into coloured blotches.
        Tonemapping::TonyMcMapface,
        // Space-coloured fog: the floor dissolves into black towards the horizon, so
        // the sharp edge of the square is hidden. Stars ignore the fog (see sky.rs).
        DistanceFog {
            color: Color::BLACK,
            falloff: FogFalloff::Linear { start: 40.0, end: 190.0 },
            ..default()
        },
    ));
}

/// Bloom setup, shared by the whole app (the settings turn it on and off).
pub fn bloom() -> Bloom {
    // max_mip_dimension 256 instead of 512: bloom is computed on a picture four
    // times smaller. On a soft halo it is not noticeable, but the frame is cheaper.
    Bloom { intensity: 0.08, max_mip_dimension: 256, ..Bloom::NATURAL }
}

/// Whether the camera has captured the mouse. The source of truth is the window
/// cursor itself, so a flag can never go out of sync with the real state.
pub fn is_captured(cursor: &CursorOptions) -> bool {
    cursor.grab_mode != CursorGrabMode::None
}

/// Click on the window - capture and hide the cursor; Esc - release it.
/// Losing focus (Alt+Tab) releases it too, otherwise the cursor would be "stuck".
fn grab_cursor(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    claimed: Res<PointerClaimed>,
    window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    let (window, mut cursor) = window.into_inner();

    if mouse.just_pressed(MouseButton::Left) && !is_captured(&cursor) && !claimed.0 {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
    if (keys.just_pressed(KeyCode::Escape) || !window.focused) && is_captured(&cursor) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

/// Camera rotation with the mouse.
///
/// We store yaw/pitch ourselves and rebuild the quaternion from them every frame.
/// Why not keep "adding" to the current rotation: accumulated small rotations
/// cause roll and drift, while explicit angles let us simply clamp pitch
/// to ±89°, so the camera never flips over the zenith.
fn look(
    cursor: Single<Ref<CursorOptions>, With<PrimaryWindow>>,
    motion: Res<AccumulatedMouseMotion>,
    mut camera: Single<(&mut Transform, &mut Spectator)>,
) {
    // Ignore mouse movement in the capture frame: the cursor "jumps" to the window
    // centre, and that jump would jerk the view.
    if !is_captured(&cursor) || cursor.is_changed() || motion.delta == Vec2::ZERO {
        return;
    }
    let (transform, spectator) = &mut *camera;

    // Mouse right (+x) -> turn right, i.e. yaw decreases (Y up, right-handed).
    spectator.yaw -= motion.delta.x * spectator.sensitivity;
    let dy = if spectator.invert_y { -motion.delta.y } else { motion.delta.y };
    spectator.pitch = (spectator.pitch - dy * spectator.sensitivity)
        .clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);

    // YXZ order: yaw around world Y first, then pitch around local X.
    transform.rotation = Quat::from_euler(EulerRot::YXZ, spectator.yaw, spectator.pitch, 0.0);
}

/// The wheel changes the base speed (multiplicatively: handy for both 0.5 and 100 m/s).
fn adjust_speed(
    scroll: Res<AccumulatedMouseScroll>,
    hand: Res<crate::hand::Hand>,
    aim: Res<crate::launch::Aim>,
    mut spectator: Single<&mut Spectator>,
) {
    // While a body is in the hand, the wheel moves it closer/farther; while aiming (R)
    // it changes the throw speed, not the flight speed.
    if scroll.delta.y != 0.0 && !hand.active() && !aim.active() {
        spectator.speed = (spectator.speed * 1.2_f32.powf(scroll.delta.y)).clamp(0.5, 200.0);
    }
}

/// Movement. Speed in m/s × real frame time -> shift per frame.
fn fly(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    mut camera: Single<(&mut Transform, &mut Spectator)>,
) {
    let (transform, spectator) = &mut *camera;

    // As in the Minecraft spectator: W flies where you look (including tilt),
    // while Space/Ctrl move strictly along the world vertical.
    let forward = *transform.forward();
    let right = *transform.right();

    let mut dir = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) { dir += forward; }
    if keys.pressed(KeyCode::KeyS) { dir -= forward; }
    if keys.pressed(KeyCode::KeyD) { dir += right; }
    if keys.pressed(KeyCode::KeyA) { dir -= right; }
    if keys.pressed(KeyCode::Space) { dir += Vec3::Y; }
    if keys.pressed(KeyCode::ControlLeft) { dir -= Vec3::Y; }

    // normalize_or_zero: moving diagonally (W+D) is not √2 times faster.
    let dir = dir.normalize_or_zero();
    let boost = if keys.pressed(KeyCode::ShiftLeft) { spectator.boost } else { 1.0 };

    let target = dir * spectator.speed * boost;

    // Exponential approach to the target velocity. The exp formula makes the
    // behaviour the same at any FPS (unlike lerp(..., 0.1)).
    let dt = time.delta_secs();
    let k = 1.0 - (-dt / FLY_SMOOTHING).exp();
    spectator.velocity = spectator.velocity.lerp(target, k);
    transform.translation += spectator.velocity * dt;
}
