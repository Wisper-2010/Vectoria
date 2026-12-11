//! The tool panels (top left corner).
//!
//!   WORLD (M) - g with preset planets, friction μ, restitution e, breaking, terrain
//!   BODY  (N) - shape, size, mass, height, initial speed, angle and direction;
//!               the scene shows a "ghost" of the body, the v₀ vector and the
//!               trajectory predicted by the formulas before the body is created.
//!
//! Panels only change resources (Planet) and send commands (SpawnBody).

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use super::theme::{ACCENT, ANIM, panel_frame, spaced_title};
use crate::camera::Spectator;
use crate::i18n::{tr, unit};
use crate::inspector::Selected;
use crate::scene::{PLANETS, Planet};
use crate::sim::body::{BodySpec, LastSpawned, SpawnBody};

/// Which panel on the left is open; never more than one.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub enum ToolPanel {
    None,
    /// Work starts with it, so it is open at launch.
    #[default]
    Problem,
    World,
    Create,
    Calc,
    Learn,
    Videos,
}

/// Parameters of the body to create (SI, angles in degrees).
#[derive(Resource, Clone)]
pub struct CreateSpec {
    pub ball: bool,
    /// Cube side or ball radius, m.
    pub size: f32,
    pub mass: f32,
    /// Height of the LOWEST point of the body above the floor, m.
    pub height: f32,
    pub speed: f32,
    /// Angle of v₀ above the horizon, °.
    pub angle: f32,
    /// How far in front of the camera to put the body, m.
    pub distance: f32,
    /// Horizontal direction: ° clockwise from the camera's view (see launch.rs).
    /// 90° by default, to the right: the trajectory is seen from the side, as in a textbook.
    pub heading: f32,
    /// Inclined plane: angle α, ° and base length, m.
    pub ramp_angle: f32,
    pub ramp_length: f32,
}

/// What was pressed in the "+ Body" panel.
#[derive(PartialEq)]
enum CreateAction {
    None,
    Body,
    Ramp,
}

impl Default for CreateSpec {
    fn default() -> Self {
        Self {
            ball: false,
            size: 1.0,
            mass: 10.0,
            height: 0.0,
            speed: 0.0,
            angle: 0.0,
            distance: 8.0,
            heading: 90.0,
            ramp_angle: 30.0,
            ramp_length: 8.0,
        }
    }
}

/// Flight until touching the floor by the formulas: (time, range), if the body falls at all.
pub fn flight(height: f32, speed: f32, angle_deg: f32, g: f32) -> Option<(f32, f32)> {
    let a = angle_deg.to_radians();
    let (vx, vy) = (speed * a.cos(), speed * a.sin());
    if g <= 0.0 || (height <= 0.0 && vy <= 0.0) {
        return None;
    }
    // y(t) = h + vy·t − g·t²/2 = 0  →  t = (vy + √(vy² + 2gh)) / g
    let t = (vy + (vy * vy + 2.0 * g * height).sqrt()) / g;
    Some((t, vx * t))
}

impl CreateSpec {
    /// From the centre to the lowest point, m.
    pub fn half(&self) -> f32 {
        if self.ball { self.size } else { self.size / 2.0 }
    }

    /// Position of the centre and initial velocity, relative to the camera.
    fn placement(&self, camera: &Transform, g: f32) -> (Vec3, Vec3) {
        let f = camera.forward();
        let forward = Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z);
        let r = camera.right();
        let right = Vec3::new(r.x, 0.0, r.z).normalize_or(Vec3::X);

        let mut center = camera.translation + forward * self.distance;
        // It flies sideways: shift the start by half the range so that the flight is centred.
        let range = flight(self.height, self.speed, self.angle, g).map_or(0.0, |(_, l)| l);
        center -= right * self.heading.to_radians().sin() * (range / 2.0).clamp(0.0, 40.0);
        center.y = self.height + self.half();
        (center, self.speed * crate::launch::direction(camera, self.heading, self.angle))
    }

    /// Panel parameters -> body description for the physics.
    fn body_spec(&self, camera: &Transform, g: f32) -> BodySpec {
        let (position, velocity) = self.placement(camera, g);
        BodySpec {
            shape: self.shape(),
            mass: self.mass,
            position,
            velocity,
            shade: if self.ball { 0.92 } else { 0.7 },
        }
    }
}

