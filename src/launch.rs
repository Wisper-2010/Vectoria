//! Launching bodies: in any direction, at any angle, at any speed.
//!
//!   • R (hold) - aim with the view: the formula trajectory and the landing point
//!     are visible; the wheel changes the speed; release - the body flies.
//!     Esc while aiming cancels. What is thrown is set in the "+ Body" panel.
//!   • The Launch section in the body card does the same for an existing body.
//!
//! The horizontal direction is an angle from the camera's view, clockwise:
//! 0° - away from the camera, 90° - right, 180° - towards the camera, 270° - left.

use bevy::{input::mouse::AccumulatedMouseScroll, prelude::*, window::PrimaryWindow};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use bevy_rapier3d::prelude::{Sleeping, Velocity};

use crate::camera::{CameraInput, Spectator};
use crate::i18n::{tr, unit};
use crate::inspector::Selected;
use crate::scene::Planet;
use crate::sim::body::{BodyShape, BodySpec, BodyVisual, Kinematics, LastSpawned, PhysicsBody, SpawnBody};
use crate::ui::theme::{ACCENT, panel_frame};
use crate::ui::tools::{CreateSpec, flight};

/// Throw speed limit, m/s.
pub const MAX_SPEED: f32 = 100.0;

/// Launch parameters of the selected body (a section in the card).
#[derive(Resource)]
pub struct LaunchSpec {
    /// Speed, m/s.
    pub speed: f32,
    /// Angle above the horizon, °.
    pub angle: f32,
    /// Horizontal direction from the camera's view, ° clockwise.
    pub heading: f32,
    /// The section is expanded, so the trajectory is visible in the scene.
    pub open: bool,
}

impl Default for LaunchSpec {
    fn default() -> Self {
        Self { speed: 10.0, angle: 45.0, heading: 90.0, open: false }
    }
}

/// Aiming with the R key.
#[derive(Resource)]
pub struct Aim {
    active: bool,
    /// The self-test aims by itself: no key or window focus needed.
    test: bool,
    pub speed: f32,
}

impl Default for Aim {
    fn default() -> Self {
        Self { active: false, test: false, speed: 15.0 }
    }
}

impl Aim {
    /// Whether aiming is in progress.
    pub fn active(&self) -> bool {
        self.active
    }
    /// For the self-test: aim without the keyboard.
    pub(crate) fn test_set(&mut self, on: bool) {
        self.active = on;
        self.test = on;
    }
}

/// Registers launching of bodies: the R crosshair and the Launch section of the card.
pub struct LaunchPlugin;

impl Plugin for LaunchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LaunchSpec>()
            .init_resource::<Aim>()
            .add_systems(
                Update,
                (aim_input.before(CameraInput), draw_aim, draw_launch.after(CameraInput))
                    .run_if(crate::menu::in_game),
            )
            .add_systems(
                EguiPrimaryContextPass,
                aim_hint
                    .after(crate::ui::theme::setup_style)
                    .run_if(crate::ui::theme::ui_ready)
                    .run_if(crate::menu::in_game),
            );
    }
}

/// Unit vector: `heading` - clockwise from the camera's view, `angle` - above the horizon.
pub fn direction(camera: &Transform, heading: f32, angle: f32) -> Vec3 {
    let r = camera.right();
    let right = Vec3::new(r.x, 0.0, r.z).normalize_or(Vec3::X);
    let forward = Vec3::Y.cross(right); // horizontal even when looking straight down
    let (h, a) = (heading.to_radians(), angle.to_radians());
    (forward * h.cos() + right * h.sin()) * a.cos() + Vec3::Y * a.sin()
}

/// Give a body velocity v (an instant push).
pub struct LaunchBody {
    pub body: Entity,
    pub velocity: Vec3,
}

impl Command for LaunchBody {
    type Out = ();

    fn apply(self, world: &mut World) {
        let Ok(mut e) = world.get_entity_mut(self.body) else { return };
        let Some(mut v) = e.get_mut::<Velocity>() else { return };
        v.linear = self.velocity;
        v.angular = Vec3::ZERO;
        // Otherwise a = Δv/Δt would show the push as an acceleration of hundreds of m/s².
        if let Some(mut kin) = e.get_mut::<Kinematics>() {
            kin.prev_vel = self.velocity;
        }
        // Rapier does not move a sleeping body.
        e.insert(Sleeping::disabled());
        // The problem's motion was changed before the check: there is nothing to compare any more.
        let mut active = world.resource_mut::<crate::problem::ActiveProblem>();
        if active
            .0
            .as_ref()
            .is_some_and(|p| p.result.is_none() && (p.body == self.body || p.second == Some(self.body)))
        {
            active.0 = None;
        }
    }
}

// ───────────────────────── controls ─────────────────────────

