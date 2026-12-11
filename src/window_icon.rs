//! Window icon: taken from resource #1 of the exe itself (assets/app.rc), the same one
//! Explorer shows. No separate image needs to be loaded.

use bevy::{prelude::*, winit::WINIT_WINDOWS};
use winit::{
    dpi::PhysicalSize,
    platform::windows::{IconExtWindows, WindowExtWindows},
    window::Icon,
};

/// true - done (or the exe has no icon, so there is no point in retrying).
/// Call only from the main thread.
pub fn set(window: Entity) -> bool {
    WINIT_WINDOWS.with_borrow(|windows| {
        let Some(w) = windows.get_window(window) else { return false };
        let scale = w.scale_factor();
        let icon = |side: f64| {
            let px = (side * scale).round() as u32;
            Icon::from_resource(1, Some(PhysicalSize::new(px, px))).ok()
        };
        w.set_window_icon(icon(16.0));
        w.set_taskbar_icon(icon(32.0));
        true
    })
}