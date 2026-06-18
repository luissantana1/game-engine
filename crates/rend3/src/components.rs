use crate::camera::CameraHandle;
use crate::light::LightHandle;
use crate::mesh::MeshHandle;

pub struct MeshRenderer {
    pub mesh: MeshHandle,
    pub visible: bool,
}

pub struct CameraComponent {
    pub camera: CameraHandle,
    pub active: bool,
}

pub struct LightSource {
    pub light: LightHandle,
    pub active: bool,
}
