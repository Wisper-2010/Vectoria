//! Settings: language, interface scale, graphics, controls.
//!
//! Stored in `settings.cfg` next to the program (`key = value` lines), so the file
//! can be opened in a text editor. Applied immediately: `apply_settings` watches the
//! resource and passes values to the window, camera and lights.

use bevy::{
    anti_alias::fxaa::Fxaa,
    prelude::*,
    render::view::Msaa,
    window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode},
};
use bevy_egui::{EguiContexts, egui};

use crate::camera::Spectator;
use crate::problem::ai::{AiConfig, PROVIDERS, Provider};
use crate::i18n::{Lang, tr};

/// Settings file next to the program: "name = value" lines.
const FILE: &str = "settings.cfg";
/// Base mouse sensitivity (rad per pixel) at multiplier 1.
const BASE_SENSITIVITY: f32 = 0.002;

/// All settings. Defaults are in `default()` below.
#[derive(Resource, Clone, PartialEq, Debug)]
pub struct Settings {
    pub lang: Lang,
    /// Interface scale, 1.0 = 100 %.
    pub ui_scale: f32,
    pub fullscreen: bool,
    pub vsync: bool,
    pub bloom: bool,
    pub shadows: bool,
    /// Mouse sensitivity multiplier.
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    /// Vertical field of view, °.
    pub fov: f32,
    pub aa: Aa,
    /// Smooth graph rewind: time gently catches up with the mouse.
    /// Off - it jumps to the moment at once and the speed is ignored.
    pub rewind_smooth: bool,
    /// Smooth rewind speed, 1.0 = 100 %.
    pub rewind_speed: f32,
    /// LLM used to parse problem statements.
    pub ai: Provider,
    /// API key. Stored only in settings.cfg on this computer.
    pub ai_key: String,
    /// Model; empty - the provider's default.
    pub ai_model: String,
    /// Address for "custom URL" (OpenAI-compatible chat/completions).
    pub ai_url: String,
}

impl Settings {
    /// Graph rewind speed multiplier; None - the rewind is instant.
    pub fn rewind(&self) -> Option<f32> {
        self.rewind_smooth.then_some(self.rewind_speed)
    }

    /// Request settings, if the LLM is enabled and ready.
    pub fn ai_config(&self) -> Option<AiConfig> {
        let p = self.ai;
        if p == Provider::Off || (p.needs_key() && self.ai_key.trim().is_empty()) {
            return None;
        }
        let url = if p == Provider::Custom { self.ai_url.trim() } else { p.url() };
        if url.is_empty() {
            return None;
        }
        let model = if self.ai_model.trim().is_empty() { p.model() } else { self.ai_model.trim() };
        Some(AiConfig { provider: p, url: url.into(), key: self.ai_key.trim().into(), model: model.into() })
    }
}

/// Antialiasing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aa {
    /// MSAA 4× - the cleanest but expensive: 4 samples per pixel in HDR.
    /// On an integrated GPU in full screen it took half of the frame.
    Msaa,
    /// FXAA - one smoothing pass over the finished picture, almost free.
    Fxaa,
    Off,
}

impl Aa {
    /// Name in the settings file.
    fn key(self) -> &'static str {
        match self {
            Aa::Msaa => "msaa",
            Aa::Fxaa => "fxaa",
            Aa::Off => "off",
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: Lang::En,
            ui_scale: 1.0,
            fullscreen: false,
            vsync: true,
            bloom: true,
            shadows: true,
            mouse_sensitivity: 1.0,
            invert_y: false,
            fov: 45.0,
            aa: Aa::Fxaa,
            rewind_smooth: true,
            rewind_speed: 1.0,
            ai: Provider::Off,
            ai_key: String::new(),
            ai_model: String::new(),
            ai_url: String::new(),
        }
    }
}

