//! The Learn tab (L): short mechanics lessons.
//!
//! A lesson has a couple of paragraphs of theory, the main formula and a "Try it"
//! button, which builds a scene (a problem, an inclined plane, a fall) where the
//! formula can be seen live in arrows, labels and graphs.
//!
//! Lesson videos are recorded by the author. Put a file into the `lessons/` folder
//! next to the program, `lessons/<id>.mp4` (or .webm, .mkv, .mov), or a link into
//! `lessons/links.txt` as a line `<id> = https://…`. The lesson then gets a "Watch
//! video" button. The list of ids is in `lessons/README.md`.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy_egui::egui;

use super::theme::{ACCENT, spaced_title};
use super::tools::{CreateSpec, ToolPanel, spawn_and_select};
use crate::i18n::{localize, tr};
use crate::scene::Planet;
use crate::sim::body::{BodyShape, BodySpec, DespawnBody, LastSpawned, PhysicsBody, SpawnBody};

/// What the "Try it" button builds.
#[derive(Clone, Copy)]
pub enum Act {
    /// A cube in front of the camera, to try out the controls.
    Cube,
    /// A sample problem from the Problem panel.
    Problem(usize),
    /// A body falls from height `h` on the chosen planet.
    Drop { h: f32, ball: bool, mass: f32, planet: usize },
    /// An inclined plane with a cube and a ball on it.
    Ramp { angle: f32 },
    /// Open the Problem panel to write your own statement.
    OpenProblem,
    /// Open the Video lessons tab.
    Videos,
}

/// Built-in lesson: texts in two languages, a formula and the button's action.
pub struct Lesson {
    pub id: &'static str,
    ru: &'static str,
    en: &'static str,
    about_ru: &'static str,
    about_en: &'static str,
    body_ru: &'static [&'static str],
    body_en: &'static [&'static str],
    formula: &'static str,
    act: Act,
}

impl Lesson {
    /// All texts of the lesson in (Russian, English) pairs, for checking translations.
    #[cfg(test)]
    pub fn strings(&self) -> Vec<(&'static str, &'static str)> {
        let mut all = vec![(self.ru, self.en), (self.about_ru, self.about_en)];
        assert_eq!(self.body_ru.len(), self.body_en.len(), "{}", self.id);
        all.extend(self.body_ru.iter().copied().zip(self.body_en.iter().copied()));
        all
    }
}

