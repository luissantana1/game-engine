//! Sound effects through SDL3 audio. Every sound is stored as mono `f32`
//! at [`SAMPLE_RATE`]; each voice is an SDL audio stream bound to the
//! playback device, and SDL mixes the voices and converts to the device's
//! format.

use std::collections::HashMap;
use std::path::Path;

use sdl3::audio::{AudioDevice, AudioFormat, AudioSpec, AudioSpecWAV, AudioStreamOwner};

/// Sample rate of every sound the engine plays (mono `f32`).
pub const SAMPLE_RATE: u32 = 48_000;

/// Sounds that can play at the same time; a new one replaces the oldest.
const VOICES: usize = 8;

// Fields drop in order: the voice streams go before the device they are
// bound to.
pub struct Audio {
    voices: Vec<AudioStreamOwner>,
    next_voice: usize,
    sounds: HashMap<String, Vec<f32>>,
    subsystem: sdl3::AudioSubsystem,
    /// Kept open for as long as the engine plays sound.
    _device: AudioDevice,
}

fn engine_spec() -> AudioSpec {
    AudioSpec::new(
        Some(SAMPLE_RATE as i32),
        Some(1),
        Some(AudioFormat::f32_sys()),
    )
}

impl Audio {
    pub fn new(sdl: &sdl3::Sdl) -> Result<Self, String> {
        let subsystem = sdl.audio().map_err(|e| e.to_string())?;
        let spec = engine_spec();
        let device = subsystem
            .open_playback_device(&spec)
            .map_err(|e| e.to_string())?;
        let mut voices = Vec::with_capacity(VOICES);
        for _ in 0..VOICES {
            let stream = subsystem
                .new_playback_stream(&spec, None)
                .map_err(|e| e.to_string())?;
            device.bind_stream(&stream).map_err(|e| e.to_string())?;
            voices.push(stream);
        }
        tracing::info!(
            "audio: {} driver, {} voices",
            subsystem.current_audio_driver(),
            VOICES
        );
        Ok(Self {
            voices,
            next_voice: 0,
            sounds: HashMap::new(),
            subsystem,
            _device: device,
        })
    }

    pub fn driver(&self) -> &'static str {
        self.subsystem.current_audio_driver()
    }

    /// Register a sound (mono `f32` at [`SAMPLE_RATE`]).
    pub fn add(&mut self, name: &str, samples: Vec<f32>) {
        self.sounds.insert(name.to_string(), samples);
    }

    /// Load a `.wav` file as sound `name`, converted to the engine format.
    pub fn load_wav(&mut self, name: &str, path: &Path) -> Result<(), String> {
        let wav = AudioSpecWAV::load_wav(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let src = AudioSpec::new(Some(wav.freq), Some(wav.channels as i32), Some(wav.format));
        let mut conv = self
            .subsystem
            .new_stream(Some(&src), Some(&engine_spec()))
            .map_err(|e| e.to_string())?;
        conv.put_data(wav.buffer()).map_err(|e| e.to_string())?;
        conv.flush().map_err(|e| e.to_string())?;
        let mut samples = Vec::new();
        let mut buf = [0.0f32; 4096];
        loop {
            let n = conv.read_f32_samples(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            samples.extend_from_slice(&buf[..n]);
        }
        self.add(name, samples);
        Ok(())
    }

    /// Load every `.wav` in `dir`, named after the file (`hit.wav` -> `hit`).
    /// A missing folder is fine.
    pub fn load_dir(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
                && let Some(name) = path.file_stem().and_then(|s| s.to_str())
            {
                match self.load_wav(name, &path) {
                    Ok(()) => tracing::info!("loaded sound '{name}'"),
                    Err(e) => tracing::warn!("could not load sound: {e}"),
                }
            }
        }
    }

    /// Length in samples of sound `name`, if it exists.
    pub fn sound_len(&self, name: &str) -> Option<usize> {
        self.sounds.get(name).map(Vec::len)
    }

    /// Start sound `name`. Returns false if there is no such sound.
    pub fn play(&mut self, name: &str) -> bool {
        let Some(samples) = self.sounds.get(name) else {
            return false;
        };
        let voice = &self.voices[self.next_voice];
        self.next_voice = (self.next_voice + 1) % self.voices.len();
        // Cut whatever the voice was playing.
        let _ = voice.clear();
        if let Err(e) = voice.put_data_f32(samples) {
            tracing::warn!("could not play '{name}': {e}");
        }
        true
    }
}
