use cgmath::{Deg, Matrix4, Point3, Quaternion, Rotation, Rotation3, Vector3};

pub type CameraHandle = u64;

#[derive(Debug, Clone)]
pub enum CameraMode {
    Orbit {
        theta: f32,
        phi: f32,
        distance: f32,
        target: [f32; 3],
    },
    FirstPerson {
        pitch: f32,
        yaw: f32,
        position: [f32; 3],
    },
    Follow {
        target_entity: u64,
        offset: [f32; 3],
        lerp_speed: f32,
        /// Resolved target position updated each frame by the follow system.
        current_target: [f32; 3],
    },
}

#[derive(Debug, Clone)]
pub struct CameraParams {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_y_radians: f32,
    pub near_plane: f32,
    pub far_plane: f32,
}

impl CameraMode {
    pub fn orbit(theta: f32, phi: f32, distance: f32, target: [f32; 3]) -> Self {
        Self::Orbit {
            theta,
            phi,
            distance,
            target,
        }
    }

    pub fn first_person(pitch: f32, yaw: f32, position: [f32; 3]) -> Self {
        Self::FirstPerson {
            pitch,
            yaw,
            position,
        }
    }

    pub fn follow(target_entity: u64, offset: [f32; 3]) -> Self {
        Self::Follow {
            target_entity,
            offset,
            lerp_speed: 5.0,
            current_target: [0.0, 0.0, 0.0],
        }
    }

    pub fn compute_view(&self) -> ([f32; 3], [f32; 3]) {
        match self {
            Self::Orbit {
                theta,
                phi,
                distance,
                target,
            } => {
                let target_v = cgmath::vec3(target[0], target[1], target[2]);
                let eye = target_v
                    + Vector3::new(
                        theta.sin() * phi.cos() * distance,
                        phi.sin() * distance,
                        theta.cos() * phi.cos() * distance,
                    );
                ([eye.x, eye.y, eye.z], *target)
            }
            Self::FirstPerson {
                pitch,
                yaw,
                position,
            } => {
                let pitch_rot = Quaternion::from_angle_x(Deg(*pitch));
                let yaw_rot = Quaternion::from_angle_y(Deg(*yaw));
                let rot = yaw_rot * pitch_rot;
                let forward = rot.rotate_vector(Vector3::unit_z());
                let pos = cgmath::vec3(position[0], position[1], position[2]);
                let target = pos + forward;
                (position.to_owned(), [target.x, target.y, target.z])
            }
            Self::Follow {
                current_target,
                offset,
                ..
            } => {
                let target_v =
                    cgmath::vec3(current_target[0], current_target[1], current_target[2]);
                let offset_v = cgmath::vec3(offset[0], offset[1], offset[2]);
                let eye = target_v - offset_v;
                ([eye.x, eye.y, eye.z], *current_target)
            }
        }
    }
}

impl CameraParams {
    pub fn view_matrix(&self) -> Matrix4<f32> {
        let eye = Point3::new(self.position[0], self.position[1], self.position[2]);
        let target = Point3::new(self.target[0], self.target[1], self.target[2]);
        let up = Vector3::new(self.up[0], self.up[1], self.up[2]);
        Matrix4::look_at_rh(eye, target, up)
    }

    pub fn projection_matrix(&self, aspect: f32) -> Matrix4<f32> {
        let mut proj = cgmath::perspective(
            cgmath::Rad(self.fov_y_radians),
            aspect,
            self.near_plane,
            self.far_plane,
        );
        // Vulkan clip-space has Y pointing DOWN, but cgmath::perspective
        // produces an OpenGL-style matrix (Y up). Negate row 1 to flip Y.
        proj[1][1] = -proj[1][1];
        proj
    }

    pub fn from_mode(mode: &CameraMode) -> Self {
        let (position, target) = mode.compute_view();
        Self {
            position,
            target,
            up: [0.0, 1.0, 0.0],
            fov_y_radians: std::f32::consts::FRAC_PI_4,
            near_plane: 0.1,
            far_plane: 100.0,
        }
    }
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
