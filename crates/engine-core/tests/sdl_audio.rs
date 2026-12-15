//! SDL audio with the silent "dummy" driver: sounds register, play, and
//! WAV files in other formats are converted to the engine format.
#![cfg(feature = "sdl")]

use engine_core::platform::audio::Audio;
use engine_core::platform::synth::{SAMPLE_RATE, builtin_sounds};

/// A 16-bit stereo PCM WAV file at `rate` Hz with `frames` frames.
fn wav_bytes(rate: u32, frames: u32) -> Vec<u8> {
    let data_len = frames * 4;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&2u16.to_le_bytes()); // stereo
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..frames {
        let v = if (i / 20) % 2 == 0 { 8000i16 } else { -8000 };
        b.extend_from_slice(&v.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}

#[test]
fn sounds_play_and_wav_files_convert() {
    sdl3::hint::set("SDL_NO_SIGNAL_HANDLERS", "1");
    sdl3::hint::set("SDL_AUDIO_DRIVER", "dummy");
    let sdl = sdl3::init().expect("SDL init");
    let mut audio = Audio::new(&sdl).expect("audio");
    assert_eq!(audio.driver(), "dummy");

    for (name, samples) in builtin_sounds() {
        audio.add(name, samples);
    }
    assert!(audio.play("attack"));
    assert!(!audio.play("no_such_sound"));
    // More sounds than voices: the oldest voice is reused.
    for _ in 0..20 {
        assert!(audio.play("step"));
    }

    // 0.5 s of 22050 Hz stereo 16-bit -> 0.5 s of 48 kHz mono f32.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("beep.wav"), wav_bytes(22_050, 11_025)).unwrap();
    std::fs::write(dir.path().join("notes.txt"), b"not a sound").unwrap();
    audio.load_dir(dir.path());
    assert!(audio.play("beep"));
    let len = audio.sound_len("beep").unwrap();
    let expected = SAMPLE_RATE as usize / 2;
    assert!(
        len.abs_diff(expected) < 200,
        "converted length {len}, expected about {expected}"
    );
}
