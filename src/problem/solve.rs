//! Solving the problem by formulas and the scene for the check.
//!
//! From `Quantities` we determine the model (problem type), solve it analytically
//! while writing down the steps, and build a `Scenario`: which body, where, at what
//! velocity, which forces, plus the "theory" (motion with constant acceleration)
//! the simulation is compared with.
//!
//! Models (all are motion with constant acceleration over a time interval):
//!   • acceleration under a force:  a = (v − v₀)/t,  F = ma (+ μmg)
//!   • force -> acceleration:       a = (F − μmg)/m
//!   • free fall:                   t = √(2h/g),  v = gt
//!   • throw (horizontal/angled):   t, L = vx·t, H, v at landing
//!   • braking by friction:         a = μg,  t = v₀/a,  s = v₀²/2a
//!   • inclined plane:              a = g(sin α − μ cos α),  s = at²/2
//!   • collision of two bodies:     m₁u₁ + m₂u₂ = m₁v₁ + m₂v₂ (+ energy if elastic)

use bevy::prelude::*;

use super::parse::{ObjectKind, Quantities, Want};
use crate::sim::body::BodyShape;

/// A number without trailing zeros: 15, 1.5, 0.125, 98.1.
pub fn fmt(x: f32) -> String {
    let a = x.abs();
    let s = if a >= 1000.0 {
        format!("{x:.0}")
    } else if a >= 100.0 {
        format!("{x:.1}")
    } else if a >= 10.0 {
        format!("{x:.2}")
    } else {
        format!("{x:.3}")
    };
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Motion with constant acceleration `a` on the interval [0, duration].
#[derive(Clone, Copy, Debug)]
pub struct Theory {
    /// Initial position, m; initial velocity, m/s; acceleration, m/s²; duration, s.
    pub p0: Vec3,
    pub v0: Vec3,
    pub a: Vec3,
    pub duration: f32,
    /// Velocity jump (impact): from moment t on, uniform motion at velocity v.
    pub after: Option<(f32, Vec3)>,
}

impl Theory {
    /// Where the body is and its velocity at moment t:
    /// p = p₀ + v₀t + at²/2,  v = v₀ + at.
    pub fn at(&self, t: f32) -> (Vec3, Vec3) {
        let t = t.clamp(0.0, self.duration);
        if let Some((tc, v)) = self.after.filter(|(tc, _)| t > *tc) {
            let (pc, _) = Theory { after: None, ..*self }.at(tc);
            return (pc + v * (t - tc), v);
        }
        (self.p0 + self.v0 * t + 0.5 * self.a * t * t, self.v0 + self.a * t)
    }
}

/// A solved problem: the solution text and everything needed to build its scene.
#[derive(Clone, Debug)]
pub struct Scenario {
    /// Which kind of motion was recognised ("Free fall", "Braking by friction"…).
    pub model: &'static str,
    /// (as in the statement, in SI if a conversion was needed).
    pub given: Vec<(String, Option<String>)>,
    pub object: ObjectKind,
    pub show: Show,
    pub graph: SolutionGraph,
    /// What we look for, solution steps, answer.
    pub find: String,
    pub steps: Vec<String>,
    pub answer: String,

    pub shape: BodyShape,
    pub mass: f32,
    /// Centre of the body at the start.
    pub start: Vec3,
    /// Rotation of the body at the start (on a slope - parallel to it).
    pub rotation: Quat,
    /// Inclined plane: (angle, °; base length, m). Placed at the origin, the high edge
    /// at −X (the body slides from left to right).
    pub ramp: Option<(f32, f32)>,
    /// Second body (collision): shape, mass, centre, velocity.
    pub second: Option<(BodyShape, f32, Vec3, Vec3)>,
    /// e for the world (None - leave as is).
    pub restitution: Option<f32>,
    pub v0: Vec3,
    /// Thrust and how many seconds it acts.
    pub applied: Option<(Vec3, f32)>,
    pub gravity: f32,
    /// μ for the world (None - leave as is).
    pub friction: Option<f32>,

    /// Motion by the formulas; the simulation is compared with it.
    pub theory: Theory,
    /// When to compare the simulation with the theory (s from the start).
    pub check_t: f32,
    /// Compare the horizontal displacement (a throw), otherwise the full one.
    pub horizontal_check: bool,
    /// A long path - the camera follows the body; otherwise a wide shot.
    pub follow: bool,
    pub frame_center: Vec3,
    /// Width and height of the area that must be fully visible, m.
    pub frame_size: Vec2,
}

/// Radius of a thrown or falling body, m.
const BALL_R: f32 = 0.15;

/// Solve the problem: choose a motion model by the set of known quantities and
/// apply its formulas. Err - a clear explanation of what was missing.
pub fn solve(q: &Quantities) -> Result<Scenario, String> {
    let g = q.gravity.as_ref().map_or(9.81, |g| g.1);
    // Given: as in the statement; if the units are not SI, an "SI" column next to it.
    let mut given: Vec<(String, Option<String>)> = Vec::new();
    // Collision: speeds before the impact are u₁ and u₂ (v₀ and v in the parser).
    let coll = q.collision && q.mass.is_some() && q.mass2.is_some();
    let mut push = |key: &'static str, value: Option<f32>, unit: &str| {
        let Some(v) = value else { return };
        let sym = match key {
            "v₀" if coll => "u₁",
            "v" if coll => "u₂",
            k => k,
        };
        let v = if coll && key == "v" && q.towards { -v } else { v };
        let pad = if sym.chars().count() == 1 { " " } else { "" };
        let sep = if unit.is_empty() || unit == "°" { "" } else { " " };
        match q.conversions.iter().find(|c| c.0 == key) {
            Some((_, orig, si)) => given.push((format!("{sym}{pad} = {orig}"), Some(format!("{sym}{pad} = {si}")))),
            None => given.push((format!("{sym}{pad} = {}{sep}{unit}", fmt(v)), None)),
        }
    };
    push("m", q.mass, "кг");
    push("m₂", q.mass2, "кг");
    push("v₀", q.v0, "м/с");
    push("v", q.v1, "м/с");
    push("t", q.time, "с");
    push("h", q.height, "м");
    push("s", q.distance, "м");
    push("α", q.angle, "°");
    push("F", q.force, "Н");
    push("a", q.accel, "м/с²");
    push("μ", q.mu, "");
    match &q.gravity {
        Some((place, g)) => given.push((format!("g  = {} м/с² ({place})", fmt(*g)), None)),
        None => given.push(("g  = 9.81 м/с²".into(), None)),
    }

    // Order matters: special cases first (collision, slope), then the general ones.
    let mut sc = if q.collision && q.mass.is_some() && q.mass2.is_some() {
        collision(q)?
    } else if q.incline && q.angle.is_some() {
        incline(q, g)?
    } else if q.angle.is_some() || (q.height.is_some() && q.v0.is_some_and(|v| v > 0.0)) {
        projectile(q, g)?
    } else if q.height.is_some() {
        free_fall(q, g)?
    } else if q.mu.is_some() && q.force.is_none() && q.v0.is_some_and(|v| v > 0.0) && q.time.is_none() {
        friction_slide(q, g)?
    } else if q.mass.is_some() && (q.force.is_some() || q.accel.is_some()) {
        force_to_motion(q, g)?
    } else if q.mass.is_some() && q.v1.is_some() && q.time.is_some() {
        kinematics_to_force(q, g)?
    } else {
        return Err(missing_hint(q));
    };
    sc.given = given;
    sc.gravity = g;
    // Object: ball/stone for flight, vehicle/puck/block for motion on the floor.
    // If the word does not fit the model (a stone that "accelerates"), a neutral shape.
    let flying = matches!(sc.shape, BodyShape::Ball { .. });
    sc.object = match (q.object, flying) {
        (ObjectKind::Ball | ObjectKind::Stone, true) => q.object,
        (_, true) => ObjectKind::Ball,
        (ObjectKind::Ball | ObjectKind::Stone, false) => ObjectKind::Block,
        (o, false) => o,
    };
    // A puck is smaller than the cube collider, so on impact the models would "not
    // touch": use a block instead.
    if sc.second.is_some() && sc.object == ObjectKind::Puck {
        sc.object = ObjectKind::Block;
    }
    Ok(sc)
}

