//! Interface language: English (default), French, Russian, Japanese, Korean,
//! Chinese, Armenian.
//!
//! Russian and English are written right where they are used:
//! `tr("Пауза", "Pause")`. The other languages live in the `src/lang/*.tsv` tables
//! (English string, tab, translation). No translation - English is shown;
//! the `every_string_is_translated` test finds missing strings.
//! The language is stored globally (atomically): dozens of UI functions need
//! strings, and passing a resource into each of them would be noise.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Interface languages. The order matches LANGS and the name tables below.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    En,
    Fr,
    Ru,
    Ja,
    Ko,
    Zh,
    Hy,
}

/// Order of the flags.
pub const LANGS: [Lang; 7] = [Lang::En, Lang::Fr, Lang::Ru, Lang::Ja, Lang::Ko, Lang::Zh, Lang::Hy];

impl Lang {
    /// Language code, used in the settings file and in src/lang/*.tsv names.
    pub fn code(self) -> &'static str {
        ["en", "fr", "ru", "ja", "ko", "zh", "hy"][self as usize]
    }

    /// The reverse: code -> language.
    pub fn from_code(code: &str) -> Option<Self> {
        LANGS.into_iter().find(|l| l.code() == code)
    }

    /// Flag tooltip. In Latin letters: fonts for other scripts are loaded only
    /// when their language is selected.
    pub fn name(self) -> &'static str {
        ["English", "Français", "Русский", "Japanese", "Korean", "Chinese", "Armenian"][self as usize]
    }

    /// Text of the translation table; embedded in the exe, no separate files needed.
    /// English and Russian are written right in the code.
    fn source(self) -> &'static str {
        match self {
            Lang::Fr => include_str!("lang/fr.tsv"),
            Lang::Ja => include_str!("lang/ja.tsv"),
            Lang::Ko => include_str!("lang/ko.tsv"),
            Lang::Zh => include_str!("lang/zh.tsv"),
            Lang::Hy => include_str!("lang/hy.tsv"),
            Lang::En | Lang::Ru => "",
        }
    }

    /// "English -> this language" table; parsed once.
    fn table(self) -> &'static HashMap<String, String> {
        static TABLES: [OnceLock<HashMap<String, String>>; LANGS.len()] = [const { OnceLock::new() }; LANGS.len()];
        TABLES[self as usize].get_or_init(|| {
            let un = |s: &str| s.replace("\\n", "\n");
            self.source().lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (un(k), un(v))).collect()
        })
    }

    /// All letters used in translations, to prepare them for the GPU in advance.
    pub fn letters(self) -> String {
        let set: std::collections::BTreeSet<char> =
            self.table().values().flat_map(|v| v.chars()).filter(|c| !c.is_ascii()).collect();
        set.into_iter().collect()
    }
}

/// Upper case for headings. The Armenian «և» has no capital form; «ԵՎ» is written instead.
pub fn upper(text: &str) -> String {
    text.replace('և', "եվ").to_uppercase()
}

/// Current language. Atomic: it is read from any thread without locks.
static LANG: AtomicU8 = AtomicU8::new(Lang::En as u8);

