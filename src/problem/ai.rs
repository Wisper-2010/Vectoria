//! An LLM parses the problem statement.
//!
//! Any model with an OpenAI-compatible API works: DeepSeek, Gemini, Grok,
//! OpenRouter, a local Ollama (free, no key) or a custom URL.
//! The key and model are set in Settings; the key is stored only in settings.cfg on
//! this computer and is sent only to the chosen provider.
//!
//! The LLM does ONLY the parsing: text -> quantities in SI (`Quantities`), what to
//! find and which object. Solution, scene and check are the same formulas and
//! simulation, so the model cannot "make up" the answer: it is computed and
//! verified. If the model fails, the problem is parsed by rules.

use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use serde::Deserialize;

use super::parse::{ObjectKind, Quantities, Want};
use crate::i18n::tr;

/// Who parses the statement. Off - no LLM, by the rules in parse.rs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Off,
    DeepSeek,
    Gemini,
    Grok,
    OpenRouter,
    Ollama,
    Custom,
}

/// Order in the settings list.
pub const PROVIDERS: [Provider; 7] = [
    Provider::Off,
    Provider::DeepSeek,
    Provider::Gemini,
    Provider::Grok,
    Provider::OpenRouter,
    Provider::Ollama,
    Provider::Custom,
];

impl Provider {
    /// Name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Provider::Off => "off",
            Provider::DeepSeek => "deepseek",
            Provider::Gemini => "gemini",
            Provider::Grok => "grok",
            Provider::OpenRouter => "openrouter",
            Provider::Ollama => "ollama",
            Provider::Custom => "custom",
        }
    }

    /// The reverse: name from the file -> provider (unknown - off).
    pub fn from_key(s: &str) -> Self {
        PROVIDERS.into_iter().find(|p| p.key() == s).unwrap_or(Provider::Off)
    }

    /// Name shown to the user.
    pub fn name(self) -> &'static str {
        match self {
            Provider::Off => tr("выкл (по правилам)", "off (rules)"),
            Provider::DeepSeek => "DeepSeek",
            Provider::Gemini => "Gemini",
            Provider::Grok => "Grok",
            Provider::OpenRouter => "OpenRouter",
            Provider::Ollama => tr("Ollama (локально)", "Ollama (local)"),
            Provider::Custom => tr("свой адрес", "custom URL"),
        }
    }

    /// Default chat/completions address.
    pub fn url(self) -> &'static str {
        match self {
            Provider::DeepSeek => "https://api.deepseek.com/chat/completions",
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
            Provider::Grok => "https://api.x.ai/v1/chat/completions",
            Provider::OpenRouter => "https://openrouter.ai/api/v1/chat/completions",
            Provider::Ollama => "http://localhost:11434/v1/chat/completions",
            Provider::Off | Provider::Custom => "",
        }
    }

    /// Default model (can be changed in the settings).
    pub fn model(self) -> &'static str {
        match self {
            Provider::DeepSeek => "deepseek-chat",
            Provider::Gemini => "gemini-2.5-flash",
            Provider::Grok => "grok-3-mini",
            Provider::OpenRouter => "deepseek/deepseek-chat",
            Provider::Ollama => "qwen2.5:7b",
            Provider::Off | Provider::Custom => "",
        }
    }

    /// Whether an API key is needed (a local Ollama needs none).
    pub fn needs_key(self) -> bool {
        !matches!(self, Provider::Off | Provider::Ollama)
    }

    /// Where to get a key: a hint in the settings.
    pub fn key_hint(self) -> &'static str {
        match self {
            Provider::DeepSeek => "platform.deepseek.com → API keys",
            Provider::Gemini => "aistudio.google.com → Get API key",
            Provider::Grok => "console.x.ai → API keys",
            Provider::OpenRouter => "openrouter.ai → Keys",
            Provider::Ollama => tr("ollama.com — установить, затем: ollama pull qwen2.5:7b", "ollama.com — install it, then: ollama pull qwen2.5:7b"),
            _ => "",
        }
    }
}

