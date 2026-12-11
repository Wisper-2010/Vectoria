//! The common visual theme of the interface (egui).
//!
//! Principles: dark panels over the scene, soft rounding, a single accent colour
//! (orange, like the velocity vectors), ~150 ms animations.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use crate::i18n::Lang;

/// Windows fonts: the main one and a serif one for headings.
const FONT_PATH: &str = "C:/Windows/Fonts/consola.ttf";
const SERIF_PATH: &str = "C:/Windows/Fonts/georgia.ttf";

/// Fallback Windows fonts for scripts missing from Consolas and Georgia.
/// They weigh up to 20 MB, so they are read only when needed. Each language has
/// several names: the first one present on the computer is used.
struct Script {
    name: &'static str,
    files: &'static [&'static str],
    /// Shift down (fraction of the font size) to align the line with Consolas.
    shift: f32,
    has: fn(char) -> bool,
}

/// Armenian, Japanese, Korean, Chinese, recognised by Unicode ranges.
const SCRIPTS: [Script; 4] = [
    Script { name: "hy", files: &["sylfaen.ttf", "segoeui.ttf"], shift: 0.0, has: |c| ('\u{530}'..='\u{58f}').contains(&c) },
    Script { name: "ja", files: &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"], shift: 0.18, has: |c| ('\u{3040}'..='\u{30ff}').contains(&c) },
    Script { name: "ko", files: &["malgun.ttf", "gulim.ttc"], shift: -0.09, has: |c| ('\u{ac00}'..='\u{d7a3}').contains(&c) },
    Script { name: "zh", files: &["msyh.ttc", "simsun.ttc"], shift: -0.09, has: |c| ('\u{4e00}'..='\u{9fff}').contains(&c) },
];

/// Which scripts occurred in video titles (a bit is an index in SCRIPTS).
static NEED: AtomicU8 = AtomicU8::new(0);

/// This text is about to appear in the interface: load a font for it.
pub fn need_glyphs(text: &str) {
    for (i, s) in SCRIPTS.iter().enumerate() {
        if text.chars().any(s.has) {
            NEED.fetch_or(1 << i, Ordering::Relaxed);
        }
    }
}

/// Heading in the style of film titles: serif capitals with wide spacing.
pub fn spaced_title(text: &str) -> egui::RichText {
    egui::RichText::new(crate::i18n::upper(text))
        .family(egui::FontFamily::Name("serif".into()))
        .size(13.0)
        .extra_letter_spacing(3.0)
        .color(egui::Color32::from_gray(215))
}

/// The orange colour of everything important in the program.
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(255, 122, 13);
/// Opaque. A translucent one turned grey over the light floor, and bodies and arrows
/// showed through it; besides, egui blends transparency in linear space, so 94 %
/// looked like ~75 % on the screen.
pub const PANEL_FILL: egui::Color32 = egui::Color32::from_rgb(17, 17, 20);
/// Panel border.
pub const PANEL_STROKE: egui::Color32 = egui::Color32::from_rgba_premultiplied(70, 70, 76, 120);
/// Corner rounding, px.
pub const RADIUS: u8 = 10;
/// Duration of interface animations, s.
pub const ANIM: f32 = 0.16;

/// Frame of all panels, so that everything looks like one family.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL_FILL)
        .stroke(egui::Stroke::new(1.0, PANEL_STROKE))
        .corner_radius(egui::CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::symmetric(14, 10))
}

/// A key "chip" for the help: [P]
pub fn key_chip(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(egui::Color32::from_gray(48))
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).monospace().color(egui::Color32::from_gray(230)));
        });
}

/// The interface can be drawn: egui applies the fonts set in setup_style only from the
/// NEXT frame. Without this check the very first text in the "serif" font crashed the
/// program ("FontFamily is not bound").
#[derive(Resource, Default)]
pub struct UiReady(pub bool);

/// Run condition for all systems that draw the interface.
pub fn ui_ready(ready: Res<UiReady>) -> bool {
    ready.0
}

/// Draw all letters in common sizes in advance: otherwise a new letter reaches the GPU
/// late, and a panel opens with gaps for a moment.
fn prewarm(ctx: &egui::Context, lang: Lang) {
    let mut text: String = (' '..='~').chain('А'..='я').collect();
    let letters = lang.letters();
    // There are hundreds of CJK characters, so prepare only the most common sizes.
    let many = letters.chars().count() > 200;
    if !many {
        text.push_str(&letters);
        text.push_str(&crate::i18n::upper(&letters));
    }
    text.push_str("Ёё№«»—–…·×²³₀₁₂°αβμσΣΔωφ≈≤≥√▸▾▶⏸⏪☰");
    let serif = egui::FontFamily::Name("serif".into());
    ctx.fonts_mut(|f| {
        for size in [10.0, 10.5, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0] {
            f.layout_no_wrap(text.clone(), egui::FontId::monospace(size), egui::Color32::WHITE);
            f.layout_no_wrap(text.clone(), egui::FontId::proportional(size), egui::Color32::WHITE);
        }
        for size in [12.0, 13.0, 16.0, 18.0, 21.0] {
            f.layout_no_wrap(text.clone(), egui::FontId::new(size, serif.clone()), egui::Color32::WHITE);
        }
        if many {
            for size in [12.0, 13.0, 13.5, 15.0, 21.0] {
                f.layout_no_wrap(letters.clone(), egui::FontId::proportional(size), egui::Color32::WHITE);
            }
        }
    });
}

