//! Formula calculator (K): fill in what you know and the rest appears at once.
//!
//! A topic is a list of quantities and "what from what" rules. The solver applies
//! rules while something new appears, so ANY quantity can be the unknown: from v₀, a
//! and s it finds t, from t and s it finds a, and so on.
//! What is missing is taken by default (v₀ = 0, μ = 0…), and the solution says so.
//! If there is more data than needed and it disagrees, a warning is shown.

use bevy::prelude::*;
use bevy_egui::egui;

use super::theme::{ACCENT, spaced_title};
use crate::i18n::{localize, tr};
use crate::problem::parse::Quantities;

/// Unit: (RU, EN, how many SI units it contains).
type Unit = (&'static str, &'static str, f64);

// Units: (Russian, English, factor to SI). The first one is SI itself.
const SPEED: &[Unit] = &[("м/с", "m/s", 1.0), ("км/ч", "km/h", 1.0 / 3.6)];
const ACCEL: &[Unit] = &[("м/с²", "m/s²", 1.0)];
const TIME: &[Unit] = &[("с", "s", 1.0), ("мин", "min", 60.0), ("ч", "h", 3600.0)];
const LEN: &[Unit] = &[("м", "m", 1.0), ("см", "cm", 0.01), ("км", "km", 1000.0)];
const MASS: &[Unit] = &[("кг", "kg", 1.0), ("г", "g", 0.001), ("т", "t", 1000.0)];
const FORCE: &[Unit] = &[("Н", "N", 1.0), ("кН", "kN", 1000.0)];
const ENERGY: &[Unit] = &[("Дж", "J", 1.0), ("кДж", "kJ", 1000.0)];
const POWER: &[Unit] = &[("Вт", "W", 1.0), ("кВт", "kW", 1000.0)];
const ANGLE: &[Unit] = &[("°", "°", 1.0)];
const IMPULSE: &[Unit] = &[("кг·м/с", "kg·m/s", 1.0)];
const STIFF: &[Unit] = &[("Н/м", "N/m", 1.0)];
const FREQ: &[Unit] = &[("Гц", "Hz", 1.0)];
const OMEGA: &[Unit] = &[("рад/с", "rad/s", 1.0)];
const NONE: &[Unit] = &[("", "", 1.0)];

/// Quantity of a topic: symbol, name in two languages, units.
struct Var {
    sym: &'static str,
    ru: &'static str,
    en: &'static str,
    units: &'static [Unit],
    /// May be negative (velocity, acceleration); mass or time may not.
    signed: bool,
}

/// A quantity that is never negative.
const fn var(sym: &'static str, ru: &'static str, en: &'static str, units: &'static [Unit]) -> Var {
    Var { sym, ru, en, units, signed: false }
}
/// A signed quantity (sign = direction).
const fn signed(sym: &'static str, ru: &'static str, en: &'static str, units: &'static [Unit]) -> Var {
    Var { sym, ru, en, units, signed: true }
}

/// Rule: quantity `out` from quantities `need`.
struct Rule {
    out: usize,
    need: &'static [usize],
    text: &'static str,
    f: fn(&[f64]) -> f64,
    /// Main formula; it is also used to check whether the data disagrees.
    main: bool,
}

/// Auxiliary formula: the main one solved for another quantity.
const fn rule(out: usize, need: &'static [usize], text: &'static str, f: fn(&[f64]) -> f64) -> Rule {
    Rule { out, need, text, f, main: false }
}
/// Main formula of the topic.
const fn main(out: usize, need: &'static [usize], text: &'static str, f: fn(&[f64]) -> f64) -> Rule {
    Rule { out, need, text, f, main: true }
}

/// Default value: used only if there was not enough data and the condition holds
/// (the argument tells whether quantity i is known).
struct Default_ {
    var: usize,
    value: f64,
    when: fn(&dyn Fn(usize) -> bool) -> bool,
}

/// A default value without an extra condition.
const fn default(var: usize, value: f64) -> Default_ {
    Default_ { var, value, when: |_| true }
}

/// Calculator topic: its quantities, formulas and defaults.
struct Topic {
    ru: &'static str,
    en: &'static str,
    vars: &'static [Var],
    rules: &'static [Rule],
    defaults: &'static [Default_],
    /// Quantities -> a problem for the 3D scene (if the topic can be shown).
    scene: Option<fn(&[Option<f64>]) -> Option<Quantities>>,
}

/// Earth's gravitational acceleration, m/s².
const G: f64 = 9.81;

/// Sine and cosine of an angle in degrees.
fn sin(deg: f64) -> f64 {
    deg.to_radians().sin()
}
fn cos(deg: f64) -> f64 {
    deg.to_radians().cos()
}
/// Signed √: of ±√x choose the root for which time ≥ 0.
fn root(x: f64, time: impl Fn(f64) -> f64) -> f64 {
    let r = x.sqrt();
    if time(r) < -1e-9 && time(-r) >= -1e-9 { -r } else { r }
}

// ───────────────────────── topics ─────────────────────────

