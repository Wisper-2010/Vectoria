//! Main screen (also the pause menu) and settings.
//!
//! App states:
//!   Menu    - main screen: the camera slowly orbits the scene, physics is paused,
//!             controls and game panels are off;
//!   Sandbox - the sandbox itself.
//!
//! Esc with a free mouse and nothing selected, or the "☰" button on the panel,
//! returns to the menu. Camera position and pause are saved and restored.

pub mod settings;

use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};

use crate::camera::Spectator;
use crate::i18n::tr;
use crate::ui::theme::{ACCENT, spaced_title};
use crate::ui::tools::ToolPanel;
pub use settings::Settings;

/// Where the program is now: in the main menu or in the sandbox.
#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Menu,
    Sandbox,
}

/// Run condition for all game systems.
pub fn in_game(state: Res<State<AppState>>) -> bool {
    *state.get() == AppState::Sandbox
}

/// Which menu page is open.
#[derive(Resource, Default, PartialEq, Clone, Copy)]
pub enum Page {
    #[default]
    Main,
    Settings,
}

/// What to restore when leaving the menu.
#[derive(Resource, Default)]
struct MenuReturn {
    /// The game has already been started: the menu shows "Continue".
    started: bool,
    /// Where the camera was before the menu; it will return there.
    camera: Option<Transform>,
    /// It was already paused before the menu, so it must stay paused after it.
    was_paused: bool,
}

/// Camera orbit in the menu.
#[derive(Resource, Default)]
struct Orbit {
    /// The point we fly around; orbit radius and height, m; current angle, rad.
    pivot: Vec3,
    radius: f32,
    height: f32,
    angle: f32,
    /// The orbit is already computed from the camera's current place (done in the first frame).
    ready: bool,
    /// When the menu was opened, s, for the fade-in.
    opened_at: f32,
}

/// Registers the main menu and the settings.
pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        let mut settings = Settings::load();
        // For self-tests: PHYS_LANG=en / fr / ru / … sets the language without writing the file.
        if let Some(l) = std::env::var("PHYS_LANG").ok().and_then(|c| crate::i18n::Lang::from_code(&c)) {
            settings.lang = l;
        }
        crate::i18n::set_lang(settings.lang);
        app.init_state::<AppState>()
            .insert_resource(settings)
            .init_resource::<Page>()
            .init_resource::<MenuReturn>()
            .init_resource::<Orbit>()
            .add_systems(OnEnter(AppState::Menu), enter_menu)
            .add_systems(OnExit(AppState::Menu), exit_menu)
            .add_systems(Update, (orbit_camera, menu_keys).run_if(in_state(AppState::Menu)))
            .add_systems(PreUpdate, esc_to_menu.after(bevy::input::InputSystems).run_if(in_game))
            .add_systems(Update, (toggle_fullscreen, settings::apply_settings).chain())
            .add_systems(
                EguiPrimaryContextPass,
                (
                    settings::apply_ui_scale.after(crate::ui::theme::setup_style),
                    main_menu
                        .after(crate::ui::theme::setup_style)
                        .run_if(crate::ui::theme::ui_ready)
                        .run_if(in_state(AppState::Menu)),
                ),
            );
    }
}

/// F11 or Alt+Enter - full screen (same as the checkbox in the settings; remembered).
fn toggle_fullscreen(keys: Res<ButtonInput<KeyCode>>, mut settings: ResMut<Settings>) {
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let enter = keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]);
    if keys.just_pressed(KeyCode::F11) || (alt && enter) {
        settings.fullscreen = !settings.fullscreen;
    }
}

/// Menu opened: pause time, free the cursor, start the orbit anew.
fn enter_menu(
    mut ret: ResMut<MenuReturn>,
    mut orbit: ResMut<Orbit>,
    mut page: ResMut<Page>,
    mut virt: ResMut<Time<Virtual>>,
    time: Res<Time<Real>>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    ret.was_paused = virt.is_paused();
    virt.pause();
    ret.camera = None; // saved in the first orbit frame (the camera may not exist yet)
    *orbit = Orbit { opened_at: time.elapsed_secs(), ..default() };
    *page = Page::Main;
    for mut c in &mut cursor {
        c.grab_mode = CursorGrabMode::None;
        c.visible = true;
    }
}

/// Menu closed: restore the camera and the pause as they were.
fn exit_menu(
    mut ret: ResMut<MenuReturn>,
    mut virt: ResMut<Time<Virtual>>,
    camera: Single<(&mut Transform, &mut Spectator)>,
) {
    let (mut transform, mut spectator) = camera.into_inner();
    // First start - the starting view of the scene; otherwise - where we were.
    let back = ret.camera.take().unwrap_or_else(|| {
        Transform::from_xyz(0.0, 4.0, 12.0).looking_at(Vec3::new(0.0, 0.5, 0.0), Vec3::Y)
    });
    let eye = back.translation;
    spectator.place(&mut transform, eye, eye + *back.forward());
    if ret.started && ret.was_paused {
        virt.pause();
    } else {
        virt.unpause();
    }
    ret.started = true;
}