/// All lessons in order. Translations into other languages are in src/lang.
pub const LESSONS: &[Lesson] = &[
    Lesson {
        id: "controls",
        ru: "Управление",
        en: "Controls",
        about_ru: "полёт, выбор тела, рука",
        about_en: "flying, selecting, the hand",
        body_ru: &[
            "Щёлкни по миру — мышь захватится, и можно летать: WASD, вверх Space, вниз Ctrl, колесо — скорость полёта.",
            "Наведи прицел на тело и нажми ЛКМ или E — тело выбрано: справа его величины, у тела стрелки сил, внизу графики.",
            "Зажми ЛКМ на теле и тащи — это «рука», настоящая сила с пределом. Колесо — дальше или ближе. ПКМ ставит куб, Delete удаляет выбранное, Backspace — всё.",
            "Держи R — прицел: видно, куда тело упадёт, колесо меняет скорость, отпустил — полетело. Точно задать скорость и направление — «Запустить» в карточке тела. K — калькулятор формул, F3 — все числа сразу.",
        ],
        body_en: &[
            "Click the world to capture the mouse and fly: WASD, Space up, Ctrl down, wheel changes flying speed.",
            "Aim at a body and press LMB or E to select it: its values on the right, force arrows on the body, graphs below.",
            "Hold LMB on a body and drag — that's the \"hand\", a real force with a limit. Wheel moves it nearer or farther. RMB places a cube, Delete removes the selection, Backspace removes everything.",
            "Hold R to aim: you see where the body will land, the wheel sets the speed, release to launch. For exact speed and direction use \"Launch\" in the body card. K opens the formula calculator, F3 shows every number.",
        ],
        formula: "",
        act: Act::Cube,
    },
    Lesson {
        id: "fall",
        ru: "Свободное падение",
        en: "Free fall",
        about_ru: "h = g·t²/2",
        about_en: "h = g·t²/2",
        body_ru: &[
            "Если на тело действует только сила тяжести, оно падает с постоянным ускорением g — у Земли 9.81 м/с², у любой массы одинаково.",
            "Скорость растёт линейно, а пройденный путь — как квадрат времени. На графике скорости — прямая, на графике высоты — парабола.",
        ],
        body_en: &[
            "When gravity is the only force, a body falls with constant acceleration g — 9.81 m/s² on Earth, the same for any mass.",
            "Speed grows linearly and distance as the square of time: a straight line on the speed graph, a parabola on the height graph.",
        ],
        formula: "h = g·t² / 2      v = g·t",
        act: Act::Problem(2),
    },
    Lesson {
        id: "newton2",
        ru: "Второй закон Ньютона",
        en: "Newton's second law",
        about_ru: "ΣF = m·a",
        about_en: "ΣF = m·a",
        body_ru: &[
            "Ускорение тела пропорционально равнодействующей всех сил и обратно пропорционально массе.",
            "Жёлтая стрелка ΣF — сумма всех сил. Она всегда смотрит туда, куда тело ускоряется. Нет ΣF — скорость не меняется.",
        ],
        body_en: &[
            "A body's acceleration is proportional to the net force and inversely proportional to its mass.",
            "The yellow ΣF arrow is the sum of all forces. It always points where the body accelerates. No ΣF — the velocity stays the same.",
        ],
        formula: "ΣF = m·a      a = Δv / Δt",
        act: Act::Problem(0),
    },
    Lesson {
        id: "friction",
        ru: "Сила трения",
        en: "Friction",
        about_ru: "Fтр = μ·N",
        about_en: "Ff = μ·N",
        body_ru: &[
            "Трение скольжения направлено против движения и равно μ·N, где N — сила реакции опоры (на горизонтали N = mg).",
            "Скользящее тело тормозит с ускорением μg и проходит путь v₀² / (2μg). Попробуй планету «Ледяная» — μ = 0.05.",
        ],
        body_en: &[
            "Sliding friction opposes motion and equals μ·N, where N is the normal force (N = mg on level ground).",
            "A sliding body decelerates at μg and travels v₀² / (2μg). Try the \"Ice\" planet — μ = 0.05.",
        ],
        formula: "Fтр = μ·N      s = v₀² / (2μg)",
        act: Act::Problem(3),
    },
    Lesson {
        id: "throw",
        ru: "Бросок под углом",
        en: "Projectile motion",
        about_ru: "движение по параболе",
        about_en: "motion along a parabola",
        body_ru: &[
            "Брошенное тело летит по параболе: по горизонтали скорость постоянна, по вертикали действует g.",
            "Оранжевая линия — след тела. В панели «+ Тело» можно задать высоту, скорость и угол — там же видна траектория по формулам до броска.",
        ],
        body_en: &[
            "A thrown body follows a parabola: constant horizontal speed, with g acting vertically.",
            "The orange line is the body's trail. In the \"+ Body\" panel you can set height, speed and angle and see the predicted path before throwing.",
        ],
        formula: "x = v₀·cosα·t      y = h + v₀·sinα·t − g·t²/2",
        act: Act::Problem(1),
    },
    Lesson {
        id: "ramp",
        ru: "Наклонная плоскость",
        en: "Inclined plane",
        about_ru: "a = g(sin α − μ cos α)",
        about_en: "a = g(sin α − μ cos α)",
        body_ru: &[
            "На склоне сила тяжести раскладывается на две части: вдоль склона (mg·sin α) и прижимающую (mg·cos α = N).",
            "Куб соскальзывает, только если tg α > μ. Шар катится — его ускорение 5/7·g·sin α и от трения не зависит. Сравни, кто быстрее.",
        ],
        body_en: &[
            "On a slope gravity splits into a part along it (mg·sin α) and a part pressing into it (mg·cos α = N).",
            "The cube slides only if tan α > μ. The ball rolls with acceleration 5/7·g·sin α regardless of friction. Compare which is faster.",
        ],
        formula: "a = g·(sin α − μ·cos α)",
        act: Act::Ramp { angle: 30.0 },
    },
    Lesson {
        id: "energy",
        ru: "Энергия",
        en: "Energy",
        about_ru: "Eк + Eп = const",
        about_en: "KE + PE = const",
        body_ru: &[
            "При падении потенциальная энергия mgh переходит в кинетическую mv²/2, а их сумма E сохраняется.",
            "На планете «Батут» удары почти упругие (e = 0.95): мяч отскакивает почти на ту же высоту. Смотри график энергии — E ступеньками теряется только в ударах.",
        ],
        body_en: &[
            "In a fall potential energy mgh turns into kinetic energy mv²/2, and their sum E is conserved.",
            "On the \"Trampoline\" planet impacts are nearly elastic (e = 0.95): the ball bounces almost as high. Watch the energy graph — E drops in steps only at impacts.",
        ],
        formula: "m·g·h = m·v² / 2      E = Eк + Eп",
        act: Act::Drop { h: 8.0, ball: true, mass: 1.0, planet: 5 },
    },
    Lesson {
        id: "graphs",
        ru: "Как читать графики",
        en: "Reading graphs",
        about_ru: "h(t), v(t), a(t), E(t)",
        about_en: "h(t), v(t), a(t), E(t)",
        body_ru: &[
            "Внизу четыре графика выбранного тела: высота, скорость, ускорение и энергия от времени. Оранжевая точка — «сейчас». G — скрыть или показать.",
            "Наклон графика скорости — это ускорение: прямая — a постоянно. Площадь под v(t) — пройденный путь. При ударе о пол a подскакивает острым пиком, а v меняет знак — у |v| это «ямка» до нуля.",
        ],
        body_en: &[
            "Below are four graphs of the selected body: height, speed, acceleration and energy over time. The orange dot is \"now\". G hides or shows them.",
            "The slope of the speed graph is the acceleration: a straight line means constant a. The area under v(t) is the distance. At an impact a jumps in a sharp spike and v reverses — a dip to zero on |v|.",
        ],
        formula: "a = Δv / Δt      s = площадь под v(t)",
        act: Act::Drop { h: 10.0, ball: true, mass: 1.0, planet: 0 },
    },
    Lesson {
        id: "rewind",
        ru: "Откат времени",
        en: "Rewinding time",
        about_ru: "посмотреть любой момент",
        about_en: "look at any moment",
        body_ru: &[
            "Зажми ЛКМ на любом графике и тяни: мир едет во времени вместе с мышью — видно, где было тело, какие были скорость и силы. У левого края график едет дальше в прошлое, до минуты назад.",
            "Отпусти — время откатится туда по-настоящему, и можно запустить заново или поменять что-то. Разбитое тело остаётся выбранным: его свойства до удара и графики можно смотреть, а кнопка в карточке вернёт его целым. P — пауза, «.» — один шаг на паузе, 1…5 — скорость времени от 0.25× до 4×.",
        ],
        body_en: &[
            "Hold LMB on any graph and drag: the world moves through time with the mouse, showing where the body was, its speed and forces. At the left edge the graph keeps going into the past, up to a minute back.",
            "Release to really rewind time there — then run again or change something. A broken body stays selected: you can see its properties and graphs before the impact, and a button in its card makes it whole again. P pauses, \".\" steps once while paused, 1…5 sets time speed from 0.25× to 4×.",
        ],
        formula: "",
        act: Act::Problem(1),
    },
    Lesson {
        id: "planets",
        ru: "Другие планеты",
        en: "Other planets",
        about_ru: "та же физика, другое g",
        about_en: "same physics, different g",
        body_ru: &[
            "Законы те же, меняется только g: на Луне 1.62 м/с², на Марсе 3.71, на Юпитере 24.79.",
            "Время падения растёт как 1/√g: на Луне тело падает в 2.5 раза дольше. Планету можно выбрать в панели «Мир».",
        ],
        body_en: &[
            "The laws are the same, only g changes: 1.62 m/s² on the Moon, 3.71 on Mars, 24.79 on Jupiter.",
            "Fall time grows as 1/√g: on the Moon a body falls 2.5× longer. Pick a planet in the \"World\" panel.",
        ],
        formula: "t = √(2h / g)",
        act: Act::Problem(5),
    },
    Lesson {
        id: "strength",
        ru: "Прочность",
        en: "Strength",
        about_ru: "σ = F / S",
        about_en: "σ = F / S",
        body_ru: &[
            "Тело ломается, когда напряжение σ — сила контакта, делённая на площадь сечения, — превышает предел прочности материала.",
            "При ударе о пол сила огромна, хоть и короткая. Полоска σ в панели тела показывает нагрузку. Импульс осколков равен импульсу тела.",
        ],
        body_en: &[
            "A body breaks when the stress σ — contact force divided by cross-section — exceeds the material's strength.",
            "An impact force is huge, though brief. The σ bar in the body panel shows the load. The fragments' momentum equals the body's.",
        ],
        formula: "σ = F / S      p = m·v",
        act: Act::Drop { h: 30.0, ball: false, mass: 10.0, planet: 0 },
    },
    Lesson {
        id: "ai",
        ru: "Задача своими словами",
        en: "Your own problem",
        about_ru: "решение и проверка",
        about_en: "solution and check",
        body_ru: &[
            "Напиши условие в панели «Задача» обычным текстом. Vectoria найдёт данные, переведёт в СИ, решит по формулам и покажет сцену.",
            "Ответ проверяется симуляцией: в конце решения — сравнение формул с тем, что получилось в мире. Для сложных формулировок можно подключить нейросеть в настройках (DeepSeek, Gemini, Grok, Ollama…).",
        ],
        body_en: &[
            "Type a problem in the \"Problem\" panel in plain words. Vectoria finds the data, converts to SI, solves it and builds the scene.",
            "The answer is checked by simulation: the solution ends with formulas compared to the world. For tricky wording, connect an AI model in settings (DeepSeek, Gemini, Grok, Ollama…).",
        ],
        formula: "",
        act: Act::OpenProblem,
    },
];

