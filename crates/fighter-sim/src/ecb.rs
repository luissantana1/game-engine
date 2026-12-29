//! The environmental collision box (spec 007, D11): a Melee-style diamond
//! of four points around the fighter's position, used only against the
//! stage. Hits use hurtboxes (Phase D), never the ECB.
//!
//! ```text
//!         top
//!        /   \
//!    left     right   ← side_y above the position, ±half_width
//!        \   /
//!        bottom       ← floors; 0 (the position) when grounded
//! ```

use ecs_core::{StableHash, StableHasher};

use serde::{Deserialize, Serialize};

use crate::fx::{Fx, Vec2Fx};

/// Offsets from the fighter's position. The diamond is symmetric left to
/// right, so facing doesn't change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ecb {
    /// Height of the bottom point (floors, landing). Negative reaches below
    /// the feet.
    pub bottom: Fx,
    /// Height of the left and right points (walls).
    pub side_y: Fx,
    /// Distance of the left and right points from the centre line.
    pub half_width: Fx,
    /// Height of the top point (ceilings).
    pub top: Fx,
}

impl Ecb {
    /// Smallest allowed height and width, so a shape can't shrink to a
    /// point and slip through gaps (0.1 m).
    pub fn min_size() -> Fx {
        Fx::from_ratio(1, 10)
    }

    pub fn bottom_point(&self, position: Vec2Fx) -> Vec2Fx {
        Vec2Fx::new(position.x, position.y + self.bottom)
    }

    pub fn top_point(&self, position: Vec2Fx) -> Vec2Fx {
        Vec2Fx::new(position.x, position.y + self.top)
    }

    pub fn left_point(&self, position: Vec2Fx) -> Vec2Fx {
        Vec2Fx::new(position.x - self.half_width, position.y + self.side_y)
    }

    pub fn right_point(&self, position: Vec2Fx) -> Vec2Fx {
        Vec2Fx::new(position.x + self.half_width, position.y + self.side_y)
    }

    /// Half the diamond's width where it is widest between two heights
    /// (relative to the position); zero if it isn't between them.
    pub fn half_width_between(&self, low: Fx, high: Fx) -> Fx {
        let (low, high) = (low.max(self.bottom), high.min(self.top));
        if low >= high {
            Fx::ZERO
        } else if high < self.side_y {
            self.half_width * ((high - self.bottom) / (self.side_y - self.bottom))
        } else if low > self.side_y {
            self.half_width * ((self.top - low) / (self.top - self.side_y))
        } else {
            self.half_width
        }
    }

    /// Why this shape is unusable, if it is: the bottom point may not be
    /// below the position (Melee clamps it at the feet), the points must be
    /// in order (`bottom < side_y < top`), and the diamond must be at least
    /// [`Ecb::min_size`] tall and wide.
    pub fn problem(&self) -> Option<&'static str> {
        if self.bottom < Fx::ZERO {
            Some("ECB bottom below the position")
        } else if !(self.bottom < self.side_y && self.side_y < self.top) {
            Some("ECB points out of order: need bottom < side_y < top")
        } else if self.top - self.bottom < Self::min_size() {
            Some("ECB shorter than 0.1 m")
        } else if self.half_width * 2 < Self::min_size() {
            Some("ECB narrower than 0.1 m")
        } else {
            None
        }
    }
}

impl StableHash for Ecb {
    fn stable_hash(&self, h: &mut StableHasher) {
        self.bottom.stable_hash(h);
        self.side_y.stable_hash(h);
        self.half_width.stable_hash(h);
        self.top.stable_hash(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ecb(bottom: i32, side_y: i32, half_width: i32, top: i32) -> Ecb {
        let r = |n| Fx::from_ratio(n, 100);
        Ecb {
            bottom: r(bottom),
            side_y: r(side_y),
            half_width: r(half_width),
            top: r(top),
        }
    }

    #[test]
    fn points_are_offsets_from_the_position() {
        let e = ecb(10, 50, 20, 100);
        let p = Vec2Fx::new(Fx::ONE, Fx::from_int(2));
        // Expected values built the same way: 0.2 isn't exact in Q16.16.
        assert_eq!(e.bottom_point(p).y, Fx::from_int(2) + e.bottom);
        assert_eq!(e.top_point(p).y, Fx::from_int(3));
        assert_eq!(e.left_point(p).x, Fx::ONE - e.half_width);
        assert_eq!(e.right_point(p).x, Fx::ONE + e.half_width);
        assert_eq!(e.left_point(p).y, e.right_point(p).y);
    }

    #[test]
    fn rejects_broken_shapes() {
        assert_eq!(ecb(0, 50, 20, 100).problem(), None);
        assert!(
            ecb(60, 50, 20, 100).problem().is_some(),
            "bottom above sides"
        );
        assert!(
            ecb(-5, 50, 20, 100).problem().is_some(),
            "bottom below the feet"
        );
        assert!(ecb(0, 3, 20, 6).problem().is_some(), "too short");
        assert!(ecb(0, 50, 4, 100).problem().is_some(), "too narrow");
    }
}