/// Create a body from the panel parameters and select it at once,
/// so its forces, graphs and trail are visible.
pub fn spawn_and_select(commands: &mut Commands, spec: &CreateSpec, camera: &Transform, g: f32) {
    commands.queue(SpawnBody(spec.body_spec(camera, g)));
    commands.queue(|world: &mut World| {
        let e = world.resource::<LastSpawned>().0;
        world.resource_mut::<Selected>().0 = e;
    });
}

/// Panel keys; pressing again closes the panel.
pub fn toggle_keys(keys: Res<ButtonInput<KeyCode>>, mut panel: ResMut<ToolPanel>) {
    let flip = |p: ToolPanel, target| if p == target { ToolPanel::None } else { target };
    if keys.just_pressed(KeyCode::Tab) {
        *panel = flip(*panel, ToolPanel::Problem);
    }
    if keys.just_pressed(KeyCode::KeyM) {
        *panel = flip(*panel, ToolPanel::World);
    }
    if keys.just_pressed(KeyCode::KeyN) {
        *panel = flip(*panel, ToolPanel::Create);
    }
    if keys.just_pressed(KeyCode::KeyK) {
        *panel = flip(*panel, ToolPanel::Calc);
    }
    if keys.just_pressed(KeyCode::KeyL) {
        *panel = flip(*panel, ToolPanel::Learn);
    }
    if keys.just_pressed(KeyCode::KeyY) {
        *panel = flip(*panel, ToolPanel::Videos);
    }
}

