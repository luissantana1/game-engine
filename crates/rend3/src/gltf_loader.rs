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

#[derive(Debug, Clone, Default)]
pub struct GltfBoneAnimation {
    pub position_times: Vec<f32>,
    pub position_values: Vec<[f32; 3]>,
    pub rotation_times: Vec<f32>,
    pub rotation_values: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, Default)]
pub struct GltfSkeletalData {
    pub inverse_bind_matrices: Vec<cgmath::Matrix4<f32>>,
    pub bone_count: u32,
    pub animations: Vec<Option<GltfBoneAnimation>>,
    pub duration: f32,
    pub bone_parents: Vec<Option<usize>>,
    /// Each joint's rest transform relative to its parent node (the glTF
    /// node's local TRS), in the same (topologically sorted) order.
    pub bone_rest_locals: Vec<cgmath::Matrix4<f32>>,
}

#[derive(Debug, Clone)]
pub struct GltfScene {
    pub meshes: Vec<GltfMesh>,
    pub skeletal_data: Option<GltfSkeletalData>,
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
    let bytes = std::fs::read(path)
        .map_err(|e| RenderError::ResourceNotFound(format!("Cannot read {path}: {e}")))?;
    let base_dir = std::path::Path::new(path).parent();
    if bytes.starts_with(b"glTF") {
        let g = gltf::Gltf::from_slice(&bytes).map_err(|e| {
            RenderError::ResourceNotFound(format!("Failed to parse GLB {path}: {e}"))
        })?;
        let blob = g.blob.as_deref().unwrap_or(&[]);
        extract_scene(&g, blob, base_dir)
    } else {
        let g = gltf::Gltf::from_reader(std::io::Cursor::new(&bytes)).map_err(|e| {
            RenderError::ResourceNotFound(format!("Failed to parse GLTF {path}: {e}"))
        })?;
        let blob = g.blob.as_deref().unwrap_or(&[]);
        extract_scene(&g, blob, base_dir)
    }
}