/// Ready request settings (from Settings).
#[derive(Clone)]
pub struct AiConfig {
    pub provider: Provider,
    pub url: String,
    pub key: String,
    pub model: String,
}

/// A running request: the worker thread will put the result here.
#[derive(Resource, Default)]
pub struct AiJob {
    /// Which text was sent and to whom; None - no request.
    pub running: Option<(String, Provider)>,
    slot: Arc<Mutex<Option<Result<Quantities, String>>>>,
}

/// Registers the system that receives LLM replies.
pub struct AiPlugin;

impl Plugin for AiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AiJob>().add_systems(Update, collect);
    }
}

/// Solve the text: with the LLM if it is enabled, otherwise by rules.
pub struct SolveText(pub String);

impl Command for SolveText {
    type Out = ();

    fn apply(self, world: &mut World) {
        let cfg = world.resource::<crate::menu::Settings>().ai_config();
        let Some(cfg) = cfg else {
            world.resource_mut::<super::ProblemText>().note = None;
            super::BuildProblem(self.0).apply(world);
            return;
        };
        let mut job = world.resource_mut::<AiJob>();
        if job.running.is_some() {
            return; // already thinking
        }
        job.running = Some((self.0.clone(), cfg.provider));
        let slot = job.slot.clone();
        {
            let mut pt = world.resource_mut::<super::ProblemText>();
            pt.error = None;
            pt.note = None;
            pt.thinking = Some(cfg.provider.name());
        }
        // The network runs in a separate thread: a reply takes seconds, and frames must not freeze.
        std::thread::spawn(move || {
            let r = ask(&cfg, &self.0);
            *slot.lock().unwrap() = Some(r);
        });
    }
}

/// A reply arrived - build the scene; an error - parse by rules with a note.
fn collect(mut commands: Commands, mut job: ResMut<AiJob>, mut text: ResMut<super::ProblemText>) {
    let Some((src, provider)) = job.running.clone() else { return };
    let Some(result) = job.slot.lock().unwrap().take() else { return };
    job.running = None;
    text.thinking = None;
    match result {
        Ok(q) => {
            text.note = Some(format!("{} {}", tr("Условие разобрала нейросеть", "Parsed by"), provider.name()));
            commands.queue(super::BuildFromQuantities(q));
        }
        Err(e) => {
            warn!("нейросеть: {e}");
            text.note = Some(format!(
                "{} {}: {e}. {}",
                provider.name(),
                tr("не ответила", "failed"),
                tr("Разобрано по правилам.", "Parsed by rules.")
            ));
            commands.queue(super::BuildProblem(src));
        }
    }
}

/// Instructions for the model. The LLM does NOT solve the problem: it only finds
/// quantities in the text and converts them to SI. The formulas in solve.rs do the
/// math, so the answer can always be checked and the model cannot invent it.
const SYSTEM: &str = r#"You extract physics quantities from a school mechanics problem (Russian or English).
Reply with ONE json object only, no prose. Convert every value to SI (kg, m, s, m/s, m/s², N). Omit unknown fields.
Fields:
 "mass": kg, "v0": initial speed m/s, "v1": final speed m/s, "time": s, "height": m (start height above ground),
 "distance": m, "angle": degrees above horizontal, "force": applied/traction force N, "accel": m/s²,
 "mu": friction coefficient, "gravity": m/s² only if not Earth, "gravity_place": e.g. "Луна" / "Moon",
 "horizontal": true if thrown horizontally,
 "collision": true if two bodies collide (then "mass" and "v0" are body 1, "mass2" and "v2" body 2 before the impact; v2 = 0 if at rest), "elastic": true for an elastic impact (false — they stick / move together), "towards": true if body 2 moves towards body 1,
 "incline": true if the body is on an inclined plane / slope (then "angle" is the slope angle, "distance" the length along the slope, "height" the slope height),
 "find": one of "force","accel","time","distance","speed","max_height",
 "object": one of "block","scooter","car","sled","puck","ball","stone" (what the body is),
 "conversions": list of {"symbol": one of "m","m₂","v₀","v","t","h","s","F", "original": value with unit exactly as in the text, "si": value with SI unit} for every value whose unit was NOT SI,
 "unsupported": short reason in the problem's language if it is not one of: acceleration under a force, force → acceleration, free fall, projectile throw, braking by friction, sliding down an inclined plane, a head-on collision of two bodies.
