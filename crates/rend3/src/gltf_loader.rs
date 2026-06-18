use crate::error::RenderError;
use crate::mesh::{MeshData, TextureHandle, Vertex};
use crate::renderer::Renderer;
use vulkanalia::prelude::v1_0::Instance;

#[derive(Debug, Clone)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct GltfMaterial {
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub base_color_texture: Option<TextureData>,
}

impl Default for GltfMaterial {
    fn default() -> Self {
        Self {
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            base_color_texture: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GltfMesh {
    pub mesh: MeshData,
    pub material: GltfMaterial,
}

#[derive(Debug, Clone)]
pub struct GltfScene {
    pub meshes: Vec<GltfMesh>,
}

pub fn load_gltf_mesh(path: &str) -> Result<MeshData, RenderError> {
    let scene = load_gltf_scene(path)?;
    if scene.meshes.is_empty() {
        return Err(RenderError::ResourceNotFound(format!(
            "No mesh found in {path}"
        )));
    }
    Ok(scene.meshes.into_iter().next().unwrap().mesh)
}

pub fn load_gltf_scene(path: &str) -> Result<GltfScene, RenderError> {
    let file = std::fs::File::open(path)
        .map_err(|e| RenderError::ResourceNotFound(format!("Cannot open {path}: {e}")))?;
    let reader = std::io::BufReader::new(file);
    let gltf = gltf::Gltf::from_reader(reader)
        .map_err(|e| RenderError::ResourceNotFound(format!("Failed to parse GLTF {path}: {e}")))?;

    let blob = gltf.blob.as_deref().unwrap_or(&[]);
    let mut meshes: Vec<GltfMesh> = Vec::new();

    for mesh in gltf.meshes() {
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|_buffer| Some(blob));

            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .ok_or_else(|| RenderError::ResourceNotFound("Mesh has no positions".into()))?
                .collect();

            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|n| n.collect())
                .unwrap_or_default();

            let tex_coords: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|t| t.into_f32().collect())
                .unwrap_or_default();

            let indices: Vec<u16> = reader
                .read_indices()
                .map(|i| i.into_u32().map(|i| i as u16).collect())
                .unwrap_or_default();

            let vertices: Vec<Vertex> = positions
                .iter()
                .enumerate()
                .map(|(i, &pos)| {
                    let normal = normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
                    let tex = tex_coords.get(i).copied().unwrap_or([0.0, 0.0]);
                    Vertex::new(pos, normal, tex)
                })
                .collect();

            let material = extract_material(primitive.material(), blob);

            meshes.push(GltfMesh {
                mesh: MeshData { vertices, indices },
                material,
            });
        }
    }

    Ok(GltfScene { meshes })
}

fn load_texture_from_source<'a>(
    source: gltf::image::Source<'a>,
    blob: &[u8],
) -> Option<TextureData> {
    let (raw_data, mime_type) = match source {
        gltf::image::Source::View { view, mime_type } => {
            let start = view.offset();
            let end = start + view.length();
            (blob.get(start..end)?, mime_type)
        }
        gltf::image::Source::Uri { .. } => return None,
    };
    let format = match mime_type {
        "image/png" => image::ImageFormat::Png,
        "image/jpeg" => image::ImageFormat::Jpeg,
        _ => return None,
    };
    let img = image::load_from_memory_with_format(raw_data, format).ok()?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(TextureData {
        width,
        height,
        pixels: rgba.into_raw(),
    })
}

fn extract_material(mat: gltf::Material<'_>, blob: &[u8]) -> GltfMaterial {
    let pbr = mat.pbr_metallic_roughness();
    let base_color_texture = pbr
        .base_color_texture()
        .and_then(|info| load_texture_from_source(info.texture().source().source(), blob));
    GltfMaterial {
        base_color: pbr.base_color_factor(),
        metallic: pbr.metallic_factor(),
        roughness: pbr.roughness_factor(),
        base_color_texture,
    }
}

pub fn load_gltf(path: &str) -> Result<GltfScene, RenderError> {
    load_gltf_scene(path)
}

/// Upload all base-color textures found in a GLTF scene to the GPU.
/// Returns a `Vec<Option<TextureHandle>>` with one entry per mesh, in the
/// same order as `gltf_scene.meshes`. A `None` entry means the mesh has no
/// base-color texture (or the texture source is an external URI).
pub fn upload_gltf_textures(
    renderer: &mut Renderer,
    instance: &Instance,
    gltf_scene: &GltfScene,
) -> Result<Vec<Option<TextureHandle>>, RenderError> {
    gltf_scene
        .meshes
        .iter()
        .map(|m| match &m.material.base_color_texture {
            Some(tex) => renderer
                .upload_texture(tex.width, tex.height, &tex.pixels, instance)
                .map(Some),
            None => Ok(None),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_texture_data_preserved_through_material() {
        let pixels = vec![
            255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ];
        let tex = TextureData {
            width: 2,
            height: 2,
            pixels: pixels.clone(),
        };
        let material = GltfMaterial {
            base_color: [1.0, 0.5, 0.5, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            base_color_texture: Some(tex),
        };
        let loaded = material.base_color_texture.unwrap();
        assert_eq!(loaded.width, 2);
        assert_eq!(loaded.height, 2);
        assert_eq!(loaded.pixels, pixels);
    }

    #[test]
    fn test_no_texture_produces_none() {
        let material = GltfMaterial {
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            base_color_texture: None,
        };
        assert!(material.base_color_texture.is_none());
    }
}