/// Change the interface language.
pub fn set_lang(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

/// Current language.
pub fn lang() -> Lang {
    LANGS[LANG.load(Ordering::Relaxed) as usize]
}

/// SI units: Cyrillic in Russian, Latin in English.
pub mod unit {
    use super::tr;
    pub fn m() -> &'static str { tr("м", "m") }
    pub fn s() -> &'static str { tr("с", "s") }
    pub fn kg() -> &'static str { tr("кг", "kg") }
    pub fn n() -> &'static str { tr("Н", "N") }
    pub fn j() -> &'static str { tr("Дж", "J") }
    pub fn mps() -> &'static str { tr("м/с", "m/s") }
    pub fn mps2() -> &'static str { tr("м/с²", "m/s²") }
}

/// Phrases of the problem solver (it writes in Russian) -> English.
/// Long phrases first, then units as separate words.
const PHRASES: &[(&str, &str)] = &[
    ("Разгон под действием силы", "Acceleration under a force"),
    ("Сила → ускорение", "Force → acceleration"),
    ("Свободное падение", "Free fall"),
    ("Горизонтальный бросок", "Horizontal throw"),
    ("Бросок под углом к горизонту", "Projectile at an angle"),
    ("Торможение трением", "Braking by friction"),
    ("Наклонная плоскость", "Inclined plane"),
    ("Упругий удар", "Elastic collision"),
    ("Неупругий удар", "Inelastic collision"),
    ("Закон сохранения импульса:", "Conservation of momentum:"),
    ("Удар упругий — сохраняется и кинетическая энергия:", "Elastic impact — kinetic energy is conserved too:"),
    ("до и после удара", "before and after the impact"),
    ("Удар неупругий — после удара тела движутся вместе:", "Inelastic impact — the bodies move together afterwards:"),
    ("Потери энергии:", "Energy lost:"),
    ("(в тепло и деформацию)", "(into heat and deformation)"),
    ("Нужна скорость хотя бы одного тела до удара.", "The speed of at least one body before the impact is needed."),
    ("Первое тело не догонит второе — удара не будет.", "The first body won't catch up with the second — no impact."),
    ("кг·м/с", "kg·m/s"),
    ("Eк", "KE"),
    ("Eп", "PE"),
    ("площадь под v(t)", "area under v(t)"),
    ("Вдоль склона: m·a = m·g·sin α − Fтр,   поперёк: N = m·g·cos α", "Along the slope: m·a = m·g·sin α − Ff,   across: N = m·g·cos α"),
    ("трение не указано — им пренебрегаем (μ = 0)", "no friction given — neglected (μ = 0)"),
    ("Тело не соскользнёт: tg α = ", "The body won't slide: tan α = "),
    (" — трение покоя удерживает его на склоне.", " — static friction holds it on the slope."),
    ("Угол наклона плоскости должен быть от 1° до 80°.", "The slope angle must be between 1° and 80°."),
    ("В невесомости тело со склона не соскользнёт — нужен g > 0.", "In zero g nothing slides down a slope — g > 0 is needed."),
    ("Склон длиннее 200 м — такую сцену не построить.", "A slope longer than 200 m is too big for a scene."),
    ("(II закон Ньютона)", "(Newton's 2nd law)"),
    ("сопротивлением воздуха пренебрегаем", "air resistance neglected"),
    ("(для показа)", "(for display)"),
    ("(масса сокращается)", "(mass cancels)"),
    (" не сдвинет тело: трение покоя μmg = ", " won't move the body: static friction μmg = "),
    (" не меньше.", " is not smaller."),
    ("Сила ", "Force "),
    ("Время должно быть больше нуля.", "Time must be positive."),
    ("Для падения нужны h > 0 и g > 0.", "A fall needs h > 0 and g > 0."),
    ("Для броска нужна начальная скорость.", "A throw needs an initial speed."),
    ("В невесомости тело не упадёт — нужен g > 0.", "In zero g the body won't fall — g > 0 is needed."),
    ("Брошено с земли — нужен угол к горизонту больше 0°.", "Thrown from the ground — the angle must be above 0°."),
    ("Без трения (μ = 0) или без тяжести тело не остановится.", "Without friction (μ = 0) or gravity the body won't stop."),
    ("(Земля)", "(Earth)"),
    ("(Луна)", "(Moon)"),
    ("(Марс)", "(Mars)"),
    ("(Юпитер)", "(Jupiter)"),
    ("(по условию)", "(given)"),
    ("Fтяги", "F_thrust"),
    ("Fтр", "Ff"),
];

/// Units are replaced only as whole words (otherwise a one-letter unit would corrupt words).
const UNITS: &[(&str, &str)] = &[
    ("м/с²", "m/s²"),
    ("м/с", "m/s"),
    ("км/ч", "km/h"),
    ("кг", "kg"),
    ("км", "km"),
    ("см", "cm"),
    ("мин", "min"),
    ("кН", "kN"),
    ("Дж", "J"),
    ("Н", "N"),
    ("м", "m"),
    ("с", "s"),
    ("г", "g"),
    ("т", "t"),
    ("ч", "h"),
];

/// Translate solver text into the current language (unchanged for Russian).
pub fn localize(text: &str) -> String {
    if lang() == Lang::Ru {
        return text.to_string();
    }
    let mut s = text.to_string();
    for &(ru, en) in PHRASES {
        s = s.replace(ru, tr(ru, en));
    }
    // Units: the whole word, optionally followed by a punctuation mark.
    let mut out = String::with_capacity(s.len());
    for (i, word) in s.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let core = word.trim_end_matches([',', '.', ')', ';', ':']);
        let tail = &word[core.len()..];
        match UNITS.iter().find(|(ru, _)| *ru == core) {
            Some(&(ru, en)) => {
                out.push_str(tr(ru, en));
                out.push_str(tail);
            }
            None => out.push_str(word),
        }
    }
    out
}

