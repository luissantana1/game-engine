//! Platform-independent hashing for rollback checksums.
//!
//! [`StableHasher`] always feeds integers as little-endian bytes and widens
//! `usize` to `u64`, so 32-bit and 64-bit peers produce the same checksum.
//! Floats are hashed by bit pattern, which is what bitwise determinism needs.

use std::hash::Hasher;
#[allow(deprecated)]
use std::hash::SipHasher;

/// SipHash-2-4 with fixed keys and explicit little-endian encoding.
#[derive(Debug, Clone)]
pub struct StableHasher(#[allow(deprecated)] SipHasher);

impl Default for StableHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl StableHasher {
    pub fn new() -> Self {
        #[allow(deprecated)]
        Self(SipHasher::new_with_keys(
            0x1234_5678_9abc_def0,
            0x0fed_cba9_8765_4321,
        ))
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        // Length prefix so that ["ab", "c"] and ["a", "bc"] differ.
        self.write_u64(bytes.len() as u64);
        self.0.write(bytes);
    }

    pub fn write_u8(&mut self, v: u8) {
        self.0.write(&[v]);
    }

    pub fn write_u16(&mut self, v: u16) {
        self.0.write(&v.to_le_bytes());
    }

    pub fn write_u32(&mut self, v: u32) {
        self.0.write(&v.to_le_bytes());
    }

    pub fn write_u64(&mut self, v: u64) {
        self.0.write(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.write_u32(v.to_bits());
    }

    pub fn write_f64(&mut self, v: f64) {
        self.write_u64(v.to_bits());
    }

    pub fn finish(&self) -> u64 {
        self.0.finish()
    }
}

/// Deterministic, platform-independent hashing used for rollback checksums.
///
/// Implement it for components with [`impl_stable_hash!`](crate::impl_stable_hash),
/// or by hand for enums and types that should only hash part of their state.
pub trait StableHash {
    fn stable_hash(&self, hasher: &mut StableHasher);

    /// Convenience: hash `self` alone and return the digest.
    fn stable_hash_u64(&self) -> u64 {
        let mut hasher = StableHasher::new();
        self.stable_hash(&mut hasher);
        hasher.finish()
    }
}

macro_rules! impl_int {
    ($($t:ty => $m:ident as $as:ty),* $(,)?) => {
        $(impl StableHash for $t {
            fn stable_hash(&self, h: &mut StableHasher) {
                h.$m(*self as $as);
            }
        })*
    };
}

impl_int!(
    u8 => write_u8 as u8,
    i8 => write_u8 as u8,
    u16 => write_u16 as u16,
    i16 => write_u16 as u16,
    u32 => write_u32 as u32,
    i32 => write_u32 as u32,
    u64 => write_u64 as u64,
    i64 => write_u64 as u64,
    usize => write_u64 as u64,
    isize => write_u64 as u64,
);

impl StableHash for bool {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_u8(*self as u8);
    }
}

impl StableHash for f32 {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_f32(*self);
    }
}

impl StableHash for f64 {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_f64(*self);
    }
}

impl StableHash for str {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_bytes(self.as_bytes());
    }
}

impl StableHash for String {
    fn stable_hash(&self, h: &mut StableHasher) {
        self.as_str().stable_hash(h);
    }
}

impl<T: StableHash> StableHash for [T] {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_u64(self.len() as u64);
        for item in self {
            item.stable_hash(h);
        }
    }
}

impl<T: StableHash, const N: usize> StableHash for [T; N] {
    fn stable_hash(&self, h: &mut StableHasher) {
        for item in self {
            item.stable_hash(h);
        }
    }
}

impl<T: StableHash> StableHash for Vec<T> {
    fn stable_hash(&self, h: &mut StableHasher) {
        self.as_slice().stable_hash(h);
    }
}

impl<T: StableHash> StableHash for Option<T> {
    fn stable_hash(&self, h: &mut StableHasher) {
        match self {
            None => h.write_u8(0),
            Some(v) => {
                h.write_u8(1);
                v.stable_hash(h);
            }
        }
    }
}

impl<T: StableHash + ?Sized> StableHash for &T {
    fn stable_hash(&self, h: &mut StableHasher) {
        (**self).stable_hash(h);
    }
}

macro_rules! impl_tuple {
    ($($name:ident),+) => {
        impl<$($name: StableHash),+> StableHash for ($($name,)+) {
            #[allow(non_snake_case)]
            fn stable_hash(&self, h: &mut StableHasher) {
                let ($($name,)+) = self;
                $($name.stable_hash(h);)+
            }
        }
    };
}

impl_tuple!(A);
impl_tuple!(A, B);
impl_tuple!(A, B, C);
impl_tuple!(A, B, C, D);
impl_tuple!(A, B, C, D, E);

/// Implement [`StableHash`] for a struct by hashing the listed fields in order.
///
/// ```
/// struct Pos { x: f32, y: f32 }
/// ecs_core::impl_stable_hash!(Pos { x, y });
/// ```
#[macro_export]
macro_rules! impl_stable_hash {
    ($ty:ty { $($field:ident),* $(,)? }) => {
        impl $crate::StableHash for $ty {
            fn stable_hash(&self, hasher: &mut $crate::StableHasher) {
                $( $crate::StableHash::stable_hash(&self.$field, hasher); )*
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_value_same_hash() {
        assert_eq!(
            (1u32, 2.5f32).stable_hash_u64(),
            (1u32, 2.5f32).stable_hash_u64()
        );
    }

    #[test]
    fn usize_hashes_like_u64() {
        assert_eq!(7usize.stable_hash_u64(), 7u64.stable_hash_u64());
    }

    #[test]
    fn length_prefix_prevents_concatenation_collisions() {
        let a = (vec![1u8, 2], vec![3u8]);
        let b = (vec![1u8], vec![2u8, 3]);
        assert_ne!(a.stable_hash_u64(), b.stable_hash_u64());
    }

    #[test]
    fn floats_hash_by_bits() {
        assert_ne!(0.0f32.stable_hash_u64(), (-0.0f32).stable_hash_u64());
    }

    #[test]
    fn option_distinguishes_none_and_some() {
        assert_ne!(None::<u8>.stable_hash_u64(), Some(0u8).stable_hash_u64());
    }

    struct Pos {
        x: f32,
        y: f32,
    }
    crate::impl_stable_hash!(Pos { x, y });

    #[test]
    fn macro_hashes_fields_in_order() {
        let p = Pos { x: 1.0, y: 2.0 };
        assert_eq!(p.stable_hash_u64(), (1.0f32, 2.0f32).stable_hash_u64());
    }
}
