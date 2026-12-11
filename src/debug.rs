//! Debugging tools.
//!
//!   F12 - save a window screenshot to the screenshots/ folder
//!
//! PHYS_AUTOSHOT=1 - automatic test without a human:
//!   • "holds" W for a moment (camera check);
//!   • throws a ball into the pyramid (collisions and vectors check);
//!   • drops a ball from 20 m and compares the height with y = h − g·t²/2;
//!   • takes screenshots along the way and quits.

use bevy::{
    prelude::*,
    render::view::screenshot::{save_to_disk, Screenshot},
};

use crate::inspector::Selected;
use crate::ui::hud::HelpOpen;
use crate::ui::tools::{CreateSpec, ToolPanel, spawn_and_select};
use crate::scene::Planet;
use crate::sim::body::{BodyShape, BodySpec, Kinematics, PhysicsBody, SpawnBody};
use crate::sim::forces::ForceBreakdown;
use crate::sim::{PHYSICS_HZ, PHYSICS_SUBSTEPS};
use crate::sim::time_control::SimClock;

/// Registers screenshots (F12) and self-tests. Tests are enabled by PHYS_… environment variables.
pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, screenshot_on_f12);
        if std::env::var("PHYS_STARTUP").is_ok() {
            app.add_systems(Last, startup_test);
            if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
                render.add_systems(bevy::render::Render, pipelines_ready);
            }
            return;
        }
        if std::env::var("PHYS_MENU").is_ok() {
            app.add_systems(Update, menu_test);
            return;
        }
        if std::env::var("PHYS_TOUR").is_ok() {
            app.add_systems(Update, tour_test);
            return;
        }
        let problems = std::env::var("PHYS_PROBLEMS").is_ok();
        let autoshot = std::env::var("PHYS_AUTOSHOT").is_ok();
        let rewind = std::env::var("PHYS_REWIND").is_ok();
        if std::env::var("PHYS_SCRUB").is_ok() {
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            })
            .add_systems(First, scrub_test);
            return;
        }
        if std::env::var("PHYS_LEARN").is_ok() {
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            })
            .add_systems(Update, learn_test);
            return;
        }
        if std::env::var("PHYS_LAUNCH").is_ok() {
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            })
            .add_systems(Update, launch_test);
            return;
        }
        if std::env::var("PHYS_WORLD").is_ok() {
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            })
            .add_systems(Update, world_test);
            return;
        }
        if std::env::var("PHYS_RAMP").is_ok() {
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            })
            .add_systems(Update, ramp_test);
            return;
        }
        if std::env::var("PHYS_BREAK").is_ok() {
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            })
            .add_systems(Update, break_test);
            return;
        }
        if std::env::var("PHYS_HAND").is_ok() {
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            })
            .add_systems(Update, hand_test);
            return;
        }
        if std::env::var("PHYS_FPS").is_ok() {
            app.add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
                .add_systems(Update, fps_test);
            return;
        }
        if rewind {
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            })
            .add_systems(Update, rewind_test);
            return;
        }
        if problems || autoshot {
            // Tests go straight to the sandbox, skipping the main screen.
            app.add_systems(Startup, |mut next: ResMut<NextState<crate::menu::AppState>>| {
                next.set(crate::menu::AppState::Sandbox);
            });
        }
        if problems {
            app.add_systems(Update, problem_test);
        } else if autoshot {
            app.add_systems(PreUpdate, fake_hold_w)
                .add_systems(Update, auto_test);
        }
    }
}

/// When all shaders are compiled: until then the scene is drawn incompletely.
fn pipelines_ready(cache: Res<bevy::render::render_resource::PipelineCache>, mut busy: Local<bool>) {
    let waiting = cache.waiting_pipelines().count();
    if (waiting > 0) != *busy {
        *busy = waiting > 0;
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        info!("STARTUP pipelines at {ms}, busy = {}", *busy);
    }
}

/// PHYS_STARTUP=1 - time from process start to the first frames (Windows clock), then exit.
fn startup_test(mut n: Local<u32>, time: Res<Time<Real>>, mut exit: MessageWriter<AppExit>) {
    *n += 1;
    if [1, 2, 3, 4, 5, 10, 30].contains(&*n) {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        info!("STARTUP frame {} at {ms}, dt = {:.0} ms", *n, time.delta_secs() * 1000.0);
    }
    if time.elapsed_secs() > 3.0 {
        exit.write(AppExit::Success);
    }
}

/// PHYS_MENU=1 - main screen screenshots: RU, settings, EN.
fn menu_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut page: ResMut<crate::menu::Page>,
    mut settings: ResMut<crate::menu::Settings>,
    mut step: Local<u8>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    let plan = [2.5_f32, 3.5, 5.0, 6.0];
    if (*step as usize) < plan.len() && now > plan[*step as usize] {
        match *step {
            0 => take_screenshot(&mut commands, "menu-main"),
            1 => *page = crate::menu::Page::Settings,
            2 => take_screenshot(&mut commands, "menu-settings"),
            _ => {
                *page = crate::menu::Page::Main;
                settings.lang = crate::i18n::Lang::En;
            }
        }
        *step += 1;
    }
    if *step == 4 && now > 7.0 {
        take_screenshot(&mut commands, "menu-en");
        *step = 5;
    }
    if now > 8.0 {
        // Restore Russian so that the test does not spoil the user's settings.
        settings.lang = crate::i18n::Lang::Ru;
        if now > 8.3 {
            exit.write(AppExit::Success);
        }
    }
}