/// Fonts egui has already received.
#[derive(Default)]
pub struct Loaded {
    style: bool,
    fonts: Option<(Lang, u8)>,
    /// Set in the previous frame; now in effect.
    fresh: bool,
}

/// Dark theme - once; fonts - at startup and when a new script is needed.
/// The language also changes here, only together with the font: otherwise there would
/// be empty boxes instead of letters for a moment.
pub fn setup_style(
    mut contexts: EguiContexts,
    settings: Res<crate::menu::Settings>,
    mut loaded: Local<Loaded>,
    mut ready: ResMut<UiReady>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if loaded.fresh {
        loaded.fresh = false;
        ready.0 = true;
        if let Some((lang, _)) = loaded.fonts {
            crate::i18n::set_lang(lang);
            prewarm(ctx, lang);
        }
    }
    let want = (settings.lang, NEED.load(Ordering::Relaxed));
    if loaded.fonts != Some(want) {
        set_fonts(ctx, want.0, want.1);
        loaded.fonts = Some(want);
        loaded.fresh = true;
    }
    if !loaded.style {
        loaded.style = true;
        set_theme(ctx);
    }
    Ok(())
}

/// Give egui the fonts for language `lang` and scripts `need`.
fn set_fonts(ctx: &egui::Context, lang: Lang, need: u8) {
    // Consolas comes first; egui's standard fonts stay as fallbacks
    // (they have the ▶ ⏸ icons that Consolas lacks).
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(FONT_PATH) {
        fonts
            .font_data
            .insert("consolas".into(), Arc::new(egui::FontData::from_owned(bytes)));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().insert(0, "consolas".into());
        }
    }
    // A serif font for headings (like the titles in the video). The family is always
    // created: if Georgia is missing, it simply equals the main one.
    let mut serif = fonts.families[&egui::FontFamily::Proportional].clone();
    if let Ok(bytes) = std::fs::read(SERIF_PATH) {
        fonts
            .font_data
            .insert("georgia".into(), Arc::new(egui::FontData::from_owned(bytes)));
        serif.insert(0, "georgia".into());
    }
    fonts.families.insert(egui::FontFamily::Name("serif".into()), serif);

    // The script of the selected language goes first: Japanese and Chinese characters
    // with the same code are drawn differently.
    let mut scripts: Vec<&Script> = SCRIPTS.iter().enumerate().filter(|(i, s)| need & (1 << i) != 0 || s.name == lang.code()).map(|p| p.1).collect();
    scripts.sort_by_key(|s| s.name != lang.code());
    for s in scripts {
        let Some(bytes) = s.files.iter().find_map(|f| std::fs::read(format!("C:/Windows/Fonts/{f}")).ok()) else { continue };
        fonts.font_data.insert(s.name.into(), Arc::new(egui::FontData::from_owned(bytes).tweak(egui::FontTweak { y_offset_factor: s.shift, ..default() })));
        for (family, list) in &mut fonts.families {
            // In headings - right after Georgia, so that Consolas does not take over.
            let at = if *family == egui::FontFamily::Name("serif".into()) { 1.min(list.len()) } else { list.len() };
            list.insert(at, s.name.into());
        }
    }
    ctx.set_fonts(fonts);
}

/// Colours, margins and sizes of all interface elements.
fn set_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.window_fill = PANEL_FILL;
    v.panel_fill = PANEL_FILL;
    v.window_stroke = egui::Stroke::new(1.0, PANEL_STROKE);
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.window_corner_radius = egui::CornerRadius::same(RADIUS);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.85);
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.override_text_color = Some(egui::Color32::from_gray(225));
    // Secondary text (quantity captions) is quieter than the main one but readable.
    v.weak_text_color = Some(egui::Color32::from_gray(150));

    let radius = egui::CornerRadius::same(6);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
        &mut v.widgets.noninteractive,
    ] {
        w.corner_radius = radius;
    }
    // Sliders: the rail up to the handle is filled with the accent, so the value is visible from afar.
    v.slider_trailing_fill = true;
    // Buttons: no border at rest, soft highlight on hover.
    // bg_fill is also the slider rail, so it is a bit denser to stay visible.
    v.widgets.inactive.bg_fill = egui::Color32::from_white_alpha(30);
    v.widgets.inactive.weak_bg_fill = egui::Color32::from_white_alpha(10);
    v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    v.widgets.hovered.bg_fill = egui::Color32::from_white_alpha(28);
    v.widgets.hovered.weak_bg_fill = egui::Color32::from_white_alpha(28);
    v.widgets.hovered.bg_stroke = egui::Stroke::NONE;
    v.widgets.hovered.expansion = 0.0;
    v.widgets.active.bg_fill = egui::Color32::from_white_alpha(40);
    v.widgets.active.weak_bg_fill = egui::Color32::from_white_alpha(40);
    v.widgets.active.expansion = 0.0;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_white_alpha(18));

    // By default egui follows the Windows theme (which may be light): force the dark one.
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.visuals = v;
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.slider_width = 150.0;
        style.spacing.slider_rail_height = 4.0;
        style.animation_time = ANIM;
        for (text_style, font) in style.text_styles.iter_mut() {
            font.size = match text_style {
                egui::TextStyle::Heading => 18.0,
                egui::TextStyle::Small => 12.0,
                _ => 15.0,
            };
        }
    });
}