/// What to show in problem mode: only what is relevant to it.
#[derive(Clone, Debug)]
pub struct Show {
    /// Force arrows: "mg", "N", "Fтр", "F", "ΣF".
    pub forces: &'static [&'static str],
    /// Graphs: "g_h", "g_v", "g_a", "g_e".
    pub plots: &'static [&'static str],
    /// Rows of the body card: "h", "v", "a", "p", "E".
    pub rows: &'static [&'static str],
}

/// Graph in the solution (by the formulas).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SolutionGraph {
    /// v(t) - acceleration, braking.
    Speed,
    /// Trajectory y(x) - a throw.
    Trajectory,
    /// h(t) - a fall.
    Height,
}

/// Hint when no model fits: what was found in the text and what the program can do.
fn missing_hint(q: &Quantities) -> String {
    use crate::i18n::tr;
    let mut found = Vec::new();
    if q.mass.is_some() {
        found.push(tr("массу", "mass"));
    }
    if q.v0.is_some() || q.v1.is_some() {
        found.push(tr("скорость", "speed"));
    }
    if q.time.is_some() {
        found.push(tr("время", "time"));
    }
    if q.height.is_some() {
        found.push(tr("высоту", "height"));
    }
    if q.force.is_some() {
        found.push(tr("силу", "force"));
    }
    let seen = if found.is_empty() {
        tr("ни одной величины с единицами", "no quantities with units").into()
    } else {
        found.join(", ")
    };
    format!(
        "{} {seen}{}",
        tr("Нашёл", "Found"),
        tr(
            ", но не понял, какое это движение. Сейчас умею: разгон под действием силы, \
             сила → ускорение, свободное падение, бросок, торможение трением, \
             наклонная плоскость, столкновение двух тел. \
             Пиши числа с единицами: 400 кг, 54 км/ч, 10 с, 30°, μ = 0,2.",
            ", but couldn't tell what kind of motion this is. Supported: acceleration under a force, \
             force → acceleration, free fall, throws, braking by friction, inclined plane, collisions. \
             Write numbers with units: 400 kg, 54 km/h, 10 s, 30°, μ = 0.2.",
        )
    )
}

