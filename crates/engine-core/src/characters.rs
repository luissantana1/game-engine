//! Skinned characters: load a `.glb` onto the GPU and spawn it into the world.
//!
//! Characters follow the n64-character asset contract
//! (`documentation/3d/n64-character-skill/engine/ENGINE_INTEGRATION.md`): one
//! skin, one primitive per material, vertex colours, named clips with
//! `loop` / `root_motion` / `duration` in their extras. Other skinned glTF
//! files load too, with PBR materials.

use std::path::{Path, PathBuf};

use ecs_core::world::World;
use rend3::Renderer;
use rend3::gltf_loader::{GltfClip, GltfSkeletalData, MaterialBlend};
use rend3::mesh::MAX_BONES;
use rend3::renderer::TextureOptions;

use crate::components::{MeshRef, SkeletalClip, SkeletalMeshComponent, Transform};

/// A character to load at startup.
#[derive(Debug, Clone, Copy)]
pub struct CharacterSpec {
    pub name: &'static str,
    /// Path relative to the working directory.
    pub path: &'static str,
    /// Where it stands in the world (feet at y = 0).
    pub position: [f32; 3],
}

/// The characters shown by the demo scene. Other models in
/// `assets/characters/` (e.g. `guy/guy.glb`) can be added here; each needs
/// its own `position`.
pub const DEMO_CHARACTERS: &[CharacterSpec] = &[
    CharacterSpec {
        name: "farmer",
        path: "assets/characters/farmer/farmer.glb",
        position: [-0.35, 0.0, 0.0],
    },
    CharacterSpec {
        name: "fisherman",
        path: "assets/characters/fisherman/fisherman.glb",
        position: [0.35, 0.0, 0.0],
    },
];

/// One drawable piece of a character (one glTF primitive / material).
#[derive(Debug, Clone)]
pub struct CharacterPart {
    pub mesh: u64,
    pub texture: Option<u64>,
    pub material_mode: u32,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
}

/// A character whose meshes and textures are on the GPU.
#[derive(Debug, Clone)]
pub struct LoadedCharacter {
    pub name: String,
    pub position: [f32; 3],
    pub parts: Vec<CharacterPart>,
    pub skeleton: Option<GltfSkeletalData>,
    /// First bone of this character in the renderer's shared bone buffer.
    pub bone_offset: u32,
}

impl LoadedCharacter {
    pub fn bone_count(&self) -> u32 {
        self.skeleton.as_ref().map_or(0, |s| s.bone_count)
    }
}

/// Load `spec` and upload its meshes and textures. `bone_offset` is where its
/// bones start in the shared bone buffer; the caller advances it by
/// [`LoadedCharacter::bone_count`].
pub fn load_character(
    renderer: &mut Renderer,
    spec: &CharacterSpec,
    bone_offset: u32,
) -> Result<LoadedCharacter, String> {
    let path: PathBuf = Path::new(spec.path).to_path_buf();
    let scene = rend3::gltf_loader::load_gltf_scene(&path.to_string_lossy())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if scene.meshes.is_empty() {
        return Err(format!("{}: no meshes", path.display()));
    }
    if let Some(sk) = &scene.skeletal_data
        && bone_offset + sk.bone_count > MAX_BONES
    {
        return Err(format!(
            "{} bones would exceed the bone buffer ({MAX_BONES} bones in total)",
            sk.bone_count
        ));
    }
    let instance = renderer
        .instance()
        .cloned()
        .ok_or("renderer has no Vulkan instance")?;

    let mut parts = Vec::with_capacity(scene.meshes.len());
    for m in &scene.meshes {
        let mesh = renderer
            .upload_mesh(&m.mesh, &instance)
            .map_err(|e| format!("mesh upload: {e}"))?;
        let texture = match &m.material.base_color_texture {
            Some(tex) => {
                // N64 textures are tiny pixel art: no mip chain, and the
                // sampler's wrap mode comes from the file (tiles repeat,
                // decals clamp).
                let options = TextureOptions {
                    mipmaps: m.material.blend == MaterialBlend::Pbr,
                    repeat: m.material.texture_repeat,
                };
                Some(
                    renderer
                        .upload_texture_with_options(
                            tex.width,
                            tex.height,
                            &tex.pixels,
                            &instance,
                            options,
                        )
                        .map_err(|e| format!("texture upload: {e}"))?,
                )
            }
            None => None,
        };
        parts.push(CharacterPart {
            mesh,
            texture,
            material_mode: m.material.blend.shader_mode(),
            base_color: m.material.base_color,
            metallic: m.material.metallic,
            roughness: m.material.roughness,
        });
    }

    let character = LoadedCharacter {
        name: spec.name.to_string(),
        position: spec.position,
        parts,
        skeleton: scene.skeletal_data,
        bone_offset,
    };
    tracing::info!(
        "loaded character '{}': {} parts, {} bones, clips {:?}",
        character.name,
        character.parts.len(),
        character.bone_count(),
        character
            .skeleton
            .as_ref()
            .map(|s| s.clips.iter().map(|c| c.name.as_str()).collect::<Vec<_>>())
            .unwrap_or_default(),
    );
    Ok(character)
}

