use crate::error::RenderError;
use crate::mesh::MeshData;

pub fn load_gltf_mesh(path: &str) -> Result<MeshData, RenderError> {
    let _ = path;
    Err(RenderError::ResourceNotFound(
        "GLTF loading not yet implemented".into(),
    ))
}