/// Scene template with usual values; the models below change what they need.
fn base(model: &'static str, shape: BodyShape, mass: f32, theory: Theory) -> Scenario {
    Scenario {
        model,
        given: vec![],
        object: ObjectKind::Block,
        show: Show { forces: &["mg", "N", "Fтр", "F", "ΣF"], plots: &["g_v"], rows: &["v", "a"] },
        graph: SolutionGraph::Speed,
        find: String::new(),
        steps: vec![],
        answer: String::new(),
        shape,
        mass,
        start: theory.p0,
        rotation: Quat::IDENTITY,
        ramp: None,
        second: None,
        restitution: None,
        v0: theory.v0,
        applied: None,
        gravity: 9.81,
        friction: None,
        theory,
        check_t: theory.duration,
        horizontal_check: false,
        follow: false,
        frame_center: theory.p0,
        frame_size: Vec2::splat(4.0),
    }
}

/// Horizontal motion on the floor (1 m cube): starts so that the path is centred.
fn horizontal(model: &'static str, mass: f32, v0: f32, a: f32, duration: f32) -> Scenario {
    let s = v0 * duration + 0.5 * a * duration * duration;
    let p0 = Vec3::new(-s / 2.0, 0.5, 0.0);
    let theory = Theory { p0, v0: Vec3::X * v0, a: Vec3::X * a, duration, after: None };
    let mut sc = base(model, BodyShape::Cube { size: 1.0 }, mass, theory);
    sc.horizontal_check = true;
    sc.follow = s > 40.0;
    sc.frame_center = Vec3::new(0.0, 0.5, 0.0);
    sc.frame_size = Vec2::new(s.abs() + 4.0, 3.0);
    sc
}

