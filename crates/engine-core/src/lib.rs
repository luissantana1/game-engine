pub mod args;
#[cfg(feature = "animation")]
pub mod characters;
pub mod components;
#[cfg(feature = "animation")]
pub mod fight_camera;
#[cfg(feature = "animation")]
pub mod fighter_data;
#[cfg(feature = "animation")]
pub mod fighter_mode;
pub mod fps;
#[cfg(feature = "animation")]
pub mod hud;
pub mod key_taps;
pub mod mod_entities;
pub mod mod_loading;
pub mod net;
pub mod platform;
pub mod systems;

pub fn init_logging() {
    tracing_subscriber::fmt()
        .with_target(true)
        .with_thread_ids(false)
        .with_file(true)
        .with_line_number(true)
        .init();
}