fn extract_scene(
    gltf: &gltf::Gltf,
    blob: &[u8],
    base_dir: Option<&std::path::Path>,
) -> Result<GltfScene, RenderError> {
    let mut meshes: Vec<GltfMesh> = Vec::new();
    let mut skeletal_data: Option<GltfSkeletalData> = None;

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

            let joints: Vec<[u16; 4]> = reader
                .read_joints(0)
                .map(|j| j.into_u16().collect())
                .unwrap_or_default();

            let weights: Vec<[f32; 4]> = reader
                .read_weights(0)
                .map(|w| w.into_f32().collect())
                .unwrap_or_default();

            let has_bones = !joints.is_empty() && joints.len() == positions.len();

            let vertices: Vec<Vertex> = positions
                .iter()
                .enumerate()
                .map(|(i, &pos)| {
                    let normal = normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
                    let tex = tex_coords.get(i).copied().unwrap_or([0.0, 0.0]);
                    if has_bones {
                        let j = joints[i];
                        let w = weights.get(i).copied().unwrap_or([0.0, 0.0, 0.0, 0.0]);
                        Vertex::with_bones(
                            pos,
                            normal,
                            tex,
                            [j[0] as u32, j[1] as u32, j[2] as u32, j[3] as u32],
                            w,
                        )
                    } else {
                        Vertex::new(pos, normal, tex)
                    }
                })
                .collect();

            let material = extract_material(primitive.material(), blob, base_dir);

            meshes.push(GltfMesh {
                mesh: MeshData { vertices, indices },
                material,
            });
        }
    }

    // GltfScene carries a single skeleton, so only the first skin is used.
    if let Some(skin) = gltf.skins().next() {
        let reader = skin.reader(|_buffer| Some(blob));
        let ibms: Vec<cgmath::Matrix4<f32>> = reader
            .read_inverse_bind_matrices()
            .map(|m| {
                m.map(|mat4: [[f32; 4]; 4]| {
                    cgmath::Matrix4::from_cols(
                        mat4[0].into(),
                        mat4[1].into(),
                        mat4[2].into(),
                        mat4[3].into(),
                    )
                })
                .collect()
            })
            .unwrap_or_default();
        if !ibms.is_empty() {
            // Build node → bone index mapping from skin joints.
            let joints: Vec<usize> = skin.joints().map(|j| j.index()).collect();
            let rest_locals: Vec<cgmath::Matrix4<f32>> = skin
                .joints()
                .map(|j| cgmath::Matrix4::from(j.transform().matrix()))
                .collect();
            let node_to_bone: std::collections::HashMap<usize, usize> = joints
                .iter()
                .enumerate()
                .map(|(bi, ni)| (*ni, bi))
                .collect();

            // Build bone parent hierarchy from GLB nodes.
            // node_id -> parent_node_id
            let mut node_parent: std::collections::HashMap<usize, usize> =
                std::collections::HashMap::new();
            for node in gltf.nodes() {
                let parent = node.index();
                for child in node.children() {
                    node_parent.insert(child.index(), parent);
                }
            }
            // Convert to bone space: bone_index -> parent_bone_index
            let bone_count = ibms.len();
            let mut bone_parents: Vec<Option<usize>> = vec![None; bone_count];
            for (bi, ni) in joints.iter().enumerate() {
                if let Some(par_ni) = node_parent.get(ni)
                    && let Some(par_bi) = node_to_bone.get(par_ni)
                {
                    bone_parents[bi] = Some(*par_bi);
                }
            }

            // Parse animations and map to per-bone data.
            let mut animations: Vec<Option<GltfBoneAnimation>> = vec![None; bone_count];
            let mut max_time: f32 = 0.0;

            for anim in gltf.animations() {
                for channel in anim.channels() {
                    let sampler = channel.sampler();
                    let target = channel.target();
                    let node_idx = target.node().index();

                    let Some(&bone_idx) = node_to_bone.get(&node_idx) else {
                        continue;
                    };
                    if bone_idx >= bone_count {
                        continue;
                    }

                    let input = sampler.input();
                    let output = sampler.output();

                    // Determine property type from accessor dimensions.
                    // VEC4 = rotation (quaternion), VEC3 = translation/scale.
                    let is_rotation =
                        matches!(output.dimensions(), gltf::accessor::Dimensions::Vec4);

                    // Read time keyframes from input accessor.
                    let times: Vec<f32> = read_accessor_f32(&input, blob);

                    if let Some(t) = times.last() {
                        max_time = max_time.max(*t);
                    }

                    let entry = animations[bone_idx].get_or_insert_with(GltfBoneAnimation::default);

                    if is_rotation {
                        let vals = read_accessor_vec4(&output, blob);
                        entry.rotation_times = times;
                        entry.rotation_values = vals;
                    } else {
                        let vals = read_accessor_vec3(&output, blob);
                        entry.position_times = times;
                        entry.position_values = vals;
                    }
                }
            }

            let some_count = animations.iter().filter(|a| a.is_some()).count();
            // Log a sample of the first animated bone's keyframe data.
            for (i, anim) in animations.iter().enumerate() {
                if let Some(a) = anim {
                    let rt = a.rotation_times.len();
                    let pt = a.position_times.len();
                    let rk = if !a.rotation_values.is_empty() {
                        let v = a.rotation_values[0];
                        format!("[{:.4},{:.4},{:.4},{:.4}]", v[0], v[1], v[2], v[3])
                    } else {
                        "none".into()
                    };
                    let pk = if !a.position_values.is_empty() {
                        let v = a.position_values[0];
                        format!("[{:.3},{:.3},{:.3}]", v[0], v[1], v[2])
                    } else {
                        "none".into()
                    };
                    tracing::info!(
                        "ANIM-DIAG bone[{}]: rot_frames={} pos_frames={} first_rot={} first_pos={}",
                        i,
                        rt,
                        pt,
                        rk,
                        pk,
                    );
                    break;
                }
            }
            tracing::info!(
                "ANIM-DIAG summary: {} bones total, {} bones animated, duration={:.3}s",
                bone_count,
                some_count,
                max_time,
            );

            // Topologically sort bones so every parent has a lower
            // index than its children. The GLB `skin.joints[]` order
            // is NOT guaranteed to be parent-first (Meshy re-exports
            // don't preserve Mixamo's original order). Downstream
            // code (`add_bone_with_parent` and
            // `evaluate_bone_transforms`) assumes parent-before-
            // child; an out-of-order hierarchy silently corrupts
            // the world transform of any child whose parent is later
            // in the array - the visible symptom is a mesh stretched
            // into a long tube.
            let perm = topological_sort_bones(&bone_parents, bone_count);
            let ibms = apply_permutation_matrix4(&ibms, &perm);
            let rest_locals = apply_permutation_matrix4(&rest_locals, &perm);
            let animations = apply_permutation_anim(&animations, &perm);
            let bone_parents = reindex_parents(&bone_parents, &perm);

            // Verify the topological invariant: every non-root bone's
            // parent index is strictly less than the bone's own
            // index. If this ever fails, the hierarchy is broken
            // and skinning will be wrong.
            for (i, par) in bone_parents.iter().enumerate() {
                if let Some(p) = par
                    && *p >= i
                {
                    tracing::warn!(
                        "TOPO-INVARIANT VIOLATED: bone[{}].parent={} (parent must be < child)",
                        i,
                        p
                    );
                }
            }
            tracing::info!(
                "TOPO-SORT: bone_count={} first_8_parents={:?}",
                bone_count,
                &bone_parents.iter().take(8).collect::<Vec<_>>()
            );

            // Reindex vertex bone_ids to match the permuted bone order.
            // The vertices were built (line 128) before the permutation,
            // so their bone_ids still reference the original GLB joint
            // order. Each vertex bone_id must be remapped through the
            // permutation so it indexes the correct row of the SSBO.
            let mut old_to_new = vec![0usize; bone_count];
            for (new_idx, &old_idx) in perm.iter().enumerate() {
                old_to_new[old_idx] = new_idx;
            }
            for mesh in &mut meshes {
                for v in &mut mesh.mesh.vertices {
                    let b = &mut v.bone_ids;
                    b[0] = old_to_new[b[0] as usize] as u32;
                    b[1] = old_to_new[b[1] as usize] as u32;
                    b[2] = old_to_new[b[2] as usize] as u32;
                    b[3] = old_to_new[b[3] as usize] as u32;
                }
            }

            skeletal_data = Some(GltfSkeletalData {
                bone_count: bone_count as u32,
                inverse_bind_matrices: ibms,
                animations,
                duration: max_time,
                bone_parents,
                bone_rest_locals: rest_locals,
            });
        }
    }

    Ok(GltfScene {
        meshes,
        skeletal_data,
    })
}

