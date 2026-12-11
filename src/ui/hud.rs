//! HUD: time panel, toasts, help.
//!
//! Toasts ("×2", "Paused", "Forces: off") are not triggered by hand from every
//! place: the HUD itself notices that the state has changed and shows it.
//! So the physics modules know nothing about the interface.

use bevy::{
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use bevy_egui::{EguiContexts, egui};

use super::theme::{ACCENT, ANIM, key_chip, panel_frame, spaced_title};
use crate::camera::{Spectator, is_captured};
use crate::i18n::{tr, unit};
use crate::scene::Planet;
use crate::sim::time_control::{SPEEDS, SimClock};
use crate::viz::VizSettings;

/// Margin of the panels from the window edge, px.
const MARGIN: f32 = 16.0;

// ───────────────────────── time panel ─────────────────────────

/// Time speed caption: 0.25×, 1×, 4×.
fn speed_label(s: f64) -> String {
    match s {
        0.25 => "0.25×".into(),
        0.5 => "0.5×".into(),
        _ => format!("{s}×"),
    }
}

/// Bottom right panel: pause, time speed, simulation clock.
pub fn time_bar(
    mut contexts: EguiContexts,
    mut virt: ResMut<Time<Virtual>>,
    clock: Res<SimClock>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    egui::Area::new(egui::Id::new("time_bar"))
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-MARGIN, -MARGIN))
        .show(ctx, |ui| {
            panel_frame().inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let paused = virt.is_paused();
                    let icon = if paused { "▶" } else { "⏸" };
                    let play = ui
                        .add(egui::Button::new(egui::RichText::new(icon).size(16.0)).min_size(egui::vec2(30.0, 26.0)))
                        .on_hover_text(tr("Пауза / продолжить  [P]", "Pause / resume  [P]"));
                    if play.clicked() {
                        if paused { virt.unpause() } else { virt.pause() }
                    }

                    ui.add_space(2.0);
                    let current = virt.relative_speed_f64();
                    for (i, s) in SPEEDS.into_iter().enumerate() {
                        let active = (current - s).abs() < 1e-9;
                        let text = egui::RichText::new(speed_label(s));
                        // Active: bold white text on an accent background.
                        let text = if active { text.color(egui::Color32::WHITE).strong() } else { text };
                        let resp = ui
                            .add(egui::Button::new(text).selected(active).min_size(egui::vec2(34.0, 26.0)))
                            .on_hover_text(format!("[{}]", i + 1));
                        if resp.clicked() {
                            virt.set_relative_speed_f64(s);
                            virt.unpause();
                        }
                    }

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(2.0);
                    // Fixed width: digits do not shift the panel when their number changes.
                    ui.add_sized(
                        [104.0, 26.0],
                        egui::Label::new(egui::RichText::new(format!("t = {:.2} {}", clock.t, unit::s())).monospace()),
                    );
                    ui.label(egui::RichText::new("H").small().weak()).on_hover_text(tr("Справка", "Help"));
                });
            });
        });
    Ok(())
}

// ───────────────────────── toasts ─────────────────────────

/// Settings in this frame. A toast appears when they differ from the previous ones,
/// no matter what changed them: a key, a button or a slider.
#[derive(PartialEq, Clone)]
struct Snapshot {
    paused: bool,
    speed: f64,
    velocity: bool,
    forces: bool,
    graphs: bool,
    trail: bool,
    /// Integers (tenths of m/s, mm/s²): comparing floats is unreliable.
    fly_speed: i32,
    gravity_mm: i32,
}

/// Toast on the screen: its text and when it appeared.
#[derive(Default)]
pub struct ToastState {
    last: Option<Snapshot>,
    text: String,
    shown_at: f32,
}

/// How long a toast is visible, s.
const TOAST_LIFE: f32 = 1.3;