Rules: "starts from rest"/"трогается с места"/"разгоняется" → v0 = 0. Braking to a stop → v1 = 0. Speed reached ("до 54 км/ч") is v1.
Example: "Автомобиль массой 1,5 т разгоняется до 72 км/ч за 8 с. Найдите силу." →
{"mass":1500,"v0":0,"v1":20,"time":8,"find":"force","object":"car","conversions":[{"symbol":"m","original":"1,5 т","si":"1500 кг"},{"symbol":"v","original":"72 км/ч","si":"20 м/с"}]}"#;

/// The model's reply (JSON). Any field may be missing.
#[derive(Deserialize, Default)]
#[serde(default)]
struct AiAnswer {
    mass: Option<f32>,
    v0: Option<f32>,
    v1: Option<f32>,
    time: Option<f32>,
    height: Option<f32>,
    distance: Option<f32>,
    angle: Option<f32>,
    force: Option<f32>,
    accel: Option<f32>,
    mu: Option<f32>,
    gravity: Option<f32>,
    gravity_place: Option<String>,
    horizontal: Option<bool>,
    incline: Option<bool>,
    collision: Option<bool>,
    elastic: Option<bool>,
    towards: Option<bool>,
    mass2: Option<f32>,
    v2: Option<f32>,
    find: Option<String>,
    object: Option<String>,
    conversions: Vec<Conversion>,
    unsupported: Option<String>,
}

/// Unit conversion: symbol, as in the statement, in SI.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Conversion {
    symbol: String,
    original: String,
    si: String,
}

/// Request to the model (blocking, called in a separate thread).
fn ask(cfg: &AiConfig, text: &str) -> Result<Quantities, String> {
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(45)).build();
    let body = |json_mode: bool| {
        let mut b = serde_json::json!({
            "model": cfg.model,
            "temperature": 0,
            "messages": [
                {"role": "system", "content": SYSTEM},
                {"role": "user", "content": text},
            ],
        });
        if json_mode {
            b["response_format"] = serde_json::json!({"type": "json_object"});
        }
        b
    };
    let send = |json_mode: bool| {
        let mut req = agent.post(&cfg.url).set("Content-Type", "application/json");
        if !cfg.key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", cfg.key));
        }
        req.send_json(body(json_mode))
    };
    // Not all providers know response_format: on a 400 retry without it.
    let resp = match send(true) {
        Err(ureq::Error::Status(400, _)) => send(false),
        r => r,
    };
    let resp = resp.map_err(|e| match e {
        ureq::Error::Status(401 | 403, _) => tr("неверный или пустой ключ", "invalid or missing key").to_string(),
        ureq::Error::Status(402, _) => tr("на счёте провайдера нет денег", "no credit on the account").to_string(),
        ureq::Error::Status(429, _) => tr("слишком много запросов, подожди", "rate limited").to_string(),
        ureq::Error::Status(code, r) => {
            let msg = r.into_string().unwrap_or_default();
            format!("HTTP {code} {}", msg.chars().take(160).collect::<String>())
        }
        ureq::Error::Transport(t) => format!("{} ({t})", tr("нет связи", "no connection")),
    })?;
    let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
    let content = v["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| tr("пустой ответ", "empty reply").to_string())?;
    // The reply may be wrapped in ```json … ```: take everything from the first { to the last }.
    let json = match (content.find('{'), content.rfind('}')) {
        (Some(a), Some(b)) if b > a => &content[a..=b],
        _ => return Err(tr("ответ не JSON", "reply is not JSON").into()),
    };
    let a: AiAnswer = serde_json::from_str(json).map_err(|e| format!("JSON: {e}"))?;
    if let Some(reason) = a.unsupported.as_ref().filter(|r| !r.trim().is_empty()) {
        return Err(reason.clone());
    }
    Ok(to_quantities(a))
}

