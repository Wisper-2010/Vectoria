//! Properties panel of the selected body (egui).
//!
//! egui is an "immediate mode" UI: the panel is described anew every frame from the
//! current data. There is no separate UI state, so the displayed numbers cannot
//! drift away from the physics.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use crate::i18n::{tr, unit};
use bevy_rapier3d::prelude::ColliderMassProperties;

use super::forces::force_views;
use super::{Selected, Smoothed};
use crate::scene::Planet;
use crate::sim::body::{BodyShape, DespawnBody, PhysicsBody};
use crate::sim::fracture::{FragmentOf, Wreck, Wrecks};
use crate::ui::theme::{ANIM, panel_frame, spaced_title};

/// Card of the selected body: mass, velocity, acceleration, forces, momentum and energy;
/// from here the body is also launched, given another mass or deleted.
pub fn inspector_panel(
    mut contexts: EguiContexts,
    mut commands: Commands,
    mut selected: ResMut<Selected>,
    smoothed: Res<Smoothed>,
    planet: Res<Planet>,
    mut bodies: Query<(&mut PhysicsBody, &mut ColliderMassProperties)>,
    (wrecks, fragments, timeline, mut scrub): (
        Res<Wrecks>,
        Query<&FragmentOf>,
        Res<crate::sim::rewind::Timeline>,
        ResMut<crate::sim::rewind::Scrub>,
    ),
    mut focus: ResMut<crate::problem::Focus>,
    mut launch: ResMut<crate::launch::LaunchSpec>,
    camera: Single<&Transform, With<crate::camera::Spectator>>,
) -> Result {
    let Some(entity) = selected.0 else { return Ok(()) };
    // Numbers come from one place: a living body, the rewind or the last moment before the impact.
    let Some(body) = smoothed.body.filter(|_| smoothed.entity == selected.0) else { return Ok(()) };
    let mut live = bodies.get_mut(entity).ok();
    let wreck = wrecks.find(entity).filter(|_| body.broken);
    // Only a living body can be edited and launched, and only in the present.
    let editable = live.is_some() && !scrub.previewing();
    let show_launch = editable && launch.open;
    let ctx = contexts.ctx_mut()?;
    // Appearance: opacity 0 -> 1 and shift 24 px -> 0 over ANIM seconds.
    // The animation key is tied to the body: selecting another one replays it.
    let appear = ctx.animate_bool_with_time(egui::Id::new(("inspector", entity)), true, ANIM);
    // Numbers are slowly smoothed: they do not flicker and can be read.
    let forces = &smoothed.text;

    let m = body.mass;
    let v = smoothed.vel;
    let a = smoothed.text_accel;
    let p = smoothed.pos;
    let speed = v.length();
    // Height of the centre of mass above the surface (the surface is y = 0).
    let h = p.y;
    // KE = mv²/2, PE = mgh.
    let kinetic = 0.5 * m * speed * speed;
    let potential = m * planet.gravity * h;

    let shape = match body.shape {
        BodyShape::Cube { size } => format!("{} {size} {}", tr("куб", "cube"), unit::m()),
        BodyShape::Ball { radius } => format!("{} r = {radius} {}", tr("шар", "ball"), unit::m()),
    };

    egui::Area::new(egui::Id::new("inspector"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-16.0 + (1.0 - appear) * 24.0, 16.0))
        .show(ctx, |ui| {
            ui.set_opacity(appear);
            panel_frame().show(ui, |ui| {
            ui.set_min_width(270.0);
            ui.horizontal(|ui| {
                ui.label(spaced_title(&format!("{} #{}", tr("Тело", "Body"), body.number)).size(16.0).color(egui::Color32::WHITE));
                ui.label(egui::RichText::new(shape).weak());
            });
            // Which moment the numbers refer to, if it is not "now".
            let moment = match (scrub.preview, wreck) {
                (Some(t), _) => Some(format!("{} t = {t:.2} {}", tr("момент", "at"), unit::s())),
                (None, Some(_)) => Some(tr("перед разрушением", "just before it broke").to_string()),
                _ => None,
            };
            if let Some(text) = moment {
                ui.label(egui::RichText::new(text).size(13.0).color(crate::ui::theme::ACCENT));
            }
            ui.add_space(2.0);
            ui.separator();

            egui::Grid::new("props").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                ui.label("m");
                let mut mass = body.mass;
                if !editable {
                    ui.monospace(format!("{mass} {}", unit::kg()));
                } else {
                let changed = ui
                    .add(
                        egui::DragValue::new(&mut mass)
                            .range(0.01..=100_000.0)
                            .speed(0.1)
                            .suffix(format!(" {}", unit::kg())),
                    )
                    .changed();
                if let Some((b, props)) = live.as_mut().filter(|_| changed) {
                    b.mass = mass;
                    // Rapier will recompute the inertia for the new mass on the next step.
                    **props = ColliderMassProperties::Mass(mass);
                }
                }
                ui.end_row();

                if focus.row("h") {
                    row(ui, "h", format!("{h:.2} {}", unit::m()));
                }
                if focus.row("v") {
                    row(ui, "|v|", format!("{speed:.2} {}", unit::mps()));
                    row(ui, "v", vec3(v));
                }
                if focus.row("a") {
                    row(ui, "|a|", format!("{:.2} {}", a.length(), unit::mps2()));
                }
                if focus.row("p") {
                    row(ui, "p = mv", format!("{:.2} {}", m * speed, tr("кг·м/с", "kg·m/s")));
                }
                if focus.row("E") {
                    row(ui, tr("Eк = mv²/2", "KE = mv²/2"), format!("{kinetic:.1} {}", unit::j()));
                    row(ui, tr("Eп = mgh", "PE = mgh"), format!("{potential:.1} {}", unit::j()));
                    row(ui, "E", format!("{:.1} {}", kinetic + potential, unit::j()));
                }
            });

            // The expanded Launch section replaces the forces, so the card fits the screen.
            if !show_launch {
                ui.separator();
                egui::Grid::new("forces").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                    for force in force_views(forces, &focus) {
                        // Without contact N and Ff are undefined: the body is in flight.
                        let undefined = !forces.in_contact && (force.name == "N" || force.name == super::forces::friction_name());
                        ui.colored_label(force.egui_color(), force.name);
                        if undefined {
                            ui.weak(tr("— нет контакта", "— no contact"));
                        } else {
                            ui.monospace(format!("{:.1} {}", force.vec.length(), unit::n()));
                        }
                        ui.end_row();
                    }
                    // Ratio of friction to the normal force: when sliding it is ≈ the friction coefficient μ.
                    let n = forces.normal.length();
                    if forces.in_contact && n > 0.02 * body.mass * planet.gravity && focus.force("Fтр") && focus.force("N") {
                        row(ui, tr("Fтр / N", "Ff / N"), format!("{:.3}", forces.friction.length() / n));
                    }
                });
                ui.add_space(2.0);
                let law = if forces.applied.length_squared() > 1e-6 {
                    tr("ΣF = mg + N + Fтр + F = ma", "ΣF = mg + N + Ff + F = ma")
                } else {
                    tr("ΣF = mg + N + Fтр = ma", "ΣF = mg + N + Ff = ma")
                };
                ui.label(egui::RichText::new(law).small().weak());
            }

            // Problem mode: irrelevant things are hidden; everything can be shown.
            if focus.show.is_some() || focus.all {
                let mut all = focus.all;
                if ui
                    .checkbox(&mut all, egui::RichText::new(tr("показать все величины", "show all quantities")).small())
                    .on_hover_text(tr(
                        "В задаче показано только то, что к ней относится.",
                        "In a problem only the relevant quantities are shown.",
                    ))
                    .changed()
                {
                    focus.all = all;
                }
            }

            // Load: how close the body is to breaking (σ = F / S against the limit).
            if planet.fracture && wreck.is_none() && focus.show.is_none() && !show_launch {
                let sigma = crate::sim::fracture::load(forces) / crate::sim::fracture::section(body.shape);
                let k = (sigma / planet.strength).clamp(0.0, 1.0);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.weak("σ");
                    let color = egui::Color32::from_rgb(255, (200.0 - 150.0 * k) as u8, (60.0 - 40.0 * k) as u8);
                    ui.add(
                        egui::ProgressBar::new(k)
                            .desired_width(150.0)
                            .desired_height(8.0)
                            .fill(color),
                    );
                    ui.monospace(format!("{:.0} %", k * 100.0));
                })
                .response
                .on_hover_text(tr(
                    "Нагрузка на тело: сила контакта / сечение, от предела прочности (панель «Мир»). 100 % — тело ломается.",
                    "Load: contact force / cross-section, relative to the strength limit (World panel). 100 % — the body breaks.",
                ));
            }

            if let Some(w) = wreck {
                broken_info(ui, w);
                ui.add_space(6.0);
                // One second before breaking: enough time to look and change something.
                let back = (w.t - 1.0).max(w.born_at).max(timeline.start().unwrap_or(0.0));
                let can = timeline.start().is_some_and(|s| s < w.t);
                let button = egui::Button::new(tr("⏪ Вернуть тело целым", "⏪ Rewind to the whole body"))
                    .min_size(egui::vec2(270.0, 28.0));
                if ui
                    .add_enabled(can, button)
                    .on_hover_text(tr("Откат на 1 с до разрушения, на паузе.", "Goes back to 1 s before the break and pauses."))
                    .clicked()
                {
                    scrub.commit = Some(back);
                }
                return;
            }
            // A fragment: you can view the body it broke off from.
            if let Some(w) = fragments.get(entity).ok().and_then(|f| wrecks.find(f.0)) {
                ui.add_space(4.0);
                if ui
                    .button(format!("{} #{}", tr("Целое тело", "Original body"), w.number))
                    .on_hover_text(tr("Свойства и графики до разрушения.", "Properties and graphs before it broke."))
                    .clicked()
                {
                    selected.0 = Some(w.old);
                }
            }
            if !editable {
                return;
            }

            ui.add_space(4.0);
            let arrow = if launch.open { "▾" } else { "▸" };
            if ui
                .button(format!("{arrow} {}", tr("Запустить", "Launch")))
                .on_hover_text(tr(
                    "Задать телу скорость в любую сторону. Бросить новое — держать R.",
                    "Give the body a velocity in any direction. To throw a new one, hold R.",
                ))
                .clicked()
            {
                launch.open = !launch.open;
            }
            if launch.open {
                let l = &mut *launch;
                crate::launch::launch_controls(ui, &mut l.speed, &mut l.angle, &mut l.heading);
                let button = egui::Button::new(
                    spaced_title(tr("Запустить", "Launch")).size(12.0).color(egui::Color32::WHITE),
                )
                .fill(crate::ui::theme::ACCENT.gamma_multiply(0.85))
                .min_size(egui::vec2(270.0, 28.0));
                ui.add_space(4.0);
                if ui.vertical_centered(|ui| ui.add(button)).inner.clicked() {
                    let velocity = l.speed * crate::launch::direction(&camera, l.heading, l.angle);
                    commands.queue(crate::launch::LaunchBody { body: entity, velocity });
                }
            }
            ui.add_space(6.0);
            if ui.button(tr("Удалить тело", "Delete body")).clicked() {
                commands.queue(DespawnBody(entity));
            }
            });
        });
    Ok(())
}

