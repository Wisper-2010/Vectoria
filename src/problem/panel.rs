//! The Problem panel: text input, solution by formulas and comparison with the simulation.

use bevy_egui::egui;

use super::{Problem, ProblemText};
use crate::i18n::{localize, tr, unit};
use crate::ui::theme::{ACCENT, spaced_title};

/// Sample problems: (RU name, RU text, EN name, EN text).
pub const EXAMPLES: [(&str, &str, &str, &str); 10] = [
    (
        "самокат",
        "Электросамокат массой 400 кг разгоняется до 54 км/ч за 10 с. Найдите равнодействующую силу.",
        "scooter",
        "An electric scooter of mass 400 kg accelerates to 54 km/h in 10 s. Find the net force.",
    ),
    (
        "бросок",
        "Мяч бросили с высоты 3 м со скоростью 8 м/с под углом 40° к горизонту. Найдите дальность полёта.",
        "throw",
        "A ball is thrown from a height of 3 m at 8 m/s at an angle of 40° above the horizontal. Find the range.",
    ),
    (
        "падение",
        "Камень падает с высоты 20 м. Сколько времени длится падение?",
        "fall",
        "A stone falls from a height of 20 m. How long does the fall take?",
    ),
    (
        "торможение",
        "Шайба скользит по льду со скоростью 10 м/с. Коэффициент трения 0,1. Какой путь она пройдёт до остановки?",
        "braking",
        "A puck slides on ice at 10 m/s. The coefficient of friction is 0.1. What distance does it travel before it stops?",
    ),
    (
        "сила",
        "На тело массой 5 кг действует сила 20 Н. Коэффициент трения 0,2. С каким ускорением движется тело?",
        "force",
        "A force of 20 N acts on a body of mass 5 kg. The coefficient of friction is 0.2. Find the acceleration.",
    ),
    (
        "Луна",
        "На Луне мяч бросили горизонтально с высоты 10 м со скоростью 5 м/с. Найдите время полёта.",
        "Moon",
        "On the Moon a ball is thrown horizontally from a height of 10 m at 5 m/s. Find the time of flight.",
    ),
    (
        "автомобиль",
        "Автомобиль массой 1,5 т трогается с места и за 8 с разгоняется до 72 км/ч. Найдите равнодействующую силу.",
        "car",
        "A car of mass 1.5 t starts from rest and accelerates to 72 km/h in 8 s. Find the net force.",
    ),
    (
        "склон",
        "Брусок массой 2 кг соскальзывает без начальной скорости с наклонной плоскости длиной 6 м и углом наклона 30°. Коэффициент трения 0,2. Найдите время спуска.",
        "slope",
        "A 2 kg block slides from rest down an inclined plane 6 m long at an angle of 30°. The coefficient of friction is 0.2. Find the time of descent.",
    ),
    (
        "неупругий удар",
        "Тележка массой 2 кг, движущаяся со скоростью 3 м/с, сталкивается с покоящейся тележкой массой 1 кг. После удара тележки движутся вместе. Найдите их скорость.",
        "inelastic",
        "A 2 kg cart moving at 3 m/s collides with a 1 kg cart at rest. After the collision the carts move together. Find their speed.",
    ),
    (
        "упругий удар",
        "Шайба массой 1 кг движется со скоростью 4 м/с и упруго сталкивается с шайбой массой 3 кг, движущейся навстречу со скоростью 2 м/с. Найдите скорости шайб после удара.",
        "elastic",
        "A 1 kg puck moving at 4 m/s collides elastically with a 3 kg puck moving towards it at 2 m/s. Find the speeds of the pucks after the impact.",
    ),
];

/// A sample in the current language: (name, text).
pub fn example(i: usize) -> Option<(&'static str, &'static str)> {
    EXAMPLES.get(i).map(|&(rn, rt, en, et)| (tr(rn, en), tr(rt, et)))
}

/// Colour of errors and of large deviations from the formulas (5 % and more).
const ERROR: egui::Color32 = egui::Color32::from_rgb(255, 130, 110);
/// Deviation below 1 %.
const GOOD: egui::Color32 = egui::Color32::from_rgb(61, 220, 132);
/// Deviation from 1 to 5 %.
const OK: egui::Color32 = egui::Color32::from_rgb(255, 212, 0);
/// Size of monospaced text, in which formula columns are aligned.
const MONO: f32 = 12.5;