/// Model reply -> problem quantities. The model is not trusted: infinities,
/// negative masses and unknown symbols are discarded.
fn to_quantities(a: AiAnswer) -> Quantities {
    let symbol = |s: &str| -> Option<&'static str> {
        Some(match s {
            "m" => "m",
            "m₂" | "m2" => "m₂",
            "v₀" | "v0" => "v₀",
            "v" | "v1" => "v",
            "t" => "t",
            "h" => "h",
            "s" => "s",
            "F" => "F",
            _ => return None,
        })
    };
    // Only finite numbers ≥ 0.
    let pos = |x: Option<f32>| x.filter(|v| v.is_finite() && *v >= 0.0);
    Quantities {
        mass: pos(a.mass).filter(|m| *m > 0.0),
        v0: pos(a.v0),
        v1: if a.collision == Some(true) { pos(a.v2) } else { pos(a.v1) },
        time: pos(a.time),
        height: pos(a.height),
        distance: pos(a.distance),
        angle: a.angle.filter(|x| x.is_finite() && (-90.0..=90.0).contains(x)),
        force: pos(a.force),
        accel: a.accel.filter(|x| x.is_finite()),
        mu: pos(a.mu),
        gravity: pos(a.gravity).map(|g| (a.gravity_place.unwrap_or_else(|| "по условию".into()), g)),
        conversions: a
            .conversions
            .into_iter()
            .filter_map(|c| Some((symbol(&c.symbol)?, c.original, c.si)))
            .collect(),
        object: match a.object.as_deref() {
            Some("scooter") => ObjectKind::Scooter,
            Some("car") => ObjectKind::Car,
            Some("sled") => ObjectKind::Sled,
            Some("puck") => ObjectKind::Puck,
            Some("ball") => ObjectKind::Ball,
            Some("stone") => ObjectKind::Stone,
            _ => ObjectKind::Block,
        },
        want: match a.find.as_deref() {
            Some("force") => Want::Force,
            Some("accel") => Want::Accel,
            Some("time") => Want::Time,
            Some("distance") => Want::Distance,
            Some("speed") => Want::Speed,
            Some("max_height") => Want::MaxHeight,
            _ => Want::Unknown,
        },
        from_rest: a.v0 == Some(0.0),
        horizontal: a.horizontal.unwrap_or(false),
        incline: a.incline.unwrap_or(false),
        collision: a.collision.unwrap_or(false),
        elastic: a.elastic.unwrap_or(false),
        towards: a.towards.unwrap_or(false),
        mass2: pos(a.mass2).filter(|m| *m > 0.0),
    }
}

/// Test parsing for the self-test: JSON as if from a model -> quantities.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_example() {
        let a: AiAnswer = serde_json::from_str(
            r#"{"mass":1500,"v0":0,"v1":20,"time":8,"find":"force","object":"car",
               "conversions":[{"symbol":"m","original":"1,5 т","si":"1500 кг"}]}"#,
        )
        .unwrap();
        let q = to_quantities(a);
        assert_eq!(q.mass, Some(1500.0));
        assert_eq!(q.object, ObjectKind::Car);
        assert_eq!(q.want, Want::Force);
        assert_eq!(q.conversions[0].0, "m");
        let sc = super::super::solve::solve(&q).unwrap();
        assert!(sc.answer.contains("3750"));
    }

    #[test]
    fn no_server_is_an_error() {
        let cfg = AiConfig {
            provider: Provider::Ollama,
            url: "http://127.0.0.1:9/v1/chat/completions".into(),
            key: String::new(),
            model: "x".into(),
        };
        let e = ask(&cfg, "Камень падает с высоты 20 м.").unwrap_err();
        assert!(e.contains("нет связи") || e.contains("no connection"), "{e}");
    }
}