/// Direction circle (top view): up is away from the camera. The arrow can be dragged.
fn dial(ui: &mut egui::Ui, heading: &mut f32) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(92.0, 92.0), egui::Sense::click_and_drag());
    let c = rect.center();
    let r = 40.0;
    if let Some(p) = resp.interact_pointer_pos() {
        let d = p - c;
        if d.length() > 4.0 {
            // A 5° step makes it easy to hit a round angle; the slider is more precise.
            let deg = d.x.atan2(-d.y).to_degrees();
            *heading = ((deg / 5.0).round() * 5.0).rem_euclid(360.0);
        }
    }
    let painter = ui.painter();
    let ring = if resp.hovered() || resp.dragged() { egui::Color32::from_gray(150) } else { egui::Color32::from_gray(85) };
    painter.circle(c, r, egui::Color32::from_white_alpha(6), egui::Stroke::new(1.0, ring));
    for i in 0..12 {
        let a = (i as f32 * 30.0).to_radians();
        let d = egui::vec2(a.sin(), -a.cos());
        let len = if i % 3 == 0 { 7.0 } else { 4.0 };
        painter.line_segment([c + d * (r - len), c + d * r], egui::Stroke::new(1.0, egui::Color32::from_gray(110)));
    }
    let a = heading.to_radians();
    let d = egui::vec2(a.sin(), -a.cos());
    painter.arrow(c - d * 8.0, d * (r + 2.0), egui::Stroke::new(2.5, ACCENT));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    resp.on_hover_text(tr(
        "Вид сверху: вверх — от камеры, вправо — вправо. Тяни стрелку.",
        "Top view: up is away from the camera, right is right. Drag the arrow.",
    ));
}

/// Speed, angle above the horizon and direction: a block shared by the panels.
pub fn launch_controls(ui: &mut egui::Ui, speed: &mut f32, angle: &mut f32, heading: &mut f32) {
    ui.add(egui::Slider::new(speed, 0.0..=MAX_SPEED).step_by(0.1).text(format!("v₀, {}", unit::mps())));
    ui.add(egui::Slider::new(angle, -90.0..=90.0).step_by(1.0).suffix("°").text("α"));
    ui.horizontal(|ui| {
        dial(ui, heading);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(tr("куда", "direction")).weak());
            ui.add(
                egui::DragValue::new(heading)
                    .speed(1.0)
                    .range(0.0..=360.0)
                    .max_decimals(1)
                    .suffix("°"),
            );
            egui::Grid::new("dirs").spacing([4.0, 4.0]).show(ui, |ui| {
                let dirs = [
                    (270.0, tr("влево", "left")),
                    (90.0, tr("вправо", "right")),
                    (0.0, tr("от меня", "away")),
                    (180.0, tr("ко мне", "to me")),
                ];
                for (i, (deg, name)) in dirs.into_iter().enumerate() {
                    let on = (*heading - deg).abs() < 0.5;
                    if ui.add(egui::Button::new(name).selected(on).min_size(egui::vec2(66.0, 0.0))).clicked() {
                        *heading = deg;
                    }
                    if i == 1 {
                        ui.end_row();
                    }
                }
            });
        });
    });
}

// ───────────────────────── aiming ─────────────────────────

/// Start of the throw: in front of the camera, not below the floor.
fn aim_start(spec: &CreateSpec, camera: &Transform) -> Vec3 {
    let mut p = camera.translation + *camera.forward() * (1.5 + spec.half());
    p.y = p.y.max(spec.half() + 0.02);
    p
}

/// R held - aim, the wheel changes the speed, released - throw.
#[allow(clippy::too_many_arguments)]
fn aim_input(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Single<&Window, With<PrimaryWindow>>,
    egui_input: Option<Res<bevy_egui::input::EguiWantsInput>>,
    camera: Single<&Transform, With<Spectator>>,
    spec: Res<CreateSpec>,
    mut aim: ResMut<Aim>,
) {
    if aim.test {
        return;
    }
    if !aim.active {
        if keys.just_pressed(KeyCode::KeyR) && crate::ui::keyboard_free(egui_input) {
            aim.active = true;
        }
        return;
    }
    // Esc or loss of focus cancels (otherwise Alt+Tab would throw the body).
    if keys.just_pressed(KeyCode::Escape) || !window.focused {
        aim.active = false;
        return;
    }
    if scroll.delta.y != 0.0 {
        let v = aim.speed * 1.1_f32.powf(scroll.delta.y);
        aim.speed = ((v * 2.0).round() / 2.0).clamp(1.0, MAX_SPEED);
    }
    if keys.just_released(KeyCode::KeyR) {
        aim.active = false;
        fire(&mut commands, &spec, &camera, aim.speed);
    }
}

/// Throw a new body where the camera looks and select it.
pub(crate) fn fire(commands: &mut Commands, spec: &CreateSpec, camera: &Transform, speed: f32) {
    commands.queue(SpawnBody(BodySpec {
        shape: spec.shape(),
        mass: spec.mass,
        position: aim_start(spec, camera),
        velocity: *camera.forward() * speed,
        shade: if spec.ball { 0.92 } else { 0.7 },
    }));
    commands.queue(|world: &mut World| {
        let e = world.resource::<LastSpawned>().0;
        world.resource_mut::<Selected>().0 = e;
    });
}

