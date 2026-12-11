//! Parsing the problem text: numbers with units -> quantities in SI.
//!
//! Without an LLM, by rules, so it is predictable and testable:
//!   1. find numbers ("54", "0,3", "2.5") and the unit right after them ("km/h", "°");
//!   2. the unit tells the quantity (kg -> mass, m/s -> speed…);
//!   3. the words BEFORE the number refine its role ("from a height of 20 m" -> height,
//!      "accelerates to 54 km/h" -> final speed, "coefficient of friction 0.3" -> μ);
//!   4. the question ("find the force") tells what to find.
//!
//! An LLM (ai.rs) fills the same `Quantities` structure, so everything after it
//! (solution, scene, check) stays the same.

/// What the problem asks to find.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Want {
    #[default]
    Unknown,
    Force,
    Accel,
    Time,
    Distance,
    Speed,
    MaxHeight,
}

/// Object from the statement. Physically it is still a cube or a ball (that is what
/// is compared with the formulas), but a recognisable model is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ObjectKind {
    #[default]
    Block,
    Scooter,
    Car,
    Sled,
    Puck,
    Ball,
    Stone,
}

impl ObjectKind {
    /// Words in the statement -> object (by word stems, RU and EN).
    fn detect(lower: &str) -> Self {
        let has = |ws: &[&str]| ws.iter().any(|w| lower.contains(w));
        if has(&["самокат", "scooter", "мотоцикл", "велосипед", "bike", "motorcycle"]) {
            ObjectKind::Scooter
        } else if has(&["автомобил", "машин", "автобус", "грузовик", "car ", "car.", "car,", "truck", "bus"]) {
            ObjectKind::Car
        } else if has(&["санк", "сани", "sled", "sledge"]) {
            ObjectKind::Sled
        } else if has(&["шайб", "puck"]) {
            ObjectKind::Puck
        } else if has(&["мяч", "шар", "ball"]) {
            ObjectKind::Ball
        } else if has(&["камен", "камн", "stone", "rock", "сосульк", "icicle"]) {
            ObjectKind::Stone
        } else {
            ObjectKind::Block
        }
    }

    /// Name of the object in the current language.
    pub fn name(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            ObjectKind::Block => tr("тело", "body"),
            ObjectKind::Scooter => tr("самокат", "scooter"),
            ObjectKind::Car => tr("автомобиль", "car"),
            ObjectKind::Sled => tr("санки", "sled"),
            ObjectKind::Puck => tr("шайба", "puck"),
            ObjectKind::Ball => tr("мяч", "ball"),
            ObjectKind::Stone => tr("камень", "stone"),
        }
    }
}