impl Settings {
    /// Read the file. If it is missing or a line is broken, the default value is used;
    /// numbers are clamped to the allowed range.
    pub fn load() -> Self {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(FILE) else { return s };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            let b = value == "true";
            let f = value.parse::<f32>().ok();
            match key {
                "language" => s.lang = Lang::from_code(value).unwrap_or_default(),
                "ui_scale" => s.ui_scale = f.unwrap_or(1.0).clamp(0.75, 1.5),
                "fullscreen" => s.fullscreen = b,
                "vsync" => s.vsync = b,
                "bloom" => s.bloom = b,
                "shadows" => s.shadows = b,
                "mouse_sensitivity" => s.mouse_sensitivity = f.unwrap_or(1.0).clamp(0.2, 3.0),
                "invert_y" => s.invert_y = b,
                "fov" => s.fov = f.unwrap_or(45.0).clamp(30.0, 100.0),
                "rewind_smooth" => s.rewind_smooth = b,
                "rewind_speed" => s.rewind_speed = f.unwrap_or(1.0).clamp(0.2, 3.0),
                "ai_provider" => s.ai = Provider::from_key(value),
                "ai_key" => s.ai_key = value.into(),
                "ai_model" => s.ai_model = value.into(),
                "ai_url" => s.ai_url = value.into(),
                "antialiasing" => {
                    s.aa = match value {
                        "msaa" => Aa::Msaa,
                        "off" => Aa::Off,
                        _ => Aa::Fxaa,
                    }
                }
                _ => {}
            }
        }
        s
    }

    /// Write the settings file.
    fn save(&self) {
        // A self-test changes settings on the fly: leave the user's file alone.
        if std::env::var_os("PHYS_LANG").is_some() {
            return;
        }
        let lang = self.lang.code();
        let text = format!(
            "# Vectoria settings (language: en / fr / ru / ja / ko / zh / hy)\n\
             language = {lang}\n\
             ui_scale = {}\n\
             fullscreen = {}\n\
             vsync = {}\n\
             bloom = {}\n\
             shadows = {}\n\
             mouse_sensitivity = {}\n\
             invert_y = {}\n\
             fov = {}\n\
             antialiasing = {}\n\
             rewind_smooth = {}\n\
             rewind_speed = {}\n\
             # AI: off / deepseek / gemini / grok / openrouter / ollama / custom\n\
             ai_provider = {}\n\
             ai_key = {}\n\
             ai_model = {}\n\
             ai_url = {}\n",
            self.ui_scale,
            self.fullscreen,
            self.vsync,
            self.bloom,
            self.shadows,
            self.mouse_sensitivity,
            self.invert_y,
            self.fov,
            self.aa.key(),
            self.rewind_smooth,
            self.rewind_speed,
            self.ai.key(),
            self.ai_key.trim(),
            self.ai_model.trim(),
            self.ai_url.trim(),
        );
        if let Err(e) = std::fs::write(FILE, text) {
            warn!("Не удалось сохранить настройки: {e}");
        }
    }
}

/// Pass the settings to the window, camera and lights; save them to the file.
#[allow(clippy::too_many_arguments)]
pub fn apply_settings(
    mut commands: Commands,
    settings: Res<Settings>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    camera: Single<(Entity, &mut Spectator, &mut Projection, Has<bevy::post_process::bloom::Bloom>)>,
    mut lights: Query<&mut DirectionalLight, Without<crate::scene::Fill>>,
    mut first: Local<bool>,
) {
    if !settings.is_changed() {
        return;
    }
    let s = &*settings;

    // Borderless full screen: switches instantly, Alt+Tab does not flicker.
    // (Exclusive mode was measured: it was not faster.)
    let mode = if s.fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    };
    if window.mode != mode {
        window.mode = mode;
    }
    let present = if s.vsync { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync };
    if window.present_mode != present {
        window.present_mode = present;
    }

    let (entity, mut spectator, mut projection, has_bloom) = camera.into_inner();
    spectator.sensitivity = BASE_SENSITIVITY * s.mouse_sensitivity;
    spectator.invert_y = s.invert_y;
    if let Projection::Perspective(p) = &mut *projection {
        p.fov = s.fov.to_radians();
    }
    match (s.bloom, has_bloom) {
        (true, false) => {
            commands.entity(entity).insert(crate::camera::bloom());
        }
        (false, true) => {
            commands.entity(entity).remove::<bevy::post_process::bloom::Bloom>();
        }
        _ => {}
    }
    let msaa = if s.aa == Aa::Msaa { Msaa::Sample4 } else { Msaa::Off };
    if s.aa == Aa::Fxaa {
        commands.entity(entity).insert((msaa, Fxaa::default()));
    } else {
        commands.entity(entity).insert(msaa).remove::<Fxaa>();
    }
    for mut light in &mut lights {
        light.shadow_maps_enabled = s.shadows;
    }

    // The first time is loading from the file: nothing to save.
    if *first {
        s.save();
    }
    *first = true;
}

/// egui interface scale.
pub fn apply_ui_scale(mut contexts: EguiContexts, settings: Res<Settings>) -> Result {
    let ctx = contexts.ctx_mut()?;
    if (ctx.zoom_factor() - settings.ui_scale).abs() > 1e-3 {
        ctx.set_zoom_factor(settings.ui_scale);
    }
    Ok(())
}

/// Section heading.
fn section(ui: &mut egui::Ui, title: &'static str) {
    ui.add_space(10.0);
    ui.label(crate::ui::theme::spaced_title(title).size(12.0).color(crate::ui::theme::ACCENT));
    ui.add_space(2.0);
}