/// The top row of buttons and the panel open below it.
#[allow(clippy::too_many_arguments)]
pub fn tool_panels(
    mut contexts: EguiContexts,
    mut commands: Commands,
    mut panel: ResMut<ToolPanel>,
    mut planet: ResMut<Planet>,
    mut spec: ResMut<CreateSpec>,
    camera: Single<&Transform, With<Spectator>>,
    (mut learn, mut calc, mut videos): (
        ResMut<super::learn::LearnState>,
        ResMut<super::calc::CalcState>,
        ResMut<super::videos::Videos>,
    ),
    (mut problem_text, active, clock, viz, selected, mut next_state): (
        ResMut<crate::problem::ProblemText>,
        Res<crate::problem::ActiveProblem>,
        Res<crate::sim::time_control::SimClock>,
        Res<crate::viz::VizSettings>,
        Res<Selected>,
        ResMut<NextState<crate::menu::AppState>>,
    ),
    // Which panel was shown last, so that this very one fades out.
    mut fading: Local<ToolPanel>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let screen_h = ctx.content_rect().height();
    let graphs_shown = viz.graphs && selected.0.is_some();
    if *panel != ToolPanel::None {
        *fading = *panel;
    }
    let shown = ctx.animate_bool_with_time(egui::Id::new("tool_panel"), *panel != ToolPanel::None, ANIM);

    egui::Area::new(egui::Id::new("tools"))
        .anchor(egui::Align2::LEFT_TOP, egui::vec2(16.0, 16.0))
        .show(ctx, |ui| {
            // Switches.
            panel_frame().inner_margin(egui::Margin::symmetric(6, 5)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(egui::RichText::new("☰").size(15.0)).min_size(egui::vec2(28.0, 24.0)))
                        .on_hover_text(tr("Главное меню  [Esc]", "Main menu  [Esc]"))
                        .clicked()
                    {
                        next_state.set(crate::menu::AppState::Menu);
                    }
                    for (target, name, key) in [
                        (ToolPanel::Problem, tr("Задача", "Problem"), "Tab"),
                        (ToolPanel::Calc, tr("Расчёт", "Calc"), "K"),
                        (ToolPanel::World, tr("Мир", "World"), "M"),
                        (ToolPanel::Create, tr("+ Тело", "+ Body"), "N"),
                        (ToolPanel::Learn, tr("Обучение", "Learn"), "L"),
                        (ToolPanel::Videos, tr("Видео-уроки", "Video lessons"), "Y"),
                    ]
                    {
                        let active = *panel == target;
                        let text = spaced_title(name).size(12.0);
                        let text = if active { text.color(egui::Color32::WHITE) } else { text };
                        if ui
                            .add(egui::Button::new(text).selected(active).min_size(egui::vec2(0.0, 24.0)))
                            .on_hover_text(format!("[{key}]"))
                            .clicked()
                        {
                            *panel = if active { ToolPanel::None } else { target };
                        }
                    }
                });
            });

            if shown <= 0.0 {
                return;
            }
            ui.add_space(8.0 - (1.0 - shown) * 8.0);
            ui.scope(|ui| {
                ui.set_opacity(shown);
                panel_frame().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                    ui.set_width(match *fading { ToolPanel::Problem => 390.0, ToolPanel::Calc => 400.0, ToolPanel::Learn => 360.0, ToolPanel::Videos => 400.0, ToolPanel::Create => 326.0, _ => 300.0 });
                    match *fading {
                        ToolPanel::Problem => {
                            let built = crate::problem::panel::problem_panel(ui, &mut problem_text);
                            // The solution extends to the top edge of the graphs if they are below the panel
                            // (graphs can be dragged, so their actual place is used).
                            let mut bottom = screen_h - 16.0;
                            if graphs_shown {
                                let me = ui.max_rect();
                                let graphs = ui.ctx().memory(|m| {
                                    m.area_rect(egui::Id::new(crate::inspector::graphs::GRAPHS_AREA))
                                });
                                if let Some(g) = graphs.filter(|g| {
                                    g.left() < me.right() && g.right() > me.left() && g.top() > me.top()
                                }) {
                                    bottom = g.top() - 10.0;
                                }
                            }
                            let avail = (bottom - 12.0 - ui.cursor().top()).max(120.0);
                            egui::ScrollArea::vertical()
                                .max_height(avail)
                                // Otherwise the height "gets stuck" at the previous frame (before the solution).
                                .min_scrolled_height(avail)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    crate::problem::panel::solution_panel(ui, active.0.as_ref(), clock.t)
                                });
                            if let Some(text) = built {
                                commands.queue(crate::problem::ai::SolveText(text));
                            }
                        }
                        ToolPanel::Calc => {
                            let avail = (screen_h - 16.0 - 12.0 - ui.cursor().top()).max(160.0);
                            let built = egui::ScrollArea::vertical()
                                .max_height(avail)
                                .min_scrolled_height(avail)
                                .auto_shrink([false, true])
                                .show(ui, |ui| super::calc::calc_panel(ui, &mut calc))
                                .inner;
                            if let Some(q) = built {
                                // Solution and check are in the Problem panel.
                                problem_text.text.clear();
                                problem_text.note = None;
                                commands.queue(crate::problem::BuildFromQuantities(q));
                                *panel = ToolPanel::Problem;
                            }
                        }
                        ToolPanel::World => world_panel(ui, &mut planet),
                        ToolPanel::Create => {
                            let avail = (screen_h - 16.0 - 12.0 - ui.cursor().top()).max(160.0);
                            let action = egui::ScrollArea::vertical()
                                .max_height(avail)
                                .min_scrolled_height(avail)
                                .auto_shrink([false, true])
                                .show(ui, |ui| create_panel(ui, &mut spec, planet.gravity, planet.friction))
                                .inner;
                            match action {
                                CreateAction::Body => {
                                    spawn_and_select(&mut commands, &spec, &camera, planet.gravity)
                                }
                                CreateAction::Ramp => spawn_ramp(&mut commands, &spec, &camera),
                                CreateAction::None => {}
                            }
                        }
                        ToolPanel::Learn => {
                            let avail = (screen_h - 16.0 - 12.0 - ui.cursor().top()).max(160.0);
                            let act = egui::ScrollArea::vertical()
                                .max_height(avail)
                                // Otherwise the height "gets stuck" at the first frame (as with the problem).
                                .min_scrolled_height(avail.min(640.0))
                                .auto_shrink([false, true])
                                .show(ui, |ui| super::learn::learn_panel(ui, &mut learn))
                                .inner;
                            if let Some(act) = act {
                                super::learn::run_act(act, &mut commands, &camera, &mut planet, &mut panel, &mut problem_text);
                            }
                        }
                        ToolPanel::Videos => {
                            let avail = (screen_h - 16.0 - 12.0 - ui.cursor().top()).max(160.0);
                            egui::ScrollArea::vertical()
                                .max_height(avail)
                                .min_scrolled_height(avail.min(640.0))
                                .auto_shrink([false, true])
                                .show(ui, |ui| super::videos::videos_panel(ui, &mut videos));
                        }
                        ToolPanel::None => {}
                    }
                });
            });
        });
    Ok(())
}

