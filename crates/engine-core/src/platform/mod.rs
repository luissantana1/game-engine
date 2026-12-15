//! Platform services from SDL3: **gamepads** and **audio** only.
//!
//! The window, keyboard and Vulkan surface stay on winit; SDL is started
//! without its video subsystem. Build without SDL with
//! `--no-default-features --features animation`: [`Platform`] then reports
//! no gamepads and plays nothing.
//!
//! Gamepad input goes into the same input bits as the keyboard, so it is
//! part of the rollback input like any key. Sounds are presentation only:
//! never trigger them from code that a rollback re-runs.

pub mod mapping;
pub mod synth;

#[cfg(feature = "sdl")]
pub mod audio;
#[cfg(feature = "sdl")]
pub mod gamepad;

/// Where `.wav` files are loaded from at start-up (relative to the working
/// directory). Each file becomes a sound named after it.
pub const SOUND_DIR: &str = "assets/sounds";

#[cfg(feature = "sdl")]
pub struct Platform {
    gamepads: Option<gamepad::Gamepads>,
    audio: Option<audio::Audio>,
    /// Dropped last: it shuts SDL down.
    _sdl: Option<sdl3::Sdl>,
}

#[cfg(feature = "sdl")]
impl Platform {
    /// Start SDL's gamepad and audio subsystems. A failure in either one is
    /// logged and the engine runs without it.
    pub fn new() -> Self {
        // Leave Ctrl+C / SIGTERM to the engine (SDL would turn them into a
        // quit event that nothing reads).
        sdl3::hint::set("SDL_NO_SIGNAL_HANDLERS", "1");
        // SDL has no window of its own, so it can't tell whether the game
        // has focus; the engine checks winit's focus instead.
        sdl3::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
        let sdl = match sdl3::init() {
            Ok(sdl) => sdl,
            Err(e) => {
                tracing::warn!("SDL3 failed to start, no gamepads or audio: {e}");
                return Self {
                    gamepads: None,
                    audio: None,
                    _sdl: None,
                };
            }
        };
        let gamepads = gamepad::Gamepads::new(&sdl)
            .map_err(|e| tracing::warn!("no gamepad support: {e}"))
            .ok();
        let audio = audio::Audio::new(&sdl)
            .map_err(|e| tracing::warn!("no audio: {e}"))
            .ok()
            .map(|mut a| {
                for (name, samples) in synth::builtin_sounds() {
                    a.add(name, samples);
                }
                a.load_dir(std::path::Path::new(SOUND_DIR));
                a
            });
        Self {
            gamepads,
            audio,
            _sdl: Some(sdl),
        }
    }

    /// Call once per frame: handles controllers being plugged in or out.
    pub fn update(&mut self) {
        let Some(pads) = &mut self.gamepads else {
            return;
        };
        for ev in pads.poll() {
            let sound = match ev {
                gamepad::PadEvent::Connected(_) => "pad_connected",
                gamepad::PadEvent::Disconnected(_) => "pad_disconnected",
            };
            self.play(sound);
        }
    }

    /// Input bits from the connected gamepads.
    pub fn gamepad_input(&self) -> u32 {
        self.gamepads.as_ref().map_or(0, |p| p.input_bits() as u32)
    }

    /// Input bits from the `index`-th connected gamepad (one per player).
    pub fn gamepad_input_for(&self, index: usize) -> u32 {
        self.gamepads
            .as_ref()
            .map_or(0, |p| p.pad_bits(index) as u32)
    }

    pub fn play(&mut self, sound: &str) {
        if let Some(audio) = &mut self.audio
            && !audio.play(sound)
        {
            tracing::warn!("no sound named '{sound}'");
        }
    }

    /// One line for the debug overlay.
    pub fn status(&self) -> String {
        format!(
            "Gamepads: {} | Audio: {}",
            self.gamepads
                .as_ref()
                .map_or("off".to_string(), |p| p.count().to_string()),
            self.audio.as_ref().map_or("off", |a| a.driver()),
        )
    }
}

#[cfg(not(feature = "sdl"))]
pub struct Platform;

#[cfg(not(feature = "sdl"))]
impl Platform {
    pub fn new() -> Self {
        Self
    }
    pub fn update(&mut self) {}
    pub fn gamepad_input(&self) -> u32 {
        0
    }
    pub fn gamepad_input_for(&self, _index: usize) -> u32 {
        0
    }
    pub fn play(&mut self, _sound: &str) {}
    pub fn status(&self) -> String {
        "Gamepads: off | Audio: off (built without SDL)".to_string()
    }
}

impl Default for Platform {
    fn default() -> Self {
        Self::new()
    }
}