/// Monospaced text of the solution.
fn mono(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).monospace().size(MONO)
}

/// Section heading.
fn heading(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(spaced_title(title).size(12.0).color(ACCENT));
    ui.add_space(1.0);
}

/// Returns the text to build the scene from (if the button was pressed).
pub fn problem_panel(
    ui: &mut egui::Ui,
    text: &mut ProblemText,
) -> Option<String> {
    let mut build = None;

    // Language changed: an untouched sample in the field is translated with the interface.
    if let Some(i) = EXAMPLES.iter().position(|e| text.text == e.1 || text.text == e.3) {
        if let Some((_, current)) = example(i) {
            if text.text != current {
                text.text = current.into();
            }
        }
    }

    heading(ui, tr("Задача", "Problem"));
    let edit = ui.add(
        egui::TextEdit::multiline(&mut text.text)
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .hint_text(tr("Текст задачи с числами и единицами…", "Problem text with numbers and units…")),
    );
    // The answer at once, without a scene: recomputed when the text changes.
    if text.quick.as_ref().is_none_or(|q| q.0 != text.text) {
        let answer = super::solve::solve(&super::parse::parse(&text.text)).ok().map(|sc| (sc.model, sc.answer));
        text.quick = Some((text.text.clone(), answer));
    }
    if let Some((_, Some((model, answer)))) = &text.quick {
        ui.label(mono(localize(answer)).size(15.0).color(ACCENT).strong())
            .on_hover_text(format!("{}: {}", tr("Прочитано как", "Read as"), localize(model)));
    }
    let ctrl_enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.ctrl);

    ui.add_space(4.0);
    // One row: the solve button + a drop-down list of samples (saves height).
    ui.horizontal(|ui| {
        let examples_w = 118.0;
        let w = ui.available_width() - examples_w - ui.spacing().item_spacing.x;
        let button = egui::Button::new(
            spaced_title(tr("Решить и показать", "Solve and show")).size(12.5).color(egui::Color32::WHITE),
        )
        .fill(ACCENT.gamma_multiply(0.85))
        .min_size(egui::vec2(w, 28.0));
        if ui.add(button).on_hover_text("Ctrl+Enter").clicked() || ctrl_enter {
            build = Some(text.text.clone());
        }
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 28.0;
            egui::ComboBox::from_id_salt("examples")
                .selected_text(tr("примеры", "examples"))
                .width(examples_w - 8.0)
                .show_ui(ui, |ui| {
                    for (name, example) in (0..EXAMPLES.len()).filter_map(example) {
                        if ui.selectable_label(text.text == example, name).clicked() {
                            text.text = example.into();
                            build = Some(text.text.clone());
                        }
                    }
                });
        });
    });
    if let Some(name) = text.thinking {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(14.0).color(ACCENT));
            ui.label(egui::RichText::new(format!("{name} {}", tr("читает условие…", "is reading the problem…"))).small());
        });
    } else if let Some(note) = &text.note {
        ui.label(egui::RichText::new(note).small().weak());
    }
    if let Some(err) = &text.error {
        ui.label(egui::RichText::new(localize(err)).small().color(ERROR));
    }

    build
}

/// Seconds per line while "writing" the solution.
const LINE_S: f64 = 0.16;