/// The camera slowly orbits the point it was looking at.
fn orbit_camera(
    time: Res<Time<Real>>,
    mut orbit: ResMut<Orbit>,
    mut ret: ResMut<MenuReturn>,
    mut camera: Single<&mut Transform, With<Spectator>>,
) {
    if !orbit.ready {
        if ret.camera.is_none() {
            ret.camera = Some(**camera);
        }
        let f = camera.forward();
        let flat = Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z);
        let pivot = Vec3::new(camera.translation.x, 0.5, camera.translation.z) + flat * 12.0;
        let offset = camera.translation - pivot;
        orbit.pivot = pivot;
        orbit.radius = Vec2::new(offset.x, offset.z).length().max(6.0);
        orbit.height = offset.y.max(2.0);
        orbit.angle = offset.x.atan2(offset.z);
        orbit.ready = true;
    }
    orbit.angle += 0.05 * time.delta_secs();
    let eye = orbit.pivot
        + Vec3::new(orbit.angle.sin() * orbit.radius, orbit.height, orbit.angle.cos() * orbit.radius);
    **camera = Transform::from_translation(eye).looking_at(orbit.pivot, Vec3::Y);
}

/// Esc in the menu: from settings to the main page, from there back to the game.
fn menu_keys(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    orbit: Res<Orbit>,
    mut page: ResMut<Page>,
    ret: Res<MenuReturn>,
    mut next: ResMut<NextState<AppState>>,
) {
    // The same Esc that opened the menu must not close it at once.
    let just_opened = time.elapsed_secs() - orbit.opened_at < 0.15;
    if keys.just_pressed(KeyCode::Escape) && !just_opened {
        if *page == Page::Settings {
            *page = Page::Main;
        } else if ret.started {
            next.set(AppState::Sandbox);
        }
    }
}

/// Esc in the game opens the menu, but only when Esc has nothing else to do:
/// the mouse is not captured (otherwise Esc releases it) and nothing is selected
/// (otherwise Esc deselects). Checked BEFORE the game systems (PreUpdate).
fn esc_to_menu(
    keys: Res<ButtonInput<KeyCode>>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    selected: Res<crate::inspector::Selected>,
    egui_input: Option<Res<bevy_egui::input::EguiWantsInput>>,
    mut next: ResMut<NextState<AppState>>,
) {
    let typing = egui_input.is_some_and(|e| e.wants_any_keyboard_input());
    if keys.just_pressed(KeyCode::Escape)
        && !crate::camera::is_captured(&cursor)
        && selected.0.is_none()
        && !typing
    {
        next.set(AppState::Menu);
    }
}

