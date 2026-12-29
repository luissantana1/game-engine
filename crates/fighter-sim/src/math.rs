//! Deterministic trigonometry, facing, and axis-aligned boxes.

use ecs_core::{StableHash, StableHasher};

use serde::{Deserialize, Serialize};

use crate::fx::{Fx, Vec2Fx};
use crate::trig_table::SIN_TABLE;

/// Sine of a whole number of degrees (any value; wraps every 360).
/// Exact at the multiples of 30 and 90 degrees.
pub fn sin_deg(degrees: i32) -> Fx {
    Fx::from_raw(SIN_TABLE[degrees.rem_euclid(360) as usize])
}

/// Cosine of a whole number of degrees.
pub fn cos_deg(degrees: i32) -> Fx {
    sin_deg(degrees.wrapping_add(90))
}

/// Which way a fighter faces. Moves are written facing right and mirrored.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Facing {
    #[default]
    Right,
    Left,
}

impl Facing {
    /// +1 facing right, −1 facing left: multiply an X offset by this.
    pub fn sign(self) -> i32 {
        match self {
            Facing::Right => 1,
            Facing::Left => -1,
        }
    }

    pub fn flipped(self) -> Facing {
        match self {
            Facing::Right => Facing::Left,
            Facing::Left => Facing::Right,
        }
    }
}

impl StableHash for Facing {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_u8(match self {
            Facing::Right => 0,
            Facing::Left => 1,
        });
    }
}

/// An axis-aligned box: a centre and half its size. Hitboxes and hurtboxes
/// are written relative to the fighter's position, facing right.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aabb {
    pub center: Vec2Fx,
    /// Half the width and half the height; never negative.
    pub half: Vec2Fx,
}

impl Aabb {
    pub const fn new(center: Vec2Fx, half: Vec2Fx) -> Aabb {
        Aabb { center, half }
    }

    pub fn min(&self) -> Vec2Fx {
        self.center - self.half
    }

    pub fn max(&self) -> Vec2Fx {
        self.center + self.half
    }

    /// True if the boxes share some area. Boxes that only touch along an
    /// edge or a corner do **not** overlap, so a hitbox that stops exactly
    /// at a hurtbox doesn't hit.
    pub fn overlaps(&self, other: &Aabb) -> bool {
        let d = self.center - other.center;
        d.x.abs() < self.half.x + other.half.x && d.y.abs() < self.half.y + other.half.y
    }

    /// This box (written facing right, relative to the fighter) for a
    /// fighter facing `facing`: facing left mirrors it across the
    /// fighter's vertical axis.
    pub fn mirrored(&self, facing: Facing) -> Aabb {
        Aabb {
            center: Vec2Fx::new(self.center.x * facing.sign(), self.center.y),
            half: self.half,
        }
    }

    /// The box moved by `offset` (e.g. from fighter space to world space).
    pub fn translated(&self, offset: Vec2Fx) -> Aabb {
        Aabb {
            center: self.center + offset,
            half: self.half,
        }
    }
}

