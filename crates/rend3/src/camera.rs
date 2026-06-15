pub type CameraHandle = u64;

#[derive(Debug, Clone)]
pub struct CameraParams {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_y_radians: f32,
    pub near_plane: f32,
    pub far_plane: f32,
}

impl Default for CameraParams {
    fn default() -> Self {
        Self {
            position: [0.0, 2.0, 5.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_radians: std::f32::consts::FRAC_PI_4,
            near_plane: 0.1,
            far_plane: 100.0,
        }
    }
}