/// Convert a loaded glTF clip into per-bone engine animations.
pub fn to_skeletal_clip(clip: &GltfClip) -> SkeletalClip {
    let bones = clip
        .bones
        .iter()
        .map(|track| {
            track.as_ref().map(|t| {
                let mut a = animation::Animation::new(clip.duration);
                for (time, v) in t.position_times.iter().zip(&t.position_values) {
                    a.add_position_key(*time, cgmath::Vector3::new(v[0], v[1], v[2]));
                }
                for (time, v) in t.rotation_times.iter().zip(&t.rotation_values) {
                    // glTF stores quaternions as [x, y, z, w].
                    a.add_rotation_key(*time, cgmath::Quaternion::new(v[3], v[0], v[1], v[2]));
                }
                a
            })
        })
        .collect();
    SkeletalClip {
        name: clip.name.clone(),
        bones,
        duration: clip.duration,
        looping: clip.looping,
        events: clip.events.clone(),
    }
}

/// The entities of a spawned character. Move it by setting the same
/// `Transform` on all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnedCharacter {
    /// Carries the skeleton (`SkeletalMeshComponent`).
    pub root: ecs_core::EntityId,
    /// One per mesh part.
    pub parts: Vec<ecs_core::EntityId>,
}

impl SpawnedCharacter {
    /// Place the whole character.
    pub fn set_transform(&self, world: &mut World, transform: Transform) {
        for id in std::iter::once(&self.root).chain(&self.parts) {
            if let Some(t) = world.get_mut::<Transform>(*id) {
                *t = transform;
            }
        }
    }
}

/// Spawn `character` into `world`: one entity carrying the skeleton, plus one
/// entity per mesh part at the same transform.
///
/// Clips with root motion (e.g. `walk`, which moves the character forward)
/// are left out: the demo plays everything in place and cycles through the
/// remaining clips.
pub fn spawn_character(world: &mut World, character: &LoadedCharacter) -> SpawnedCharacter {
    let transform = Transform {
        position: character.position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };

    let root = world.spawn(());
    world.add_component(root, transform);
    if let Some(sk) = &character.skeleton {
        let mut mesh = animation::SkeletalMesh::new();
        for (i, ibm) in sk.inverse_bind_matrices.iter().enumerate() {
            let parent = sk.bone_parents.get(i).and_then(|p| *p);
            let _ = mesh.add_bone_with_parent(*ibm, parent);
        }
        mesh.bone_rest_locals = sk.bone_rest_locals.clone();
        let clips: Vec<SkeletalClip> = sk
            .clips
            .iter()
            .filter(|c| !c.root_motion)
            .map(to_skeletal_clip)
            .collect();
        let mut comp = SkeletalMeshComponent {
            skeletal: mesh,
            clips,
            auto_cycle: true,
            bone_offset: character.bone_offset,
            ..Default::default()
        };
        comp.play("idle");
        world.add_component(root, comp);
    }

    let mut parts = Vec::with_capacity(character.parts.len());
    for part in &character.parts {
        let id = world.spawn(());
        parts.push(id);
        world.add_component(id, transform);
        world.add_component(
            id,
            MeshRef {
                mesh_handle: part.mesh,
                base_color: part.base_color,
                metallic: part.metallic,
                roughness: part.roughness,
                base_color_texture: part.texture,
                material_mode: part.material_mode,
                bone_offset: character.bone_offset,
            },
        );
    }
    SpawnedCharacter { root, parts }
}
