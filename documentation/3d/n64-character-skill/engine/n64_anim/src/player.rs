//! Playing one clip over time: wrapping/clamping, event firing, root motion.

use crate::model::{Character, Pose};
use glam::Vec3;

/// An event that fired during an update.
#[derive(Clone, Debug)]
pub struct FiredEvent {
    pub clip: String,
    pub name: String,
    pub t: f32,
    pub data: serde_json::Value,
}

#[derive(Clone, Debug)]
pub struct ClipPlayer {
    pub clip: usize,
    /// Current time in the clip, seconds.
    pub time: f32,
    /// Playback speed multiplier.
    pub rate: f32,
    /// One-shot clip reached its end.
    pub finished: bool,
    started: bool,
}

impl ClipPlayer {
    pub fn new(clip: usize) -> Self {
        ClipPlayer { clip, time: 0.0, rate: 1.0, finished: false, started: false }
    }

    /// Advance by `dt`. Events with previous time < t <= new time fire; the first
    /// update after starting also fires events at exactly t = 0, and a looping clip
    /// that wraps fires the rest of the cycle, then events from t = 0. Returns the root-motion delta
    /// (model space, horizontal only) when the clip has root motion.
    pub fn advance(&mut self, ch: &Character, dt: f32, events: &mut Vec<FiredEvent>) -> Vec3 {
        let clip = &ch.clips[self.clip];
        let d = clip.duration.max(1e-6);
        let prev = self.time;
        let mut next = prev + dt * self.rate;
        let mut fire = |a: f32, b: f32, include_a: bool| {
            for e in &clip.events {
                if (e.t > a || (include_a && e.t >= a)) && e.t <= b {
                    events.push(FiredEvent { clip: clip.name.clone(), name: e.name.clone(), t: e.t, data: e.data.clone() });
                }
            }
        };
        if self.finished {
            return Vec3::ZERO;
        }
        let first = !self.started;
        self.started = true;
        let mut root_delta = Vec3::ZERO;
        let s = &ch.skeleton;
        if clip.looping {
            if next >= d {
                fire(prev, d - 1e-6, first);
                next %= d;
                fire(0.0, next, true);
                if clip.root_motion {
                    root_delta = (clip.root_translation(s, d) - clip.root_translation(s, prev))
                        + (clip.root_translation(s, next) - clip.root_translation(s, 0.0));
                }
            } else {
                fire(prev, next, first);
                if clip.root_motion {
                    root_delta = clip.root_translation(s, next) - clip.root_translation(s, prev);
                }
            }
        } else {
            if next >= d {
                next = d;
                self.finished = true;
            }
            fire(prev, next, first);
            if clip.root_motion {
                root_delta = clip.root_translation(s, next) - clip.root_translation(s, prev);
            }
        }
        self.time = next;
        Vec3::new(root_delta.x, 0.0, root_delta.z)
    }

    /// Local pose at the current time. With root motion, the root's horizontal
    /// travel is removed (the game moves the character by the returned deltas).
    pub fn pose(&self, ch: &Character, out: &mut Pose) {
        let clip = &ch.clips[self.clip];
        clip.sample(&ch.skeleton, self.time, out);
        if clip.root_motion {
            let rest = ch.skeleton.rest_translation[0];
            out.translation[0].x = rest.x;
            out.translation[0].z = rest.z;
        }
    }
}
