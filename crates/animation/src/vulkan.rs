//! Vulkan integration helpers for the animation system.
//!
//! Thin wrappers around cgmath conversions used by the renderer.
//! The animation crate stays decoupled from engine-core by working
//! with cgmath types directly.
//!
//! See `specs/005-animation-system/contracts/animation-system-interface.md`
//! section 2.7 for the contract.

use cgmath::Matrix4;

/// Convert a model matrix from cgmath's `Matrix4<f32>` to a
/// column-major `[[f32; 4]; 4]` suitable for uploading to a Vulkan
/// uniform buffer object (UBO).
///
/// Note: the source doc (`vulkanalia_full_animation_system.md`)
/// defined a struct `UBO { pub model: glam::Mat4 }` that the
/// renderer populated directly. We use the existing
/// `Transform::to_matrix()` in `engine-core/src/components.rs`
/// which already returns `[[f32; 4]; 4]`; the renderer passes
/// that result here (wrapped in `Matrix4::from(...)`) to make
/// the column-major conversion explicit at the renderer call site.
pub fn model_matrix_ubo(matrix: Matrix4<f32>) -> [[f32; 4]; 4] {
    matrix.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::SquareMatrix;

    #[test]
    fn test_model_matrix_ubo_translation() {
        // A pure translation matrix should have w = (tx, ty, tz, 1).
        let m = Matrix4::from_translation(cgmath::Vector3::new(1.0, 2.0, 3.0));
        let ubo = model_matrix_ubo(m);
        assert_eq!(ubo[3][0], 1.0);
        assert_eq!(ubo[3][1], 2.0);
        assert_eq!(ubo[3][2], 3.0);
        assert_eq!(ubo[3][3], 1.0);
    }

    #[test]
    fn test_model_matrix_ubo_identity() {
        let ubo = model_matrix_ubo(Matrix4::identity());
        // Identity: diagonal is 1, off-diagonal is 0.
        for (col, col_ubo) in ubo.iter().enumerate() {
            for (row, &val) in col_ubo.iter().enumerate() {
                let expected = if col == row { 1.0 } else { 0.0 };
                assert_eq!(val, expected, "ubo[{}][{}]", col, row);
            }
        }
    }
}