fn load_texture_from_source<'a>(
    source: gltf::image::Source<'a>,
    blob: &[u8],
    base_dir: Option<&std::path::Path>,
) -> Option<TextureData> {
    let (raw_data, mime_type) = match source {
        gltf::image::Source::View { view, mime_type } => {
            let start = view.offset();
            let end = start + view.length();
            (blob.get(start..end)?.to_vec(), mime_type)
        }
        gltf::image::Source::Uri { uri, mime_type } => {
            let path = base_dir?.join(uri);
            let data = std::fs::read(&path).ok()?;
            (
                data,
                mime_type.or_else(|| {
                    if path.extension().is_some_and(|e| e == "png") {
                        Some("image/png")
                    } else if path.extension().is_some_and(|e| e == "jpg" || e == "jpeg") {
                        Some("image/jpeg")
                    } else {
                        None
                    }
                })?,
            )
        }
    };
    let format = match mime_type {
        "image/png" => image::ImageFormat::Png,
        "image/jpeg" => image::ImageFormat::Jpeg,
        _ => return None,
    };
    let img = image::load_from_memory_with_format(&raw_data, format).ok()?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(TextureData {
        width,
        height,
        pixels: rgba.into_raw(),
    })
}

fn extract_material(
    mat: gltf::Material<'_>,
    blob: &[u8],
    base_dir: Option<&std::path::Path>,
) -> GltfMaterial {
    let pbr = mat.pbr_metallic_roughness();
    let base_color_texture = pbr.base_color_texture().and_then(|info| {
        load_texture_from_source(info.texture().source().source(), blob, base_dir)
    });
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

fn read_accessor_f32(accessor: &gltf::Accessor<'_>, blob: &[u8]) -> Vec<f32> {
    let view = match accessor.view() {
        Some(v) => v,
        None => return Vec::new(),
    };
    let offset = view.offset() + accessor.offset();
    let stride = view.stride().unwrap_or(size_of::<f32>()) as usize;
    let count = accessor.count();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let start = offset + i * stride;
        if start + 4 <= blob.len() {
            let bytes: [u8; 4] = blob[start..start + 4].try_into().unwrap();
            out.push(f32::from_le_bytes(bytes));
        }
    }
    out
}

fn read_accessor_vec3(accessor: &gltf::Accessor<'_>, blob: &[u8]) -> Vec<[f32; 3]> {
    let view = match accessor.view() {
        Some(v) => v,
        None => return Vec::new(),
    };
    let offset = view.offset() + accessor.offset();
    let stride = view.stride().unwrap_or(size_of::<f32>() * 3) as usize;
    let count = accessor.count();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let start = offset + i * stride;
        if start + 12 <= blob.len() {
            let bytes: [u8; 12] = blob[start..start + 12].try_into().unwrap();
            out.push([
                f32::from_le_bytes(bytes[0..4].try_into().unwrap()),
                f32::from_le_bytes(bytes[4..8].try_into().unwrap()),
                f32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            ]);
        }
    }
    out
}