/// Solution "as in a notebook": Given | SI, Find, Solution, Answer, graph, check.
/// Lines appear one by one, so the solution is "written" before your eyes.
pub fn solution_panel(ui: &mut egui::Ui, active: Option<&Problem>, now: f64) {
    let Some(p) = active else { return };
    let sc = &p.scenario;

    // How many lines are already "written": time since this problem was built.
    let id = egui::Id::new(("solution", p.born_at.to_bits(), p.body));
    let t_real = ui.input(|i| i.time);
    let start = ui.ctx().data_mut(|d| *d.get_temp_mut_or_insert_with(id, || t_real));
    let budget = ((t_real - start) / LINE_S) as usize;
    let total = sc.given.len() + 1 + sc.steps.len() + 2;
    if budget < total {
        ui.ctx().request_repaint();
    }
    let mut shown = 0usize;
    let next = |shown: &mut usize| {
        *shown += 1;
        *shown <= budget
    };

    heading(ui, &format!("{} · {}", sc.object.name(), localize(sc.model)));

    // Given | SI: two columns with a rule, as in a notebook.
    let has_si = sc.given.iter().any(|g| g.1.is_some());
    egui::Grid::new("given").num_columns(if has_si { 3 } else { 1 }).spacing([10.0, 2.0]).show(ui, |ui| {
        ui.label(egui::RichText::new(tr("Дано:", "Given:")).small().weak());
        if has_si {
            ui.label("");
            ui.label(egui::RichText::new(tr("СИ:", "SI:")).small().weak());
        }
        ui.end_row();
        for (orig, si) in &sc.given {
            if !next(&mut shown) {
                break;
            }
            ui.add(egui::Label::new(mono(localize(orig))).wrap_mode(egui::TextWrapMode::Extend));
            if has_si {
                ui.label(mono("│").weak());
                ui.label(mono(si.as_deref().map(localize).unwrap_or_default()).color(egui::Color32::from_gray(200)));
            }
            ui.end_row();
        }
    });
    if next(&mut shown) {
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr("Найти:", "Find:")).small().weak());
            ui.label(mono(format!("{} — ?", localize(&sc.find))).color(egui::Color32::WHITE));
        });
    }

    heading(ui, tr("Решение", "Solution"));
    for step in &sc.steps {
        if !next(&mut shown) {
            break;
        }
        ui.label(mono(localize(step)).color(egui::Color32::from_gray(205)));
    }

    if next(&mut shown) {
        ui.add_space(6.0);
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, ACCENT))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("{}:  {}", tr("Ответ", "Answer"), localize(&sc.answer)))
                        .monospace()
                        .size(17.0)
                        .color(egui::Color32::WHITE)
                        .strong(),
                );
            });
    }

    if next(&mut shown) {
        heading(ui, tr("График", "Graph"));
        solution_graph(ui, sc, p.result.map(|r| r.elapsed).unwrap_or(((now - p.born_at) as f32).max(0.0)));
        heading(ui, tr("Проверка симуляцией", "Check by simulation"));
        check_block(ui, p, now);
    }
}

/// A small graph by the formulas: v(t), h(t) or the trajectory y(x);
/// the point shows where the body is now (by simulation time).
fn solution_graph(ui: &mut egui::Ui, sc: &super::solve::Scenario, t_now: f32) {
    use super::solve::SolutionGraph;
    let th = &sc.theory;
    let n = 60;
    let pts: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let t = th.duration * i as f32 / n as f32;
            let (p, v) = th.at(t);
            match sc.graph {
                SolutionGraph::Speed => (t, v.length()),
                SolutionGraph::Height => (t, p.y),
                SolutionGraph::Trajectory => (p.x - th.p0.x, p.y),
            }
        })
        .collect();
    let now = {
        let (p, v) = th.at(t_now);
        match sc.graph {
            SolutionGraph::Speed => (t_now.min(th.duration), v.length()),
            SolutionGraph::Height => (t_now.min(th.duration), p.y),
            SolutionGraph::Trajectory => (p.x - th.p0.x, p.y),
        }
    };
    let (xl, yl) = match sc.graph {
        SolutionGraph::Speed => (format!("t, {}", unit::s()), format!("v, {}", unit::mps())),
        SolutionGraph::Height => (format!("t, {}", unit::s()), format!("h, {}", unit::m())),
        SolutionGraph::Trajectory => (format!("x, {}", unit::m()), format!("y, {}", unit::m())),
    };
    let xmax = pts.iter().map(|p| p.0).fold(1e-3, f32::max);
    let ymax = pts.iter().map(|p| p.1).fold(1e-3, f32::max) * 1.1;

    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(320.0), 120.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let plot = rect.shrink2(egui::vec2(26.0, 14.0)).translate(egui::vec2(8.0, -4.0));
    let map = |(x, y): (f32, f32)| {
        egui::pos2(plot.left() + x / xmax * plot.width(), plot.bottom() - y / ymax * plot.height())
    };
    let axis = egui::Stroke::new(1.0, egui::Color32::from_gray(110));
    painter.line_segment([plot.left_bottom(), plot.right_bottom()], axis);
    painter.line_segment([plot.left_bottom(), plot.left_top()], axis);
    let font = egui::FontId::monospace(10.0);
    let weak = egui::Color32::from_gray(150);
    painter.text(plot.right_bottom() + egui::vec2(0.0, 3.0), egui::Align2::RIGHT_TOP, xl, font.clone(), weak);
    painter.text(plot.left_top() + egui::vec2(4.0, 0.0), egui::Align2::LEFT_TOP, yl, font.clone(), weak);
    painter.text(plot.left_bottom() + egui::vec2(-3.0, 0.0), egui::Align2::RIGHT_CENTER, "0", font.clone(), weak);
    painter.text(
        map((0.0, ymax / 1.1)) + egui::vec2(-3.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        super::solve::fmt(ymax / 1.1),
        font.clone(),
        weak,
    );
    painter.text(
        map((xmax, 0.0)) + egui::vec2(0.0, 3.0),
        egui::Align2::CENTER_TOP,
        super::solve::fmt(xmax),
        font,
        weak,
    );
    painter.add(egui::Shape::line(pts.iter().map(|&p| map(p)).collect(), egui::Stroke::new(1.8, egui::Color32::WHITE)));
    painter.circle_filled(map(now), 4.0, ACCENT);
}