/// State of the tab.
#[derive(Resource, Default)]
pub struct LearnState {
    /// The open lesson (None - the list).
    pub open: Option<usize>,
    /// Lessons where "Try it" has already been pressed.
    tried: Vec<bool>,
}

/// Lesson video: a file in lessons/ or a link from lessons/links.txt.
fn video(id: &str) -> Option<String> {
    let dir = PathBuf::from("lessons");
    for ext in ["mp4", "webm", "mkv", "mov"] {
        let p = dir.join(format!("{id}.{ext}"));
        if p.is_file() {
            return std::fs::canonicalize(&p).ok().map(|p| p.display().to_string().trim_start_matches(r"\\?\").to_string());
        }
    }
    let links = std::fs::read_to_string(dir.join("links.txt")).ok()?;
    links.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        let v = v.trim();
        (k.trim() == id && (v.starts_with("https://") || v.starts_with("http://"))).then(|| v.to_string())
    })
}

/// Open the video in the system player / browser.
fn open_external(target: &str) {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("cmd").args(["/C", "start", "", target]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(target).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(target).spawn();
    if let Err(e) = r {
        warn!("не удалось открыть видео: {e}");
    }
}

/// Lessons panel. Returns the "Try it" action if it was pressed.
pub fn learn_panel(ui: &mut egui::Ui, st: &mut LearnState) -> Option<Act> {
    st.tried.resize(LESSONS.len(), false);
    let mut act = None;
    match st.open {
        None => {
            ui.label(spaced_title(tr("Обучение", "Learn")).size(12.0).color(ACCENT));
            ui.label(egui::RichText::new(tr(
                "Короткие уроки: теория, формула и сцена, где её видно.",
                "Short lessons: theory, a formula and a scene that shows it.",
            )).small().weak());
            ui.add_space(6.0);
            for (i, l) in LESSONS.iter().enumerate() {
                let done = st.tried[i];
                let r = ui.add(
                    egui::Button::new(
                        egui::RichText::new(format!("{:>2}  {}", i + 1, tr(l.ru, l.en)))
                            .size(14.0)
                            .color(if done { egui::Color32::from_gray(150) } else { egui::Color32::WHITE }),
                    )
                    .right_text(egui::RichText::new(if done { "✓" } else { "›" }).color(ACCENT))
                    .min_size(egui::vec2(ui.available_width(), 30.0))
                    .frame(true),
                );
                if r.on_hover_text(tr(l.about_ru, l.about_en)).clicked() {
                    st.open = Some(i);
                }
            }
        }
        Some(i) => {
            let l = &LESSONS[i];
            ui.horizontal(|ui| {
                if ui.button(tr("‹ все уроки", "‹ all lessons")).clicked() {
                    st.open = None;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(format!("{} / {}", i + 1, LESSONS.len()));
                });
            });
            ui.add_space(6.0);
            ui.label(spaced_title(tr(l.ru, l.en)).size(16.0).color(egui::Color32::WHITE));
            ui.add_space(4.0);
            for (ru, en) in l.body_ru.iter().zip(l.body_en) {
                ui.label(egui::RichText::new(tr(ru, en)).size(13.5));
                ui.add_space(4.0);
            }
            if !l.formula.is_empty() {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(24, 24, 30))
                    .stroke(egui::Stroke::new(1.0, ACCENT.gamma_multiply(0.6)))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new(localize(l.formula)).monospace().size(15.0).color(egui::Color32::WHITE));
                    });
                ui.add_space(6.0);
            }
            ui.horizontal(|ui| {
                let try_text = egui::RichText::new(spaced_title(tr("Попробовать", "Try it")).text()).color(egui::Color32::WHITE);
                if ui.add(egui::Button::new(try_text).fill(ACCENT).min_size(egui::vec2(140.0, 30.0))).clicked() {
                    st.tried[i] = true;
                    act = Some(l.act);
                }
                match video(l.id) {
                    Some(v) => {
                        if ui.add(egui::Button::new(tr("▶ Смотреть видео", "▶ Watch video")).min_size(egui::vec2(0.0, 30.0))).clicked() {
                            open_external(&v);
                        }
                    }
                    None => {
                        if ui.add(egui::Button::new(tr("▶ Видео-уроки", "▶ Video lessons")).min_size(egui::vec2(0.0, 30.0))).clicked() {
                            act = Some(Act::Videos);
                        }
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if i > 0 && ui.button(tr("‹ назад", "‹ back")).clicked() {
                    st.open = Some(i - 1);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if i + 1 < LESSONS.len() && ui.button(tr("дальше ›", "next ›")).clicked() {
                        st.open = Some(i + 1);
                    }
                });
            });
        }
    }
    act
}