/// PHYS_TOUR=1 - a shot of every screen in the PHYS_LANG language: menu, settings,
/// all tabs, a lesson, help, F3. Starts in English and switches the language
/// on the fly, the way a click on a flag would.
fn tour_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut page: ResMut<crate::menu::Page>,
    mut panel: ResMut<ToolPanel>,
    mut learn: ResMut<crate::ui::learn::LearnState>,
    mut help: ResMut<HelpOpen>,
    mut f3: ResMut<crate::ui::debug_screen::DebugScreen>,
    mut settings: ResMut<crate::menu::Settings>,
    mut next: ResMut<NextState<crate::menu::AppState>>,
    mut stage: Local<(u8, f32, Option<crate::i18n::Lang>)>,
    mut exit: MessageWriter<AppExit>,
) {
    use crate::i18n::Lang;
    let now = time.elapsed_secs();
    let lang = *stage.2.get_or_insert(settings.lang);
    if stage.0 == 0 && stage.1 == 0.0 {
        settings.lang = Lang::En;
        stage.1 = 1.5;
    }
    if now < stage.1 {
        return;
    }
    let step = stage.0;
    stage.0 += 1;
    // Even steps prepare a screen, odd steps take the shot.
    let names = ["menu", "settings", "problem", "world", "create", "calc", "learn", "lesson", "videos", "help", "f3"];
    stage.1 = now + if step % 2 == 0 { 1.3 } else { 0.3 };
    if step % 2 == 1 {
        take_screenshot(&mut commands, &format!("tour-{}-{}", lang.code(), names[step as usize / 2]));
        return;
    }
    match step / 2 {
        0 => settings.lang = lang,
        1 => *page = crate::menu::Page::Settings,
        2 => {
            next.set(crate::menu::AppState::Sandbox);
            *panel = ToolPanel::Problem;
            commands.queue(crate::problem::BuildProblem(crate::problem::panel::example(4).unwrap().1.into()));
            stage.1 = now + 4.0;
        }
        3 => *panel = ToolPanel::World,
        4 => *panel = ToolPanel::Create,
        5 => *panel = ToolPanel::Calc,
        6 => *panel = ToolPanel::Learn,
        7 => learn.open = Some(8),
        8 => {
            *panel = ToolPanel::Videos;
            stage.1 = now + 6.0;
        }
        9 => {
            *panel = ToolPanel::None;
            help.0 = true;
        }
        10 => {
            help.0 = false;
            f3.0 = true;
        }
        _ => {
            exit.write(AppExit::Success);
        }
    }
}