/// Menu item: large letter-spaced serif text. On hover it shifts right and turns
/// orange, and a dot lights up on the left.
fn menu_item(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let size = egui::vec2(360.0, 42.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.15);
    let painter = ui.painter();
    let x = rect.left() + 22.0 + hover * 10.0;
    let color = lerp_color(egui::Color32::from_gray(200), ACCENT, hover);
    let galley = painter.layout_job({
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &crate::i18n::upper(text),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::new(21.0, egui::FontFamily::Name("serif".into())),
                color,
                extra_letter_spacing: 5.0,
                ..default()
            },
        );
        job
    });
    let pos = egui::pos2(x, rect.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
    if hover > 0.0 {
        let dot = egui::pos2(rect.left() + 8.0, rect.center().y);
        painter.circle_filled(dot, 9.0 * hover, ACCENT.gamma_multiply(0.10 * hover));
        painter.circle_filled(dot, 5.5 * hover, ACCENT.gamma_multiply(0.25 * hover));
        painter.circle_filled(dot, 3.0 * hover, ACCENT);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Colour between a and b (t from 0 to 1), for smooth highlighting.
fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Draws the menu: title, items, language flags; the live scene is visible on the right.
#[allow(clippy::too_many_arguments)]
fn main_menu(
    mut contexts: EguiContexts,
    time: Res<Time<Real>>,
    orbit: Res<Orbit>,
    mut page: ResMut<Page>,
    ret: Res<MenuReturn>,
    mut settings: ResMut<Settings>,
    mut panel: ResMut<ToolPanel>,
    mut next: ResMut<NextState<AppState>>,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let screen = ctx.content_rect();
    // Smooth fade-in of the screen.
    let t = ((time.elapsed_secs() - orbit.opened_at) / 0.4).clamp(0.0, 1.0);
    let fade = t * t * (3.0 - 2.0 * t);

    // Darkening on the left keeps text readable over a light floor; the scene is visible on the right.
    let painter = ctx.layer_painter(egui::LayerId::background());
    // A solid dark strip under the text, then a smooth fade to transparent.
    let mut mesh = egui::Mesh::default();
    // Many nodes along a smoothstep, so there is no visible gradient "banding".
    const N: usize = 24;
    for k in 0..=N {
        let x = k as f32 / N as f32 * 0.78;
        let s = ((x - 0.30) / 0.48).clamp(0.0, 1.0);
        let a = 248.0 * (1.0 - s * s * (3.0 - 2.0 * s));
        let c = egui::Color32::from_black_alpha((a * fade) as u8);
        let x = screen.left() + screen.width() * x;
        mesh.colored_vertex(egui::pos2(x, screen.top()), c);
        mesh.colored_vertex(egui::pos2(x, screen.bottom()), c);
        if k > 0 {
            let i = (k as u32) * 2;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i, i + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));

    egui::Area::new(egui::Id::new("main_menu"))
        .anchor(egui::Align2::LEFT_CENTER, egui::vec2(90.0 - (1.0 - fade) * 30.0, 0.0))
        .show(ctx, |ui| {
            ui.set_opacity(fade);
            ui.set_width(440.0);

            ui.label(
                spaced_title("Vectoria")
                    .size(54.0)
                    .extra_letter_spacing(16.0)
                    .color(egui::Color32::WHITE),
            );
            let line_y = ui.cursor().top() + 8.0;
            let x0 = ui.cursor().left() + 2.0;
            ui.painter().line_segment(
                [egui::pos2(x0, line_y), egui::pos2(x0 + 70.0, line_y)],
                egui::Stroke::new(2.0, ACCENT),
            );
            ui.add_space(20.0);
            ui.label(
                egui::RichText::new(tr(
                    "Песочница классической механики",
                    "A classical mechanics sandbox",
                ))
                .size(15.0)
                .color(egui::Color32::from_gray(150)),
            );
            ui.add_space(36.0);

            match *page {
                Page::Main => {
                    if ret.started && menu_item(ui, tr("Продолжить", "Continue")).clicked() {
                        next.set(AppState::Sandbox);
                    }
                    if menu_item(ui, tr("Решить задачу", "Solve a problem")).clicked() {
                        *panel = ToolPanel::Problem;
                        next.set(AppState::Sandbox);
                    }
                    if menu_item(ui, tr("Калькулятор", "Calculator")).clicked() {
                        *panel = ToolPanel::Calc;
                        next.set(AppState::Sandbox);
                    }
                    if menu_item(ui, tr("Песочница", "Sandbox")).clicked() {
                        *panel = ToolPanel::None;
                        next.set(AppState::Sandbox);
                    }
                    if menu_item(ui, tr("Видео-уроки", "Video lessons")).clicked() {
                        *panel = ToolPanel::Videos;
                        next.set(AppState::Sandbox);
                    }
                    if menu_item(ui, tr("Настройки", "Settings")).clicked() {
                        *page = Page::Settings;
                    }
                    if menu_item(ui, tr("Выход", "Quit")).clicked() {
                        exit.write(AppExit::Success);
                    }
                    ui.add_space(22.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        let mut lang = settings.lang;
                        if crate::ui::flags::flag_row(ui, &mut lang) {
                            settings.lang = lang;
                        }
                    });
                }
                Page::Settings => {
                    ui.label(
                        spaced_title(tr("Настройки", "Settings"))
                            .size(18.0)
                            .color(egui::Color32::WHITE),
                    );
                    // There are many settings now: scrolling keeps "Back" on the screen.
                    let max_h = (ui.ctx().content_rect().height() - ui.cursor().top() - 90.0).max(200.0);
                    egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                        ui.set_max_width(400.0);
                        settings::settings_ui(ui, &mut settings);
                    });
                    ui.add_space(18.0);
                    if menu_item(ui, tr("Назад", "Back")).clicked() {
                        *page = Page::Main;
                    }
                }
            }
        });

    // Footer: hint and version (not needed on the long settings page).
    if *page == Page::Settings {
        return Ok(());
    }
    egui::Area::new(egui::Id::new("menu_footer"))
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(90.0, -28.0))
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_opacity(fade * 0.8);
            ui.label(
                egui::RichText::new(format!(
                    "v{}  ·  Bevy · Rapier  ·  {}",
                    env!("CARGO_PKG_VERSION"),
                    tr("Esc — назад", "Esc — back")
                ))
                .small()
                .color(egui::Color32::from_gray(110)),
            );
        });
    Ok(())
}