/// What broke the body: impact force and stress against the limit.
fn broken_info(ui: &mut egui::Ui, w: &Wreck) {
    let red = egui::Color32::from_rgb(255, 105, 80);
    ui.separator();
    ui.label(
        egui::RichText::new(format!("{} t = {:.2} {}", tr("Разрушено при", "Broke at"), w.t, unit::s())).color(red),
    );
    let kilo = |x: f32, u: &str, ku: &str| {
        if x >= 1000.0 { format!("{:.2} {ku}", x / 1000.0) } else { format!("{x:.0} {u}") }
    };
    let pa = |x: f32| kilo(x, tr("Па", "Pa"), tr("кПа", "kPa"));
    egui::Grid::new("broken").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
        row(ui, tr("F нагрузки", "F load"), kilo(w.load, unit::n(), tr("кН", "kN")));
        row(ui, "σ = F / S", pa(w.stress));
        row(ui, tr("предел", "limit"), pa(w.strength));
    });
}

/// Table row: name and value.
fn row(ui: &mut egui::Ui, name: &str, value: String) {
    ui.weak(name);
    ui.monospace(value);
    ui.end_row();
}

/// Vector as text: (x, y, z).
fn vec3(v: Vec3) -> String {
    // Almost zero is shown as 0.00, not "−0.00" (solver noise).
    let c = |x: f32| if x.abs() < 0.005 { 0.0 } else { x };
    format!("({:.2}, {:.2}, {:.2})", c(v.x), c(v.y), c(v.z))
}
