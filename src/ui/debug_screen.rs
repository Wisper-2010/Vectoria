//! F3: a detailed screen, as in Minecraft.
//!
//! Left: frames, camera, crosshair, world, physics. Right: all about the selected body.
//! While it is open, the tool panels and the body card are hidden.
//! Numbers update 10 times per second (FPS twice), so that they can be read.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use bevy_rapier3d::prelude::{QueryFilter, ReadRapierContext, Velocity};

use crate::camera::Spectator;
use crate::i18n::{tr, unit};
use crate::inspector::Selected;
use crate::scene::{PLANETS, Planet};
use crate::sim::body::{BodyShape, Kinematics, PhysicsBody};
use crate::sim::forces::ForceBreakdown;
use crate::sim::time_control::SimClock;
use crate::sim::{PHYSICS_HZ, PHYSICS_SUBSTEPS};

/// Whether the F3 screen is open.
#[derive(Resource, Default)]
pub struct DebugScreen(pub bool);

/// F3 - open or close.
pub fn toggle(keys: Res<ButtonInput<KeyCode>>, mut screen: ResMut<DebugScreen>) {
    if keys.just_pressed(KeyCode::F3) {
        screen.0 = !screen.0;
    }
}

/// Regular panels are visible only when the F3 screen is closed.
pub fn closed(screen: Res<DebugScreen>) -> bool {
    !screen.0
}

/// Almost zero is just 0 (no "−0.000" from solver noise).
fn z(x: f32) -> f32 {
    if x.abs() < 0.0005 { 0.0 } else { x }
}

/// Vector as text: x / y / z.
fn v3(v: Vec3) -> String {
    format!("{:.3} / {:.3} / {:.3}", z(v.x), z(v.y), z(v.z))
}

/// Azimuth: 0° is north (−Z), clockwise.
fn azimuth(v: Vec3) -> f32 {
    z(v.x.atan2(-v.z).to_degrees()).rem_euclid(360.0)
}

/// Compass direction from the azimuth.
fn facing(az: f32) -> &'static str {
    match ((az + 45.0) / 90.0) as i32 % 4 {
        0 => tr("север (−Z)", "north (−Z)"),
        1 => tr("восток (+X)", "east (+X)"),
        2 => tr("юг (+Z)", "south (+Z)"),
        _ => tr("запад (−X)", "west (−X)"),
    }
}

/// Ready lines: recomputed less often than frames, so that numbers do not flicker.
#[derive(Default)]
pub struct Cache {
    /// Duration of the last 240 frames, s, for FPS.
    frames: VecDeque<f32>,
    /// Lines on the left and on the right.
    left: Vec<String>,
    right: Vec<String>,
    fps: String,
    /// When to update the numbers and the FPS, s.
    next: f32,
    next_fps: f32,
    /// The screen was open last frame (if it was just opened, update at once).
    was_open: bool,
}