/// All topics. Numbers in `rules` are indices into `vars` (listed above each one):
/// `rule(1, &[0, 2, 4], …)` means "quantity 1 is found from quantities 0, 2 and 4".
static TOPICS: &[Topic] = &[
    Topic {
        ru: "Равноускоренное движение",
        en: "Uniform acceleration",
        // 0 v₀, 1 v, 2 a, 3 t, 4 s
        vars: &[
            signed("v₀", "начальная скорость", "initial speed", SPEED),
            signed("v", "конечная скорость", "final speed", SPEED),
            signed("a", "ускорение", "acceleration", ACCEL),
            var("t", "время", "time", TIME),
            signed("s", "перемещение", "displacement", LEN),
        ],
        rules: &[
            main(1, &[0, 2, 3], "v = v₀ + at", |x| x[0] + x[2] * x[3]),
            rule(1, &[0, 3, 4], "v = 2s/t − v₀", |x| 2.0 * x[4] / x[3] - x[0]),
            rule(1, &[0, 2, 4], "v = √(v₀² + 2as)", |x| {
                root(x[0] * x[0] + 2.0 * x[2] * x[4], |v| if x[2] == 0.0 { v * x[0] } else { (v - x[0]) / x[2] })
            }),
            rule(0, &[1, 2, 3], "v₀ = v − at", |x| x[1] - x[2] * x[3]),
            rule(0, &[1, 3, 4], "v₀ = 2s/t − v", |x| 2.0 * x[4] / x[3] - x[1]),
            rule(0, &[2, 3, 4], "v₀ = s/t − at/2", |x| x[4] / x[3] - x[2] * x[3] / 2.0),
            rule(0, &[1, 2, 4], "v₀ = √(v² − 2as)", |x| {
                root(x[1] * x[1] - 2.0 * x[2] * x[4], |v| if x[2] == 0.0 { v * x[1] } else { (x[1] - v) / x[2] })
            }),
            rule(2, &[0, 1, 3], "a = (v − v₀)/t", |x| (x[1] - x[0]) / x[3]),
            rule(2, &[0, 3, 4], "a = 2(s − v₀t)/t²", |x| 2.0 * (x[4] - x[0] * x[3]) / (x[3] * x[3])),
            rule(2, &[0, 1, 4], "a = (v² − v₀²)/2s", |x| (x[1] * x[1] - x[0] * x[0]) / (2.0 * x[4])),
            rule(3, &[0, 1, 2], "t = (v − v₀)/a", |x| (x[1] - x[0]) / x[2]),
            rule(3, &[0, 1, 4], "t = 2s/(v₀ + v)", |x| 2.0 * x[4] / (x[0] + x[1])),
            main(4, &[0, 2, 3], "s = v₀t + at²/2", |x| x[0] * x[3] + x[2] * x[3] * x[3] / 2.0),
            rule(4, &[0, 1, 2], "s = (v² − v₀²)/2a", |x| (x[1] * x[1] - x[0] * x[0]) / (2.0 * x[2])),
            rule(4, &[0, 1, 3], "s = (v₀ + v)t/2", |x| (x[0] + x[1]) * x[3] / 2.0),
        ],
        defaults: &[default(0, 0.0)],
        scene: None,
    },
    Topic {
        ru: "Падение и бросок",
        en: "Fall and throw",
        // 0 v₀, 1 α, 2 h, 3 g, 4 t, 5 L, 6 H, 7 v
        vars: &[
            var("v₀", "начальная скорость", "initial speed", SPEED),
            signed("α", "угол к горизонту", "angle to horizon", ANGLE),
            var("h", "начальная высота", "initial height", LEN),
            var("g", "ускорение свободного падения", "gravity", ACCEL),
            var("t", "время полёта", "flight time", TIME),
            var("L", "дальность", "range", LEN),
            var("H", "наибольшая высота", "max height", LEN),
            var("v", "скорость у земли", "impact speed", SPEED),
        ],
        rules: &[
            main(4, &[0, 1, 2, 3], "t = (v₀sin α + √(v₀²sin²α + 2gh))/g", |x| {
                let vy = x[0] * sin(x[1]);
                (vy + (vy * vy + 2.0 * x[3] * x[2]).sqrt()) / x[3]
            }),
            main(5, &[0, 1, 4], "L = v₀cos α · t", |x| x[0] * cos(x[1]) * x[4]),
            main(6, &[0, 1, 2, 3], "H = h + v₀²sin²α/2g", |x| {
                let vy = (x[0] * sin(x[1])).max(0.0);
                x[2] + vy * vy / (2.0 * x[3])
            }),
            main(7, &[0, 2, 3], "v = √(v₀² + 2gh)", |x| (x[0] * x[0] + 2.0 * x[3] * x[2]).sqrt()),
            rule(0, &[1, 2, 3, 5], "v₀ = L/cos α · √(g/(2(h + L·tan α)))", |x| {
                x[5] / cos(x[1]) * (x[3] / (2.0 * (x[2] + x[5] * x[1].to_radians().tan()))).sqrt()
            }),
            rule(0, &[1, 4, 5], "v₀ = L/(t·cos α)", |x| x[5] / (x[4] * cos(x[1]))),
            rule(0, &[1, 2, 3, 4], "v₀ = (gt²/2 − h)/(t·sin α)", |x| {
                (x[3] * x[4] * x[4] / 2.0 - x[2]) / (x[4] * sin(x[1]))
            }),
            rule(0, &[2, 3, 7], "v₀ = √(v² − 2gh)", |x| (x[7] * x[7] - 2.0 * x[3] * x[2]).sqrt()),
            rule(0, &[1, 2, 3, 6], "v₀ = √(2g(H − h))/sin α", |x| (2.0 * x[3] * (x[6] - x[2])).sqrt() / sin(x[1])),
            rule(1, &[0, 2, 3, 4], "sin α = (gt²/2 − h)/(v₀t)", |x| {
                ((x[3] * x[4] * x[4] / 2.0 - x[2]) / (x[0] * x[4])).asin().to_degrees()
            }),
            rule(1, &[0, 2, 3, 6], "sin α = √(2g(H − h))/v₀", |x| {
                ((2.0 * x[3] * (x[6] - x[2])).sqrt() / x[0]).asin().to_degrees()
            }),
            // Of two angles with the same range, take the smaller one (flat trajectory).
            rule(1, &[0, 2, 3, 5], "h + L·tan α − gL²/(2v₀²cos²α) = 0  →  α", |x| {
                let k = x[3] * x[5] * x[5] / (2.0 * x[0] * x[0]);
                ((x[5] - (x[5] * x[5] - 4.0 * k * (k - x[2])).sqrt()) / (2.0 * k)).atan().to_degrees()
            }),
            rule(1, &[0, 4, 5], "cos α = L/(v₀t)", |x| (x[5] / (x[0] * x[4])).acos().to_degrees()),
            rule(2, &[0, 1, 3, 4], "h = gt²/2 − v₀sin α·t", |x| {
                x[3] * x[4] * x[4] / 2.0 - x[0] * sin(x[1]) * x[4]
            }),
            rule(2, &[0, 3, 7], "h = (v² − v₀²)/2g", |x| (x[7] * x[7] - x[0] * x[0]) / (2.0 * x[3])),
            rule(2, &[0, 1, 3, 6], "h = H − v₀²sin²α/2g", |x| {
                x[6] - (x[0] * sin(x[1])).powi(2) / (2.0 * x[3])
            }),
        ],
        defaults: &[
            default(3, G),
            // Nothing is said about speed: the body was simply released.
            Default_ { var: 0, value: 0.0, when: |k| !k(1) && !k(5) && !k(6) && !(k(2) && (k(4) || k(7))) },
            Default_ { var: 1, value: 0.0, when: |k| !(k(0) && k(5)) && !k(6) },
            default(2, 0.0),
        ],
        scene: Some(|x| {
            let (v0, a, h) = (x[0]?, x[1]?, x[2]?);
            Some(Quantities {
                v0: (v0 > 0.0).then_some(v0 as f32),
                angle: (v0 > 0.0).then_some(a as f32),
                height: (h > 0.0).then_some(h as f32),
                gravity: gravity(x[3]),
                object: crate::problem::parse::ObjectKind::Ball,
                ..Default::default()
            })
        }),
    },
    Topic {
        ru: "Сила и трение",
        en: "Force and friction",
        // 0 F, 1 m, 2 μ, 3 g, 4 N, 5 Ff, 6 a
        vars: &[
            var("F", "сила тяги", "applied force", FORCE),
            var("m", "масса", "mass", MASS),
            var("μ", "коэффициент трения", "friction coefficient", NONE),
            var("g", "ускорение свободного падения", "gravity", ACCEL),
            var("N", "реакция опоры", "normal force", FORCE),
            var("Fтр", "сила трения", "friction force", FORCE),
            var("a", "ускорение", "acceleration", ACCEL),
        ],
        rules: &[
            main(4, &[1, 3], "N = mg", |x| x[1] * x[3]),
            rule(1, &[3, 4], "m = N/g", |x| x[4] / x[3]),
            rule(5, &[0, 1, 6], "Fтр = F − ma", |x| x[0] - x[1] * x[6]),
            rule(5, &[0, 2, 4], "Fтр = min(μN, F)", |x| (x[2] * x[4]).min(x[0])),
            rule(5, &[2, 4], "Fтр = μN", |x| x[2] * x[4]),
            main(6, &[0, 1, 5], "a = (F − Fтр)/m", |x| (x[0] - x[5]) / x[1]),
            main(0, &[1, 5, 6], "F = ma + Fтр", |x| x[1] * x[6] + x[5]),
            rule(1, &[0, 2, 3, 6], "m = F/(a + μg)", |x| x[0] / (x[6] + x[2] * x[3])),
            rule(1, &[0, 5, 6], "m = (F − Fтр)/a", |x| (x[0] - x[5]) / x[6]),
            rule(2, &[4, 5], "μ = Fтр/N", |x| x[5] / x[4]),
        ],
        defaults: &[default(3, G), default(2, 0.0)],
        scene: Some(|x| {
            Some(Quantities {
                force: Some(x[0]? as f32),
                mass: Some(x[1]? as f32),
                mu: Some(x[2]? as f32),
                gravity: gravity(x[3]),
                ..Default::default()
            })
        }),
    },
    Topic {
        ru: "Наклонная плоскость",
        en: "Inclined plane",
        // 0 α, 1 L, 2 h, 3 μ, 4 g, 5 m, 6 a, 7 t, 8 v, 9 N, 10 Ff
        vars: &[
            var("α", "угол наклона", "slope angle", ANGLE),
            var("L", "длина склона", "slope length", LEN),
            var("h", "высота склона", "slope height", LEN),
            var("μ", "коэффициент трения", "friction coefficient", NONE),
            var("g", "ускорение свободного падения", "gravity", ACCEL),
            var("m", "масса", "mass", MASS),
            var("a", "ускорение", "acceleration", ACCEL),
            var("t", "время спуска", "descent time", TIME),
            var("v", "скорость внизу", "speed at bottom", SPEED),
            var("N", "реакция опоры", "normal force", FORCE),
            var("Fтр", "сила трения", "friction force", FORCE),
        ],
        rules: &[
            main(2, &[0, 1], "h = L·sin α", |x| x[1] * sin(x[0])),
            rule(1, &[0, 2], "L = h/sin α", |x| x[2] / sin(x[0])),
            rule(0, &[1, 2], "sin α = h/L", |x| (x[2] / x[1]).asin().to_degrees()),
            main(6, &[0, 3, 4], "a = g(sin α − μcos α)", |x| (x[4] * (sin(x[0]) - x[3] * cos(x[0]))).max(0.0)),
            rule(6, &[1, 7], "a = 2L/t²", |x| 2.0 * x[1] / (x[7] * x[7])),
            rule(6, &[1, 8], "a = v²/2L", |x| x[8] * x[8] / (2.0 * x[1])),
            rule(6, &[7, 8], "a = v/t", |x| x[8] / x[7]),
            main(7, &[1, 6], "t = √(2L/a)", |x| (2.0 * x[1] / x[6]).sqrt()),
            main(8, &[1, 6], "v = √(2aL)", |x| (2.0 * x[6] * x[1]).sqrt()),
            rule(1, &[6, 7], "L = at²/2", |x| x[6] * x[7] * x[7] / 2.0),
            rule(1, &[6, 8], "L = v²/2a", |x| x[8] * x[8] / (2.0 * x[6])),
            rule(3, &[0, 4, 6], "μ = tan α − a/(g·cos α)", |x| {
                x[0].to_radians().tan() - x[6] / (x[4] * cos(x[0]))
            }),
            rule(0, &[3, 4, 6], "sin α − μcos α = a/g  →  α", |x| {
                (x[6] / (x[4] * (1.0 + x[3] * x[3]).sqrt())).asin().to_degrees() + x[3].atan().to_degrees()
            }),
            main(9, &[0, 4, 5], "N = mg·cos α", |x| x[5] * x[4] * cos(x[0])),
            rule(0, &[4, 5, 9], "cos α = N/mg", |x| (x[9] / (x[5] * x[4])).acos().to_degrees()),
            rule(3, &[9, 10], "μ = Fтр/N", |x| x[10] / x[9]),
            rule(5, &[0, 4, 9], "m = N/(g·cos α)", |x| x[9] / (x[4] * cos(x[0]))),
            // A body at rest is held by static friction, exactly mg·sin α.
            main(10, &[0, 3, 4, 5, 9], "Fтр = min(μN, mg·sin α)", |x| (x[3] * x[9]).min(x[5] * x[4] * sin(x[0]))),
        ],
        defaults: &[default(4, G), default(3, 0.0)],
        scene: Some(|x| {
            Some(Quantities {
                incline: true,
                angle: Some(x[0]? as f32),
                distance: Some(x[1]? as f32),
                mu: Some(x[3]? as f32),
                gravity: gravity(x[4]),
                mass: x[5].map(|m| m as f32),
                ..Default::default()
            })
        }),
    },
    Topic {
        ru: "Энергия",
        en: "Energy",
        // 0 m, 1 v, 2 h, 3 g, 4 KE, 5 PE, 6 E
        vars: &[
            var("m", "масса", "mass", MASS),
            var("v", "скорость", "speed", SPEED),
            var("h", "высота", "height", LEN),
            var("g", "ускорение свободного падения", "gravity", ACCEL),
            var("Eк", "кинетическая энергия", "kinetic energy", ENERGY),
            var("Eп", "потенциальная энергия", "potential energy", ENERGY),
            var("E", "полная энергия", "total energy", ENERGY),
        ],
        rules: &[
            main(4, &[0, 1], "Eк = mv²/2", |x| x[0] * x[1] * x[1] / 2.0),
            main(5, &[0, 2, 3], "Eп = mgh", |x| x[0] * x[3] * x[2]),
            main(6, &[4, 5], "E = Eк + Eп", |x| x[4] + x[5]),
            rule(4, &[5, 6], "Eк = E − Eп", |x| x[6] - x[5]),
            rule(5, &[4, 6], "Eп = E − Eк", |x| x[6] - x[4]),
            rule(1, &[0, 4], "v = √(2Eк/m)", |x| (2.0 * x[4] / x[0]).sqrt()),
            rule(2, &[0, 3, 5], "h = Eп/mg", |x| x[5] / (x[0] * x[3])),
            rule(0, &[1, 4], "m = 2Eк/v²", |x| 2.0 * x[4] / (x[1] * x[1])),
            rule(0, &[2, 3, 5], "m = Eп/gh", |x| x[5] / (x[3] * x[2])),
        ],
        defaults: &[default(3, G)],
        scene: None,
    },
    Topic {
        ru: "Работа и мощность",
        en: "Work and power",
        // 0 F, 1 s, 2 α, 3 A, 4 t, 5 P, 6 v
        vars: &[
            var("F", "сила", "force", FORCE),
            var("s", "путь", "distance", LEN),
            signed("α", "угол между F и s", "angle between F and s", ANGLE),
            signed("A", "работа", "work", ENERGY),
            var("t", "время", "time", TIME),
            signed("P", "мощность", "power", POWER),
            var("v", "средняя скорость", "average speed", SPEED),
        ],
        rules: &[
            main(3, &[0, 1, 2], "A = F·s·cos α", |x| x[0] * x[1] * cos(x[2])),
            rule(3, &[4, 5], "A = Pt", |x| x[5] * x[4]),
            main(5, &[3, 4], "P = A/t", |x| x[3] / x[4]),
            rule(5, &[0, 2, 6], "P = F·v·cos α", |x| x[0] * x[6] * cos(x[2])),
            main(6, &[1, 4], "v = s/t", |x| x[1] / x[4]),
            rule(1, &[4, 6], "s = vt", |x| x[6] * x[4]),
            rule(4, &[1, 6], "t = s/v", |x| x[1] / x[6]),
            rule(4, &[3, 5], "t = A/P", |x| x[3] / x[5]),
            rule(0, &[1, 2, 3], "F = A/(s·cos α)", |x| x[3] / (x[1] * cos(x[2]))),
            rule(0, &[2, 5, 6], "F = P/(v·cos α)", |x| x[5] / (x[6] * cos(x[2]))),
            rule(1, &[0, 2, 3], "s = A/(F·cos α)", |x| x[3] / (x[0] * cos(x[2]))),
            rule(2, &[0, 1, 3], "cos α = A/(F·s)", |x| (x[3] / (x[0] * x[1])).clamp(-1.0, 1.0).acos().to_degrees()),
            rule(2, &[0, 5, 6], "cos α = P/(F·v)", |x| (x[5] / (x[0] * x[6])).clamp(-1.0, 1.0).acos().to_degrees()),
            rule(6, &[0, 2, 5], "v = P/(F·cos α)", |x| x[5] / (x[0] * cos(x[2]))),
        ],
        defaults: &[default(2, 0.0)],
        scene: None,
    },
    Topic {
        ru: "Неупругий удар",
        en: "Inelastic collision",
        // 0 m₁, 1 u₁, 2 m₂, 3 u₂, 4 v, 5 p, 6 Q
        vars: &[
            var("m₁", "масса первого", "first mass", MASS),
            signed("u₁", "скорость первого до удара", "first speed before", SPEED),
            var("m₂", "масса второго", "second mass", MASS),
            signed("u₂", "скорость второго (навстречу — минус)", "second speed (towards — minus)", SPEED),
            signed("v", "общая скорость после", "common speed after", SPEED),
            signed("p", "импульс системы", "total momentum", IMPULSE),
            var("Q", "потери энергии", "energy lost", ENERGY),
        ],
        rules: &[
            main(4, &[0, 1, 2, 3], "v = (m₁u₁ + m₂u₂)/(m₁ + m₂)", |x| (x[0] * x[1] + x[2] * x[3]) / (x[0] + x[2])),
            rule(1, &[0, 2, 3, 4], "u₁ = (v(m₁ + m₂) − m₂u₂)/m₁", |x| (x[4] * (x[0] + x[2]) - x[2] * x[3]) / x[0]),
            rule(3, &[0, 1, 2, 4], "u₂ = (v(m₁ + m₂) − m₁u₁)/m₂", |x| (x[4] * (x[0] + x[2]) - x[0] * x[1]) / x[2]),
            rule(2, &[0, 1, 3, 4], "m₂ = m₁(u₁ − v)/(v − u₂)", |x| x[0] * (x[1] - x[4]) / (x[4] - x[3])),
            rule(0, &[1, 2, 3, 4], "m₁ = m₂(v − u₂)/(u₁ − v)", |x| x[2] * (x[4] - x[3]) / (x[1] - x[4])),
            main(5, &[0, 1, 2, 3], "p = m₁u₁ + m₂u₂", |x| x[0] * x[1] + x[2] * x[3]),
            rule(3, &[0, 1, 2, 5], "u₂ = (p − m₁u₁)/m₂", |x| (x[5] - x[0] * x[1]) / x[2]),
            rule(1, &[0, 2, 3, 5], "u₁ = (p − m₂u₂)/m₁", |x| (x[5] - x[2] * x[3]) / x[0]),
            rule(4, &[0, 2, 5], "v = p/(m₁ + m₂)", |x| x[5] / (x[0] + x[2])),
            main(6, &[0, 1, 2, 3], "Q = m₁m₂(u₁ − u₂)²/(2(m₁ + m₂))", |x| {
                x[0] * x[2] * (x[1] - x[3]).powi(2) / (2.0 * (x[0] + x[2]))
            }),
        ],
        defaults: &[default(3, 0.0)],
        scene: Some(|x| collision(x, false)),
    },
    Topic {
        ru: "Упругий удар",
        en: "Elastic collision",
        // 0 m₁, 1 u₁, 2 m₂, 3 u₂, 4 v₁, 5 v₂
        vars: &[
            var("m₁", "масса первого", "first mass", MASS),
            signed("u₁", "скорость первого до удара", "first speed before", SPEED),
            var("m₂", "масса второго", "second mass", MASS),
            signed("u₂", "скорость второго (навстречу — минус)", "second speed (towards — minus)", SPEED),
            signed("v₁", "скорость первого после", "first speed after", SPEED),
            signed("v₂", "скорость второго после", "second speed after", SPEED),
        ],
        rules: &[
            main(4, &[0, 1, 2, 3], "v₁ = ((m₁ − m₂)u₁ + 2m₂u₂)/(m₁ + m₂)", |x| {
                ((x[0] - x[2]) * x[1] + 2.0 * x[2] * x[3]) / (x[0] + x[2])
            }),
            main(5, &[0, 1, 2, 3], "v₂ = ((m₂ − m₁)u₂ + 2m₁u₁)/(m₁ + m₂)", |x| {
                ((x[2] - x[0]) * x[3] + 2.0 * x[0] * x[1]) / (x[0] + x[2])
            }),
            rule(3, &[1, 4, 5], "u₂ = u₁ + v₁ − v₂", |x| x[1] + x[4] - x[5]),
            rule(1, &[3, 4, 5], "u₁ = u₂ + v₂ − v₁", |x| x[3] + x[5] - x[4]),
            rule(5, &[1, 3, 4], "v₂ = u₁ + v₁ − u₂", |x| x[1] + x[4] - x[3]),
            rule(4, &[1, 3, 5], "v₁ = u₂ + v₂ − u₁", |x| x[3] + x[5] - x[1]),
            rule(2, &[0, 1, 3, 4], "m₂ = m₁(u₁ − v₁)/(u₁ + v₁ − 2u₂)", |x| {
                x[0] * (x[1] - x[4]) / (x[1] + x[4] - 2.0 * x[3])
            }),
            rule(0, &[1, 2, 3, 4], "m₁ = m₂(u₁ + v₁ − 2u₂)/(u₁ − v₁)", |x| {
                x[2] * (x[1] + x[4] - 2.0 * x[3]) / (x[1] - x[4])
            }),
            rule(3, &[0, 1, 2, 4], "u₂ = (v₁(m₁ + m₂) − (m₁ − m₂)u₁)/2m₂", |x| {
                (x[4] * (x[0] + x[2]) - (x[0] - x[2]) * x[1]) / (2.0 * x[2])
            }),
            rule(3, &[0, 1, 2, 5], "u₂ = (v₂(m₁ + m₂) − 2m₁u₁)/(m₂ − m₁)", |x| {
                (x[5] * (x[0] + x[2]) - 2.0 * x[0] * x[1]) / (x[2] - x[0])
            }),
            rule(1, &[0, 2, 4, 5], "u₁ = ((m₁ − m₂)v₁ + 2m₂v₂)/(m₁ + m₂)", |x| {
                ((x[0] - x[2]) * x[4] + 2.0 * x[2] * x[5]) / (x[0] + x[2])
            }),
            rule(3, &[0, 2, 4, 5], "u₂ = ((m₂ − m₁)v₂ + 2m₁v₁)/(m₁ + m₂)", |x| {
                ((x[2] - x[0]) * x[5] + 2.0 * x[0] * x[4]) / (x[0] + x[2])
            }),
        ],
        defaults: &[default(3, 0.0)],
        scene: Some(|x| collision(x, true)),
    },
    Topic {
        ru: "Движение по окружности",
        en: "Circular motion",
        // 0 r, 1 v, 2 T, 3 f, 4 ω, 5 a, 6 m, 7 F
        vars: &[
            var("r", "радиус", "radius", LEN),
            var("v", "скорость", "speed", SPEED),
            var("T", "период", "period", TIME),
            var("f", "частота", "frequency", FREQ),
            var("ω", "угловая скорость", "angular speed", OMEGA),
            var("a", "центростремительное ускорение", "centripetal acceleration", ACCEL),
            var("m", "масса", "mass", MASS),
            var("F", "центростремительная сила", "centripetal force", FORCE),
        ],
        rules: &[
            rule(3, &[2], "f = 1/T", |x| 1.0 / x[2]),
            main(2, &[3], "T = 1/f", |x| 1.0 / x[3]),
            main(4, &[3], "ω = 2πf", |x| std::f64::consts::TAU * x[3]),
            rule(3, &[4], "f = ω/2π", |x| x[4] / std::f64::consts::TAU),
            main(1, &[0, 4], "v = ωr", |x| x[4] * x[0]),
            rule(4, &[0, 1], "ω = v/r", |x| x[1] / x[0]),
            rule(0, &[1, 4], "r = v/ω", |x| x[1] / x[4]),
            main(5, &[0, 1], "a = v²/r", |x| x[1] * x[1] / x[0]),
            rule(1, &[0, 5], "v = √(ar)", |x| (x[5] * x[0]).sqrt()),
            rule(0, &[1, 5], "r = v²/a", |x| x[1] * x[1] / x[5]),
            rule(0, &[4, 5], "r = a/ω²", |x| x[5] / (x[4] * x[4])),
            main(7, &[5, 6], "F = ma", |x| x[6] * x[5]),
            rule(5, &[6, 7], "a = F/m", |x| x[7] / x[6]),
            rule(6, &[5, 7], "m = F/a", |x| x[7] / x[5]),
        ],
        defaults: &[],
        scene: None,
    },
    Topic {
        ru: "Пружина",
        en: "Spring",
        // 0 k, 1 x, 2 F, 3 E, 4 m, 5 T, 6 f
        vars: &[
            var("k", "жёсткость", "stiffness", STIFF),
            var("x", "деформация", "extension", LEN),
            var("F", "сила упругости", "spring force", FORCE),
            var("E", "энергия пружины", "spring energy", ENERGY),
            var("m", "масса груза", "load mass", MASS),
            var("T", "период колебаний", "oscillation period", TIME),
            var("f", "частота", "frequency", FREQ),
        ],
        rules: &[
            main(2, &[0, 1], "F = kx", |x| x[0] * x[1]),
            rule(0, &[1, 2], "k = F/x", |x| x[2] / x[1]),
            rule(1, &[0, 2], "x = F/k", |x| x[2] / x[0]),
            main(3, &[0, 1], "E = kx²/2", |x| x[0] * x[1] * x[1] / 2.0),
            rule(1, &[0, 3], "x = √(2E/k)", |x| (2.0 * x[3] / x[0]).sqrt()),
            rule(0, &[1, 3], "k = 2E/x²", |x| 2.0 * x[3] / (x[1] * x[1])),
            rule(1, &[2, 3], "x = 2E/F", |x| 2.0 * x[3] / x[2]),
            main(5, &[0, 4], "T = 2π√(m/k)", |x| std::f64::consts::TAU * (x[4] / x[0]).sqrt()),
            rule(5, &[6], "T = 1/f", |x| 1.0 / x[6]),
            main(6, &[5], "f = 1/T", |x| 1.0 / x[5]),
            rule(4, &[0, 5], "m = k(T/2π)²", |x| x[0] * (x[5] / std::f64::consts::TAU).powi(2)),
            rule(0, &[4, 5], "k = m(2π/T)²", |x| x[4] * (std::f64::consts::TAU / x[5]).powi(2)),
        ],
        defaults: &[],
        scene: None,
    },
];