/// PHYS_FPS=1 - frame timing: 4 s in the menu, then the sandbox with a problem
/// (throw, graphs, forces, trail) and 20 cubes, 4 s each; average and worst frame.
fn fps_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut next: ResMut<NextState<crate::menu::AppState>>,
    mut frames: Local<Vec<f32>>,
    mut stage: Local<u8>,
    mut exit: MessageWriter<AppExit>,
    mut settings: ResMut<crate::menu::Settings>,
    mut viz: ResMut<crate::viz::VizSettings>,
) {
    let now = time.elapsed_secs();
    let dt = time.delta_secs();
    let report = |name: &str, frames: &mut Vec<f32>| {
        if frames.is_empty() {
            return;
        }
        frames.sort_by(f32::total_cmp);
        let avg = frames.iter().sum::<f32>() / frames.len() as f32;
        let p99 = frames[(frames.len() as f32 * 0.99) as usize - 1];
        info!(
            "FPS {name}: средний {:.0} к/с ({:.1} мс), 1% худших {:.1} мс, кадров {}",
            1.0 / avg,
            avg * 1000.0,
            p99 * 1000.0,
            frames.len()
        );
        frames.clear();
    };
    match *stage {
        0 if now > 2.0 => {
            frames.push(dt);
            if now > 6.0 {
                report("меню", &mut frames);
                next.set(crate::menu::AppState::Sandbox);
                commands.queue(crate::problem::BuildProblem(crate::problem::panel::example(1).unwrap().1.into()));
                *stage = 1;
            }
        }
        1 if now > 7.0 => {
            frames.push(dt);
            if now > 11.0 {
                report("задача + графики", &mut frames);
                for i in 0..20 {
                    commands.queue(SpawnBody(BodySpec {
                        shape: BodyShape::Cube { size: 0.8 },
                        mass: 5.0,
                        position: Vec3::new((i % 5) as f32 * 1.2 - 3.0, 1.0 + (i / 5) as f32 * 1.0, -6.0),
                        velocity: Vec3::ZERO,
                        shade: 0.8,
                    }));
                }
                *stage = 2;
            }
        }
        2 if now > 12.0 => {
            frames.push(dt);
            if now > 16.0 {
                report("+20 тел", &mut frames);
                settings.vsync = false;
                *stage = 3;
            }
        }
        // From here on without vsync, to see the real throughput; shadows / bloom /
        // antialiasing are turned off one by one to find what is expensive.
        3 if now > 17.0 => {
            frames.push(dt);
            if now > 20.0 {
                report("без vsync", &mut frames);
                settings.shadows = false;
                *stage = 4;
            }
        }
        4 if now > 21.0 => {
            frames.push(dt);
            if now > 24.0 {
                report("без vsync, без теней", &mut frames);
                settings.shadows = true;
                settings.bloom = false;
                *stage = 5;
            }
        }
        5 if now > 25.0 => {
            frames.push(dt);
            if now > 28.0 {
                report("без vsync, без свечения", &mut frames);
                settings.bloom = true;
                viz.graphs = false;
                *stage = 6;
            }
        }
        6 if now > 29.0 => {
            frames.push(dt);
            if now > 32.0 {
                report("без vsync, без графиков", &mut frames);
                viz.graphs = true;
                // The test must not change the user's saved settings.
                settings.vsync = true;
                *stage = 7;
            }
        }
        7 if now > 32.5 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// PHYS_HAND=1 - the hand takes the top cube of the pyramid and holds it 8 m in
/// front of the camera: after 2.5 s the body must stay at the point and the hand
/// force F ≈ its weight (−mg). Then it lets go and the body falls freely (|a| ≈ g).
#[allow(clippy::too_many_arguments)]
fn hand_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut hand: ResMut<crate::hand::Hand>,
    mut selected: ResMut<Selected>,
    camera: Single<&Transform, With<crate::camera::Spectator>>,
    bodies: Query<(Entity, &Transform, &ForceBreakdown, &Kinematics, &PhysicsBody), Without<crate::camera::Spectator>>,
    mut stage: Local<(u8, Option<Entity>)>,
    mut exit: MessageWriter<AppExit>,
) {
    use crate::problem::solve::fmt;
    let now = time.elapsed_secs();
    let (st, target) = &mut *stage;
    match *st {
        0 if now > 1.5 => {
            let top = bodies.iter().max_by(|a, b| a.1.translation.y.total_cmp(&b.1.translation.y));
            if let Some((e, ..)) = top {
                hand.test_grab(&mut commands, e, 8.0);
                selected.0 = Some(e);
                *target = Some(e);
            }
            *st = 1;
        }
        1 if now > 4.0 => {
            let Some((_, tr, f, _, body)) = target.and_then(|e| bodies.get(e).ok()) else { return };
            let miss = (hand.target_point(&camera) - tr.translation).length();
            info!(
                "рука держит: до точки {} м, F руки = {} Н (вес mg = {} Н), |ΣF| = {} Н",
                fmt(miss),
                fmt(f.applied.length()),
                fmt(f.gravity.length()),
                fmt(f.net.length()),
            );
            let _ = body;
            take_screenshot(&mut commands, "hand");
            hand.test_release(&mut commands);
            *st = 2;
        }
        2 if now > 4.4 => {
            let Some((_, _, f, kin, _)) = target.and_then(|e| bodies.get(e).ok()) else { return };
            info!(
                "отпустили: |a| = {} м/с², F руки = {} Н",
                fmt(kin.accel.length()),
                fmt(f.applied.length())
            );
            *st = 3;
        }
        3 if now > 5.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// PHYS_LEARN=1 - the Learn tab: list, lesson, "Try it" (inclined plane).
#[allow(clippy::too_many_arguments)]
fn learn_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut planet: ResMut<crate::scene::Planet>,
    mut panel: ResMut<ToolPanel>,
    mut learn: ResMut<crate::ui::learn::LearnState>,
    mut text: ResMut<crate::problem::ProblemText>,
    camera: Single<&Transform, With<crate::camera::Spectator>>,
    bodies: Query<(&PhysicsBody, &bevy_rapier3d::prelude::Velocity)>,
    mut stage: Local<u8>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    match *stage {
        0 if now > 1.5 => {
            *panel = ToolPanel::Learn;
            *stage = 1;
        }
        1 if now > 2.5 => {
            take_screenshot(&mut commands, "learn-list");
            *stage = 9;
        }
        9 if now > 3.0 => {
            learn.open = Some(5);
            *stage = 2;
        }
        2 if now > 4.0 => {
            take_screenshot(&mut commands, "learn-lesson");
            crate::ui::learn::run_act(
                crate::ui::learn::Act::Ramp { angle: 30.0 },
                &mut commands,
                &camera,
                &mut planet,
                &mut panel,
                &mut text,
            );
            *stage = 3;
        }
        3 if now > 6.0 => {
            for (b, v) in &bodies {
                info!("урок-плоскость: тело #{} {:?}: |v| = {:.2} м/с", b.number, b.shape, v.linear.length());
            }
            take_screenshot(&mut commands, "learn-ramp");
            *stage = 4;
        }
        4 if now > 6.6 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// PHYS_WORLD=1 - fly 2 km away: the world is built, FPS, screenshot; then Mars.
fn world_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut planet: ResMut<crate::scene::Planet>,
    mut panel: ResMut<crate::ui::tools::ToolPanel>,
    chunks: Query<(), With<crate::scene::world_gen::Chunk>>,
    mut camera: Single<(&mut Transform, &mut crate::camera::Spectator)>,
    mut st: Local<(u8, Vec<f32>)>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    let (stage, frames) = &mut *st;
    match *stage {
        0 if now > 1.5 => {
            let (tr, sp) = &mut *camera;
            sp.place(tr, Vec3::new(2000.0, 14.0, 2000.0), Vec3::new(1960.0, 2.0, 1950.0));
            *panel = crate::ui::tools::ToolPanel::World;
            *stage = 1;
        }
        1 if now > 4.0 => {
            frames.push(time.delta_secs());
            if now > 7.0 {
                frames.sort_by(f32::total_cmp);
                let avg = frames.iter().sum::<f32>() / frames.len() as f32;
                info!(
                    "мир: участков {}, FPS {:.0}, 1% худших {:.1} мс",
                    chunks.iter().count(),
                    1.0 / avg,
                    frames[(frames.len() as f32 * 0.99) as usize - 1] * 1000.0
                );
                take_screenshot(&mut commands, "world");
                *stage = 2;
            }
        }
        2 if now > 7.5 => {
            planet.apply_preset(2); // Mars
            *stage = 3;
        }
        3 if now > 8.5 => {
            take_screenshot(&mut commands, "world-mars");
            *stage = 4;
        }
        4 if now > 9.2 => {
            exit.write(AppExit::Success);
        }
        _ if *stage == 1 => frames.clear(),
        _ => {}
    }
}

/// PHYS_RAMP=1 - a 30° wedge, μ = 0.5: a cube slides with a = g(sin α − μ cos α),
/// a ball rolls with a = 5/7·g·sin α. Compared with the simulation.
#[allow(clippy::too_many_arguments)]
fn ramp_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    planet: Res<crate::scene::Planet>,
    mut panel: ResMut<crate::ui::tools::ToolPanel>,
    mut selected: ResMut<Selected>,
    bodies: Query<(Entity, &PhysicsBody, &bevy_rapier3d::prelude::Velocity)>,
    mut camera: Single<&mut Transform, (With<crate::camera::Spectator>, Without<PhysicsBody>)>,
    mut st: Local<(u8, f32, Vec<(Entity, f32)>)>,
    mut exit: MessageWriter<AppExit>,
) {
    use crate::problem::solve::fmt;
    use crate::sim::body::{BodyShape, BodySpec, DespawnBody, LastSpawned, PoseHistory, SpawnBody};
    let now = time.elapsed_secs();
    let (stage, at, v0) = &mut *st;
    let alpha: f32 = 30.0;
    let (l, a) = (12.0_f32, alpha.to_radians());
    match *stage {
        0 if now > 1.5 => {
            for (e, ..) in &bodies {
                commands.queue(DespawnBody(e));
            }
            commands.queue(crate::ramp::SpawnRamp { angle_deg: alpha, length: l, position: Vec3::ZERO, facing: Vec3::Z });
            let n = Vec3::new(0.0, a.cos(), a.sin());
            for (x, shape) in [(-0.8, BodyShape::Cube { size: 1.0 }), (0.8, BodyShape::Ball { radius: 0.4 })] {
                let z = -l / 2.0 + 1.5;
                let half = match shape { BodyShape::Cube { size } => size / 2.0, BodyShape::Ball { radius } => radius };
                let pos = Vec3::new(x, (l / 2.0 - z) * a.tan(), z) + n * (half + 0.01);
                commands.queue(SpawnBody(BodySpec { shape, mass: 10.0, position: pos, velocity: Vec3::ZERO, shade: 0.75 }));
                let rot = Quat::from_rotation_x(a);
                commands.queue(move |world: &mut World| {
                    let Some(e) = world.resource::<LastSpawned>().0 else { return };
                    let mut ent = world.entity_mut(e);
                    if let Some(mut t) = ent.get_mut::<Transform>() { t.rotation = rot; }
                    if let Some(mut h) = ent.get_mut::<PoseHistory>() { h.prev.rot = rot; h.curr.rot = rot; }
                });
            }
            **camera = Transform::from_xyz(14.0, 6.0, 4.0).looking_at(Vec3::new(0.0, 2.0, 0.0), Vec3::Y);
            *panel = crate::ui::tools::ToolPanel::Create;
            *stage = 1;
            *at = now;
        }
        1 if now - *at > 0.5 => {
            *v0 = bodies.iter().map(|(e, _, v)| (e, v.linear.length())).collect();
            selected.0 = bodies.iter().find(|b| matches!(b.1.shape, BodyShape::Cube { .. })).map(|b| b.0);
            *stage = 2;
            *at = now;
        }
        2 if now - *at > 1.0 => {
            let dt = now - *at;
            let g = planet.gravity;
            for (e, v_start) in v0.iter() {
                let Ok((_, body, v)) = bodies.get(*e) else { continue };
                let sim = (v.linear.length() - v_start) / dt;
                let (name, th) = match body.shape {
                    BodyShape::Cube { .. } => ("куб скользит", crate::ramp::slide_accel(alpha, planet.friction, g)),
                    BodyShape::Ball { .. } => ("шар катится", 5.0 / 7.0 * g * a.sin()),
                };
                info!("{name}: a формула {} / симуляция {} м/с²", fmt(th), fmt(sim));
            }
            take_screenshot(&mut commands, "ramp");
            *stage = 3;
            *at = now;
        }
        3 if now - *at > 0.5 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// PHYS_BREAK=1 - a 10 kg cube falls from 40 m and breaks; rewinding to the
/// moment of the fall brings it back whole; it falls again and breaks again.
/// Then the hand tries to lift a 1 t cube: the force hits its limit, the cube stays down.
#[allow(clippy::too_many_arguments)]
fn break_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut virt: ResMut<Time<Virtual>>,
    clock: Res<SimClock>,
    count: Res<crate::sim::fracture::FractureCount>,
    mut scrub: ResMut<crate::sim::rewind::Scrub>,
    mut hand: ResMut<crate::hand::Hand>,
    mut selected: ResMut<Selected>,
    (wrecks, smoothed): (Res<crate::sim::fracture::Wrecks>, Res<crate::inspector::Smoothed>),
    bodies: Query<(Entity, &Transform, &PhysicsBody, &ForceBreakdown)>,
    mut st: Local<(u8, f32, f64, Option<Entity>)>,
    mut exit: MessageWriter<AppExit>,
) {
    use crate::problem::solve::fmt;
    use crate::sim::body::{BodyShape, BodySpec, DespawnBody, SpawnBody};
    let now = time.elapsed_secs();
    let (stage, at, t_mark, heavy) = &mut *st;
    let light = || bodies.iter().filter(|b| b.2.mass < 100.0).count();
    match *stage {
        0 if now > 1.5 => {
            for (e, ..) in &bodies {
                commands.queue(DespawnBody(e));
            }
            for (y, m) in [(40.0, 10.0), (0.5, 1000.0)] {
                commands.queue(SpawnBody(BodySpec {
                    shape: BodyShape::Cube { size: 1.0 },
                    mass: m,
                    position: Vec3::new(if m > 100.0 { -4.0 } else { 3.0 }, y, -6.0),
                    velocity: Vec3::ZERO,
                    shade: 0.7,
                }));
            }
            *t_mark = clock.t + 1.0; // rewind moment: the cube is still in the air
            *stage = 1;
            *at = now;
        }
        1 if count.0 == 0 && selected.0.is_none() => {
            selected.0 = bodies.iter().find(|b| b.2.mass == 10.0).map(|b| b.0);
        }
        1 if count.0 >= 1 => {
            info!("разбился: t = {}, лёгких тел {}", fmt((*t_mark - 1.0 - clock.t).abs() as f32), light());
            take_screenshot(&mut commands, "burst");
            *stage = 2;
            *at = now;
        }
        2 if now - *at > 1.0 => {
            info!("через 1 с: лёгких тел {} (8 осколков)", light());
            // The body is gone but stays selected: the card and graphs show the time before the impact.
            info!("выбрано разбитое тело: {}", wrecks.0.last().is_some_and(|w| selected.0 == Some(w.old)));
            take_screenshot(&mut commands, "broken-card");
            *stage = 10;
            *at = now;
        }
        10 if now - *at > 0.7 => {
            // Rewinding with the mouse: the body is whole in the air again, no fragments visible.
            scrub.preview = Some(*t_mark + 0.8);
            if now - *at > 1.2 {
                info!("перемотка: числа тела h = {}, |v| = {}", fmt(smoothed.pos.y), fmt(smoothed.vel.length()));
                take_screenshot(&mut commands, "break");
                *stage = 11;
                *at = now;
            }
        }
        11 => {
            scrub.preview = Some(*t_mark + 0.8);
            if now - *at > 0.5 {
                scrub.preview = None;
                scrub.commit = Some(*t_mark);
                *stage = 3;
                *at = now;
            }
        }
        3 if now - *at > 0.4 => {
            let cube = bodies.iter().find(|b| b.2.mass == 10.0);
            info!(
                "после отката: лёгких тел {}, куб 10 кг цел = {}, y = {}",
                light(),
                cube.is_some(),
                cube.map_or("—".into(), |b| fmt(b.1.translation.y))
            );
            virt.unpause();
            *stage = 4;
        }
        4 if count.0 >= 2 => {
            info!("снова разбился, лёгких тел {}", light());
            if let Some((e, ..)) = bodies.iter().find(|b| b.2.mass == 1000.0) {
                hand.test_grab(&mut commands, e, 8.0);
                selected.0 = Some(e);
                *heavy = Some(e);
            }
            *stage = 5;
            *at = now;
        }
        5 if now - *at > 2.0 => {
            if let Some((_, tr, _, f)) = heavy.and_then(|e| bodies.get(e).ok()) {
                info!(
                    "рука и куб 1 т: F руки = {} Н (предел 2000), y = {} (на полу 0.5), N = {} Н",
                    fmt(f.applied.length()),
                    fmt(tr.translation.y),
                    fmt(f.normal.length())
                );
            }
            hand.test_release(&mut commands);
            exit.write(AppExit::Success);
        }
        _ if now > 40.0 => {
            warn!("тест разрушения завис на этапе {}", *stage);
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// PHYS_SCRUB=1 - rewinding a graph with mouse events: press, drag left, past the
/// edge (the window moves into the past), release; then drag forward again.
#[allow(clippy::too_many_arguments)]
fn scrub_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    virt: Res<Time<Virtual>>,
    clock: Res<SimClock>,
    mut planet: ResMut<Planet>,
    scrub: Res<crate::sim::rewind::Scrub>,
    smoothed: Res<crate::inspector::Smoothed>,
    window: Single<(Entity, &Window), With<bevy::window::PrimaryWindow>>,
    mut selected: ResMut<Selected>,
    mut tool: ResMut<ToolPanel>,
    last: Res<crate::sim::body::LastSpawned>,
    mut events: MessageWriter<bevy::window::WindowEvent>,
    mut st: Local<(usize, f32)>,
    mut exit: MessageWriter<AppExit>,
) {
    use crate::{problem::solve::fmt, sim::body::*};
    let now = time.elapsed_secs();
    let (id, win) = *window;
    let (stage, at) = &mut *st;
    // (action, mouse x, duration): the |a| graph in the bottom left corner.
    let script: [(&str, f32, f32); 9] = [
        ("hover", 250.0, 0.5),
        ("press", 290.0, 0.3),
        ("drag", 150.0, 0.8),
        ("edge", 40.0, 0.7),
        ("back", 200.0, 0.6),
        ("release", 200.0, 0.6),
        ("press", 200.0, 0.2),
        ("forward", 270.0, 0.6),
        ("release", 270.0, 0.6),
    ];
    if *stage == 0 {
        if now > 1.0 {
            planet.restitution = 0.9;
            *tool = ToolPanel::None;
            commands.queue(SpawnBody(BodySpec {
                shape: BodyShape::Ball { radius: 0.5 },
                mass: 5.0,
                position: Vec3::new(3.0, 8.0, -2.0),
                velocity: Vec3::new(-0.4, 0.0, 0.0),
                shade: 0.8,
            }));
            (*stage, *at) = (1, now);
        }
        return;
    }
    if *stage == 1 {
        selected.0 = last.0;
        if now - *at > 13.0 {
            (*stage, *at) = (2, now);
        }
        return;
    }
    let i = *stage - 2;
    let Some(&(name, x, len)) = script.get(i) else {
        exit.write(AppExit::Success);
        return;
    };
    let from = if i == 0 { x } else { script[i - 1].1 };
    let k = ((now - *at) / len).min(1.0);
    let y = win.height() - 80.0;
    let position = Vec2::new(from + (x - from) * k, y);
    events.write(bevy::window::CursorMoved { window: id, position, delta: None }.into());
    if k < 1.0 {
        return;
    }
    info!(
        "{name}: t симуляции = {}, просмотр = {}, h = {}, пауза = {}",
        fmt(clock.t as f32),
        scrub.preview.map_or("—".into(), |t| fmt(t as f32)),
        fmt(smoothed.pos.y),
        virt.is_paused()
    );
    take_screenshot(&mut commands, &format!("scrub-{i}-{name}"));
    *stage += 1;
    *at = now;
    let state = match script.get(i + 1).map(|s| s.0) {
        Some("press") => bevy::input::ButtonState::Pressed,
        Some("release") => bevy::input::ButtonState::Released,
        _ => return,
    };
    events.write(bevy::input::mouse::MouseButtonInput { button: MouseButton::Left, state, window: id }.into());
}

/// PHYS_REWIND=1 - a fall from 20 m; at 1.5 s rewind to t = 0.5 s: the height must
/// match the formula; then the simulation runs again up to the check.
fn rewind_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut virt: ResMut<Time<Virtual>>,
    clock: Res<SimClock>,
    active: Res<crate::problem::ActiveProblem>,
    mut scrub: ResMut<crate::sim::rewind::Scrub>,
    bodies: Query<&Transform, With<PhysicsBody>>,
    mut state: Local<(u8, f32)>,
    mut exit: MessageWriter<AppExit>,
) {
    use crate::problem::{BuildProblem, panel::example, solve::fmt};
    let now = time.elapsed_secs();
    let (stage, at) = &mut *state;
    match *stage {
        0 if now > 1.0 => {
            commands.queue(BuildProblem(example(2).unwrap().1.to_string()));
            *stage = 1;
        }
        1 => {
            let Some(p) = active.0.as_ref() else { return };
            if clock.t - p.born_at > 1.5 {
                let y = bodies.get(p.body).map(|t| t.translation.y).unwrap_or(f32::NAN);
                info!("до отката: t = {}, y = {}", fmt((clock.t - p.born_at) as f32), fmt(y));
                scrub.commit = Some(p.born_at + 0.5);
                *stage = 2;
                *at = now;
            }
        }
        2 if now - *at > 0.5 => {
            let p = active.0.as_ref().unwrap();
            let el = (clock.t - p.born_at) as f32;
            let y = bodies.get(p.body).map(|t| t.translation.y).unwrap_or(f32::NAN);
            let (th, _) = p.scenario.theory.at(el);
            info!(
                "после отката: пауза = {}, t = {}, y симуляция {} / формула {}, проверка сброшена = {}",
                virt.is_paused(),
                fmt(el),
                fmt(y),
                fmt(th.y),
                p.result.is_none()
            );
            take_screenshot(&mut commands, "rewind");
            virt.unpause();
            *stage = 3;
        }
        3 => {
            let p = active.0.as_ref().unwrap();
            if let Some(r) = p.result {
                let (th_p, th_v) = p.scenario.theory.at(r.elapsed);
                info!(
                    "повторный прогон: t = {}, |v| формулы {} / симуляция {}, y формулы {} / симуляция {}",
                    fmt(r.elapsed),
                    fmt(th_v.length()),
                    fmt(r.vel.length()),
                    fmt(th_p.y),
                    fmt(r.pos.y)
                );
                exit.write(AppExit::Success);
            } else if now > 30.0 {
                info!("НЕТ ПРОВЕРКИ после отката");
                exit.write(AppExit::Success);
            }
        }
        _ => {}
    }
}

/// PHYS_LAUNCH=1 - launching bodies, F3 screen, calculator: flight vs formula, and screenshots.
#[allow(clippy::too_many_arguments)]
fn launch_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    clock: Res<SimClock>,
    planet: Res<Planet>,
    camera: Single<&Transform, With<crate::camera::Spectator>>,
    mut aim: ResMut<crate::launch::Aim>,
    mut launch: ResMut<crate::launch::LaunchSpec>,
    (mut panel, mut spec, mut calc, mut f3): (
        ResMut<ToolPanel>,
        ResMut<CreateSpec>,
        ResMut<crate::ui::calc::CalcState>,
        ResMut<crate::ui::debug_screen::DebugScreen>,
    ),
    selected: Res<Selected>,
    bodies: Query<(&Transform, &bevy_rapier3d::prelude::Velocity), Without<crate::camera::Spectator>>,
    mut state: Local<(u8, f32, Vec3, Vec3, f64)>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    let (stage, at, p0, v0, t0) = &mut *state;
    let wait = now - *at;
    let mut next = |s: &mut u8| {
        *s += 1;
        *at = now;
    };
    match *stage {
        0 if now > 2.0 => {
            *panel = ToolPanel::None;
            *spec = CreateSpec { ball: true, size: 0.4, mass: 5.0, ..default() };
            aim.speed = 14.0;
            aim.test_set(true);
            next(stage);
        }
        1 if wait > 0.5 => {
            take_screenshot(&mut commands, "launch-aim");
            next(stage);
        }
        2 if wait > 0.5 => {
            aim.test_set(false);
            crate::launch::fire(&mut commands, &spec, &camera, aim.speed);
            *t0 = clock.t;
            *stage = 3;
        }
        // Throw with R: compare with the formula after 0.3 s of flight.
        3 => {
            let Some((t, v)) = selected.0.and_then(|e| bodies.get(e).ok()) else { return };
            if *p0 == Vec3::ZERO {
                *p0 = t.translation;
                // Take point, velocity and time together: a physics step may already have passed.
                *v0 = v.linear;
                *t0 = clock.t;
            }
            *stage = 4;
        }
        4 | 7 if clock.t - *t0 >= 0.3 => {
            let Some((t, _)) = selected.0.and_then(|e| bodies.get(e).ok()) else { return };
            let dt = (clock.t - *t0) as f32;
            let want = *p0 + *v0 * dt - Vec3::Y * 0.5 * planet.gravity * dt * dt;
            info!("ЗАПУСК {}: t = {dt:.3}, sim = {:.3}, theory = {want:.3}, err = {:.3} m", *stage, t.translation, t.translation.distance(want));
            next(stage);
        }
        5 if wait > 3.0 => {
            // Launch an existing body: to the right of the camera at 45°.
            *launch = crate::launch::LaunchSpec { speed: 12.0, angle: 50.0, heading: 60.0, open: true };
            // The body has rolled away; spawn a new one, which shows the section already open.
            spawn_and_select(&mut commands, &CreateSpec { distance: 7.0, heading: 90.0, ..default() }, &camera, planet.gravity);
            next(stage);
        }
        6 if wait > 1.0 => {
            take_screenshot(&mut commands, "launch-panel");
            let Some(e) = selected.0 else { return };
            let Ok((t, _)) = bodies.get(e) else { return };
            *p0 = t.translation;
            *v0 = launch.speed * crate::launch::direction(&camera, launch.heading, launch.angle);
            *t0 = clock.t;
            commands.queue(crate::launch::LaunchBody { body: e, velocity: *v0 });
            next(stage);
        }
        8 => {
            f3.0 = true;
            next(stage);
        }
        9 if wait > 0.3 => {
            take_screenshot(&mut commands, "f3");
            next(stage);
        }
        10 if wait > 0.6 => {
            f3.0 = false;
            *panel = ToolPanel::Create;
            spec.height = 2.0;
            spec.speed = 9.0;
            spec.angle = 35.0;
            next(stage);
        }
        11 if wait > 0.6 => {
            take_screenshot(&mut commands, "create");
            next(stage);
        }
        12 if wait > 0.5 => {
            calc.test_fill(1, &[(0, "54", 1), (1, "30", 0), (2, "2,5", 0)]);
            *panel = ToolPanel::Calc;
            next(stage);
        }
        13 if wait > 0.6 => {
            take_screenshot(&mut commands, "calc");
            next(stage);
        }
        14 if wait > 0.5 => {
            *panel = ToolPanel::Problem;
            next(stage);
        }
        15 if wait > 0.6 => {
            take_screenshot(&mut commands, "quick-answer");
            next(stage);
        }
        16 if wait > 1.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

/// PHYS_PROBLEMS=1 - run all sample problems: build, wait for the simulation check
/// (at ×4), log the answer and the deviations, take a screenshot, go to the next
/// problem. Quit at the end.
fn problem_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut virt: ResMut<Time<Virtual>>,
    active: Res<crate::problem::ActiveProblem>,
    text: Res<crate::problem::ProblemText>,
    bodies: Query<(&PhysicsBody, &bevy_rapier3d::prelude::Velocity)>,
    mut state: Local<(usize, u8, f32)>,
    mut exit: MessageWriter<AppExit>,
) {
    use crate::problem::{BuildProblem, panel::example, solve::fmt};
    let now = time.elapsed_secs();
    let (idx, stage, at) = &mut *state;
    if now < 1.0 {
        return;
    }
    match *stage {
        0 => {
            let Some((name, body)) = example(*idx) else {
                exit.write(AppExit::Success);
                return;
            };
            info!("── ЗАДАЧА «{name}»: {body}");
            commands.queue(BuildProblem(body.to_string()));
            *stage = 1;
            *at = now;
        }
        1 => {
            if let Some(err) = &text.error {
                info!("   ОШИБКА РАЗБОРА: {err}");
                *idx += 1;
                *stage = 0;
                return;
            }
            virt.set_relative_speed_f64(4.0);
            let Some(p) = active.0.as_ref() else { return };
            let Some(r) = p.result else {
                if now - *at > 30.0 {
                    info!("   НЕТ ПРОВЕРКИ за 30 с");
                    *idx += 1;
                    *stage = 0;
                }
                return;
            };
            let sc = &p.scenario;
            let (th_p, th_v) = sc.theory.at(r.elapsed);
            let disp = |q: Vec3| {
                let d = q - sc.theory.p0;
                if sc.horizontal_check { d.with_y(0.0).length() } else { d.length() }
            };
            info!("   модель: {}; предмет: {:?}; ответ: {}", sc.model, sc.object, sc.answer);
            info!(
                "   t = {} с: |v| формулы {} / симуляция {};  путь формулы {} / симуляция {}",
                fmt(r.elapsed),
                fmt(th_v.length()),
                fmt(r.vel.length()),
                fmt(disp(th_p)),
                fmt(disp(r.pos)),
            );
            // Collision: total momentum before and after, a check of the physics.
            if let (Some(e2), Some((_, m2, _, u2))) = (p.second, sc.second) {
                if let (Ok((b1, v1)), Ok((b2, v2))) = (bodies.get(p.body), bodies.get(e2)) {
                    info!(
                        "   импульс: до {} / после {} (v₁ = {}, v₂ = {})",
                        fmt(sc.mass * sc.v0.x + m2 * u2.x),
                        fmt(b1.mass * v1.linear.x + b2.mass * v2.linear.x),
                        fmt(v1.linear.x),
                        fmt(v2.linear.x)
                    );
                }
            }
            virt.set_relative_speed_f64(1.0);
            take_screenshot(&mut commands, &format!("problem-{}", *idx));
            *stage = 2;
            *at = now;
        }
        _ => {
            if now - *at > 1.5 {
                *idx += 1;
                *stage = 0;
            }
        }
    }
}

/// Save the frame to screenshots/<name>.png.
fn take_screenshot(commands: &mut Commands, name: &str) {
    let _ = std::fs::create_dir_all("screenshots");
    let path = format!("screenshots/{name}.png");
    info!("Скриншот: {path}");
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}

/// F12 - a screenshot with a sequential number.
fn screenshot_on_f12(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut counter: Local<u32>,
) {
    if keys.just_pressed(KeyCode::F12) {
        take_screenshot(&mut commands, &format!("shot-{}", *counter));
        *counter += 1;
    }
}

/// For the self-test: "press" W from 0.5 to 0.8 s after launch.
fn fake_hold_w(time: Res<Time<Real>>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    let t = time.elapsed_secs();
    if (0.5..0.8).contains(&t) {
        keys.press(KeyCode::KeyW);
    } else {
        keys.release(KeyCode::KeyW);
    }
}

/// Fall height in the self-test, m.
const FALL_H0: f32 = 20.0;

/// Which step the self-test is at.
#[derive(Default)]
struct AutoTestState {
    stage: u8,
}

/// Step-by-step self-test: each step runs once, when its time comes.
fn auto_test(
    mut commands: Commands,
    time: Res<Time<Real>>,
    clock: Res<SimClock>,
    planet: Res<Planet>,
    mut state: Local<AutoTestState>,
    bodies: Query<(&Transform, &PhysicsBody, &ForceBreakdown, &Kinematics)>,
    bodies_e: Query<(Entity, &PhysicsBody)>,
    mut selected: ResMut<Selected>,
    window: Single<&Window>,
    mut virt: ResMut<Time<Virtual>>,
    mut help: ResMut<HelpOpen>,
    (mut panel, mut spec, camera): (
        ResMut<ToolPanel>,
        ResMut<CreateSpec>,
        Single<&Transform, With<crate::camera::Spectator>>,
    ),
    mut exit: MessageWriter<AppExit>,
) {
    let t = time.elapsed_secs();
    match state.stage {
        0 if t > 0.3 => {
            // Reference 1: a 10 kg cube just lies there -> N = mg, Ff ≈ 0.
            commands.queue(SpawnBody(BodySpec {
                shape: BodyShape::Cube { size: 1.0 },
                mass: 10.0,
                position: Vec3::new(-6.0, 0.5, -4.0),
                velocity: Vec3::ZERO,
                shade: 0.6,
            }));
            // A ball for free fall, off to the side so that it hits nothing.
            commands.queue(SpawnBody(BodySpec {
                shape: BodyShape::Ball { radius: 0.25 },
                mass: 1.0,
                position: Vec3::new(6.0, FALL_H0, -4.0),
                velocity: Vec3::ZERO,
                shade: 0.95,
            }));
            state.stage = 1;
        }
        1 if t > 1.85 => {
            // A heavy ball into the pyramid, right before the shot, to catch the impact.
            commands.queue(SpawnBody(BodySpec {
                shape: BodyShape::Ball { radius: 0.35 },
                mass: 20.0,
                position: Vec3::new(-0.3, 1.0, 4.0),
                velocity: Vec3::new(0.0, 0.0, -20.0),
                shade: 0.95,
            }));
            // Reference 2: a cube slides on the floor at 5 m/s -> Ff/N = μ.
            commands.queue(SpawnBody(BodySpec {
                shape: BodyShape::Cube { size: 1.0 },
                mass: 10.0,
                position: Vec3::new(-6.0, 0.5, 4.0),
                velocity: Vec3::new(5.0, 0.0, 0.0),
                shade: 0.6,
            }));
            state.stage = 2;
        }
        2 if t > 2.0 => {
            // Select the thrown ball (it has the largest number) to check the inspector.
            selected.0 = bodies_e
                .iter()
                .max_by_key(|(_, b)| b.number)
                .map(|(e, _)| e);
            state.stage = 4;
        }
        4 if t > 2.2 => {
            info!(
                "ОКНО: {}x{} физ. пикселей, фокус = {}",
                window.physical_width(),
                window.physical_height(),
                window.focused
            );
            take_screenshot(&mut commands, "auto");
            for (transform, _, forces, kin) in &bodies {
                let p = transform.translation;
                if p.x < -3.0 {
                    let which = if p.z < 0.0 { "ЛЕЖИТ" } else { "СКОЛЬЗИТ" };
                    let n = forces.normal.length();
                    info!(
                        "{which}: mg = {:.2} Н, N = {n:.2} Н, Fтр = {:.2} Н, Fтр/N = {:.3}, |a| = {:.2} м/с²",
                        forces.gravity.length(),
                        forces.friction.length(),
                        if n > 0.0 { forces.friction.length() / n } else { 0.0 },
                        kin.accel.length(),
                    );
                }
            }
            // The probe is the ball created at x = 6 (it collides with nothing).
            for (transform, body, _, _) in &bodies {
                if transform.translation.x < 5.0 {
                    continue;
                }
                let dt = (clock.t - body.born_at) as f32;
                let expected = FALL_H0 - planet.gravity * dt * dt / 2.0;
                // Theoretical error of semi-implicit Euler: g·h·t/2, where h is the substep.
                let h = 1.0 / (PHYSICS_HZ as f32 * PHYSICS_SUBSTEPS as f32);
                info!(
                    "СВОБОДНОЕ ПАДЕНИЕ: t = {dt:.4} с, y_sim = {:.4} м, y_теор = {expected:.4} м, \
                     ошибка = {:.4} м (ожидаемая ошибка метода {:.4} м)",
                    transform.translation.y,
                    (transform.translation.y - expected).abs(),
                    planet.gravity * h * dt / 2.0,
                );
            }
            state.stage = 5;
        }
        5 if t > 2.4 => {
            // Check the help and the toast: speed ×2 + open H.
            virt.set_relative_speed_f64(2.0);
            help.0 = true;
            state.stage = 6;
        }
        6 if t > 2.75 => {
            take_screenshot(&mut commands, "auto-help");
            help.0 = false;
            state.stage = 7;
        }
        7 if t > 3.9 => {
            take_screenshot(&mut commands, "auto-graphs");
            // The Body panel: a 2 kg ball from a height of 3 m, v₀ = 8 m/s at 40°.
            *spec = CreateSpec {
                ball: true,
                size: 0.3,
                mass: 2.0,
                height: 3.0,
                speed: 8.0,
                angle: 40.0,
                distance: 8.0,
                ..default()
            };
            *panel = ToolPanel::Create;
            state.stage = 8;
        }
        8 if t > 4.25 => {
            // The screenshot is taken at the end of the frame; the body is created later so
            // that the shot shows exactly the "ghost" and the predicted trajectory.
            take_screenshot(&mut commands, "auto-create");
            state.stage = 10;
        }
        10 if t > 4.45 => {
            spawn_and_select(&mut commands, &spec, &camera, planet.gravity);
            *panel = ToolPanel::None;
            state.stage = 9;
        }
        9 if t > 5.4 => {
            take_screenshot(&mut commands, "auto-trail");
            state.stage = 3;
        }
        3 if t > 5.7 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
