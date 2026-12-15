//! `Fx`: Q16.16 fixed-point numbers, and `Vec2Fx`.
//!
//! An `Fx` is an `i32` counting 1/65536ths, so it holds values from about
//! −32768 to +32768 with a step of about 0.000015. Integer arithmetic is
//! exact and identical on every platform, unlike floating point.
//!
//! Rules:
//! - Multiplication and division **round toward zero** (they truncate).
//! - Overflow panics in debug builds (like Rust integers) and wraps in
//!   release builds. Gameplay values stay far inside the range.
//! - Division by zero panics.

use std::fmt;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use ecs_core::{StableHash, StableHasher};

/// Number of fractional bits.
pub const FRAC_BITS: u32 = 16;
const ONE_RAW: i32 = 1 << FRAC_BITS;

/// A Q16.16 fixed-point number.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fx(i32);

/// Narrow a 64-bit intermediate result, checking for overflow in debug.
#[inline]
fn narrow(v: i64) -> i32 {
    debug_assert!(
        i32::try_from(v).is_ok(),
        "Fx overflow: {} is outside the Q16.16 range",
        v as f64 / ONE_RAW as f64
    );
    v as i32
}

impl Fx {
    pub const ZERO: Fx = Fx(0);
    pub const ONE: Fx = Fx(ONE_RAW);
    pub const HALF: Fx = Fx(ONE_RAW / 2);
    pub const MIN: Fx = Fx(i32::MIN);
    pub const MAX: Fx = Fx(i32::MAX);

    /// From the raw count of 1/65536ths.
    pub const fn from_raw(raw: i32) -> Fx {
        Fx(raw)
    }

    /// The raw count of 1/65536ths.
    pub const fn raw(self) -> i32 {
        self.0
    }

    /// A whole number. Panics in debug outside −32768..=32767.
    pub const fn from_int(n: i32) -> Fx {
        debug_assert!(n >= -32768 && n <= 32767, "Fx::from_int out of range");
        Fx(n << FRAC_BITS)
    }

    /// `num / den`, rounded toward zero: `from_ratio(3, 2)` is 1.5,
    /// `from_ratio(1, 3)` is 0.33332824… Use it to write decimals exactly
    /// (`from_ratio(15, 10)` instead of `1.5`).
    pub const fn from_ratio(num: i32, den: i32) -> Fx {
        let v = ((num as i64) << FRAC_BITS) / den as i64;
        debug_assert!(
            v >= i32::MIN as i64 && v <= i32::MAX as i64,
            "Fx::from_ratio overflow"
        );
        Fx(v as i32)
    }

    /// For the renderer only: never feed the result back into the
    /// simulation.
    pub fn to_f32(self) -> f32 {
        self.0 as f32 / ONE_RAW as f32
    }

    /// The whole part, rounded toward zero.
    pub const fn to_int(self) -> i32 {
        if self.0 >= 0 {
            self.0 >> FRAC_BITS
        } else {
            -((-(self.0 as i64)) >> FRAC_BITS) as i32
        }
    }

    pub const fn abs(self) -> Fx {
        Fx(self.0.abs())
    }

    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    /// −1, 0 or 1.
    pub const fn signum(self) -> Fx {
        Fx::from_int(self.0.signum())
    }

    /// Square root, rounded down. Panics on a negative number.
    pub fn sqrt(self) -> Fx {
        assert!(self.0 >= 0, "Fx::sqrt of a negative number");
        // sqrt(raw / 2^16) * 2^16 = sqrt(raw * 2^16).
        Fx(isqrt_u64((self.0 as u64) << FRAC_BITS) as i32)
    }
}

/// Integer square root, rounded down (Newton's method; exact).
fn isqrt_u64(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

impl Add for Fx {
    type Output = Fx;
    fn add(self, rhs: Fx) -> Fx {
        Fx(self.0 + rhs.0)
    }
}

impl Sub for Fx {
    type Output = Fx;
    fn sub(self, rhs: Fx) -> Fx {
        Fx(self.0 - rhs.0)
    }
}

impl Neg for Fx {
    type Output = Fx;
    fn neg(self) -> Fx {
        Fx(-self.0)
    }
}

impl AddAssign for Fx {
    fn add_assign(&mut self, rhs: Fx) {
        *self = *self + rhs;
    }
}

impl SubAssign for Fx {
    fn sub_assign(&mut self, rhs: Fx) {
        *self = *self - rhs;
    }
}

impl Mul for Fx {
    type Output = Fx;
    /// Rounded toward zero.
    fn mul(self, rhs: Fx) -> Fx {
        Fx(narrow((self.0 as i64 * rhs.0 as i64) / ONE_RAW as i64))
    }
}

impl Div for Fx {
    type Output = Fx;
    /// Rounded toward zero. Panics on division by zero.
    fn div(self, rhs: Fx) -> Fx {
        Fx(narrow(((self.0 as i64) << FRAC_BITS) / rhs.0 as i64))
    }
}

impl Mul<i32> for Fx {
    type Output = Fx;
    fn mul(self, rhs: i32) -> Fx {
        Fx(narrow(self.0 as i64 * rhs as i64))
    }
}

impl Div<i32> for Fx {
    type Output = Fx;
    /// Rounded toward zero.
    fn div(self, rhs: i32) -> Fx {
        Fx(self.0 / rhs)
    }
}

impl StableHash for Fx {
    fn stable_hash(&self, h: &mut StableHasher) {
        self.0.stable_hash(h);
    }
}

impl fmt::Debug for Fx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fx({})", self)
    }
}