/// g for the scene; Earth's is not specified, it is the default anyway.
fn gravity(g: Option<f64>) -> Option<(String, f32)> {
    g.filter(|g| (g - G).abs() > 1e-6).map(|g| ("по условию".into(), g as f32))
}

/// Data of the Collision topic -> a problem for the 3D scene.
fn collision(x: &[Option<f64>], elastic: bool) -> Option<Quantities> {
    let u2 = x[3]?;
    Some(Quantities {
        collision: true,
        elastic,
        mass: Some(x[0]? as f32),
        v0: Some(x[1]? as f32),
        mass2: Some(x[2]? as f32),
        v1: (u2 != 0.0).then_some(u2.abs() as f32),
        towards: u2 < 0.0,
        ..Default::default()
    })
}

// ───────────────────────── solver ─────────────────────────

#[derive(Debug)]
enum Step {
    /// Rule `rules[i]` gave a value.
    Rule(usize),
    /// The default value was used for quantity i.
    Default(usize),
}

/// The result: all quantities and the order in which they were found.
struct Solved {
    values: Vec<Option<f64>>,
    steps: Vec<Step>,
    /// A main formula that did not add up (the data contradicts itself).
    conflict: Option<usize>,
}

/// Find everything that follows from the entered data.
fn solve(topic: &Topic, given: &[Option<f64>]) -> Solved {
    let s = solve_with(topic, given, true);
    // It is not the data that disagrees but our default (h and t were given while we
    // assumed v₀ = 0): an incomplete answer beats a false accusation or a wrong number.
    if s.conflict.is_some() && s.steps.iter().any(|s| matches!(s, Step::Default(i) if topic.vars[*i].sym != "g")) {
        return solve_with(topic, given, false);
    }
    s
}