/// Contents of the settings screen. We edit a copy and write the resource only when
/// something changed, otherwise the settings would "change" every frame.
pub fn settings_ui(ui: &mut egui::Ui, settings: &mut ResMut<Settings>) {
    let mut s = (**settings).clone();

    section(ui, tr("Язык", "Language"));
    crate::ui::flags::flag_row(ui, &mut s.lang);

    section(ui, tr("Интерфейс", "Interface"));
    ui.add(
        egui::Slider::new(&mut s.ui_scale, 0.75..=1.5)
            .step_by(0.05)
            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
            .text(tr("масштаб", "scale")),
    );

    section(ui, tr("Перемотка графика", "Graph rewind"));
    ui.checkbox(&mut s.rewind_smooth, tr("Плавная перемотка", "Smooth rewind"));
    ui.add_enabled(
        s.rewind_smooth,
        egui::Slider::new(&mut s.rewind_speed, 0.2..=3.0)
            .step_by(0.1)
            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
            .text(tr("скорость перемотки", "rewind speed")),
    );
    ui.label(
        egui::RichText::new(if s.rewind_smooth {
            tr("Время плавно догоняет мышь, когда тянешь график.", "Time glides after the mouse while you drag a graph.")
        } else {
            tr("Выключено: время сразу встаёт под мышь.", "Off: time jumps straight to the mouse.")
        })
        .small()
        .weak(),
    );

    section(ui, tr("Графика", "Graphics"));
    ui.checkbox(&mut s.fullscreen, tr("Полный экран", "Fullscreen"));
    ui.checkbox(&mut s.vsync, tr("Вертикальная синхронизация", "Vertical sync"));
    ui.checkbox(&mut s.bloom, tr("Свечение (bloom)", "Glow (bloom)"));
    ui.checkbox(&mut s.shadows, tr("Тени", "Shadows"));
    ui.horizontal(|ui| {
        ui.label(tr("Сглаживание", "Anti-aliasing"));
        for (aa, name) in [(Aa::Fxaa, "FXAA"), (Aa::Msaa, "MSAA 4×"), (Aa::Off, tr("выкл", "off"))] {
            if ui.add(egui::Button::new(name).selected(s.aa == aa)).clicked() {
                s.aa = aa;
            }
        }
    });
    ui.add(egui::Slider::new(&mut s.fov, 30.0..=100.0).step_by(1.0).suffix("°").text(tr("поле зрения", "field of view")));

    section(ui, tr("Управление", "Controls"));
    ui.add(
        egui::Slider::new(&mut s.mouse_sensitivity, 0.2..=3.0)
            .step_by(0.05)
            .text(tr("чувствительность мыши", "mouse sensitivity")),
    );
    ui.checkbox(&mut s.invert_y, tr("Инвертировать мышь по вертикали", "Invert mouse Y"));

    section(ui, tr("Нейросеть для задач", "AI for problems"));
    egui::ComboBox::from_id_salt("ai_provider")
        .selected_text(s.ai.name())
        .width(220.0)
        .show_ui(ui, |ui| {
            for p in PROVIDERS {
                ui.selectable_value(&mut s.ai, p, p.name());
            }
        });
    if s.ai != Provider::Off {
        if s.ai == Provider::Custom {
            ui.horizontal(|ui| {
                ui.label(tr("адрес", "URL"));
                ui.add(
                    egui::TextEdit::singleline(&mut s.ai_url)
                        .desired_width(300.0)
                        .hint_text("https://…/v1/chat/completions"),
                );
            });
        }
        if s.ai.needs_key() || s.ai == Provider::Custom {
            ui.horizontal(|ui| {
                ui.label(tr("ключ", "key"));
                ui.add(egui::TextEdit::singleline(&mut s.ai_key).password(true).desired_width(300.0));
            });
        }
        ui.horizontal(|ui| {
            ui.label(tr("модель", "model"));
            ui.add(egui::TextEdit::singleline(&mut s.ai_model).desired_width(200.0).hint_text(s.ai.model()));
        });
        let hint = s.ai.key_hint();
        if !hint.is_empty() {
            ui.label(egui::RichText::new(hint).small().weak());
        }
        ui.label(
            egui::RichText::new(tr(
                "Нейросеть только читает условие. Решение и ответ считают формулы и проверяет симуляция. \
                 Ключ хранится в settings.cfg на этом компьютере и уходит только выбранному провайдеру.",
                "The AI only reads the problem. Formulas compute the answer and the simulation checks it. \
                 The key stays in settings.cfg on this computer and goes only to the chosen provider.",
            ))
            .small()
            .weak(),
        );
    }

    ui.add_space(10.0);
    if ui.button(tr("Сбросить настройки", "Reset to defaults")).clicked() {
        s = Settings::default();
    }

    if s != **settings {
        **settings = s;
    }
}