/// Speeds and time are known -> force: a = (v − v₀)/t, ΣF = ma.
fn kinematics_to_force(q: &Quantities, g: f32) -> Result<Scenario, String> {
    let (m, v1, t) = (q.mass.unwrap(), q.v1.unwrap(), q.time.unwrap());
    let v0 = q.v0.unwrap_or(0.0);
    if t <= 0.0 {
        return Err("Время должно быть больше нуля.".into());
    }
    let a = (v1 - v0) / t;
    let f_net = m * a;
    let s = (v0 + v1) / 2.0 * t;
    let mut sc = horizontal("Разгон под действием силы", m, v0, a, t);
    sc.steps.push(format!("a = (v − v₀) / t = ({} − {}) / {} = {} м/с²", fmt(v1), fmt(v0), fmt(t), fmt(a)));
    sc.steps.push(format!("ΣF = m·a = {} · {} = {} Н   (II закон Ньютона)", fmt(m), fmt(a), fmt(f_net)));
    let thrust = match q.mu {
        Some(mu) => {
            let ftr = mu * m * g;
            sc.steps.push(format!("Fтр = μ·m·g = {} Н", fmt(ftr)));
            sc.steps.push(format!("Fтяги = ma + μmg = {} Н", fmt(f_net + ftr)));
            sc.friction = Some(mu);
            f_net + ftr
        }
        None => {
            sc.friction = Some(0.0); // friction is not mentioned, so it is neglected
            f_net
        }
    };
    sc.steps.push(format!("s = (v₀ + v)/2 · t = {} м", fmt(s)));
    sc.applied = Some((Vec3::X * thrust, t));
    sc.show = Show {
        forces: if q.mu.is_some() { &["F", "Fтр", "ΣF"] } else { &["F", "ΣF"] },
        plots: &["g_v", "g_a"],
        rows: &["v", "a", "p"],
    };
    let (find, answer) = match q.want {
        Want::Accel => ("a", format!("a = {} м/с²", fmt(a))),
        Want::Distance => ("s", format!("s = {} м", fmt(s))),
        _ if q.mu.is_some() => ("Fтяги", format!("Fтяги = {} Н", fmt(thrust))),
        _ => ("ΣF", format!("ΣF = {} Н", fmt(f_net))),
    };
    sc.find = find.into();
    sc.answer = answer;
    Ok(sc)
}

/// The force (or acceleration) is known -> motion: a = (F − μmg)/m.
fn force_to_motion(q: &Quantities, g: f32) -> Result<Scenario, String> {
    let m = q.mass.unwrap();
    let mut steps = Vec::new();
    let f = match (q.force, q.accel) {
        (Some(f), _) => f,
        (None, Some(a)) => {
            steps.push(format!("F = m·a = {} Н", fmt(m * a)));
            m * a
        }
        _ => unreachable!(),
    };
    let ftr = q.mu.map_or(0.0, |mu| mu * m * g);
    let a = (f - ftr) / m;
    if a <= 0.0 {
        return Err(format!(
            "Сила {} Н не сдвинет тело: трение покоя μmg = {} Н не меньше.",
            fmt(f),
            fmt(ftr)
        ));
    }
    if q.mu.is_some() {
        steps.push(format!("Fтр = μ·m·g = {} Н", fmt(ftr)));
        steps.push(format!("a = (F − Fтр) / m = {} м/с²", fmt(a)));
    } else {
        steps.push(format!("a = F / m = {} / {} = {} м/с²", fmt(f), fmt(m), fmt(a)));
    }
    let v0 = q.v0.unwrap_or(0.0);
    let t = q.time.unwrap_or(5.0);
    let v = v0 + a * t;
    let s = v0 * t + 0.5 * a * t * t;
    let tn = if q.time.is_some() { "t" } else { "t = 5 с (для показа)" };
    steps.push(format!("v = v₀ + a·t = {} м/с   ({tn})", fmt(v)));
    steps.push(format!("s = v₀t + at²/2 = {} м", fmt(s)));

    let mut sc = horizontal("Сила → ускорение", m, v0, a, t);
    sc.steps = steps;
    sc.applied = Some((Vec3::X * f, t));
    sc.friction = Some(q.mu.unwrap_or(0.0));
    sc.show = Show {
        forces: if q.mu.is_some() { &["F", "Fтр", "ΣF"] } else { &["F", "ΣF"] },
        plots: &["g_v", "g_a"],
        rows: &["v", "a"],
    };
    let (find, answer) = match q.want {
        Want::Speed => ("v", format!("v = {} м/с", fmt(v))),
        Want::Distance => ("s", format!("s = {} м", fmt(s))),
        Want::Force if q.force.is_none() => ("F", format!("F = {} Н", fmt(f))),
        _ => ("a", format!("a = {} м/с²", fmt(a))),
    };
    sc.find = find.into();
    sc.answer = answer;
    Ok(sc)
}

