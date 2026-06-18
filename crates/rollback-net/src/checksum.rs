use std::hash::{Hash, Hasher};

/// Returns a stable hasher consistent across Rust versions and platforms.
/// Uses SipHash-2-4 with fixed keys via the `siphasher`-equivalent algorithm.
/// SipHasher is deprecated in std but the algorithm itself is stable;
/// we keep the fixed-key variant for cross-platform determinism.
#[allow(deprecated)]
pub fn checksum_hasher() -> std::hash::SipHasher {
    std::hash::SipHasher::new_with_keys(0, 0)
}

/// Compute a checksum from a byte slice using the stable hasher.
pub fn checksum_bytes(data: &[u8]) -> u64 {
    let mut hasher = checksum_hasher();
    hasher.write(data);
    hasher.finish()
}

/// Example checksum function for a 2D position (x, y).
/// Uses `to_bits()` for float determinism.
pub fn checksum_position(x: f32, y: f32) -> u64 {
    let mut hasher = checksum_hasher();
    assert!(x.is_finite(), "position.x must be finite");
    assert!(y.is_finite(), "position.y must be finite");
    x.to_bits().hash(&mut hasher);
    y.to_bits().hash(&mut hasher);
    hasher.finish()
}

/// Example checksum function for a 3D position (x, y, z).
pub fn checksum_position3(x: f32, y: f32, z: f32) -> u64 {
    let mut hasher = checksum_hasher();
    assert!(x.is_finite());
    assert!(y.is_finite());
    assert!(z.is_finite());
    x.to_bits().hash(&mut hasher);
    y.to_bits().hash(&mut hasher);
    z.to_bits().hash(&mut hasher);
    hasher.finish()
}

/// Generate a checksum from an iterator of component byte slices.
/// This is used to checksum all rollback components in the world.
pub fn checksum_components<'a>(components: impl Iterator<Item = &'a [u8]>) -> u64 {
    let mut hasher = checksum_hasher();
    for data in components {
        hasher.write(data);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_checksum_hasher_is_stable() {
        let mut h1 = checksum_hasher();
        h1.write_u32(42);
        let result1 = h1.finish();

        let mut h2 = checksum_hasher();
        h2.write_u32(42);
        let result2 = h2.finish();

        assert_eq!(result1, result2, "same input must produce same hash");
    }

    #[test]
    fn test_checksum_bytes() {
        let a = checksum_bytes(&[1, 2, 3, 4]);
        let b = checksum_bytes(&[1, 2, 3, 4]);
        assert_eq!(a, b);
    }

    #[test]
    fn test_checksum_bytes_different_inputs() {
        let a = checksum_bytes(&[1, 2, 3, 4]);
        let b = checksum_bytes(&[4, 3, 2, 1]);
        assert_ne!(a, b, "different inputs must produce different hashes");
    }

    #[test]
    fn test_checksum_position_deterministic() {
        let a = checksum_position(1.5, -2.3);
        let b = checksum_position(1.5, -2.3);
        assert_eq!(a, b);
    }

    #[test]
    fn test_checksum_position_different() {
        let a = checksum_position(1.0, 2.0);
        let b = checksum_position(2.0, 1.0);
        assert_ne!(a, b);
    }

    #[test]
    fn test_checksum_position3() {
        let a = checksum_position3(0.1, 0.2, 0.3);
        let b = checksum_position3(0.1, 0.2, 0.3);
        assert_eq!(a, b);
    }

    #[test]
    fn test_checksum_components_iterator() {
        let components = vec![vec![1u8, 2, 3, 4], vec![5u8, 6, 7, 8]];
        let result = checksum_components(components.iter().map(|v| v.as_slice()));
        assert_ne!(result, 0);
    }

    #[test]
    fn test_checksum_empty_input() {
        let a = checksum_bytes(&[]);
        let b = checksum_bytes(&[]);
        assert_eq!(a, b);
    }

    #[test]
    #[should_panic(expected = "position.x must be finite")]
    fn test_checksum_position_nan_panics() {
        checksum_position(f32::NAN, 0.0);
    }

    #[test]
    #[should_panic(expected = "position.y must be finite")]
    fn test_checksum_position_infinity_panics() {
        checksum_position(0.0, f32::INFINITY);
    }

    #[test]
    fn test_float_bit_representation() {
        let zero = 0.0f32;
        let neg_zero = -0.0f32;
        assert_eq!(zero.to_bits(), 0x00000000);
        assert_eq!(neg_zero.to_bits(), 0x80000000);
        assert_ne!(zero.to_bits(), neg_zero.to_bits());
        assert_eq!(zero, neg_zero);
    }
}