/// The check: a progress bar until its moment comes, then a table
/// "formulas / simulation / difference".
fn check_block(ui: &mut egui::Ui, p: &Problem, now: f64) {
    let sc = &p.scenario;
    match p.result {
        None => {
            let el = ((now - p.born_at) as f32).max(0.0);
            let frac = (el / sc.check_t.max(1e-3)).clamp(0.0, 1.0);
            ui.add(
                egui::ProgressBar::new(frac)
                    .desired_height(6.0)
                    .fill(ACCENT.gamma_multiply(0.8))
                    .corner_radius(3.0),
            );
            ui.label(mono(format!(
                "t = {} {} {} {} …",
                super::solve::fmt(el),
                tr("из", "of"),
                super::solve::fmt(sc.check_t),
                unit::s()
            )).weak());
        }
        Some(r) => {
            let (th_pos, th_vel) = sc.theory.at(r.elapsed);
            let disp = |p: bevy::math::Vec3| {
                let d = p - sc.theory.p0;
                if sc.horizontal_check { d.with_y(0.0).length() } else { d.length() }
            };
            let s_name = if sc.horizontal_check { "L" } else { "s" };
            let rows = [
                ("t", r.elapsed, r.elapsed, unit::s()),
                ("|v|", th_vel.length(), r.vel.length(), unit::mps()),
                (s_name, disp(th_pos), disp(r.pos), unit::m()),
            ];
            egui::Grid::new("check").num_columns(4).spacing([14.0, 3.0]).show(ui, |ui| {
                for h in ["", tr("формулы", "formulas"), tr("симуляция", "simulation"), "Δ"] {
                    ui.label(egui::RichText::new(h).small().weak());
                }
                ui.end_row();
                for (name, th, sim, unit) in rows {
                    ui.label(mono(name).weak());
                    ui.label(mono(format!("{} {unit}", super::solve::fmt(th))));
                    ui.label(mono(format!("{} {unit}", super::solve::fmt(sim))));
                    if name == "t" {
                        ui.label("");
                    } else {
                        // Relative error; absolute for quantities near zero.
                        let err = (sim - th).abs();
                        let (txt, rel) = if th.abs() > 0.05 {
                            let rel = err / th.abs() * 100.0;
                            (format!("{rel:.2} %"), rel)
                        } else {
                            (format!("{} {unit}", super::solve::fmt(err)), err * 100.0)
                        };
                        let color = if rel < 1.0 { GOOD } else if rel < 5.0 { OK } else { ERROR };
                        ui.label(mono(txt).color(color));
                    }
                    ui.end_row();
                }
            });
        }
    }
}
