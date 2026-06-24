//! [`Animator`]: multi-animation state with blending.
//!
//! Wraps an [`AnimationPlayer`] and adds support for transitioning
//! between two animations over a blend duration.
//!
//! See `specs/005-animation-system/contracts/animation-system-interface.md`
//! section 2.4 for the full API.

use cgmath::Matrix4;

use super::animation::{blend_vec3, Animation};
use super::player::AnimationPlayer;

/// Multi-animation state: current + optional next (blending).
///
/// `current` is the actively playing animation. `next` is set
/// during a transition; when blending completes, `next` is moved
/// to `current` and `player.time` resets to 0.
///
/// `blend_time` is the duration of the blend in seconds. `blend_elapsed`
/// is how long the current blend has been running (0..blend_time).
/// Both are only meaningful when `next` is `Some`.
///
/// `player` tracks playback state of the `current` animation.
#[derive(Debug, Clone)]
pub struct Animator {
    pub current: Animation,
    pub next: Option<Animation>,
    pub blend_time: f32,
    pub blend_elapsed: f32,
    pub player: AnimationPlayer,
}

impl Default for Animator {
    fn default() -> Self {
        Self::new(Animation::default())
    }
}

impl Animator {
    /// Create a new animator playing the given animation. No blend.
    pub fn new(animation: Animation) -> Self {
        Self {
            current: animation,
            next: None,
            blend_time: 0.0,
            blend_elapsed: 0.0,
            player: AnimationPlayer::default(),
        }
    }

    /// Replace the current animation with a new one. Cancels any
    /// in-progress blend. Resets `player.time` to 0.
    pub fn play(&mut self, animation: Animation) {
        self.current = animation;
        self.next = None;
        self.blend_time = 0.0;
        self.blend_elapsed = 0.0;
        self.player.time = 0.0;
    }

    /// Start blending to `next` over `duration` seconds. If a blend
    /// is already in progress, it is replaced. `duration` is clamped
    /// to `>= 0.0` (a duration of 0 means an instant snap).
    pub fn transition_to(&mut self, next: Animation, duration: f32) {
        self.next = Some(next);
        self.blend_time = duration.max(0.0);
        self.blend_elapsed = 0.0;
    }

    /// True if currently blending between two animations.
    #[inline]
    pub fn is_blending(&self) -> bool {
        self.next.is_some()
    }

    /// Advance the animation by `dt` seconds and return the model
    /// matrix. Handles both non-blending (single animation) and
    /// blending (cross-fade) cases. When the blend completes, `next`
    /// becomes `current` and `player.time` resets to 0.
    pub fn update(&mut self, dt: f32) -> Matrix4<f32> {
        // Advance current animation's playback time.
        self.player.time += dt;
        if self.player.looping && self.current.duration > 0.0 {
            self.player.time = wrap_time(self.player.time, self.current.duration);
        }

        // Sample: either the current animation, or a blend with `next`.
        let matrix = match self.next.as_ref() {
            None => self.current.evaluate(self.player.time),
            Some(next) => {
                self.blend_elapsed += dt;
                let t = if self.blend_time > 0.0 {
                    (self.blend_elapsed / self.blend_time).clamp(0.0, 1.0)
                } else {
                    1.0
                };

                let pos = blend_vec3(
                    self.current.sample_position(self.player.time),
                    next.sample_position(0.0),
                    t,
                );
                let rot = self
                    .current
                    .sample_rotation(self.player.time)
                    .slerp(next.sample_rotation(0.0), t);
                let scl = blend_vec3(
                    self.current.sample_scale(self.player.time),
                    next.sample_scale(0.0),
                    t,
                );

                let translation = Matrix4::from_translation(pos);
                let s = Matrix4::from_nonuniform_scale(scl.x, scl.y, scl.z);
                let r: Matrix4<f32> = rot.into();
                translation * r * s
            }
        };

        // Commit transition if blend has finished.
        if self.next.is_some() && self.blend_elapsed >= self.blend_time {
            let n = self.next.take().expect("checked is_some above");
            self.current = n;
            self.blend_time = 0.0;
            self.blend_elapsed = 0.0;
            self.player.time = 0.0;
        }

        matrix
    }
}

/// Wrap `time` to `[0, duration)`. Copied from `player::wrap_time`
/// to keep the animator module self-contained.
#[inline]
fn wrap_time(time: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        time
    } else {
        let m = time.rem_euclid(duration);
        if m.is_nan() { 0.0 } else { m }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;

    fn idle_animation() -> Animation {
        let mut a = Animation::new(1.0);
        a.add_position_key(0.0, Vector3::new(0.0, 0.0, 0.0));
        a.add_position_key(1.0, Vector3::new(1.0, 0.0, 0.0));
        a
    }

    fn walk_animation() -> Animation {
        let mut a = Animation::new(1.0);
        a.add_position_key(0.0, Vector3::new(0.0, 0.0, 0.0));
        a.add_position_key(1.0, Vector3::new(0.0, 0.0, 2.0));
        a
    }

    #[test]
    fn test_animator_new_initial_state() {
        let a = Animator::new(idle_animation());
        assert!(!a.is_blending());
        assert_eq!(a.blend_time, 0.0);
        assert_eq!(a.blend_elapsed, 0.0);
        assert_eq!(a.player.time, 0.0);
    }

    #[test]
    fn test_animator_play_replaces_current() {
        let mut a = Animator::new(idle_animation());
        a.play(walk_animation());
        assert!(!a.is_blending());
        assert_eq!(a.player.time, 0.0);
    }

    #[test]
    fn test_animator_transition_to_starts_blend() {
        let mut a = Animator::new(idle_animation());
        a.transition_to(walk_animation(), 0.5);
        assert!(a.is_blending());
        assert_eq!(a.blend_time, 0.5);
        assert_eq!(a.blend_elapsed, 0.0);
    }

    #[test]
    fn test_animator_update_no_blend_advances() {
        let mut a = Animator::new(idle_animation());
        let _m = a.update(0.5);
        assert_eq!(a.player.time, 0.5);
    }

    #[test]
    fn test_animator_update_during_blend_finishes() {
        let mut a = Animator::new(idle_animation());
        a.transition_to(walk_animation(), 0.5);
        assert!(a.is_blending());
        // Advance past the blend duration
        let _m = a.update(1.0);
        // After the blend, next should be committed as current
        assert!(!a.is_blending(), "blend should be complete");
        assert_eq!(a.player.time, 0.0, "player.time should reset to 0");
    }

    #[test]
    fn test_animator_is_blending_true_during_transition() {
        let mut a = Animator::new(idle_animation());
        a.transition_to(walk_animation(), 1.0);
        // After one update but before the blend completes
        let _m = a.update(0.3);
        assert!(a.is_blending());
    }
}