/// A short toast at the top of the screen: what has just been switched.
pub fn toasts(
    mut contexts: EguiContexts,
    time: Res<Time<Real>>,
    virt: Res<Time<Virtual>>,
    viz: Res<VizSettings>,
    planet: Res<Planet>,
    spectator: Single<&Spectator>,
    mut state: Local<ToastState>,
) -> Result {
    let now = time.elapsed_secs();
    let snap = Snapshot {
        paused: virt.is_paused(),
        speed: virt.relative_speed_f64(),
        velocity: viz.velocity,
        forces: viz.forces,
        graphs: viz.graphs,
        trail: viz.trail,
        fly_speed: (spectator.speed * 10.0).round() as i32,
        gravity_mm: (planet.gravity * 1000.0).round() as i32,
    };

    if let Some(last) = &state.last {
        let on_off = |b: bool| if b { tr("вкл", "on") } else { tr("выкл", "off") };
        let msg = if last.paused != snap.paused {
            Some(if snap.paused { tr("Пауза", "Paused").to_string() } else { format!("{}", speed_label(snap.speed)) })
        } else if last.speed != snap.speed {
            Some(format!("{} {}", tr("Скорость времени", "Time speed"), speed_label(snap.speed)))
        } else if last.velocity != snap.velocity {
            Some(format!("{}: {}", tr("Векторы скорости", "Velocity vectors"), on_off(snap.velocity)))
        } else if last.forces != snap.forces {
            Some(format!("{}: {}", tr("Силы", "Forces"), on_off(snap.forces)))
        } else if last.graphs != snap.graphs {
            Some(format!("{}: {}", tr("Графики", "Graphs"), on_off(snap.graphs)))
        } else if last.trail != snap.trail {
            Some(format!("{}: {}", tr("След", "Trail"), on_off(snap.trail)))
        } else if last.fly_speed != snap.fly_speed {
            Some(format!("{} {:.1} {}", tr("Скорость полёта", "Flight speed"), spectator.speed, unit::mps()))
        } else if last.gravity_mm != snap.gravity_mm {
            Some(format!("g = {:.2} {}", planet.gravity, unit::mps2()))
        } else {
            None
        };
        if let Some(msg) = msg {
            state.text = msg;
            state.shown_at = now;
        }
    }
    state.last = Some(snap);

    let age = now - state.shown_at;
    if state.text.is_empty() || age > TOAST_LIFE {
        return Ok(());
    }
    // Smooth: fades in over 0.12 s, fades out during the last 0.35 s.
    let alpha = (age / 0.12).min(1.0) * ((TOAST_LIFE - age) / 0.35).min(1.0);
    let rise = (1.0 - (age / 0.12).min(1.0)) * 8.0;

    let ctx = contexts.ctx_mut()?;
    egui::Area::new(egui::Id::new("toast"))
        .order(egui::Order::Tooltip) // above the help and the panels
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 64.0 + rise))
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_opacity(alpha);
            panel_frame().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                // No wrapping: the toast area remembers last frame's width and, when the text
                // changed, shrank to a column one or two letters wide.
                ui.add(egui::Label::new(egui::RichText::new(&state.text).size(16.0)).extend());
            });
        });
    ctx.request_repaint();
    Ok(())
}

// ───────────────────────── help ─────────────────────────

/// Whether the help is open (H).
#[derive(Resource, Default)]
pub struct HelpOpen(pub bool);

/// H - open or close the help.
pub fn toggle_help(keys: Res<ButtonInput<KeyCode>>, mut help: ResMut<HelpOpen>) {
    if keys.just_pressed(KeyCode::KeyH) {
        help.0 = !help.0;
    }
}