impl StableHash for Aabb {
    fn stable_hash(&self, h: &mut StableHasher) {
        self.center.stable_hash(h);
        self.half.stable_hash(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn fx(n: i32) -> Fx {
        Fx::from_int(n)
    }

    fn bx(cx: i32, cy: i32, hx: i32, hy: i32) -> Aabb {
        Aabb::new(Vec2Fx::new(fx(cx), fx(cy)), Vec2Fx::new(fx(hx), fx(hy)))
    }

    #[test]
    fn exact_angles() {
        assert_eq!(sin_deg(0), Fx::ZERO);
        assert_eq!(sin_deg(30), Fx::HALF);
        assert_eq!(sin_deg(90), Fx::ONE);
        assert_eq!(sin_deg(180), Fx::ZERO);
        assert_eq!(sin_deg(270), -Fx::ONE);
        assert_eq!(cos_deg(0), Fx::ONE);
        assert_eq!(cos_deg(60), Fx::HALF);
        assert_eq!(cos_deg(90), Fx::ZERO);
        assert_eq!(cos_deg(180), -Fx::ONE);
        // sin 45 = 0.70710678 * 65536 = 46340.95 -> 46341.
        assert_eq!(sin_deg(45).raw(), 46341);
        assert_eq!(cos_deg(45), sin_deg(45));
    }

    #[test]
    fn angles_wrap() {
        assert_eq!(sin_deg(-90), -Fx::ONE);
        assert_eq!(sin_deg(450), Fx::ONE);
        assert_eq!(sin_deg(-330), sin_deg(30));
        assert_eq!(cos_deg(i32::MAX), cos_deg(i32::MAX.wrapping_add(360)));
    }

    #[test]
    fn table_matches_float_sine_closely() {
        for d in 0..360 {
            let exact = (d as f64).to_radians().sin() * 65536.0;
            let got = sin_deg(d).raw() as f64;
            assert!(
                (got - exact).abs() <= 0.5,
                "sin({d}) = {got}, exact {exact}"
            );
        }
    }

    proptest! {
        #[test]
        fn symmetries_are_exact(a in -720i32..720) {
            prop_assert_eq!(sin_deg(180 - a), sin_deg(a));
            prop_assert_eq!(sin_deg(-a), -sin_deg(a));
            prop_assert_eq!(cos_deg(-a), cos_deg(a));
            prop_assert_eq!(sin_deg(a + 360), sin_deg(a));
        }
    }

    #[test]
    fn overlap_cases() {
        let a = bx(0, 0, 2, 2);
        assert!(a.overlaps(&bx(3, 0, 2, 2)), "partial overlap");
        assert!(a.overlaps(&bx(0, 0, 1, 1)), "containment");
        assert!(bx(0, 0, 1, 1).overlaps(&a), "contained, other way round");
        assert!(a.overlaps(&a), "itself");
        assert!(!a.overlaps(&bx(4, 0, 2, 2)), "touching edge");
        assert!(!a.overlaps(&bx(4, 4, 2, 2)), "touching corner");
        assert!(!a.overlaps(&bx(10, 0, 2, 2)), "apart on X");
        assert!(!a.overlaps(&bx(0, -5, 2, 2)), "apart on Y");
        assert!(!a.overlaps(&bx(3, 5, 2, 2)), "overlap on X only");
        // One step past touching overlaps.
        let nudged = Aabb::new(Vec2Fx::new(fx(4) - Fx::from_raw(1), Fx::ZERO), a.half);
        assert!(a.overlaps(&nudged));
    }

    #[test]
    fn zero_size_box_never_overlaps_at_an_edge() {
        let point = bx(2, 0, 0, 0);
        assert!(!bx(0, 0, 2, 2).overlaps(&point));
        assert!(bx(0, 0, 2, 2).overlaps(&bx(1, 0, 0, 0)));
    }

    #[test]
    fn mirroring() {
        let jab = bx(3, 1, 1, 1);
        assert_eq!(jab.mirrored(Facing::Right), jab);
        assert_eq!(jab.mirrored(Facing::Left), bx(-3, 1, 1, 1));
        assert_eq!(jab.mirrored(Facing::Left).mirrored(Facing::Left), jab);
        assert_eq!(Facing::Left.flipped(), Facing::Right);
        let at = Vec2Fx::new(fx(10), fx(0));
        assert_eq!(jab.mirrored(Facing::Left).translated(at), bx(7, 1, 1, 1));
        assert_eq!(jab.min(), Vec2Fx::new(fx(2), fx(0)));
        assert_eq!(jab.max(), Vec2Fx::new(fx(4), fx(2)));
    }

    #[test]
    fn facing_hash_differs() {
        assert_ne!(
            Facing::Left.stable_hash_u64(),
            Facing::Right.stable_hash_u64()
        );
    }
}
