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

/// How a material combines its texture with the vertex colour.
///
/// The N64 modes follow the n64-character asset contract
/// (`documentation/3d/n64-character-skill/engine/ENGINE_INTEGRATION.md`):
/// the material name says which one (`vertex_color`, `decal_*`, `tile_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialBlend {
    /// PBR lighting of `base_color * texture * vertex colour`.
    #[default]
    Pbr,
    /// N64: the vertex colour only (shading is baked into it).
    VertexColor,
    /// N64: texture over the vertex colour by texture alpha (faces, emblems).
    Decal,
    /// N64: texture times vertex colour (tiled cloth).
    Tile,
}

impl MaterialBlend {
    /// The value the shader expects in its `material_mode` push constant.
    pub fn shader_mode(self) -> u32 {
        match self {
            MaterialBlend::Pbr => 0,
            MaterialBlend::VertexColor => 1,
            MaterialBlend::Decal => 2,
            MaterialBlend::Tile => 3,
        }
    }

    /// Pick the blend mode from a glTF material name.
    pub fn from_material_name(name: Option<&str>) -> Self {
        match name {
            Some("vertex_color") => MaterialBlend::VertexColor,
            Some(n) if n.starts_with("decal_") => MaterialBlend::Decal,
            Some(n) if n.starts_with("tile_") => MaterialBlend::Tile,
            _ => MaterialBlend::Pbr,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GltfMaterial {
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub base_color_texture: Option<TextureData>,
    pub blend: MaterialBlend,
    /// The texture's sampler repeats (tiling) instead of clamping.
    pub texture_repeat: bool,
}

impl Default for GltfMaterial {
    fn default() -> Self {
        Self {
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            base_color_texture: None,
            blend: MaterialBlend::Pbr,
            texture_repeat: false,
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

/// One glTF animation, split per bone.
#[derive(Debug, Clone, Default)]
pub struct GltfClip {
    pub name: String,
    /// Clip length in seconds (`extras.duration`, else the last keyframe).
    pub duration: f32,
    /// `extras.loop`; clips without extras loop.
    pub looping: bool,
    /// `extras.root_motion`: the clip moves the `root` bone through space.
    pub root_motion: bool,
    /// Indexed like the skeleton's bones.
    pub bones: Vec<Option<GltfBoneAnimation>>,
    /// `extras.events`: named moments in the clip (`hit`, `footstep_l`,
    /// `takeoff`, `land`, …), sorted by time.
    pub events: Vec<ClipEvent>,
}

/// A named moment in a clip.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipEvent {
    /// Seconds from the start of the clip.
    pub time: f32,
    pub name: String,
}

impl GltfClip {
    /// Time of the first event called `name`.
    pub fn event_time(&self, name: &str) -> Option<f32> {
        self.events.iter().find(|e| e.name == name).map(|e| e.time)
    }
}

#[derive(Debug, Clone, Default)]
pub struct GltfSkeletalData {
    pub inverse_bind_matrices: Vec<cgmath::Matrix4<f32>>,
    pub bone_count: u32,
    /// The first clip's tracks (kept for callers that play one clip).
    pub animations: Vec<Option<GltfBoneAnimation>>,
    /// The first clip's duration.
    pub duration: f32,
    /// Every clip in the file, in file order.
    pub clips: Vec<GltfClip>,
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

            let colors: Vec<[f32; 4]> = reader
                .read_colors(0)
                .map(|c| c.into_rgba_f32().collect())
                .unwrap_or_default();

            let has_bones = !joints.is_empty() && joints.len() == positions.len();

            let vertices: Vec<Vertex> = positions
                .iter()
                .enumerate()
                .map(|(i, &pos)| {
                    let normal = normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
                    let tex = tex_coords.get(i).copied().unwrap_or([0.0, 0.0]);
                    let mut v = if has_bones {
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
                    };
                    if let Some(c) = colors.get(i) {
                        v.color = *c;
                    }
                    v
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

            // Parse each glTF animation into its own clip, split per bone.
            let mut clips: Vec<GltfClip> = Vec::new();
            for anim in gltf.animations() {
                let mut bones: Vec<Option<GltfBoneAnimation>> = vec![None; bone_count];
                let mut max_time: f32 = 0.0;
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

                    let times: Vec<f32> = read_accessor_f32(&sampler.input(), blob);
                    if let Some(t) = times.last() {
                        max_time = max_time.max(*t);
                    }
                    let entry = bones[bone_idx].get_or_insert_with(GltfBoneAnimation::default);
                    let output = sampler.output();
                    match target.property() {
                        gltf::animation::Property::Rotation => {
                            entry.rotation_times = times;
                            entry.rotation_values = read_accessor_vec4(&output, blob);
                        }
                        gltf::animation::Property::Translation => {
                            entry.position_times = times;
                            entry.position_values = read_accessor_vec3(&output, blob);
                        }
                        // Scale and morph weights are not animated by the engine.
                        _ => {}
                    }
                }

                let extras: serde_json::Value = anim
                    .extras()
                    .as_ref()
                    .and_then(|raw| serde_json::from_str(raw.get()).ok())
                    .unwrap_or_default();
                let duration = extras
                    .get("duration")
                    .and_then(|d| d.as_f64())
                    .map_or(max_time, |d| d as f32);
                let clip = GltfClip {
                    name: anim
                        .name()
                        .map_or_else(|| format!("clip_{}", anim.index()), str::to_owned),
                    duration,
                    looping: extras.get("loop").and_then(|l| l.as_bool()).unwrap_or(true),
                    root_motion: extras
                        .get("root_motion")
                        .and_then(|r| r.as_bool())
                        .unwrap_or(false),
                    bones,
                    events: parse_events(&extras),
                };
                tracing::info!(
                    "clip '{}': {:.2}s, loop={}, root_motion={}, {} bones animated",
                    clip.name,
                    clip.duration,
                    clip.looping,
                    clip.root_motion,
                    clip.bones.iter().filter(|b| b.is_some()).count(),
                );
                clips.push(clip);
            }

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
            for clip in &mut clips {
                clip.bones = apply_permutation_anim(&clip.bones, &perm);
            }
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

            let (animations, duration) = clips
                .first()
                .map(|c| (c.bones.clone(), c.duration))
                .unwrap_or_else(|| (vec![None; bone_count], 0.0));
            skeletal_data = Some(GltfSkeletalData {
                bone_count: bone_count as u32,
                inverse_bind_matrices: ibms,
                animations,
                duration,
                clips,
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
    let texture_repeat = pbr.base_color_texture().is_some_and(|info| {
        matches!(
            info.texture().sampler().wrap_s(),
            gltf::texture::WrappingMode::Repeat
        )
    });
    GltfMaterial {
        base_color: pbr.base_color_factor(),
        metallic: pbr.metallic_factor(),
        roughness: pbr.roughness_factor(),
        base_color_texture,
        blend: MaterialBlend::from_material_name(mat.name()),
        texture_repeat,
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

/// `extras.events` (`[{"t": 0.38, "name": "hit"}, …]`), sorted by time.
/// Entries without a time or name are skipped.
fn parse_events(extras: &serde_json::Value) -> Vec<ClipEvent> {
    let mut events: Vec<ClipEvent> = extras
        .get("events")
        .and_then(|e| e.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|e| {
                    Some(ClipEvent {
                        time: e.get("t")?.as_f64()? as f32,
                        name: e.get("name")?.as_str()?.to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    events.sort_by(|a, b| a.time.total_cmp(&b.time));
    events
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
            ..Default::default()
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
            ..Default::default()
        };
        assert!(material.base_color_texture.is_none());
    }

    #[test]
    fn material_blend_from_name() {
        use MaterialBlend::*;
        assert_eq!(
            MaterialBlend::from_material_name(Some("vertex_color")),
            VertexColor
        );
        assert_eq!(MaterialBlend::from_material_name(Some("decal_face")), Decal);
        assert_eq!(MaterialBlend::from_material_name(Some("tile_0")), Tile);
        assert_eq!(MaterialBlend::from_material_name(Some("Material.001")), Pbr);
        assert_eq!(MaterialBlend::from_material_name(None), Pbr);
    }

    fn farmer_path() -> String {
        format!(
            "{}/../../assets/characters/farmer/farmer.glb",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    // Regression: every glTF animation used to be merged into one track set,
    // so a file with idle + walk + chop played all of them at once.
    #[test]
    fn clip_events_load_sorted() {
        let scene = load_gltf_scene(&farmer_path()).unwrap();
        let sk = scene.skeletal_data.unwrap();
        let jump = sk.clips.iter().find(|c| c.name == "jump").unwrap();
        let names: Vec<_> = jump.events.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["takeoff", "apex", "land", "cancel_window"]);
        assert_eq!(jump.event_time("apex"), Some(0.5));
        assert_eq!(jump.event_time("missing"), None);
        let idle = sk.clips.iter().find(|c| c.name == "idle").unwrap();
        assert!(idle.events.is_empty());
    }

    #[test]
    fn clips_load_separately_with_extras() {
        let scene = load_gltf_scene(&farmer_path()).unwrap();
        let sk = scene.skeletal_data.unwrap();
        let names: Vec<_> = sk.clips.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "idle",
                "walk",
                "walk_inplace",
                "chop",
                "jump",
                "run",
                "run_inplace",
                "dash",
                "skid",
                "teeter",
                "walk_fast",
                "walk_fast_inplace",
                "jab",
                "up_air",
                "hurt",
                "ledge_hang",
                "ledge_climb",
                "down_attack",
                "neutral_air",
                "forward_air",
                "up_attack",
                "back_air",
                "down_air",
                "shield",
                "spot_dodge",
                "roll",
                "air_dodge",
                "helpless",
                "dizzy",
                "grab",
                "hold",
                "pummel",
                "throw_forward",
                "throw_back",
                "throw_up",
                "throw_down",
                "grabbed",
                "thrown",
                "slammed",
                "grab_release",
                "ledge_attack",
                "ledge_roll",
            ]
        );
        let run = &sk.clips[5];
        assert!((run.duration - 0.4).abs() < 1e-6);
        assert!(run.looping && run.root_motion);
        assert!(!sk.clips[6].root_motion, "run_inplace stays put");

        let chop = &sk.clips[3];
        assert!((chop.duration - 32.0 / 60.0).abs() < 1e-4);
        assert!(!chop.looping);
        assert!(!chop.root_motion);
        assert!(sk.clips[1].root_motion, "walk moves the root");
        // Idle animates fewer bones than chop: tracks were not merged.
        let animated = |c: &GltfClip| c.bones.iter().filter(|b| b.is_some()).count();
        assert!(animated(&sk.clips[0]) < animated(chop));
        assert_eq!(sk.bone_count, 16);
    }

    #[test]
    fn n64_materials_and_vertex_colors_load() {
        let scene = load_gltf_scene(&farmer_path()).unwrap();
        let blends: Vec<_> = scene.meshes.iter().map(|m| m.material.blend).collect();
        assert_eq!(
            blends,
            [
                MaterialBlend::VertexColor,
                MaterialBlend::Decal,
                MaterialBlend::Tile
            ]
        );
        // The face decal clamps, the plaid tile repeats.
        assert!(!scene.meshes[1].material.texture_repeat);
        assert!(scene.meshes[2].material.texture_repeat);
        // Vertex colours are read (the body is not all white).
        assert!(
            scene.meshes[0]
                .mesh
                .vertices
                .iter()
                .any(|v| v.color != [1.0, 1.0, 1.0, 1.0])
        );
    }
}