/// The string in the current language.
pub fn tr(ru: &'static str, en: &'static str) -> &'static str {
    match lang() {
        Lang::Ru => ru,
        Lang::En => en,
        l => l.table().get(en).map_or(en, |s| s.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cyrillic(s: &str) -> bool {
        s.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c))
    }

    const WORDS: &[&str] = &["?", "Japanese", "bike", "brak", "car ", "collid", "from rest", "icicle", "incline", "towards"];
    #[rustfmt::skip]
    const SAME: &[&str] = &[
        "E, J", "F", "F_thrust", "Ff", "Ff / N", "Ff = μ·N", "Hz", "J", "KE", "KE + PE = const", "KE = mv²/2", "KE₀", "N",
        "N/m", "PE", "PE = mgh", "PE₀", "Pa", "SI:", "URL", "W", "a = g(sin α − μ cos α)", "cm", "g", "h", "h = g·t²/2",
        "h(t), v(t), a(t), E(t)", "h, m", "kJ", "kN", "kPa", "kW", "kg", "kg·m/s", "km", "km/h", "m", "m/s", "m/s²", "min",
        "rad/s", "s", "t", "t, s", "|a|, m/s²", "|v|, m/s", "ΣF", "ΣF = mg + N + Ff + F = ma", "ΣF = mg + N + Ff = ma",
        "ΣF = m·a", "σ = F / S",
    ];

    /// "Russian string, English string" pairs from all source files.
    fn pairs() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                    let text = text.split("#[cfg(test)]\nmod ").next().unwrap().to_string();
                    let code: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).map(|l| format!("{l}\n")).collect();
                    let lits = literals(&code);
                    for w in lits.windows(2) {
                        let between = code[w[0].1..w[1].0].replace(char::is_whitespace, "");
                        if cyrillic(&w[0].2) && !cyrillic(&w[1].2) && [",", ",en:", ",about_en:"].contains(&between.as_str()) {
                            out.push((w[0].2.clone(), w[1].2.clone()));
                        }
                    }
                }
            }
        }
        /// String literals: start, end, contents.
        fn literals(code: &str) -> Vec<(usize, usize, String)> {
            let b = code.as_bytes();
            let (mut out, mut i) = (Vec::new(), 0);
            while i < b.len() {
                if b[i] == b'r' && b.get(i + 1) == Some(&b'"') {
                    i += 2 + code[i + 2..].find('"').unwrap() + 1; // r"…" has no escapes
                } else if b[i] == b'\'' && b.get(i + 2) == Some(&b'\'') {
                    i += 3; // a char literal such as '"'
                } else if b[i] == b'"' {
                    let start = i;
                    i += 1;
                    let mut raw = String::new();
                    let mut from = i;
                    while b[i] != b'"' {
                        if b[i] == b'\\' {
                            raw.push_str(&code[from..i]);
                            match b[i + 1] {
                                b'n' => raw.push('\n'),
                                b'"' => raw.push('"'),
                                b'\n' => {
                                    while (b[i + 2] as char).is_whitespace() {
                                        i += 1;
                                    }
                                }
                                c => raw.push(c as char),
                            }
                            i += 2;
                            from = i;
                        } else {
                            i += 1;
                        }
                    }
                    raw.push_str(&code[from..i]);
                    i += 1;
                    out.push((start, i, raw));
                } else {
                    i += 1;
                }
            }
            out
        }
        let mut out = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        for l in crate::ui::learn::LESSONS {
            out.extend(l.strings().into_iter().map(|(a, b)| (a.to_string(), b.to_string())));
        }
        // Words used by the problem parser never reach the screen; symbols and units are the same everywhere.
        out.retain(|(_, en)| !WORDS.contains(&en.as_str()) && !SAME.contains(&en.as_str()));
        out
    }

    /// List of English strings: `cargo test dump_strings -- --ignored`.
    #[test]
    #[ignore]
    fn dump_strings() {
        let mut keys: Vec<String> = pairs().into_iter().map(|p| p.1.replace('\n', "\\n")).collect();
        keys.sort();
        keys.dedup();
        std::fs::write(std::env::var("DUMP").unwrap(), keys.join("\n")).unwrap();
    }

    #[test]
    fn every_string_is_translated() {
        let pairs = pairs();
        assert!(pairs.len() > 350, "найдено пар: {}", pairs.len());
        for l in LANGS.into_iter().filter(|l| !matches!(l, Lang::En | Lang::Ru)) {
            let missing: Vec<_> = pairs.iter().map(|p| &p.1).filter(|en| !l.table().contains_key(*en)).collect();
            assert!(missing.is_empty(), "{l:?}: нет перевода {missing:#?}");
            let bad: Vec<_> = l.table().iter().filter(|(k, v)| v.trim().is_empty() || cyrillic(v) || k.contains('\n') != v.contains('\n')).collect();
            assert!(bad.is_empty(), "{l:?}: {bad:#?}");
        }
    }
}