/// Free fall from height h: t = √(2h/g), v = √(2gh).
fn free_fall(q: &Quantities, g: f32) -> Result<Scenario, String> {
    let h = q.height.unwrap();
    if g <= 0.0 || h <= 0.0 {
        return Err("Для падения нужны h > 0 и g > 0.".into());
    }
    let t = (2.0 * h / g).sqrt();
    let v = g * t;
    let m = q.mass.unwrap_or(1.0);
    let p0 = Vec3::new(0.0, h + BALL_R, 0.0);
    let theory = Theory { p0, v0: Vec3::ZERO, a: Vec3::NEG_Y * g, duration: t, after: None };
    let mut sc = base("Свободное падение", BodyShape::Ball { radius: BALL_R }, m, theory);
    sc.steps.push(format!("h = g·t²/2  →  t = √(2h/g) = √(2·{}/{}) = {} с", fmt(h), fmt(g), fmt(t)));
    sc.steps.push(format!("v = g·t = √(2gh) = {} м/с", fmt(v)));
    sc.steps.push("сопротивлением воздуха пренебрегаем".into());
    sc.show = Show { forces: &["mg"], plots: &["g_h", "g_v"], rows: &["h", "v"] };
    sc.graph = SolutionGraph::Height;
    let (find, answer) = match q.want {
        Want::Speed => ("v", format!("v = {} м/с", fmt(v))),
        _ => ("t", format!("t = {} с", fmt(t))),
    };
    sc.find = find.into();
    sc.answer = answer;
    sc.frame_center = Vec3::new(0.0, (h + BALL_R) / 2.0, 0.0);
    sc.frame_size = Vec2::new((h * 0.6).max(4.0), h + 1.5);
    sc.follow = h > 80.0;
    Ok(sc)
}

/// A throw at an angle or horizontally. Motions along the axes are independent:
/// uniform along x, uniformly accelerated along y.
fn projectile(q: &Quantities, g: f32) -> Result<Scenario, String> {
    let h = q.height.unwrap_or(0.0);
    let v0 = q.v0.or(q.v1).ok_or("Для броска нужна начальная скорость.")?;
    let angle = if q.horizontal { 0.0 } else { q.angle.unwrap_or(0.0) };
    if g <= 0.0 {
        return Err("В невесомости тело не упадёт — нужен g > 0.".into());
    }
    if h <= 0.0 && angle <= 0.0 {
        return Err("Брошено с земли — нужен угол к горизонту больше 0°.".into());
    }
    let a = angle.to_radians();
    let (vx, vy) = (v0 * a.cos(), v0 * a.sin());
    // Flight time is the positive root of h + vy·t − g·t²/2 = 0.
    let t = (vy + (vy * vy + 2.0 * g * h).sqrt()) / g;
    let l = vx * t;
    let hmax = if vy > 0.0 { h + vy * vy / (2.0 * g) } else { h };
    let v_land = (vx * vx + (vy - g * t).powi(2)).sqrt();

    let m = q.mass.unwrap_or(1.0);
    let p0 = Vec3::new(-l / 2.0, h + BALL_R, 0.0);
    let theory = Theory { p0, v0: Vec3::new(vx, vy, 0.0), a: Vec3::NEG_Y * g, duration: t, after: None };
    let model = if angle == 0.0 { "Горизонтальный бросок" } else { "Бросок под углом к горизонту" };
    let mut sc = base(model, BodyShape::Ball { radius: BALL_R }, m, theory);
    if angle != 0.0 {
        sc.steps.push(format!("vx = v₀·cos α = {} м/с,  vy = v₀·sin α = {} м/с", fmt(vx), fmt(vy)));
    }
    sc.steps.push("y(t) = h + vy·t − g·t²/2 = 0".into());
    sc.steps.push(format!("t = (vy + √(vy² + 2gh)) / g = {} с", fmt(t)));
    sc.steps.push(format!("L = vx·t = {} м", fmt(l)));
    if vy > 0.0 {
        sc.steps.push(format!("H = h + vy²/2g = {} м", fmt(hmax)));
    }
    sc.steps.push(format!("v = √(vx² + (vy − g·t)²) = {} м/с", fmt(v_land)));
    sc.show = Show { forces: &["mg"], plots: &["g_h", "g_v"], rows: &["h", "v"] };
    sc.graph = SolutionGraph::Trajectory;
    let (find, answer) = match q.want {
        Want::Time => ("t", format!("t = {} с", fmt(t))),
        Want::MaxHeight => ("H", format!("H = {} м", fmt(hmax))),
        Want::Speed => ("v", format!("v = {} м/с", fmt(v_land))),
        _ => ("L", format!("L = {} м", fmt(l))),
    };
    sc.find = find.into();
    sc.answer = answer;
    sc.horizontal_check = true;
    sc.frame_center = Vec3::new(0.0, hmax / 2.0 + 0.3, 0.0);
    sc.frame_size = Vec2::new(l + 3.0, hmax + 1.5);
    sc.follow = l > 80.0;
    Ok(sc)
}

