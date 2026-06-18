use cgmath::{InnerSpace, Matrix, Matrix4, Vector4};

#[derive(Debug, Clone)]
pub struct Frustum {
    planes: [Vector4<f32>; 6],
}

impl Frustum {
    pub fn from_view_proj(vp: Matrix4<f32>) -> Self {
        // Transpose to row-major, then extract planes from columns
        let t = vp.transpose();
        let (x, y, z, w) = (t.x, t.y, t.z, t.w);
        let left = w + x;
        let right = w - x;
        let bottom = w + y;
        let top = w - y;
        let near = w + z;
        let far = w - z;

        Self {
            planes: [
                Self::normalize_plane(left),
                Self::normalize_plane(right),
                Self::normalize_plane(bottom),
                Self::normalize_plane(top),
                Self::normalize_plane(near),
                Self::normalize_plane(far),
            ],
        }
    }

    fn normalize_plane(p: Vector4<f32>) -> Vector4<f32> {
        let len = (p.x * p.x + p.y * p.y + p.z * p.z).sqrt();
        if len > 0.0 { p / len } else { p }
    }

    pub fn contains_sphere(&self, center: [f32; 3], radius: f32) -> bool {
        let c = Vector4::new(center[0], center[1], center[2], 1.0);
        for plane in &self.planes {
            if plane.dot(c) < -radius {
                return false;
            }
        }
        true
    }

    pub fn contains_aabb(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        for plane in &self.planes {
            let px = if plane.x >= 0.0 { max[0] } else { min[0] };
            let py = if plane.y >= 0.0 { max[1] } else { min[1] };
            let pz = if plane.z >= 0.0 { max[2] } else { min[2] };
            let dot = plane.x * px + plane.y * py + plane.z * pz + plane.w;
            if dot < 0.0 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::{Matrix4, SquareMatrix};

    #[test]
    fn test_identity_frustum() {
        let f = Frustum::from_view_proj(Matrix4::identity());
        assert!(f.contains_sphere([0.0, 0.0, 0.0], 0.0));
    }

    #[test]
    fn test_sphere_visible() {
        let proj = cgmath::perspective(cgmath::Deg(90.0), 1.0, 0.1, 100.0);
        let view = Matrix4::look_at_rh(
            cgmath::Point3::new(0.0, 0.0, 5.0),
            cgmath::Point3::new(0.0, 0.0, 0.0),
            cgmath::Vector3::unit_y(),
        );
        let f = Frustum::from_view_proj(proj * view);
        assert!(f.contains_sphere([0.0, 0.0, 0.0], 1.0));
        assert!(!f.contains_sphere([0.0, 0.0, 20.0], 1.0));
    }

    #[test]
    fn test_aabb_visible() {
        let proj = cgmath::perspective(cgmath::Deg(90.0), 1.0, 0.1, 100.0);
        let view = Matrix4::look_at_rh(
            cgmath::Point3::new(0.0, 0.0, 5.0),
            cgmath::Point3::new(0.0, 0.0, 0.0),
            cgmath::Vector3::unit_y(),
        );
        let f = Frustum::from_view_proj(proj * view);
        assert!(f.contains_aabb([-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]));
        assert!(!f.contains_aabb([10.0, 10.0, 10.0], [11.0, 11.0, 11.0]));
    }
}
