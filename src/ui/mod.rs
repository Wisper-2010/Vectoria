//! Interface (egui). Only what is needed right now is on the screen:
//!
//!   theme.rs - common theme: dark panels, rounding, accent, animations
//!   hud.rs   - time panel (clickable), toasts, help (H)
//!   tools.rs - the World (M) and Body (N) panels
//!   calc.rs  - formula calculator (K)
//!   debug_screen.rs - detailed F3 screen
//!   learn.rs - the Learn tab (L): lessons and scenes
//!   videos.rs - the Video lessons tab (Y): videos from the YouTube channel
//!   flags.rs - language choice with flags
//!
//! The selected body's panel is in the inspector module.

pub mod calc;
pub mod debug_screen;
pub mod flags;
pub mod hud;
pub mod learn;
pub mod theme;
pub mod tools;
pub mod videos;

use bevy::prelude::*;
use bevy_egui::EguiPrimaryContextPass;

/// Run condition for hotkey systems: the keyboard is not used by an egui text field.
/// Otherwise typing "12" into the mass field would switch the time speed.
pub fn keyboard_free(egui_input: Option<Res<bevy_egui::input::EguiWantsInput>>) -> bool {
    egui_input.is_none_or(|e| !e.wants_any_keyboard_input())
}

/// Registers the interface: theme, panels, toasts, help, F3 screen.
pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<hud::HelpOpen>()
            .init_resource::<theme::UiReady>()
            .init_resource::<tools::ToolPanel>()
            .init_resource::<tools::CreateSpec>()
            .init_resource::<learn::LearnState>()
            .init_resource::<videos::Videos>()
            .init_resource::<calc::CalcState>()
            .init_resource::<debug_screen::DebugScreen>()
            .add_systems(
                Update,
                ((hud::toggle_help, tools::toggle_keys).run_if(keyboard_free), debug_screen::toggle, debug_screen::axes, tools::preview)
                    .run_if(crate::menu::in_game),
            )
            .add_systems(
                EguiPrimaryContextPass,
                (
                    theme::setup_style,
                    (
                        tools::tool_panels.run_if(debug_screen::closed),
                        debug_screen::debug_screen,
                        hud::time_bar,
                        hud::toasts,
                        hud::help_overlay,
                    )
                        .chain()
                        .run_if(theme::ui_ready)
                        .run_if(crate::menu::in_game),
                )
                    .chain(),
            );
    }
}