/// Braking by friction to a stop: a = μg, s = v₀²/2a.
fn friction_slide(q: &Quantities, g: f32) -> Result<Scenario, String> {
    let (v0, mu) = (q.v0.unwrap(), q.mu.unwrap());
    if mu <= 0.0 || g <= 0.0 {
        return Err("Без трения (μ = 0) или без тяжести тело не остановится.".into());
    }
    let m = q.mass.unwrap_or(10.0);
    let a = mu * g;
    let t = v0 / a;
    let s = v0 * v0 / (2.0 * a);
    let mut sc = horizontal("Торможение трением", m, v0, -a, t);
    sc.friction = Some(mu);
    sc.steps.push(format!("Fтр = μ·m·g = {} Н", fmt(mu * m * g)));
    sc.steps.push(format!("a = Fтр / m = μ·g = {} м/с²   (масса сокращается)", fmt(a)));
    sc.steps.push(format!("t = v₀ / a = {} с", fmt(t)));
    sc.steps.push(format!("s = v₀² / 2a = {} м", fmt(s)));
    sc.show = Show { forces: &["Fтр"], plots: &["g_v"], rows: &["v", "a"] };
    let (find, answer) = match q.want {
        Want::Time => ("t", format!("t = {} с", fmt(t))),
        Want::Accel => ("a", format!("a = {} м/с²", fmt(a))),
        Want::Force => ("Fтр", format!("Fтр = {} Н", fmt(mu * m * g))),
        _ => ("s", format!("s = {} м", fmt(s))),
    };
    sc.find = find.into();
    sc.answer = answer;
    Ok(sc)
}