/// Section heading.
fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(spaced_title(title).size(12.0).color(ACCENT));
    ui.add_space(2.0);
}

/// The World panel: planet, g, friction, restitution, breaking, terrain.
fn world_panel(ui: &mut egui::Ui, planet: &mut ResMut<Planet>) {
    // We edit a copy and write the resource only when something changed, otherwise
    // "planet changed" would fire every frame and resend μ/e to all bodies.
    let mut p = (**planet).clone();

    section(ui, tr("Планета", "Planet"));
    ui.horizontal_wrapped(|ui| {
        for (i, pl) in PLANETS.iter().enumerate() {
            if ui
                .add(egui::Button::new(tr(pl.ru, pl.en)).selected(p.preset == Some(i)))
                .on_hover_text(tr(pl.about_ru, pl.about_en))
                .clicked()
            {
                p.apply_preset(i);
            }
        }
    });
    ui.add(egui::Slider::new(&mut p.gravity, 0.0..=30.0).step_by(0.01).text(format!("g, {}", unit::mps2())));

    section(ui, tr("Материал", "Material"));
    ui.add(egui::Slider::new(&mut p.friction, 0.0..=1.5).step_by(0.01).text(tr("μ трение", "μ friction")));
    ui.add(egui::Slider::new(&mut p.restitution, 0.0..=1.0).step_by(0.01).text(tr("e упругость", "e restitution")));
    ui.label(egui::RichText::new(tr(
        "μ и e — общие для пола и всех тел. e = 1 — удар без потерь.",
        "μ and e are shared by the floor and all bodies. e = 1 — lossless impact.",
    )).small().weak());

    section(ui, tr("Прочность", "Strength"));
    ui.checkbox(&mut p.fracture, tr("тела ломаются", "bodies break"));
    ui.add_enabled(
        p.fracture,
        egui::Slider::new(&mut p.strength, 500.0..=1_000_000.0)
            .logarithmic(true)
            .step_by(100.0)
            .text(tr("σ предел, Па", "σ limit, Pa")),
    );
    ui.add(
        egui::Slider::new(&mut p.hand_force, 50.0..=100_000.0)
            .logarithmic(true)
            .step_by(10.0)
            .text(format!("{}, {}", tr("сила руки", "hand force"), unit::n())),
    );
    ui.label(egui::RichText::new(tr(
        "Тело ломается, если сила контакта / сечение > σ. Рука не тянет сильнее своего предела.",
        "A body breaks when contact force / cross-section > σ. The hand can't pull harder than its limit.",
    )).small().weak());

    section(ui, tr("Мир", "World"));
    ui.checkbox(&mut p.props, tr("объекты в мире (колонны, склоны, валуны)", "world objects (pillars, slopes, rocks)"))
        .on_hover_text(tr(
            "Мир бесконечный: участки строятся вокруг камеры по мере полёта.",
            "The world is infinite: areas are built around the camera as you fly.",
        ));

    ui.add_space(6.0);
    if ui.button(tr("Как на Земле", "Earth defaults")).clicked() {
        p = Planet::default();
    }

    // Editing g, μ or e by hand makes it no longer a preset (the surface colour stays).
    if let Some(i) = p.preset {
        let pl = &PLANETS[i];
        if p.gravity != pl.g || p.friction != pl.mu || p.restitution != pl.e {
            p.preset = None;
        }
    }

    let changed = p.gravity != planet.gravity
        || p.friction != planet.friction
        || p.restitution != planet.restitution
        || p.fracture != planet.fracture
        || p.strength != planet.strength
        || p.hand_force != planet.hand_force
        || p.props != planet.props
        || p.preset != planet.preset
        || p.ground != planet.ground;
    if changed {
        **planet = p;
    }
}