/// Collect and draw the F3 screen.
#[allow(clippy::type_complexity)]
pub fn debug_screen(
    mut contexts: EguiContexts,
    screen: Res<DebugScreen>,
    time: Res<Time<Real>>,
    virt: Res<Time<Virtual>>,
    clock: Res<SimClock>,
    planet: Res<Planet>,
    selected: Res<Selected>,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    window: Single<&Window>,
    camera: Single<(&Transform, &Spectator)>,
    rapier: ReadRapierContext,
    (bodies, ramps, chunks): (
        Query<(&PhysicsBody, &Transform, &Velocity, &Kinematics, &ForceBreakdown)>,
        Query<(), With<crate::ramp::Ramp>>,
        Query<(), With<crate::scene::world_gen::Chunk>>,
    ),
    mut cache: Local<Cache>,
) -> Result {
    let cache = &mut *cache;
    cache.frames.push_back(time.delta_secs());
    if cache.frames.len() > 240 {
        cache.frames.pop_front();
    }
    if !screen.0 {
        cache.was_open = false;
        return Ok(());
    }
    let now = time.elapsed_secs();
    let fresh = !cache.was_open;
    cache.was_open = true;

    if fresh || now >= cache.next_fps {
        cache.next_fps = now + 0.5;
        let mut sorted: Vec<f32> = cache.frames.iter().copied().filter(|d| *d > 0.0).collect();
        sorted.sort_by(f32::total_cmp);
        // "1 % low": a frame that only 1 % of frames are slower than; it reveals hitches
        // that the average FPS hides.
        if let Some(worst) = sorted.get((sorted.len() as f32 * 0.99) as usize) {
            let mean = sorted.iter().sum::<f32>() / sorted.len() as f32;
            cache.fps = format!(
                "{:.0} fps   {:.1} ms   {}: {:.0} fps",
                1.0 / mean,
                mean * 1000.0,
                tr("худший 1 %", "1 % low"),
                1.0 / worst
            );
        }
    }

    if fresh || now >= cache.next {
        cache.next = now + 0.1;
        let (cam, spectator) = *camera;
        let f = *cam.forward();
        let p = cam.translation;
        let az = azimuth(f);

        // What is under the crosshair (screen centre): a body, a slope, a world object or the floor.
        let target = rapier.single().ok().and_then(|c| {
            c.with_query_pipeline(QueryFilter::default(), |q| q.cast_ray(p, f, 1000.0, true))
        });
        let (what, point) = match target {
            None => (tr("ничего", "nothing").to_string(), None),
            Some((e, d)) => {
                let name = if let Ok((b, ..)) = bodies.get(e) {
                    format!("{} #{}", tr("тело", "body"), b.number)
                } else if ramps.contains(e) {
                    tr("наклонная плоскость", "inclined plane").into()
                } else if (p + f * d).y.abs() < 0.02 {
                    tr("поверхность", "ground").into()
                } else {
                    tr("объект мира", "world object").into()
                };
                (format!("{name}, {d:.2} {}", unit::m()), Some(p + f * d))
            }
        };

        let planet_name = planet.preset.map_or(tr("своя", "custom"), |i| tr(PLANETS[i].ru, PLANETS[i].en));
        let chunk = |x: f32| (x / crate::scene::world_gen::CHUNK).floor() as i32;
        let mut left = vec![
            format!("Vectoria {}", env!("CARGO_PKG_VERSION")),
            String::new(), // FPS line
        ];
        if let Some(a) = &adapter {
            left.push(format!("{} ({:?})", a.name, a.backend));
        }
        left.push(format!("{}x{}", window.physical_width(), window.physical_height()));
        left.push(String::new());
        left.push(format!("XYZ: {}", v3(p)));
        left.push(format!(
            "{}: {} {}   ({} {})",
            tr("Участок", "Chunk"),
            chunk(p.x),
            chunk(p.z),
            tr("загружено", "loaded"),
            chunks.iter().count()
        ));
        left.push(format!(
            "{}: {}   {} {az:.1}° / {} {:.1}°",
            tr("Взгляд", "Facing"),
            facing(az),
            tr("азимут", "azimuth"),
            tr("наклон", "pitch"),
            f.y.clamp(-1.0, 1.0).asin().to_degrees()
        ));
        left.push(format!("{}: {:.1} {}", tr("Скорость полёта", "Flight speed"), spectator.speed, unit::mps()));
        left.push(format!("{}: {what}", tr("Прицел", "Looking at")));
        if let Some(q) = point {
            left.push(format!("  {}", v3(q)));
        }
        left.push(String::new());
        left.push(format!("{}: {planet_name}", tr("Планета", "Planet")));
        left.push(format!(
            "g = {:.3} {}   μ = {:.2}   e = {:.2}",
            planet.gravity,
            unit::mps2(),
            planet.friction,
            planet.restitution
        ));
        left.push(format!(
            "{}: {}",
            tr("Разрушение", "Fracture"),
            if planet.fracture { format!("σ = {:.0} {}", planet.strength, tr("Па", "Pa")) } else { tr("выкл", "off").into() }
        ));
        left.push(String::new());
        left.push(format!(
            "t = {:.3} {}   ×{}{}",
            clock.t,
            unit::s(),
            virt.relative_speed_f64(),
            if virt.is_paused() { tr("   ПАУЗА", "   PAUSED") } else { "" }
        ));
        left.push(format!("{}: {PHYSICS_HZ:.0} Hz × {PHYSICS_SUBSTEPS}", tr("Шаг физики", "Physics step")));
        // Sums over all bodies: you can see whether momentum and energy are conserved.
        let (mut sum_p, mut sum_e) = (Vec3::ZERO, 0.0);
        for (b, t, v, ..) in &bodies {
            sum_p += b.mass * v.linear;
            sum_e += kinetic(b, v).0 + kinetic(b, v).1 + b.mass * planet.gravity * t.translation.y;
        }
        left.push(format!("{}: {}", tr("Тел", "Bodies"), bodies.iter().count()));
        left.push(format!("Σp = {}", v3(sum_p)));
        left.push(format!("ΣE = {sum_e:.1} {}", unit::j()));
        cache.left = left;

        cache.right = match selected.0.and_then(|e| bodies.get(e).ok()) {
            Some((b, t, v, k, f)) => body_lines(b, t, v, k, f, &planet, clock.t),
            None => vec![tr("Тело не выбрано (клик / E)", "No body selected (click / E)").into()],
        };
    }
    if cache.left.len() > 1 {
        cache.left[1] = cache.fps.clone();
    }

    let ctx = contexts.ctx_mut()?;
    for (id, align, lines) in [
        ("f3_left", egui::Align2::LEFT_TOP, &cache.left),
        ("f3_right", egui::Align2::RIGHT_TOP, &cache.right),
    ] {
        let side = if id == "f3_left" { 1.0 } else { -1.0 };
        egui::Area::new(egui::Id::new(id))
            .anchor(align, egui::vec2(6.0 * side, 6.0))
            .interactable(false)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let layout = if side > 0.0 {
                    egui::Layout::top_down(egui::Align::Min)
                } else {
                    egui::Layout::top_down(egui::Align::Max)
                };
                ui.with_layout(layout, |ui| {
                    for line in lines {
                        if line.is_empty() {
                            ui.add_space(9.0);
                            continue;
                        }
                        // Background only under the line itself, so the scene is visible between lines.
                        egui::Frame::new()
                            .fill(egui::Color32::from_black_alpha(225))
                            .inner_margin(egui::Margin::symmetric(4, 1))
                            .show(ui, |ui| {
                                let text = egui::RichText::new(line).monospace().size(13.0).color(egui::Color32::from_gray(235));
                                ui.add(egui::Label::new(text).extend());
                            });
                    }
                });
            });
    }
    Ok(())
}