/// Remove all bodies and planes (like Backspace).
fn clear_scene(commands: &mut Commands) {
    commands.queue(|world: &mut World| {
        let bodies: Vec<Entity> = world.query_filtered::<Entity, With<PhysicsBody>>().iter(world).collect();
        for e in bodies {
            DespawnBody(e).apply(world);
        }
        let ramps: Vec<Entity> = world.query_filtered::<Entity, With<crate::ramp::Ramp>>().iter(world).collect();
        for e in ramps {
            world.despawn(e);
        }
    });
}

/// Perform "Try it".
pub fn run_act(
    act: Act,
    commands: &mut Commands,
    camera: &Transform,
    planet: &mut Planet,
    panel: &mut ToolPanel,
    problem_text: &mut crate::problem::ProblemText,
) {
    // A scene is being built: hide the panel so that it is visible (and the graphs too).
    // The lesson stays open: press L to return to it.
    if matches!(act, Act::Cube | Act::Drop { .. } | Act::Ramp { .. }) {
        *panel = ToolPanel::None;
    }
    match act {
        Act::OpenProblem => *panel = ToolPanel::Problem,
        Act::Videos => *panel = ToolPanel::Videos,
        Act::Problem(i) => {
            if let Some((_, text)) = crate::problem::panel::example(i) {
                problem_text.text = text.to_string();
                *panel = ToolPanel::Problem;
                commands.queue(crate::problem::ai::SolveText(text.to_string()));
            }
        }
        Act::Cube => {
            clear_scene(commands);
            let spec = CreateSpec { distance: 6.0, ..default() };
            spawn_and_select(commands, &spec, camera, planet.gravity);
        }
        Act::Drop { h, ball, mass, planet: p } => {
            clear_scene(commands);
            planet.apply_preset(p);
            planet.fracture = true;
            let spec = CreateSpec {
                ball,
                size: if ball { 0.5 } else { 1.0 },
                mass,
                height: h,
                distance: 6.0 + h * 0.6,
                ..default()
            };
            spawn_and_select(commands, &spec, camera, planet.gravity);
        }
        Act::Ramp { angle } => {
            clear_scene(commands);
            let length = 8.0;
            let f = camera.forward();
            let forward = Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z);
            let position = Vec3::new(camera.translation.x, 0.0, camera.translation.z) + forward * (6.0 + length / 2.0);
            commands.queue(crate::ramp::SpawnRamp { angle_deg: angle, length, position, facing: -forward });
            // Position on the slope in the plane's frame: the high edge is at −Z.
            let rot = Quat::from_rotation_arc(Vec3::Z, -forward);
            let a = angle.to_radians();
            let hl = length / 2.0;
            let z = -hl * 0.5;
            let surface = Vec3::new(0.0, a.tan() * (hl - z), z);
            let normal = Vec3::new(0.0, a.cos(), a.sin());
            let tilt = rot * Quat::from_rotation_arc(Vec3::Y, normal);
            for (x, shape) in [(-0.7, BodyShape::Cube { size: 0.8 }), (0.7, BodyShape::Ball { radius: 0.4 })] {
                // Half of a 0.8 m cube / radius of a 0.4 m ball and a 2 cm gap.
                let local = surface + Vec3::X * x + normal * 0.42;
                let ball = matches!(shape, BodyShape::Ball { .. });
                commands.queue(SpawnBody(BodySpec {
                    shape,
                    mass: 5.0,
                    position: position + rot * local,
                    velocity: Vec3::ZERO,
                    shade: if ball { 0.92 } else { 0.7 },
                }));
                // The cube starts parallel to the slope, otherwise it would fall on an edge.
                commands.queue(move |world: &mut World| {
                    let Some(e) = world.resource::<LastSpawned>().0 else { return };
                    if !ball {
                        if let Some(mut t) = world.get_mut::<Transform>(e) {
                            t.rotation = tilt;
                        }
                        world.resource_mut::<crate::inspector::Selected>().0 = Some(e);
                    }
                });
            }
        }
    }
}