/// A wedge in front of the camera: the slope descends towards it, the middle is 6 m + L/2 away.
fn spawn_ramp(commands: &mut Commands, spec: &CreateSpec, camera: &Transform) {
    let f = camera.forward();
    let forward = Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z);
    commands.queue(crate::ramp::SpawnRamp {
        angle_deg: spec.ramp_angle,
        length: spec.ramp_length,
        position: camera.translation + forward * (6.0 + spec.ramp_length / 2.0),
        facing: -forward,
    });
}

/// The "+ Body" panel: parameters of a body and of an inclined plane.
fn create_panel(ui: &mut egui::Ui, spec: &mut CreateSpec, g: f32, mu: f32) -> CreateAction {
    let body = create_body(ui, spec, g);

    section(ui, tr("Наклонная плоскость", "Inclined plane"));
    ui.add(egui::Slider::new(&mut spec.ramp_angle, 5.0..=60.0).step_by(1.0).suffix("°").text("α"));
    ui.add(
        egui::Slider::new(&mut spec.ramp_length, 2.0..=30.0)
            .step_by(0.5)
            .text(format!("{}, {}", tr("основание", "base"), unit::m())),
    );
    let a = crate::ramp::slide_accel(spec.ramp_angle, mu, g);
    let tan = spec.ramp_angle.to_radians().tan();
    let tg = tr("tg", "tan");
    let verdict = if a > 0.0 {
        format!(
            "{tg} α = {tan:.2} > μ = {mu:.2}: {}\na = g(sin α − μ cos α) = {a:.2} {}",
            tr("тело скользит", "body slides"),
            unit::mps2()
        )
    } else {
        format!("{tg} α = {tan:.2} ≤ μ = {mu:.2}: {}", tr("тело стоит (трение покоя)", "body stays (static friction)"))
    };
    ui.label(egui::RichText::new(verdict).monospace().size(13.0).color(egui::Color32::from_gray(200)));
    ui.label(egui::RichText::new(tr(
        "Для шара — меньше: он катится. ПКМ ставит куб на склон, Backspace убирает всё.",
        "Less for a ball: it rolls. RMB places a cube on the slope, Backspace clears all.",
    )).small().weak());
    ui.add_space(4.0);
    let place = egui::Button::new(spaced_title(tr("Поставить плоскость", "Place plane")).size(12.0))
        .min_size(egui::vec2(300.0, 26.0));
    let ramp = ui.vertical_centered(|ui| ui.add(place)).inner.clicked();

    if body {
        CreateAction::Body
    } else if ramp {
        CreateAction::Ramp
    } else {
        CreateAction::None
    }
}

