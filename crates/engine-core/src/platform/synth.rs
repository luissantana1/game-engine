//! Tiny retro sound-effect synthesiser: square / triangle / noise with a
//! pitch sweep and a linear decay, like early console sound chips. Lets the
//! engine make sounds with no audio files. Pure and deterministic.

/// Sample rate of every sound the engine plays (mono `f32`).
pub const SAMPLE_RATE: u32 = 48_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    Square,
    Triangle,
    Noise,
}

/// One note: `wave` sweeping from `start_hz` to `end_hz` over `seconds`,
/// at `volume` (0..=1), with a 2 ms attack and a linear fade to silence.
pub fn tone(wave: Wave, start_hz: f32, end_hz: f32, seconds: f32, volume: f32) -> Vec<f32> {
    let n = (seconds * SAMPLE_RATE as f32) as usize;
    let attack = (0.002 * SAMPLE_RATE as f32) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut noise = 0x1234_5678u32;
    let mut noise_value = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n.max(1) as f32;
        // Exponential sweep sounds even in pitch.
        let hz = start_hz * (end_hz / start_hz).powf(t);
        let prev_phase = phase;
        phase = (phase + hz / SAMPLE_RATE as f32).fract();
        let s = match wave {
            Wave::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Wave::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
            Wave::Noise => {
                // New random value once per cycle: pitched noise.
                if phase < prev_phase || i == 0 {
                    noise ^= noise << 13;
                    noise ^= noise >> 17;
                    noise ^= noise << 5;
                    noise_value = (noise as f32 / u32::MAX as f32) * 2.0 - 1.0;
                }
                noise_value
            }
        };
        let env = if i < attack {
            i as f32 / attack as f32
        } else {
            1.0 - t
        };
        out.push(s * env * volume);
    }
    out
}

/// Mix `b` into `a` (sample by sample, `a` grows to fit), clamped to ±1.
pub fn mix(mut a: Vec<f32>, b: &[f32]) -> Vec<f32> {
    if a.len() < b.len() {
        a.resize(b.len(), 0.0);
    }
    for (x, y) in a.iter_mut().zip(b) {
        *x = (*x + y).clamp(-1.0, 1.0);
    }
    a
}

/// The engine's built-in sounds, by name.
pub fn builtin_sounds() -> Vec<(&'static str, Vec<f32>)> {
    let attack = mix(
        tone(Wave::Noise, 4000.0, 800.0, 0.12, 0.25),
        &tone(Wave::Square, 900.0, 250.0, 0.10, 0.18),
    );
    let mut connected = tone(Wave::Square, 660.0, 660.0, 0.07, 0.15);
    connected.extend(tone(Wave::Square, 990.0, 990.0, 0.10, 0.15));
    let mut disconnected = tone(Wave::Square, 990.0, 990.0, 0.07, 0.15);
    disconnected.extend(tone(Wave::Square, 660.0, 660.0, 0.10, 0.15));
    let step = tone(Wave::Triangle, 180.0, 90.0, 0.05, 0.3);
    let jump = tone(Wave::Square, 300.0, 900.0, 0.12, 0.15);
    // A short downward whoosh with a bright blip on top: the fall turning
    // fast.
    let fast_fall = mix(
        tone(Wave::Noise, 2500.0, 400.0, 0.14, 0.18),
        &tone(Wave::Square, 1400.0, 500.0, 0.06, 0.12),
    );
    vec![
        ("attack", attack),
        ("pad_connected", connected),
        ("pad_disconnected", disconnected),
        ("step", step),
        ("jump", jump),
        ("fast_fall", fast_fall),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_has_right_length_range_and_fades_out() {
        for wave in [Wave::Square, Wave::Triangle, Wave::Noise] {
            let s = tone(wave, 440.0, 220.0, 0.1, 0.5);
            assert_eq!(s.len(), 4800);
            assert!(s.iter().all(|v| v.abs() <= 0.5 + 1e-6), "{wave:?} too loud");
            assert!(s.last().unwrap().abs() < 0.01, "{wave:?} doesn't fade");
            assert!(s.iter().any(|v| v.abs() > 0.2), "{wave:?} is silent");
        }
    }

    #[test]
    fn sounds_are_deterministic() {
        assert_eq!(builtin_sounds(), builtin_sounds());
    }

    #[test]
    fn mix_clamps_and_extends() {
        let m = mix(vec![0.8, 0.8], &[0.5, 0.5, 0.5]);
        assert_eq!(m, vec![1.0, 1.0, 0.5]);
    }

    #[test]
    fn builtin_names_are_unique() {
        let sounds = builtin_sounds();
        let mut names: Vec<_> = sounds.iter().map(|(n, _)| *n).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), sounds.len());
    }
}
