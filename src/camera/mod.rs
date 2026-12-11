//! Cameras. Only one so far: the spectator (free flight).
//! Other modes could be added here later.

mod spectator;

pub use spectator::{
    CameraInput, Follow, PointerClaimed, Spectator, SpectatorCameraPlugin, bloom, is_captured,
};