/// Key help on top of the scene.
pub fn help_overlay(
    mut contexts: EguiContexts,
    help: Res<HelpOpen>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    camera: Single<&Transform, With<Spectator>>,
    planet: Res<Planet>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let alpha = ctx.animate_bool_with_time(egui::Id::new("help_anim"), help.0, ANIM);
    if alpha <= 0.0 {
        return Ok(());
    }

    let sections: [(&str, &[(&str, &str)]); 5] = [
        (tr("Камера", "Camera"), &[
            (tr("клик", "click"), tr("захватить мышь", "capture mouse")),
            ("Esc", tr("отпустить мышь → снять выбор → меню", "release mouse → deselect → menu")),
            ("W A S D", tr("полёт", "fly")),
            ("Space / Ctrl", tr("вверх / вниз", "up / down")),
            ("Shift", tr("быстрее", "faster")),
            (tr("колесо", "wheel"), tr("скорость полёта", "flight speed")),
        ]),
        (tr("Тела", "Bodies"), &[
            (tr("ПКМ", "RMB"), tr("поставить куб", "place a cube")),
            (tr("держать R", "hold R"), tr("прицел; отпустить — бросить", "aim; release to launch")),
            ("Delete", tr("удалить выбранное", "delete selected")),
            ("Backspace", tr("убрать всё", "clear all")),
        ]),
        (tr("Выбор", "Selection"), &[
            (tr("клик по телу", "click a body"), tr("выбрать", "select")),
            (tr("ЛКМ / E", "LMB / E"), tr("тело под прицелом", "body under crosshair")),
            (tr("держать ЛКМ", "hold LMB"), tr("тащить тело (колесо — дальше)", "drag body (wheel — distance)")),
        ]),
        (tr("Время", "Time"), &[
            ("P", tr("пауза", "pause")),
            ("1 … 5", "0.25× 0.5× 1× 2× 4×"),
            (".", tr("один шаг на паузе", "single step while paused")),
        ]),
        (tr("Вид", "View"), &[
            ("V", tr("векторы скорости", "velocity vectors")),
            ("F", tr("силы выбранного тела", "forces on selected body")),
            ("G", tr("графики (тянуть ЛКМ — мотать время)", "graphs (drag with LMB to rewind)")),
            ("T", tr("след траектории", "trajectory trail")),
            ("C", tr("камера за телом", "camera follows body")),
            ("Tab", tr("задача из текста", "problem from text")),
            ("K", tr("калькулятор формул", "formula calculator")),
            ("M", tr("мир: g, трение, упругость", "world: g, friction, restitution")),
            ("N", tr("создать тело с параметрами", "create a body with parameters")),
            ("L", tr("обучение: уроки", "learn: lessons")),
                ("Y", tr("видео-уроки", "video lessons")),
            ("F3", tr("подробный экран", "debug screen")),
            ("F11 / Alt+Enter", tr("полный экран", "fullscreen")),
            ("F12", tr("скриншот", "screenshot")),
            ("H", tr("эта справка", "this help")),
        ]),
    ];

    egui::Area::new(egui::Id::new("help"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, (1.0 - alpha) * 12.0))
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_opacity(alpha);
            panel_frame().inner_margin(egui::Margin::same(20)).show(ui, |ui| {
                ui.label(spaced_title(tr("Управление", "Controls")).size(17.0).color(egui::Color32::WHITE));
                ui.add_space(6.0);
                // Two columns of sections, so the help fits any screen.
                let (left, right) = sections.split_at(3);
                ui.horizontal_top(|ui| {
                    for (col, part) in [left, right].into_iter().enumerate() {
                        egui::Grid::new(("help_grid", col)).num_columns(2).spacing([16.0, 5.0]).show(
                            ui,
                            |ui| {
                                for (title, rows) in part {
                                    ui.label(spaced_title(title).color(ACCENT));
                                    ui.end_row();
                                    for (keys, what) in rows.iter() {
                                        key_chip(ui, keys);
                                        ui.label(*what);
                                        ui.end_row();
                                    }
                                }
                            },
                        );
                        if col == 0 {
                            ui.add_space(28.0);
                        }
                    }
                });
                ui.add_space(8.0);
                let p = camera.translation;
                let planet_desc = match planet.preset {
                    Some(i) => format!("{}, {}", tr(crate::scene::PLANETS[i].ru, crate::scene::PLANETS[i].en), tr("бесконечная", "infinite")),
                    None => tr("своя, бесконечная", "custom, infinite").to_string(),
                };
                let mouse = if is_captured(&cursor) { tr("мышь захвачена", "mouse captured") } else { tr("мышь свободна", "mouse free") };
                ui.label(
                    egui::RichText::new(format!(
                        "{} ({:.1}, {:.1}, {:.1}) {} · {mouse}\n{}: {planet_desc}, g = {:.2} {}",
                        tr("Камера", "Camera"), p.x, p.y, p.z, unit::m(), tr("Планета", "Planet"), planet.gravity, unit::mps2()
                    ))
                    .small()
                    .weak(),
                );
            });
        });
    Ok(())
}