/// Returns true if "Create" was pressed.
fn create_body(ui: &mut egui::Ui, spec: &mut CreateSpec, g: f32) -> bool {
    section(ui, tr("Тело", "Body"));
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new(tr("Куб", "Cube")).selected(!spec.ball)).clicked() {
            spec.ball = false;
        }
        if ui.add(egui::Button::new(tr("Шар", "Ball")).selected(spec.ball)).clicked() {
            spec.ball = true;
        }
    });
    let size_name = format!("{}, {}", if spec.ball { "r" } else { "a" }, unit::m());
    ui.add(egui::Slider::new(&mut spec.size, 0.05..=10.0).logarithmic(true).text(size_name));
    ui.add(egui::Slider::new(&mut spec.mass, 0.01..=10_000.0).logarithmic(true).text(format!("m, {}", unit::kg())));

    section(ui, tr("Начальные условия", "Initial conditions"));
    ui.add(egui::Slider::new(&mut spec.height, 0.0..=100.0).step_by(0.1).text(format!("h, {}", unit::m())));
    crate::launch::launch_controls(ui, &mut spec.speed, &mut spec.angle, &mut spec.heading);
    ui.add(egui::Slider::new(&mut spec.distance, 2.0..=50.0).step_by(0.5).text(format!("{}, {}", tr("до камеры", "to camera"), unit::m())));

    // Prediction by the formulas, what the simulation is later compared with.
    section(ui, tr("По формулам", "By formulas"));
    let vy = spec.speed * spec.angle.to_radians().sin();
    let h = spec.height;
    let mut lines = vec![
        format!("{} = mv₀²/2 = {:.1} {}", tr("Eк₀", "KE₀"), 0.5 * spec.mass * spec.speed * spec.speed, unit::j()),
        format!("{} = mgh   = {:.1} {}", tr("Eп₀", "PE₀"), spec.mass * g * h, unit::j()),
    ];
    if let Some((t, l)) = flight(h, spec.speed, spec.angle, g) {
        lines.push(format!("{}   t = {t:.2} {}", tr("полёт", "flight"), unit::s()));
        lines.push(format!("{} L = {l:.2} {}", tr("дальность", "range"), unit::m()));
        if vy > 0.0 {
            lines.push(format!("{} = {:.2} {}", tr("макс. высота", "max height"), h + vy * vy / (2.0 * g), unit::m()));
        }
    }
    ui.label(egui::RichText::new(lines.join("\n")).monospace().size(13.0).color(egui::Color32::from_gray(200)));

    ui.add_space(8.0);
    let create = egui::Button::new(spaced_title(tr("Создать", "Create")).size(13.0).color(egui::Color32::WHITE))
        .fill(ACCENT.gamma_multiply(0.85))
        .min_size(egui::vec2(300.0, 30.0));
    ui.vertical_centered(|ui| ui.add(create)).inner.clicked()
}

/// "Ghost" of the future body, the v₀ vector and the formula trajectory,
/// while the Body panel is open.
pub fn preview(
    panel: Res<ToolPanel>,
    spec: Res<CreateSpec>,
    planet: Res<Planet>,
    camera: Single<&Transform, With<Spectator>>,
    mut gizmos: Gizmos,
) {
    if *panel != ToolPanel::Create {
        return;
    }
    let (center, v0) = spec.placement(&camera, planet.gravity);
    let ghost = Color::srgba(1.0, 1.0, 1.0, 0.85);
    if spec.ball {
        gizmos.sphere(Isometry3d::from_translation(center), spec.size, ghost);
    } else {
        gizmos.cube(Transform::from_translation(center).with_scale(Vec3::splat(spec.size)), ghost);
    }
    // Plumb line from the lowest point to the floor, showing the height h.
    let bottom = center - Vec3::Y * spec.half();
    if spec.height > 0.0 {
        gizmos.line(bottom, bottom.with_y(0.0), Color::srgba(1.0, 1.0, 1.0, 0.4));
    }
    if v0.length() > 0.01 {
        let accent = crate::viz::ACCENT;
        gizmos.arrow(center, center + v0 * crate::viz::VELOCITY_ARROW_SECS, accent).with_tip_length(0.25);
    }

    // Trajectory by the formulas: a prediction, not something that has already happened.
    crate::launch::draw_trajectory(
        &mut gizmos,
        center,
        v0,
        planet.gravity,
        spec.half(),
        Color::srgba(1.0, 1.0, 1.0, 0.6),
    );
}