/// A block slides down an inclined plane.
fn incline(q: &Quantities, g: f32) -> Result<Scenario, String> {
    let deg = q.angle.unwrap();
    if !(1.0..=80.0).contains(&deg) {
        return Err("Угол наклона плоскости должен быть от 1° до 80°.".into());
    }
    if g <= 0.0 {
        return Err("В невесомости тело со склона не соскользнёт — нужен g > 0.".into());
    }
    let al = deg.to_radians();
    let (sin, cos) = (al.sin(), al.cos());
    let mu = q.mu.unwrap_or(0.0);
    let a = g * (sin - mu * cos);
    let m = q.mass.unwrap_or(5.0);
    let mut steps = vec![
        "Вдоль склона: m·a = m·g·sin α − Fтр,   поперёк: N = m·g·cos α".to_string(),
    ];
    if q.mu.is_some() {
        steps.push(format!("Fтр = μ·N = μ·m·g·cos α = {} Н", fmt(mu * m * g * cos)));
    } else {
        steps.push("трение не указано — им пренебрегаем (μ = 0)".into());
    }
    if a <= 1e-3 {
        return Err(format!(
            "Тело не соскользнёт: tg α = {} ≤ μ = {} — трение покоя удерживает его на склоне.",
            fmt(al.tan()),
            fmt(mu)
        ));
    }
    steps.push(format!(
        "a = g·(sin α − μ·cos α) = {}·({} − {}·{}) = {} м/с²",
        fmt(g),
        fmt(sin),
        fmt(mu),
        fmt(cos),
        fmt(a)
    ));
    let v0 = q.v0.unwrap_or(0.0);
    // Path along the slope: its length, or height / sin α, or from the time.
    let (s, t) = if let Some(s) = q.distance {
        let t = (-v0 + (v0 * v0 + 2.0 * a * s).sqrt()) / a;
        (s, t)
    } else if let Some(h) = q.height {
        let s = h / sin;
        steps.push(format!("s = h / sin α = {} м", fmt(s)));
        let t = (-v0 + (v0 * v0 + 2.0 * a * s).sqrt()) / a;
        (s, t)
    } else {
        let t = q.time.unwrap_or(3.0);
        (v0 * t + 0.5 * a * t * t, t)
    };
    if s > 200.0 {
        return Err("Склон длиннее 200 м — такую сцену не построить.".into());
    }
    let v = v0 + a * t;
    if q.distance.is_some() || q.height.is_some() {
        steps.push(format!("s = v₀t + at²/2  →  t = {} с", fmt(t)));
    }
    steps.push(format!("v = v₀ + a·t = {} м/с", fmt(v)));
    if q.distance.is_none() && q.height.is_none() {
        steps.push(format!("s = v₀t + at²/2 = {} м   (t = {} с)", fmt(s), fmt(t)));
    }

    // Scene: a slope with a margin, start 0.75 m from the top edge, finish above the foot.
    let len = s + 1.5;
    let base_len = len * cos;
    let height = len * sin;
    let u0 = len - 0.75; // distance of the body's centre from the foot along the slope
    // The high edge is at −X: a point at distance u from the foot.
    let down = Vec3::new(cos, -sin, 0.0);
    let normal = Vec3::new(sin, cos, 0.0);
    let foot = Vec3::new(base_len / 2.0, 0.0, 0.0);
    // A 1 cm gap to the slope (with 5 mm the match with the formulas was worse).
    let p0 = foot - down * u0 + normal * 0.51;
    let theory = Theory { p0, v0: down * v0, a: down * a, duration: t, after: None };
    let mut sc = base("Наклонная плоскость", BodyShape::Cube { size: 1.0 }, m, theory);
    sc.steps = steps;
    sc.rotation = Quat::from_rotation_arc(Vec3::Y, normal);
    sc.ramp = Some((deg, base_len));
    sc.friction = Some(mu);
    sc.show = Show {
        forces: if q.mu.is_some() { &["mg", "N", "Fтр", "ΣF"] } else { &["mg", "N", "ΣF"] },
        plots: &["g_v", "g_a"],
        rows: &["v", "a"],
    };
    let (find, answer) = match q.want {
        Want::Time => ("t", format!("t = {} с", fmt(t))),
        Want::Speed => ("v", format!("v = {} м/с", fmt(v))),
        Want::Distance => ("s", format!("s = {} м", fmt(s))),
        Want::Force if q.mu.is_some() => ("Fтр", format!("Fтр = {} Н", fmt(mu * m * g * cos))),
        _ => ("a", format!("a = {} м/с²", fmt(a))),
    };
    sc.find = find.into();
    sc.answer = answer;
    sc.frame_center = Vec3::new(0.0, height / 2.0, 0.0);
    sc.frame_size = Vec2::new(base_len + 3.0, height + 2.0);
    sc.follow = base_len > 80.0;
    Ok(sc)
}
/// Collision of two bodies on a smooth floor (central impact).
fn collision(q: &Quantities) -> Result<Scenario, String> {
    let (m1, m2) = (q.mass.unwrap(), q.mass2.unwrap());
    // u₁ is the speed of the first body; the second speed given belongs to the second one (otherwise it is at rest).
    let u1 = q.v0.or(q.v1).ok_or("Нужна скорость хотя бы одного тела до удара.")?;
    let u2_abs = if q.v0.is_some() && q.v1.is_some() { q.v1.unwrap() } else { 0.0 };
    let u2 = if q.towards { -u2_abs } else { u2_abs };
    if u1 <= u2 {
        return Err("Первое тело не догонит второе — удара не будет.".into());
    }
    let mut steps = vec![
        format!(
            "Закон сохранения импульса:  m₁u₁ + m₂u₂ = {}·{} + {}·{} = {} кг·м/с",
            fmt(m1),
            fmt(u1),
            fmt(m2),
            fmt(u2),
            fmt(m1 * u1 + m2 * u2)
        ),
    ];
    let p = m1 * u1 + m2 * u2;
    let e0 = 0.5 * m1 * u1 * u1 + 0.5 * m2 * u2 * u2;
    let (v1, v2, model, answer, find);
    if q.elastic {
        v1 = ((m1 - m2) * u1 + 2.0 * m2 * u2) / (m1 + m2);
        v2 = ((m2 - m1) * u2 + 2.0 * m1 * u1) / (m1 + m2);
        steps.push("Удар упругий — сохраняется и кинетическая энергия:".into());
        steps.push(format!("v₁ = ((m₁ − m₂)u₁ + 2m₂u₂) / (m₁ + m₂) = {} м/с", fmt(v1)));
        steps.push(format!("v₂ = ((m₂ − m₁)u₂ + 2m₁u₁) / (m₁ + m₂) = {} м/с", fmt(v2)));
        steps.push(format!("Eк = {} Дж до и после удара", fmt(e0)));
        model = "Упругий удар";
        find = "v₁, v₂";
        answer = format!("v₁ = {} м/с,  v₂ = {} м/с", fmt(v1), fmt(v2));
    } else {
        v1 = p / (m1 + m2);
        v2 = v1;
        let e1 = 0.5 * (m1 + m2) * v1 * v1;
        steps.push("Удар неупругий — после удара тела движутся вместе:".into());
        steps.push(format!("v = (m₁u₁ + m₂u₂) / (m₁ + m₂) = {} м/с", fmt(v1)));
        steps.push(format!("Потери энергии: ΔE = {} − {} = {} Дж (в тепло и деформацию)", fmt(e0), fmt(e1), fmt(e0 - e1)));
        model = "Неупругий удар";
        find = "v";
        answer = format!("v = {} м/с", fmt(v1));
    }
    // Scene: 1 m cubes on a smooth floor; the impact is 1 s after the start.
    let tc = 1.0;
    let gap = (u1 - u2) * tc;
    let x2 = 0.0;
    let x1 = x2 - 1.0 - gap;
    let duration = tc + 2.0;
    let p0 = Vec3::new(x1, 0.5, 0.0);
    let theory = Theory { p0, v0: Vec3::X * u1, a: Vec3::ZERO, duration, after: Some((tc, Vec3::X * v1)) };
    let mut sc = base(model, BodyShape::Cube { size: 1.0 }, m1, theory);
    sc.steps = steps;
    sc.second = Some((BodyShape::Cube { size: 1.0 }, m2, Vec3::new(x2, 0.5, 0.0), Vec3::X * u2));
    sc.friction = Some(0.0);
    sc.restitution = Some(if q.elastic { 1.0 } else { 0.0 });
    sc.horizontal_check = true;
    sc.show = Show { forces: &["ΣF"], plots: &["g_v"], rows: &["v", "p"] };
    sc.find = find.into();
    sc.answer = answer;
    // Frame: from the start of the first body to where the bodies end up.
    let end1 = x1 + u1 * tc + v1 * (duration - tc);
    let end2 = x2 + u2 * tc + v2 * (duration - tc) + 1.0;
    let (lo, hi) = (x1.min(end1) - 1.0, end2.max(x2 + 1.0).max(end1) + 1.0);
    sc.frame_center = Vec3::new((lo + hi) / 2.0, 0.5, 0.0);
    sc.frame_size = Vec2::new(hi - lo + 2.0, 3.0);
    sc.follow = hi - lo > 80.0;
    Ok(sc)
}