/// Everything understood from the statement, in SI. None - not in the text.
#[derive(Debug, Clone, Default)]
pub struct Quantities {
    pub mass: Option<f32>,
    /// Initial speed, m/s.
    pub v0: Option<f32>,
    /// Final speed, m/s.
    pub v1: Option<f32>,
    pub time: Option<f32>,
    pub height: Option<f32>,
    pub distance: Option<f32>,
    /// Angle above the horizon, °.
    pub angle: Option<f32>,
    pub force: Option<f32>,
    pub accel: Option<f32>,
    pub mu: Option<f32>,
    /// Gravitational acceleration and the place ("on the Moon"), if given.
    pub gravity: Option<(String, f32)>,
    /// Conversions to SI: (symbol, as in the statement, in SI), e.g. ("v", "54 km/h", "15 m/s").
    pub conversions: Vec<(&'static str, String, String)>,
    /// What the problem is about: which 3D object to draw.
    pub object: ObjectKind,
    pub want: Want,
    /// "accelerates", "from rest": the initial speed is 0.
    pub from_rest: bool,
    /// "horizontally": the angle is 0.
    pub horizontal: bool,
    /// The body is on an inclined plane (the angle is the slope of the plane).
    pub incline: bool,
    /// Collision of two bodies.
    pub collision: bool,
    /// The impact is elastic (otherwise inelastic: the bodies move together).
    pub elastic: bool,
    /// Mass of the second body, kg.
    pub mass2: Option<f32>,
    /// The second body moves towards the first one.
    pub towards: bool,
}

/// A number from the text; a comma works as a decimal point.
fn num(s: &str) -> Option<f32> {
    s.replace(',', ".").parse().ok()
}

/// The last `n` characters before a position (by characters, not bytes).
fn before(chars: &[char], i: usize, n: usize) -> String {
    chars[i.saturating_sub(n)..i].iter().collect()
}

/// Rule-based parsing without an LLM: keywords and numbers with units.
pub fn parse(text: &str) -> Quantities {
    let lower = text.to_lowercase();
    let chars: Vec<char> = lower.chars().collect();
    let mut q = Quantities {
        from_rest: [
            "разгон", "покоя", "трогается", "начинает движение", "без начальной",
            "from rest", "starts moving", "starts from", "accelerates",
        ]
            .iter()
            .any(|w| lower.contains(w)),
        horizontal: (lower.contains("горизонтальн") && !lower.contains("к горизонту"))
            || lower.contains("horizontally"),
        object: ObjectKind::detect(&lower),
        collision: ["столкн", "сталкив", "удар", "соударен", "collid", "collision", "hits ", "impact"]
            .iter()
            .any(|w| lower.contains(w)),
        elastic: (lower.contains("упруг") && !lower.contains("неупруг"))
            || (lower.contains("elastic") && !lower.contains("inelastic")),
        towards: ["навстречу", "towards", "toward each", "opposite direction"].iter().any(|w| lower.contains(w)),
        incline: ["наклонн", "склон", "горк", "уклон", "incline", "slope", "ramp"]
            .iter()
            .any(|w| lower.contains(w)),
        ..Default::default()
    };

    for (word, name, g) in [
        ("лун", "Луна", 1.62),
        ("moon", "Луна", 1.62),
        ("марс", "Марс", 3.71),
        ("mars", "Марс", 3.71),
        ("юпитер", "Юпитер", 24.79),
        ("jupiter", "Юпитер", 24.79),
    ] {
        if lower.contains(word) {
            q.gravity = Some((name.into(), g));
        }
    }

    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // A number, possibly fractional: 0,3 / 2.5
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i + 1 < chars.len() && (chars[i] == ',' || chars[i] == '.') && chars[i + 1].is_ascii_digit() {
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
        }
        let raw: String = chars[start..i].iter().collect();
        let Some(value) = num(&raw) else { continue };

        // The unit comes right after the number (a space is allowed): "54 km/h", "30°".
        let mut j = i;
        while j < chars.len() && chars[j] == ' ' {
            j += 1;
        }
        let ustart = j;
        while j < chars.len() && !chars[j].is_whitespace() && !",;:!?()".contains(chars[j]) {
            j += 1;
        }
        let unit: String = chars[ustart..j].iter().collect::<String>().trim_end_matches('.').to_string();
        let ctx = before(&chars, start, 32);
        classify(&mut q, value, &raw, &unit, &ctx);
        i = j.max(i);
    }

    if q.from_rest && q.v0.is_none() {
        q.v0 = Some(0.0);
    }
    if ["тормоз", "останов", "brak", "stop"].iter().any(|w| lower.contains(w)) && q.v1.is_none() {
        q.v1 = Some(0.0);
    }
    q.want = detect_want(&lower);
    q
}

/// Number with a unit -> quantity. The unit tells WHAT it is (kg - mass), and the
/// nearby words (`ctx`) tell which one exactly: initial or final speed.
fn classify(q: &mut Quantities, v: f32, raw: &str, unit: &str, ctx: &str) {
    let u = unit;
    let pair = |si: f32, si_unit: &str| (format!("{raw} {u}"), format!("{} {si_unit}", super::solve::fmt(si)));
    // Convert to SI and remember the "before -> after" record for the Given section.
    let convert = |q: &mut Quantities, key: &'static str, si: f32, si_unit: &str| {
        q.conversions.push((key, pair(si, si_unit).0, pair(si, si_unit).1));
        si
    };
    match u {
        "кг" | "kg" => set_mass(q, v, None),
        "г" | "гр" | "грамм" | "граммов" | "g" | "gram" | "grams" => {
            set_mass(q, v / 1000.0, Some(pair(v / 1000.0, "кг")))
        }
        _ if u == "т" || u.starts_with("тонн") || u == "t" || u.starts_with("ton") => {
            set_mass(q, v * 1000.0, Some(pair(v * 1000.0, "кг")))
        }
        "км/ч" | "km/h" | "kmh" | "kph" => {
            let si = v / 3.6;
            let key = set_speed(q, si, ctx);
            let (o, s) = pair(si, "м/с");
            q.conversions.push((key, o, s));
        }
        "м/с" | "m/s" => {
            set_speed(q, v, ctx);
        }
        "м/с²" | "м/с2" | "м/с^2" | "m/s²" | "m/s2" | "m/s^2" => {
            if ctx.trim_end().ends_with("g =") || ctx.trim_end().ends_with("g=") {
                q.gravity = Some(("по условию".into(), v));
            } else {
                q.accel = Some(v);
            }
        }
        _ if u == "с" || u.starts_with("сек") || u == "s" || u.starts_with("sec") => q.time = Some(v),
        _ if u.starts_with("мин") || u.starts_with("min") => q.time = Some(convert(q, "t", v * 60.0, "с")),
        _ if u == "ч" || u.starts_with("час") || u == "h" || u.starts_with("hour") => {
            q.time = Some(convert(q, "t", v * 3600.0, "с"))
        }
        _ if u == "м" || u.starts_with("метр") || u == "m" || u.starts_with("met") => {
            set_length(q, v, ctx);
        }
        _ if u == "км" || u.starts_with("километр") || u == "km" || u.starts_with("kilomet") => {
            let key = set_length(q, v * 1000.0, ctx);
            let (o, s) = pair(v * 1000.0, "м");
            q.conversions.push((key, o, s));
        }
        "см" | "cm" => {
            let key = set_length(q, v / 100.0, ctx);
            let (o, s) = pair(v / 100.0, "м");
            q.conversions.push((key, o, s));
        }
        _ if u.starts_with('°') || u.starts_with("град") || u.starts_with("deg") => q.angle = Some(v),
        _ if u == "н" || u.starts_with("ньютон") || u == "n" || u.starts_with("newton") => q.force = Some(v),
        "кн" | "kn" => q.force = Some(convert(q, "F", v * 1000.0, "Н")),
        _ => {
            // A dimensionless number after the word "friction" / "μ" is the friction coefficient.
            if ctx.contains("трени")
                || ctx.contains('μ')
                || ctx.contains("мю")
                || ctx.contains("friction")
                || ctx.contains("mu ")
                || ctx.contains("mu=")
            {
                q.mu = Some(v);
            } else if ctx.trim_end().ends_with("g =") || ctx.trim_end().ends_with("g=") {
                q.gravity = Some(("по условию".into(), v));
            }
        }
    }
}