/// The solver itself. While there is a formula with a single unknown quantity,
/// compute that quantity; the rest are found in a chain this way.
/// Finally the main formulas are checked: does the data contradict itself?
fn solve_with(topic: &Topic, given: &[Option<f64>], defaults: bool) -> Solved {
    let mut values = given.to_vec();
    let mut steps = Vec::new();
    let eval = |r: &Rule, values: &[Option<f64>]| -> Option<f64> {
        if r.need.iter().any(|&i| values[i].is_none()) {
            return None;
        }
        let x: Vec<f64> = values.iter().map(|v| v.unwrap_or(0.0)).collect();
        let y = (r.f)(&x);
        // −1e-12 from rounding is zero, not a "negative mass".
        let y = if y.abs() < 1e-9 { 0.0 } else { y };
        (y.is_finite() && (y >= 0.0 || topic.vars[r.out].signed)).then_some(y)
    };
    // Nothing entered - nothing to compute (otherwise only defaults would show up).
    if given.iter().all(Option::is_none) {
        return Solved { values, steps, conflict: None };
    }
    loop {
        let next = topic
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| values[r.out].is_none())
            .find_map(|(i, r)| eval(r, &values).map(|y| (i, r.out, y)));
        if let Some((i, out, y)) = next {
            values[out] = Some(y);
            steps.push(Step::Rule(i));
            continue;
        }
        let known = |i: usize| values[i].is_some();
        let Some(d) = topic.defaults.iter().find(|d| (defaults || topic.vars[d.var].sym == "g") && !known(d.var) && (d.when)(&known)) else { break };
        let (var, value) = (d.var, d.value);
        values[var] = Some(value);
        steps.push(Step::Default(var));
    }
    let conflict = topic.rules.iter().position(|r| {
        let (true, Some(have)) = (r.main, values[r.out]) else { return false };
        if r.need.iter().any(|&i| values[i].is_none()) {
            return false;
        }
        let x: Vec<f64> = values.iter().map(|v| v.unwrap_or(0.0)).collect();
        let want = (r.f)(&x);
        // 3 % - a margin for rounded numbers in the statement.
        let scale = r.need.iter().map(|&i| x[i].abs()).fold(have.abs(), f64::max);
        want.is_finite() && (want - have).abs() > 0.03 * scale.min(want.abs().max(have.abs()).max(0.3 * scale))
    });
    // A quantity was not found because the formula gives a negative value (friction < 0…).
    let impossible = || {
        topic.rules.iter().position(|r| {
            let ready = values[r.out].is_none() && r.need.iter().all(|&i| values[i].is_some());
            let x: Vec<f64> = values.iter().map(|v| v.unwrap_or(0.0)).collect();
            let scale = r.need.iter().map(|&i| x[i].abs()).fold(0.0, f64::max);
            let y = (r.f)(&x);
            ready && !topic.vars[r.out].signed && y.is_finite() && y < -0.03 * scale
        })
    };
    let conflict = conflict.or_else(impossible);
    Solved { values, steps, conflict }
}