/// Trajectory of the centre by p₀ + v₀t + gt²/2, dashed until it touches the floor,
/// and a ring at the landing point. Obstacles are ignored: this is the pure formula.
pub fn draw_trajectory(gizmos: &mut Gizmos, start: Vec3, v0: Vec3, g: f32, half: f32, color: Color) {
    let h = (start.y - half).max(0.0);
    let fall = if g > 0.0 { Some((v0.y + (v0.y * v0.y + 2.0 * g * h).sqrt()) / g) } else { None };
    let t_end = fall.unwrap_or(5.0).min(60.0);
    if t_end <= 0.0 || (v0.length() < 0.01 && fall.is_none()) {
        return;
    }
    let at = |t: f32| start + v0 * t - Vec3::Y * 0.5 * g * t * t;
    let n = ((t_end / 0.02) as i32).clamp(24, 400);
    for i in (0..n).step_by(2) {
        let dt = t_end / n as f32;
        gizmos.line(at(i as f32 * dt), at((i + 1) as f32 * dt), color);
    }
    if fall.is_some_and(|t| t <= 60.0) {
        let p = at(t_end).with_y(0.03);
        let flat = Isometry3d::new(p, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
        gizmos.circle(flat, half.max(0.25), crate::viz::ACCENT);
        gizmos.circle(flat, half.max(0.25) * 0.4, crate::viz::ACCENT);
    }
}

/// Trajectory of the future throw while R is held.
fn draw_aim(
    aim: Res<Aim>,
    spec: Res<CreateSpec>,
    planet: Res<Planet>,
    camera: Single<&Transform, With<Spectator>>,
    mut gizmos: Gizmos,
) {
    if aim.active {
        let start = aim_start(&spec, &camera);
        let v = *camera.forward() * aim.speed;
        draw_trajectory(&mut gizmos, start, v, planet.gravity, spec.half(), Color::srgba(1.0, 1.0, 1.0, 0.8));
    }
}

/// Trajectory of the selected body while the Launch section is expanded.
fn draw_launch(
    launch: Res<LaunchSpec>,
    selected: Res<Selected>,
    planet: Res<Planet>,
    bodies: Query<&PhysicsBody>,
    visuals: Query<&Transform, (With<BodyVisual>, Without<Spectator>)>,
    camera: Single<&Transform, With<Spectator>>,
    mut gizmos: Gizmos,
) {
    if !launch.open {
        return;
    }
    let Some(body) = selected.0.and_then(|e| bodies.get(e).ok()) else { return };
    let Ok(t) = visuals.get(body.visual) else { return };
    let v = launch.speed * direction(&camera, launch.heading, launch.angle);
    if v.length() > 0.01 {
        gizmos
            .arrow(t.translation, t.translation + v * crate::viz::VELOCITY_ARROW_SECS, crate::viz::ACCENT)
            .with_tip_length(0.25);
    }
    draw_trajectory(&mut gizmos, t.translation, v, planet.gravity, body.shape_half_height(), Color::srgba(1.0, 1.0, 1.0, 0.6));
}

/// Hint at the top of the screen (at the bottom it would cover the trajectory): speed, angle, flight time and range.
fn aim_hint(
    mut contexts: EguiContexts,
    aim: Res<Aim>,
    spec: Res<CreateSpec>,
    planet: Res<Planet>,
    camera: Single<&Transform, With<Spectator>>,
) -> Result {
    if !aim.active {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    let angle = camera.forward().y.clamp(-1.0, 1.0).asin().to_degrees();
    let height = aim_start(&spec, &camera).y - spec.half();
    let mut text = format!("v₀ = {:.1} {}   α = {angle:.0}°", aim.speed, unit::mps());
    if let Some((t, l)) = flight(height, aim.speed, angle, planet.gravity) {
        text += &format!("   t = {t:.2} {}   L = {l:.1} {}", unit::s(), unit::m());
    }
    egui::Area::new(egui::Id::new("aim_hint"))
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 84.0))
        .interactable(false)
        .show(ctx, |ui| {
            panel_frame().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(text).monospace()).extend());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(tr(
                                "колесо — скорость · отпустить R — бросок · Esc — отмена",
                                "wheel — speed · release R — launch · Esc — cancel",
                            ))
                            .small()
                            .weak(),
                        )
                        .extend(),
                    );
                });
            });
        });
    Ok(())
}

impl CreateSpec {
    /// Shape of the body being created.
    pub fn shape(&self) -> BodyShape {
        if self.ball { BodyShape::Ball { radius: self.size } } else { BodyShape::Cube { size: self.size } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions() {
        // The camera looks along −Z, right is +X.
        let cam = Transform::IDENTITY;
        for (heading, want) in [(0.0, Vec3::NEG_Z), (90.0, Vec3::X), (180.0, Vec3::Z), (270.0, Vec3::NEG_X)] {
            assert!((direction(&cam, heading, 0.0) - want).length() < 1e-5, "{heading}");
        }
        assert!((direction(&cam, 123.0, 90.0) - Vec3::Y).length() < 1e-5);
        // Camera tilt does not change the horizontal direction.
        let tilted = Transform::from_rotation(Quat::from_rotation_x(-1.2));
        assert!((direction(&tilted, 0.0, 0.0) - Vec3::NEG_Z).length() < 1e-5);
    }
}