/// The first mass is m, the second is m₂ (collisions). conv - conversion to SI.
fn set_mass(q: &mut Quantities, v: f32, conv: Option<(String, String)>) {
    let key = if q.mass.is_none() {
        q.mass = Some(v);
        "m"
    } else {
        q.mass2 = Some(v);
        "m₂"
    };
    if let Some((o, s)) = conv {
        q.conversions.push((key, o, s));
    }
}

/// Returns the symbol the speed was stored under: "v₀" or "v".
fn set_speed(q: &mut Quantities, v: f32, ctx: &str) -> &'static str {
    // "accelerates TO 54 km/h", "reaches 15 m/s", "final speed" - the final one.
    let is_final = ctx.ends_with("до ")
        || ctx.contains("достиг")
        || ctx.contains("конечн")
        || ctx.contains("набира")
        || (ctx.contains(" до ") && !ctx.contains("со скорост"))
        || ctx.ends_with(" to ")
        || ctx.contains("reach")
        || ctx.contains("final")
        || ctx.contains("gains");
    if is_final {
        q.v1 = Some(v);
        "v"
    } else if q.v0.is_none() {
        q.v0 = Some(v);
        "v₀"
    } else {
        q.v1 = Some(v);
        "v"
    }
}

/// Is a length in metres a height or a distance? Nearby words decide.
/// Returns the symbol of the quantity.
fn set_length(q: &mut Quantities, v: f32, ctx: &str) -> &'static str {
    if ctx.contains("высот") || ctx.contains("height") || ctx.contains("high") {
        q.height = Some(v);
        "h"
    } else {
        q.distance = Some(v);
        "s"
    }
}

/// What is asked, judged by the last question sentence.
fn detect_want(lower: &str) -> Want {
    let question = lower
        .split(['.', '!', '\n'])
        .filter(|s| {
            [
                "найд", "определ", "вычисл", "как", "сколько", "чему", "?",
                "find", "determine", "calculate", "how", "what",
            ]
            .iter()
            .any(|w| s.contains(w))
        })
        .last()
        .unwrap_or("");
    let has = |w: &str| question.contains(w);
    if has("сил") || has("force") {
        Want::Force
    } else if has("ускорен") || has("accelerat") {
        Want::Accel
    } else if has("дальност") || has("расстояни") || has("путь") || has("далеко")
        || has("range") || has("distance") || has("how far")
    {
        Want::Distance
    } else if (has("максимальн") && has("высот")) || has("на какую высоту")
        || has("max") && has("height") || has("how high")
    {
        Want::MaxHeight
    } else if has("врем") || has("сколько секунд") || has("как долго") || has("time") || has("how long") {
        Want::Time
    } else if has("скорост") || has("speed") || has("velocity") {
        Want::Speed
    } else {
        Want::Unknown
    }
}