/// A number from a field: "2,5", "1.2e3", "3/4", "-5".
fn number(s: &str) -> Option<f64> {
    let one = |s: &str| s.trim().replace(',', ".").replace('−', "-").parse::<f64>().ok();
    let v = match s.split_once('/') {
        Some((a, b)) => one(a)? / one(b)?,
        None => one(s)?,
    };
    v.is_finite().then_some(v)
}

/// 4 significant digits without trailing zeros; very large and small ones use an exponent.
fn show(x: f64) -> String {
    let a = x.abs();
    if a == 0.0 {
        return "0".into();
    }
    if !(1e-4..1e7).contains(&a) {
        return format!("{x:.3e}");
    }
    let digits = (3 - a.log10().floor() as i32).max(0) as usize;
    let s = format!("{x:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

// ───────────────────────── panel ─────────────────────────

/// What is entered in the calculator.
#[derive(Resource)]
pub struct CalcState {
    topic: usize,
    /// [topic][quantity] - field text and the selected unit.
    input: Vec<Vec<(String, usize)>>,
}

impl Default for CalcState {
    fn default() -> Self {
        Self { topic: 0, input: TOPICS.iter().map(|t| vec![(String::new(), 0); t.vars.len()]).collect() }
    }
}

impl CalcState {
    /// For the self-test: open a topic and fill in the fields.
    pub(crate) fn test_fill(&mut self, topic: usize, fields: &[(usize, &str, usize)]) {
        self.topic = topic;
        for (i, text, unit) in fields {
            self.input[topic][*i] = (text.to_string(), *unit);
        }
    }
}

/// Returns a problem if "Show in 3D" was pressed.
pub fn calc_panel(ui: &mut egui::Ui, st: &mut CalcState) -> Option<Quantities> {
    let topic = &TOPICS[st.topic];
    ui.add_space(4.0);
    ui.label(spaced_title(tr("Калькулятор", "Calculator")).size(12.0).color(ACCENT));
    ui.add_space(2.0);
    egui::ComboBox::from_id_salt("calc_topic")
        .selected_text(tr(topic.ru, topic.en))
        .width(ui.available_width() - 8.0)
        .height(400.0)
        .show_ui(ui, |ui| {
            for (i, t) in TOPICS.iter().enumerate() {
                ui.selectable_value(&mut st.topic, i, tr(t.ru, t.en));
            }
        });
    let topic_i = st.topic;
    let topic = &TOPICS[topic_i];
    ui.label(egui::RichText::new(tr(
        "Впиши, что известно, — остальное посчитается само.",
        "Fill in what you know — the rest is computed instantly.",
    )).small().weak());

    let fields = &mut st.input[topic_i];
    let mut bad = vec![false; fields.len()];
    let given: Vec<Option<f64>> = fields
        .iter()
        .zip(topic.vars)
        .enumerate()
        .map(|(i, ((text, unit), var))| {
            if text.trim().is_empty() {
                return None;
            }
            let v = number(text).map(|v| v * var.units[*unit].2).filter(|v| var.signed || *v >= 0.0);
            bad[i] = v.is_none();
            v
        })
        .collect();
    let solved = solve(topic, &given);

    ui.add_space(4.0);
    egui::Grid::new(("calc", topic_i)).num_columns(4).spacing([8.0, 5.0]).show(ui, |ui| {
        for (i, var) in topic.vars.iter().enumerate() {
            let (text, unit) = &mut fields[i];
            ui.label(egui::RichText::new(localize(var.sym)).monospace().size(15.0));
            // A found value is shown in orange right in the empty field.
            let found = solved.values[i].filter(|_| text.is_empty()).map(|v| show(v / var.units[*unit].2));
            let mut edit = egui::TextEdit::singleline(text);
            if bad[i] {
                edit = edit.text_color(egui::Color32::from_rgb(255, 130, 110));
            }
            let field = ui.add_sized([104.0, 22.0], edit);
            if text.is_empty() {
                let (value, color) = match found {
                    Some(v) => (v, ACCENT),
                    None => ("?".into(), egui::Color32::from_gray(90)),
                };
                // In the field with the cursor it is paler, showing that you can type there.
                let color = if field.has_focus() { color.gamma_multiply(0.45) } else { color };
                let at = field.rect.left_center() + egui::vec2(6.0, 0.0);
                ui.painter().text(at, egui::Align2::LEFT_CENTER, value, egui::FontId::monospace(15.0), color);
            }
            if var.units.len() > 1 {
                egui::ComboBox::from_id_salt(("calc_unit", topic_i, i))
                    .selected_text(tr(var.units[*unit].0, var.units[*unit].1))
                    .width(58.0)
                    .show_ui(ui, |ui| {
                        for (k, u) in var.units.iter().enumerate() {
                            ui.selectable_value(unit, k, tr(u.0, u.1));
                        }
                    });
            } else {
                ui.label(tr(var.units[0].0, var.units[0].1));
            }
            ui.add(egui::Label::new(egui::RichText::new(tr(var.ru, var.en)).small().weak()).wrap());
            ui.end_row();
        }
    });

    if bad.contains(&true) {
        ui.label(
            egui::RichText::new(tr("Здесь нужно число (не отрицательное, если это масса, время…).", "A number is needed here (not negative for mass, time…)."))
                .small()
                .color(egui::Color32::from_rgb(255, 130, 110)),
        );
    }
    if let Some(i) = solved.conflict {
        ui.label(
            egui::RichText::new(format!(
                "{}: {}",
                tr("Данные противоречат друг другу", "The values contradict each other"),
                localize(topic.rules[i].text)
            ))
            .small()
            .color(egui::Color32::from_rgb(255, 130, 110)),
        );
    }

    // Solution: step by step, in SI.
    let lines: Vec<String> = solved
        .steps
        .iter()
        .map(|s| {
            let line = |i: usize| {
                let u = topic.vars[i].units[0];
                let v = show(solved.values[i].unwrap_or(0.0));
                let u = tr(u.0, u.1);
                if u.is_empty() || u == "°" { format!("{v}{u}") } else { format!("{v} {u}") }
            };
            match s {
                Step::Rule(r) => {
                    let r = &topic.rules[*r];
                    // "sin α = …": the right side is not the angle itself, so it is written separately.
                    if r.text.starts_with(topic.vars[r.out].sym) {
                        format!("{} = {}", localize(r.text), line(r.out))
                    } else {
                        format!("{},  {} = {}", localize(r.text), localize(topic.vars[r.out].sym), line(r.out))
                    }
                }
                Step::Default(i) => {
                    format!("{} = {}  ({})", localize(topic.vars[*i].sym), line(*i), tr("не задано", "not given"))
                }
            }
        })
        .collect();
    if !lines.is_empty() {
        ui.add_space(4.0);
        ui.label(spaced_title(tr("Решение", "Solution")).size(12.0).color(ACCENT));
        for l in &lines {
            ui.label(egui::RichText::new(l).monospace().size(12.5).color(egui::Color32::from_gray(205)));
        }
    }
    if !given.iter().all(Option::is_none) && solved.values.iter().any(Option::is_none) {
        ui.label(egui::RichText::new(tr("Чтобы найти остальное, нужно ещё одно число.", "One more value is needed to find the rest.")).small().weak());
    }

    ui.add_space(6.0);
    let mut out = None;
    ui.horizontal(|ui| {
        let scene = topic
            .scene
            .and_then(|f| f(&solved.values))
            .filter(|q| solved.conflict.is_none() && crate::problem::solve::solve(q).is_ok());
        if topic.scene.is_some() {
            let b = egui::Button::new(
                egui::RichText::new(tr("Показать в 3D", "Show in 3D")).color(egui::Color32::WHITE),
            )
            .fill(ACCENT.gamma_multiply(0.85));
            if ui.add_enabled(scene.is_some(), b).clicked() {
                out = scene;
            }
        }
        if ui.add_enabled(!lines.is_empty(), egui::Button::new(tr("Копировать", "Copy"))).clicked() {
            let mut text: Vec<String> = given
                .iter()
                .enumerate()
                .filter_map(|(i, v)| {
                    let (v, u) = ((*v)?, topic.vars[i].units[0]);
                    Some(format!("{} = {} {}", localize(topic.vars[i].sym), show(v), tr(u.0, u.1)).trim_end().to_string())
                })
                .collect();
            text.push(String::new());
            text.extend(lines.iter().cloned());
            ui.ctx().copy_text(text.join("\n"));
        }
        if ui.button(tr("Очистить", "Clear")).clicked() {
            for (text, _) in fields.iter_mut() {
                text.clear();
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(topic: usize, given: &[(usize, f64)]) -> Solved {
        let t = &TOPICS[topic];
        let mut g = vec![None; t.vars.len()];
        for &(i, v) in given {
            g[i] = Some(v);
        }
        solve(t, &g)
    }

    #[track_caller]
    fn near(s: &Solved, i: usize, want: f64) {
        let got = s.values[i].unwrap_or(f64::NAN);
        assert!((got - want).abs() <= 1e-3 * want.abs().max(1.0), "[{i}] = {got}, ждали {want}");
        assert!(s.conflict.is_none(), "ложное противоречие {:?}", s.conflict);
    }

    #[test]
    fn rules_use_only_declared_inputs() {
        for t in TOPICS {
            for r in t.rules {
                assert!(!r.need.contains(&r.out), "{}", r.text);
                // Undeclared quantities = NaN: if a formula reads them, the answer becomes NaN.
                let mut x = vec![f64::NAN; t.vars.len()];
                for (k, &i) in r.need.iter().enumerate() {
                    x[i] = 0.31 + 0.17 * k as f64;
                }
                let full: Vec<f64> = (0..x.len()).map(|i| if x[i].is_nan() { 7.0 } else { x[i] }).collect();
                assert_eq!((r.f)(&x).is_nan(), (r.f)(&full).is_nan(), "{}: {}", t.en, r.text);
            }
        }
    }

    /// Full solution -> take any two to four quantities -> the answer must match or
    /// stay incomplete, but never be wrong.
    #[test]
    fn any_subset_agrees() {
        let full: [(usize, &[(usize, f64)]); 10] = [
            (0, &[(0, 3.0), (2, 2.0), (3, 4.0)]),
            (1, &[(0, 12.0), (1, 20.0), (2, 3.0)]),
            (7, &[(0, 2.0), (1, 3.0), (2, 1.0), (3, -1.0)]),
            (2, &[(0, 50.0), (1, 5.0), (2, 0.2)]),
            (3, &[(0, 30.0), (1, 6.0), (3, 0.2), (5, 2.0)]),
            (4, &[(0, 2.0), (1, 3.0), (2, 5.0)]),
            (5, &[(0, 10.0), (1, 5.0), (2, 60.0), (4, 2.0)]),
            (6, &[(0, 2.0), (1, 3.0), (2, 1.0), (3, -1.0)]),
            (8, &[(0, 2.0), (1, 4.0), (6, 3.0)]),
            (9, &[(0, 100.0), (1, 0.1), (4, 1.0)]),
        ];
        for (topic, given) in full {
            let base = run(topic, given);
            let n = base.values.len();
            assert!(base.values.iter().all(Option::is_some), "тема {topic}: неполное решение");
            for mask in 1u32..(1 << n) {
                let sub: Vec<(usize, f64)> =
                    (0..n).filter(|i| mask >> i & 1 == 1).map(|i| (i, base.values[i].unwrap())).collect();
                let s = run(topic, &sub);
                assert!(s.conflict.is_none(), "тема {topic}, дано {sub:?}: ложное противоречие");
                // With defaults (v₀ = 0…) the answer may legitimately differ, so compare only without them.
                if s.steps.iter().any(|s| matches!(s, Step::Default(i) if TOPICS[topic].vars[*i].sym != "g")) {
                    continue;
                }
                for i in 0..n {
                    if let (Some(a), Some(b)) = (s.values[i], base.values[i]) {
                        assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "тема {topic}, дано {sub:?}: [{i}] {a} ≠ {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn motion() {
        // Scooter: 0 -> 15 m/s in 10 s.
        let s = run(0, &[(1, 15.0), (3, 10.0)]);
        near(&s, 2, 1.5);
        near(&s, 4, 75.0);
        // Braking: from 10 m/s to a stop over 25 m.
        let s = run(0, &[(0, 10.0), (1, 0.0), (4, 25.0)]);
        near(&s, 2, -2.0);
        near(&s, 3, 5.0);
        // Thrown up at 5 m/s, lands 20 m lower: the negative root is needed.
        let s = run(0, &[(0, 5.0), (2, -9.81), (4, -20.0)]);
        near(&s, 3, 2.5917);
        // Uniform motion.
        near(&run(0, &[(0, 5.0), (2, 0.0), (4, 20.0)]), 3, 4.0);
    }

    #[test]
    fn throws() {
        let s = run(1, &[(2, 20.0)]);
        near(&s, 4, 2.0193);
        near(&s, 7, 19.809);
        let s = run(1, &[(0, 8.0), (1, 40.0), (2, 3.0)]);
        near(&s, 5, 8.982);
        near(&run(1, &[(0, 8.0), (1, 40.0)]), 6, 1.3477);
        near(&run(1, &[(1, 45.0), (5, 40.0)]), 0, 19.809); // h = 0
        near(&run(1, &[(2, 10.0), (5, 5.0)]), 0, 3.5018); // horizontally
        near(&run(1, &[(4, 2.0)]), 2, 19.62);
        near(&run(1, &[(0, 20.0), (5, 30.0)]), 1, 23.68); // the smaller of two angles
        near(&run(1, &[(0, 0.0), (2, 10.0), (3, 1.62)]), 4, 3.5136); // Moon
    }

    #[test]
    fn forces_and_collisions() {
        near(&run(2, &[(0, 20.0), (1, 5.0), (2, 0.2)]), 6, 2.038);
        near(&run(2, &[(0, 20.0), (1, 5.0)]), 6, 4.0);
        near(&run(2, &[(0, 5.0), (1, 5.0), (2, 0.2)]), 6, 0.0); // static friction
        near(&run(3, &[(0, 30.0), (1, 6.0), (3, 0.2)]), 7, 1.9348);
        near(&run(6, &[(0, 2.0), (1, 3.0), (2, 1.0)]), 4, 2.0);
        let s = run(7, &[(0, 1.0), (1, 4.0), (2, 3.0), (3, -2.0)]);
        near(&s, 4, -5.0);
        near(&s, 5, 1.0);
    }

    #[test]
    fn conflicts_and_numbers() {
        assert!(run(0, &[(0, 0.0), (1, 15.0), (2, 1.0), (3, 10.0)]).conflict.is_some());
        assert!(run(2, &[(0, 10.0), (1, 5.0), (6, 9.0)]).conflict.is_some());
        assert_eq!(number(" 2,5 "), Some(2.5));
        assert_eq!(number("3/4"), Some(0.75));
        assert_eq!(number("−5"), Some(-5.0));
        assert_eq!(number("1/0"), None);
        assert_eq!(number("abc"), None);
        assert_eq!(show(2.038), "2.038");
        assert_eq!(show(19.80909), "19.81");
        assert_eq!(show(1500.0), "1500");
        assert_eq!(show(0.0125), "0.0125");
    }
}