fn read_accessor_vec4(accessor: &gltf::Accessor<'_>, blob: &[u8]) -> Vec<[f32; 4]> {
    let view = match accessor.view() {
        Some(v) => v,
        None => return Vec::new(),
    };
    let offset = view.offset() + accessor.offset();
    let stride = view.stride().unwrap_or(size_of::<f32>() * 4) as usize;
    let count = accessor.count();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let start = offset + i * stride;
        if start + 16 <= blob.len() {
            let bytes: [u8; 16] = blob[start..start + 16].try_into().unwrap();
            out.push([
                f32::from_le_bytes(bytes[0..4].try_into().unwrap()),
                f32::from_le_bytes(bytes[4..8].try_into().unwrap()),
                f32::from_le_bytes(bytes[8..12].try_into().unwrap()),
                f32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            ]);
        }
    }
    out
}

/// Topologically sort bones so every parent has a lower index than
/// its children. Returns `perm` such that `new_bone[i] = old_bone[perm[i]]`,
/// i.e. `perm[new_idx] = old_idx`. Cycles in the parent graph are
/// broken by appending the unresolvable bones at the end (they will
/// fall through to the `unwrap_or(Matrix4::identity())` path in the
/// downstream code, which is no worse than the pre-fix behavior).
fn topological_sort_bones(bone_parents: &[Option<usize>], bone_count: usize) -> Vec<usize> {
    // Build child lists for each parent.
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); bone_count];
    for (i, par) in bone_parents.iter().enumerate() {
        if let Some(p) = par
            && *p < bone_count
        {
            children[*p].push(i);
        }
    }
    // Kahn's algorithm starting from roots (parent = None).
    let mut perm: Vec<usize> = Vec::with_capacity(bone_count);
    let mut in_perm = vec![false; bone_count];
    // First pass: roots.
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for (i, par) in bone_parents.iter().enumerate() {
        if par.is_none() {
            queue.push_back(i);
            in_perm[i] = true;
        }
    }
    // Second pass: any bone whose parent was already dequeued (handles
    // disconnected components where a node has a parent that is itself
    // a root of a sub-tree; Kahn's BFS will still reach it).
    let head = 0;
    while head < perm.len() || !queue.is_empty() {
        // Drain current BFS layer, then add any newly-reachable bones.
        let layer: Vec<usize> = queue.drain(..).collect();
        for node in layer {
            perm.push(node);
            for &c in &children[node] {
                if !in_perm[c] {
                    in_perm[c] = true;
                    queue.push_back(c);
                }
            }
        }
        if queue.is_empty() {
            // Sweep for any node whose parent is now in perm but
            // wasn't reachable in the initial BFS (handles cycles,
            // multi-root, or weird parent graphs).
            let mut added_any = false;
            for i in 0..bone_count {
                if in_perm[i] {
                    continue;
                }
                if let Some(p) = bone_parents[i] {
                    if in_perm.get(p).copied().unwrap_or(false) {
                        in_perm[i] = true;
                        queue.push_back(i);
                        added_any = true;
                    }
                } else if !in_perm[i] {
                    in_perm[i] = true;
                    queue.push_back(i);
                    added_any = true;
                }
            }
            if !added_any {
                break;
            }
        }
    }
    // Append any bones we couldn't reach (cycle remnants). They keep
    // their original relative order.
    perm.extend((0..bone_count).filter(|&i| !in_perm[i]));
    perm
}

/// Reorder a parallel `Vec<Matrix4>` using the given permutation:
/// `out[i] = src[perm[i]]`.
fn apply_permutation_matrix4(
    src: &[cgmath::Matrix4<f32>],
    perm: &[usize],
) -> Vec<cgmath::Matrix4<f32>> {
    perm.iter().map(|&old_idx| src[old_idx]).collect()
}

/// Reorder a parallel `Vec<Option<GltfBoneAnimation>>` using `perm`.
fn apply_permutation_anim(
    src: &[Option<GltfBoneAnimation>],
    perm: &[usize],
) -> Vec<Option<GltfBoneAnimation>> {
    perm.iter().map(|&old_idx| src[old_idx].clone()).collect()
}

/// Reindex `bone_parents` using `perm`: the parent of `new_bone[i]`
/// is the new index of `old_bone[perm[i]]`'s old parent.
fn reindex_parents(old_parents: &[Option<usize>], perm: &[usize]) -> Vec<Option<usize>> {
    // Build old_idx -> new_idx map.
    let mut old_to_new = vec![0usize; old_parents.len()];
    for (new_idx, &old_idx) in perm.iter().enumerate() {
        old_to_new[old_idx] = new_idx;
    }
    perm.iter()
        .map(|&old_idx| old_parents[old_idx].map(|p| old_to_new[p]))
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