impl fmt::Display for Fx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // f64 holds every Q16.16 value exactly.
        write!(f, "{}", self.0 as f64 / ONE_RAW as f64)
    }
}

/// A 2D vector of [`Fx`]. The simulation is 2D: +X right, +Y up.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Vec2Fx {
    pub x: Fx,
    pub y: Fx,
}

impl Vec2Fx {
    pub const ZERO: Vec2Fx = Vec2Fx {
        x: Fx::ZERO,
        y: Fx::ZERO,
    };

    pub const fn new(x: Fx, y: Fx) -> Vec2Fx {
        Vec2Fx { x, y }
    }

    /// Length, rounded down. Computed in 64 bits, so it doesn't overflow
    /// for any vector whose length fits in an `Fx`.
    pub fn length(self) -> Fx {
        let sq = self.x.0 as i64 * self.x.0 as i64 + self.y.0 as i64 * self.y.0 as i64;
        // sqrt(sq) is already in raw units.
        Fx(narrow(isqrt_u64(sq as u64) as i64))
    }

    /// For the renderer only.
    pub fn to_f32(self) -> [f32; 2] {
        [self.x.to_f32(), self.y.to_f32()]
    }
}

impl Add for Vec2Fx {
    type Output = Vec2Fx;
    fn add(self, rhs: Vec2Fx) -> Vec2Fx {
        Vec2Fx::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2Fx {
    type Output = Vec2Fx;
    fn sub(self, rhs: Vec2Fx) -> Vec2Fx {
        Vec2Fx::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Neg for Vec2Fx {
    type Output = Vec2Fx;
    fn neg(self) -> Vec2Fx {
        Vec2Fx::new(-self.x, -self.y)
    }
}

impl AddAssign for Vec2Fx {
    fn add_assign(&mut self, rhs: Vec2Fx) {
        *self = *self + rhs;
    }
}

impl SubAssign for Vec2Fx {
    fn sub_assign(&mut self, rhs: Vec2Fx) {
        *self = *self - rhs;
    }
}

impl Mul<Fx> for Vec2Fx {
    type Output = Vec2Fx;
    fn mul(self, rhs: Fx) -> Vec2Fx {
        Vec2Fx::new(self.x * rhs, self.y * rhs)
    }
}

impl StableHash for Vec2Fx {
    fn stable_hash(&self, h: &mut StableHasher) {
        self.x.stable_hash(h);
        self.y.stable_hash(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn r(n: i32, d: i32) -> Fx {
        Fx::from_ratio(n, d)
    }

    #[test]
    fn constants_and_conversions() {
        assert_eq!(Fx::ONE.raw(), 65536);
        assert_eq!(Fx::from_int(3).raw(), 3 * 65536);
        assert_eq!(Fx::from_int(-2).raw(), -2 * 65536);
        assert_eq!(r(3, 2).raw(), 98304);
        assert_eq!(r(15, 10), r(3, 2));
        assert_eq!(Fx::HALF, r(1, 2));
        assert_eq!(r(3, 2).to_f32(), 1.5);
        assert_eq!(format!("{}", r(-5, 4)), "-1.25");
    }

    #[test]
    fn ratios_round_toward_zero() {
        // 1/3 = 21845.33 raw -> 21845; -1/3 -> -21845 (not -21846).
        assert_eq!(r(1, 3).raw(), 21845);
        assert_eq!(r(-1, 3).raw(), -21845);
        assert_eq!(r(1, -3).raw(), -21845);
        assert_eq!(r(2, 3).raw(), 43690);
    }

    #[test]
    fn exact_arithmetic() {
        assert_eq!(r(3, 2) + r(1, 4), r(7, 4));
        assert_eq!(r(3, 2) - Fx::from_int(2), r(-1, 2));
        assert_eq!(r(3, 2) * r(3, 2), r(9, 4));
        assert_eq!(r(-3, 2) * r(3, 2), r(-9, 4));
        assert_eq!(Fx::from_int(9) / Fx::from_int(4), r(9, 4));
        assert_eq!(Fx::from_int(-9) / Fx::from_int(4), r(-9, 4));
        assert_eq!(r(5, 2) * 3, r(15, 2));
        assert_eq!(r(15, 2) / 3, r(5, 2));
        assert_eq!(-r(1, 4), r(-1, 4));
    }

    #[test]
    fn multiplication_and_division_truncate_toward_zero() {
        // (1/3 raw) * 3 = 65535 raw, one step short of 1: truncation.
        assert_eq!((r(1, 3) * Fx::from_int(3)).raw(), 65535);
        assert_eq!((r(-1, 3) * Fx::from_int(3)).raw(), -65535);
        // Smallest step times one half: 0.5 raw truncates to 0 either sign.
        assert_eq!((Fx::from_raw(1) * Fx::HALF).raw(), 0);
        assert_eq!((Fx::from_raw(-1) * Fx::HALF).raw(), 0);
        assert_eq!((Fx::ONE / Fx::from_int(3)).raw(), 21845);
        assert_eq!((-Fx::ONE / Fx::from_int(3)).raw(), -21845);
        assert_eq!((Fx::from_raw(-7) / 2).raw(), -3);
    }

    #[test]
    fn to_int_truncates() {
        assert_eq!(r(7, 2).to_int(), 3);
        assert_eq!(r(-7, 2).to_int(), -3);
        assert_eq!(Fx::from_raw(-1).to_int(), 0);
    }

    #[test]
    fn sqrt_and_length() {
        assert_eq!(Fx::from_int(4).sqrt(), Fx::from_int(2));
        assert_eq!(r(9, 4).sqrt(), r(3, 2));
        assert_eq!(Fx::ZERO.sqrt(), Fx::ZERO);
        // sqrt(2) = 1.41421356… -> 92681.9 raw, rounded down.
        assert_eq!(Fx::from_int(2).sqrt().raw(), 92681);
        let v = Vec2Fx::new(Fx::from_int(3), Fx::from_int(-4));
        assert_eq!(v.length(), Fx::from_int(5));
        // Big components that would overflow an Fx multiply still work.
        let v = Vec2Fx::new(Fx::from_int(30000), Fx::from_int(-1000));
        assert_eq!(v.length().to_int(), 30016);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Fx overflow")]
    fn overflow_panics_in_debug() {
        let _ = Fx::from_int(30000) * Fx::from_int(30000);
    }

    #[test]
    #[should_panic]
    fn division_by_zero_panics() {
        let _ = Fx::ONE / Fx::ZERO;
    }

    #[test]
    fn vectors() {
        let a = Vec2Fx::new(Fx::ONE, Fx::from_int(2));
        let b = Vec2Fx::new(r(1, 2), Fx::from_int(-1));
        assert_eq!(a + b, Vec2Fx::new(r(3, 2), Fx::ONE));
        assert_eq!(a - b, Vec2Fx::new(r(1, 2), Fx::from_int(3)));
        assert_eq!(a * Fx::HALF, Vec2Fx::new(r(1, 2), Fx::ONE));
        assert_eq!(-a, Vec2Fx::new(-Fx::ONE, Fx::from_int(-2)));
    }

    #[test]
    fn hash_depends_on_value() {
        assert_eq!(r(3, 2).stable_hash_u64(), r(15, 10).stable_hash_u64());
        assert_ne!(r(3, 2).stable_hash_u64(), r(3, 4).stable_hash_u64());
        let v = Vec2Fx::new(Fx::ONE, Fx::ZERO);
        let w = Vec2Fx::new(Fx::ZERO, Fx::ONE);
        assert_ne!(v.stable_hash_u64(), w.stable_hash_u64());
    }

    proptest! {
        #[test]
        fn add_sub_round_trip(a in -1_000_000_000i32..1_000_000_000, b in -1_000_000_000i32..1_000_000_000) {
            let (a, b) = (Fx::from_raw(a), Fx::from_raw(b));
            prop_assert_eq!(a + b - b, a);
        }

        #[test]
        fn mul_matches_exact_rational(a in -2_000_000i32..2_000_000, b in -2_000_000i32..2_000_000) {
            // The exact product in raw units is a*b/65536; Fx truncates it.
            let exact = (a as i64 * b as i64) / 65536;
            prop_assert_eq!((Fx::from_raw(a) * Fx::from_raw(b)).raw() as i64, exact);
        }

        #[test]
        fn mul_is_commutative(a in -2_000_000i32..2_000_000, b in -2_000_000i32..2_000_000) {
            prop_assert_eq!(Fx::from_raw(a) * Fx::from_raw(b), Fx::from_raw(b) * Fx::from_raw(a));
        }

        #[test]
        fn sqrt_is_floor(raw in 0i32..i32::MAX) {
            let s = Fx::from_raw(raw).sqrt().raw() as i128;
            let target = (raw as i128) << 16;
            prop_assert!(s * s <= target && (s + 1) * (s + 1) > target);
        }
    }
}