/// Kinetic energy: translational and rotational.
fn kinetic(b: &PhysicsBody, v: &Velocity) -> (f32, f32) {
    // Moment of inertia about the centre: cube - ma²/6, ball - 2mr²/5.
    let inertia = match b.shape {
        BodyShape::Cube { size } => b.mass * size * size / 6.0,
        BodyShape::Ball { radius } => 0.4 * b.mass * radius * radius,
    };
    (0.5 * b.mass * v.linear.length_squared(), 0.5 * inertia * v.angular.length_squared())
}

/// Right half: all quantities of the selected body.
fn body_lines(
    b: &PhysicsBody,
    t: &Transform,
    v: &Velocity,
    k: &Kinematics,
    f: &ForceBreakdown,
    planet: &Planet,
    now: f64,
) -> Vec<String> {
    let (m, s, mps, n, j) = (unit::m(), unit::s(), unit::mps(), unit::n(), unit::j());
    let shape = match b.shape {
        BodyShape::Cube { size } => format!("{} {size:.2} {m}", tr("куб", "cube")),
        BodyShape::Ball { radius } => format!("{} r = {radius:.2} {m}", tr("шар", "ball")),
    };
    let vel = v.linear;
    let speed = vel.length();
    let (kin, rot) = kinetic(b, v);
    let pot = b.mass * planet.gravity * t.translation.y;
    let mut out = vec![
        format!("{} #{}   {shape}   m = {:.3} {}", tr("Тело", "Body"), b.number, b.mass, unit::kg()),
        format!("{}: {:.2} {s}", tr("возраст", "age"), now - b.born_at),
        String::new(),
        format!("XYZ: {}", v3(t.translation)),
        format!("v = {} {mps}", v3(vel)),
        format!("|v| = {speed:.3} {mps} = {:.2} {}", speed * 3.6, tr("км/ч", "km/h")),
    ];
    if speed > 0.05 {
        out.push(format!(
            "{} {:.1}°   {} {:.1}°",
            tr("направление: азимут", "heading: azimuth"),
            azimuth(vel),
            tr("к горизонту", "elevation"),
            (vel.y / speed).clamp(-1.0, 1.0).asin().to_degrees()
        ));
    }
    out.push(format!("a = {} {}   |a| = {:.3}", v3(k.accel), unit::mps2(), k.accel.length()));
    out.push(format!("ω = {} {}", v3(v.angular), tr("рад/с", "rad/s")));
    let (y, x, zr) = t.rotation.to_euler(EulerRot::YXZ);
    out.push(format!(
        "{}: {:.1}° / {:.1}° / {:.1}°",
        tr("поворот YXZ", "rotation YXZ"),
        z(y.to_degrees()),
        z(x.to_degrees()),
        z(zr.to_degrees())
    ));
    out.push(String::new());
    for (name, force) in [
        ("mg", f.gravity),
        ("N", f.normal),
        (tr("Fтр", "Ff"), f.friction),
        ("F", f.applied),
        ("ΣF", f.net),
    ] {
        out.push(format!("{name} = {} {n}   |{name}| = {:.2}", v3(force), force.length()));
    }
    out.push(format!("{}: {}", tr("контакт", "contact"), if f.in_contact { tr("да", "yes") } else { tr("нет", "no") }));
    out.push(String::new());
    out.push(format!("p = mv = {:.3} {}", b.mass * speed, tr("кг·м/с", "kg·m/s")));
    out.push(format!("{} = {kin:.2} {j}   {} = {rot:.2} {j}", tr("Eк", "KE"), tr("Eвращ", "KE rot")));
    out.push(format!("{} = {pot:.2} {j}   E = {:.2} {j}", tr("Eп", "PE"), kin + rot + pot));
    // In flight: when and where it lands (by the formulas, without obstacles).
    let h = t.translation.y - b.shape_half_height();
    if !f.in_contact && planet.gravity > 0.0 && h > 0.01 {
        let time = (vel.y + (vel.y * vel.y + 2.0 * planet.gravity * h).sqrt()) / planet.gravity;
        let x = t.translation + vel * time;
        out.push(String::new());
        out.push(format!("{} ≈ {time:.2} {s}   X / Z ≈ {:.2} / {:.2}", tr("до падения", "lands in"), x.x, x.z));
        out.push(format!(
            "{} ≈ {:.2} {mps}",
            tr("скорость у земли", "impact speed"),
            (speed * speed + 2.0 * planet.gravity * h).sqrt()
        ));
    }
    out
}

/// World axes in the screen centre, as in Minecraft: X - red, Y - green, Z - blue.
pub fn axes(screen: Res<DebugScreen>, camera: Single<&Transform, With<Spectator>>, mut gizmos: Gizmos) {
    if !screen.0 {
        return;
    }
    let o = camera.translation + *camera.forward() * 2.0;
    let l = 0.08;
    gizmos.line(o, o + Vec3::X * l, Color::srgb(1.0, 0.25, 0.2));
    gizmos.line(o, o + Vec3::Y * l, Color::srgb(0.3, 1.0, 0.3));
    gizmos.line(o, o + Vec3::Z * l, Color::srgb(0.35, 0.5, 1.0));
}
