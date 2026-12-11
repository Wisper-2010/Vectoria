//! Entry point. It only assembles the app from plugins; all the logic lives in
//! modules. This file reads as the program's "table of contents".

// The release build opens without a black console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod camera;
mod debug;
mod hand;
mod i18n;
mod inspector;
mod launch;
mod menu;
mod problem;
mod ramp;
mod sandbox;
mod scene;
mod sim;
mod ui;
mod viz;
#[cfg(windows)]
mod window_icon;

use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;

/// The first frame has been drawn: the GPU and the driver work.
static STARTED: AtomicBool = AtomicBool::new(false);

/// Pick Vulkan right away: probing all backends (Vulkan, DirectX, OpenGL) made
/// startup ~0.4 s longer. If Vulkan does not work on this computer, the program
/// restarts itself once on DirectX 12 / OpenGL.
/// To choose manually, set the WGPU_BACKEND environment variable.
fn pick_backend() {
    const KEY: &str = "WGPU_BACKEND";
    if std::env::var_os(KEY).is_some() {
        return;
    }
    // SAFETY: the very start of main, there are no other threads yet.
    unsafe { std::env::set_var(KEY, "vulkan") };
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if STARTED.load(Ordering::Relaxed) {
            return default_hook(info);
        }
        eprintln!("Vulkan не запустился ({info}) — пробуем DirectX 12 / OpenGL");
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(std::env::args().skip(1)).env(KEY, "dx12,gl").spawn();
        }
        std::process::exit(1);
    }));
}

/// Window and taskbar icon (on Windows taken from the exe itself).
fn set_icon(_main_thread: bevy::ecs::system::NonSendMarker, window: Query<Entity, With<bevy::window::PrimaryWindow>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    #[cfg(windows)]
    if let Ok(e) = window.single() {
        *done = window_icon::set(e);
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        *done = true;
    }
}

/// Assembles the program from parts: each part is a separate Bevy plugin.
fn main() {
    pick_backend();
    // The release build keeps settings, lessons and screenshots next to the program,
    // even if it was started by a shortcut from another folder.
    #[cfg(not(debug_assertions))]
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        let _ = std::env::set_current_dir(dir);
    }
    if std::env::var_os("PHYS_STARTUP").is_some() {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        eprintln!("STARTUP main at {ms}, ");
    }
    App::new()
        // An error in one command (e.g. the body was removed before an edit reached it)
        // is a warning in the log, not a crash.
        .set_error_handler(bevy::ecs::error::warn)
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Vectoria".into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(bevy_egui::EguiPlugin::default())
        .add_plugins((
            scene::ScenePlugin,              // planet, sky, light
            sim::SimPlugin,                  // Rapier physics, time, bodies
            camera::SpectatorCameraPlugin,   // free flight: WASD + mouse
            sandbox::SandboxPlugin,          // starting scene, tools
            hand::HandPlugin,                // LMB - drag a body with a force
            launch::LaunchPlugin,            // launching bodies: R, direction, speed
            viz::VizPlugin,                  // vectors
            inspector::InspectorPlugin,      // body picking, properties panel, labels
            problem::ProblemPlugin,          // problem text -> solution -> scene -> check
            ui::UiPlugin,                    // HUD
            menu::MenuPlugin,                // main screen, settings, language
            debug::DebugPlugin,              // F12 - screenshot, self-tests
        ))
        .add_systems(Update, set_icon)
        .add_systems(Last, |mut n: Local<u8>| {
            *n = n.saturating_add(1);
            if *n == 3 {
                STARTED.store(true, Ordering::Relaxed);
            }
        })
        .run();
}
