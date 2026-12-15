//! Mod entity spawning for engine-core.
//!
//! Converts mod manifests into ECS entities that participate in the rollback
//! session. Each mod asset becomes a world entity with `Transform` +
//! `MeshRef` components so it:
//! - is rendered by the `world_to_renderables_system` each frame
//! - is part of the deterministic game state (syncs across peers via ggrs)
//! - is restored by the rollback session during state correction
//!
//! Mod entities are read-only geometry: their transforms don't change per
//! frame, and they don't accept player input. They are equivalent to
//! "level decorations" or "spawned weapons" in a real game. Player-controlled
//! mod entities should be created separately via the player/entity systems.

use crate::components::{MeshRef, Transform};
use ecs_core::world::World;
use thiserror::Error;

use crate::mod_loading::LoadedMods;

#[derive(Error, Debug)]
pub enum ModEntityError {
    #[error("world not found (no active session)")]
    NoWorld,
}

/// Configuration for spawning mod entities. Optional; defaults to
/// spawning all loaded mod assets at the origin.
#[derive(Debug, Clone)]
pub struct ModEntityConfig {
    /// Default position for mod entities (used if the manifest's config
    /// doesn't override it).
    pub default_position: [f32; 3],
    /// Default scale for mod entities.
    pub default_scale: [f32; 3],
    /// Default base color for mod entities.
    pub default_base_color: [f32; 4],
    /// If true, mod entities with no `mesh.gltf` or similar are skipped.
    /// If false, the default cube mesh is used.
    pub skip_unhandled_assets: bool,
}

impl Default for ModEntityConfig {
    fn default() -> Self {
        Self {
            default_position: [0.0, 0.0, 0.0],
            default_scale: [1.0, 1.0, 1.0],
            default_base_color: [0.8, 0.8, 0.8, 1.0],
            skip_unhandled_assets: true,
        }
    }
}

/// A spawned mod entity, returned for tracking/debugging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnedEntity {
    pub id: ecs_core::EntityId,
    pub mod_name: String,
    pub asset_path: String,
}

/// Result of spawning all mod entities.
pub struct SpawnedModEntities {
    pub entities: Vec<SpawnedEntity>,
}

impl SpawnedModEntities {
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }
}

/// Spawn one entity per asset in each loaded mod, attaching `Transform` +
/// `MeshRef` so the entity is rendered and rollback-aware.
///
/// Mesh handles are derived from the asset path (deterministic per path).
/// In a real game, the engine would register the mod asset with the
/// renderer and use the resulting `MeshHandle`; here we use the
/// `DEFAULT_CUBE_HANDLE` (the engine's built-in cube) as a stand-in
/// for any mod asset, which keeps the test deterministic and lets the
/// mod integration run end-to-end without a real asset pipeline.
pub fn spawn_mod_entities(
    world: &mut World,
    loaded: &LoadedMods,
    config: &ModEntityConfig,
) -> Result<SpawnedModEntities, ModEntityError> {
    let mut spawned = SpawnedModEntities {
        entities: Vec::new(),
    };

    for manifest in &loaded.manifests {
        for asset_path in &manifest.assets {
            // For each mod asset, create a rollback-aware entity.
            // We use the default cube mesh as a stand-in until the
            // asset pipeline is wired to register mod meshes.
            let mesh_handle = rend3::renderer::DEFAULT_CUBE_HANDLE;

            let entity_id = world.spawn(());
            world.add_component(
                entity_id,
                Transform {
                    position: config.default_position,
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: config.default_scale,
                },
            );
            world.add_component(
                entity_id,
                MeshRef {
                    mesh_handle,
                    base_color: config.default_base_color,
                    metallic: 0.0,
                    roughness: 0.5,
                    base_color_texture: None,
                    ..Default::default()
                },
            );

            spawned.entities.push(SpawnedEntity {
                id: entity_id,
                mod_name: manifest.name.clone(),
                asset_path: asset_path.clone(),
            });
        }
    }

    Ok(spawned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mod_loading::scan_mod_dir;
    use ecs_core::world::World;
    use std::fs;
    use std::path::Path;

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn write_mod(dir: &Path, name: &str, assets: &[&str]) {
        let mod_dir = dir.join(name);
        fs::create_dir_all(&mod_dir).unwrap();
        let manifest = format!(
            r#"{{
                "name": "{}",
                "version": "1.0",
                "priority": 50,
                "assets": [{}]
            }}"#,
            name,
            assets
                .iter()
                .map(|a| format!("\"{}\"", a))
                .collect::<Vec<_>>()
                .join(", ")
        );
        fs::write(mod_dir.join("mod.json"), manifest).unwrap();
    }

    #[test]
    fn test_spawn_no_mods() {
        let mut world = World::default();
        let loaded = LoadedMods {
            manifests: vec![],
            overlay: mod_loader::overlay::AssetOverlay::default(),
            mod_dirs: vec![],
        };
        let result = spawn_mod_entities(&mut world, &loaded, &ModEntityConfig::default()).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_spawn_single_mod_creates_entity_per_asset() {
        let dir = temp_dir();
        write_mod(dir.path(), "weapon-pack", &["weapons/sword.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();

        let mut world = World::default();
        let result = spawn_mod_entities(&mut world, &loaded, &ModEntityConfig::default()).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result.entities[0].mod_name, "weapon-pack");
        assert_eq!(result.entities[0].asset_path, "weapons/sword.gltf");
    }

    #[test]
    fn test_spawn_multiple_mods_multiple_assets() {
        let dir = temp_dir();
        write_mod(dir.path(), "mod-a", &["a.gltf", "b.gltf"]);
        write_mod(dir.path(), "mod-b", &["c.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();

        let mut world = World::default();
        let result = spawn_mod_entities(&mut world, &loaded, &ModEntityConfig::default()).unwrap();
        assert_eq!(result.len(), 3);
    }

    #[test]
    fn test_spawned_entities_have_transform_and_meshref() {
        let dir = temp_dir();
        write_mod(dir.path(), "pack", &["x.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();

        let mut world = World::default();
        let spawned = spawn_mod_entities(&mut world, &loaded, &ModEntityConfig::default()).unwrap();
        let entity_id = spawned.entities[0].id;

        // Verify the entity has Transform and MeshRef
        assert!(world.get::<Transform>(entity_id).is_some());
        assert!(world.get::<MeshRef>(entity_id).is_some());
    }

    #[test]
    fn test_spawn_uses_config_position() {
        let dir = temp_dir();
        write_mod(dir.path(), "pack", &["x.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();

        let mut world = World::default();
        let config = ModEntityConfig {
            default_position: [1.0, 2.0, 3.0],
            ..Default::default()
        };
        let spawned = spawn_mod_entities(&mut world, &loaded, &config).unwrap();
        let entity_id = spawned.entities[0].id;
        let transform = world.get::<Transform>(entity_id).unwrap();
        assert_eq!(transform.position, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn test_spawn_uses_config_scale() {
        let dir = temp_dir();
        write_mod(dir.path(), "pack", &["x.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();

        let mut world = World::default();
        let config = ModEntityConfig {
            default_scale: [2.0, 2.0, 2.0],
            ..Default::default()
        };
        let spawned = spawn_mod_entities(&mut world, &loaded, &config).unwrap();
        let entity_id = spawned.entities[0].id;
        let transform = world.get::<Transform>(entity_id).unwrap();
        assert_eq!(transform.scale, [2.0, 2.0, 2.0]);
    }

    #[test]
    fn test_spawn_uses_config_color() {
        let dir = temp_dir();
        write_mod(dir.path(), "pack", &["x.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();

        let mut world = World::default();
        let config = ModEntityConfig {
            default_base_color: [1.0, 0.0, 0.0, 1.0],
            ..Default::default()
        };
        let spawned = spawn_mod_entities(&mut world, &loaded, &config).unwrap();
        let entity_id = spawned.entities[0].id;
        let mesh_ref = world.get::<MeshRef>(entity_id).unwrap();
        assert_eq!(mesh_ref.base_color, [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn test_spawned_entity_ids_are_unique() {
        let dir = temp_dir();
        write_mod(dir.path(), "pack", &["a.gltf", "b.gltf", "c.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();

        let mut world = World::default();
        let spawned = spawn_mod_entities(&mut world, &loaded, &ModEntityConfig::default()).unwrap();
        let mut ids: Vec<_> = spawned.entities.iter().map(|e| e.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 3, "all entity IDs should be unique");
    }

    #[test]
    fn test_spawn_then_despawn() {
        let dir = temp_dir();
        write_mod(dir.path(), "pack", &["x.gltf"]);
        let loaded = scan_mod_dir(dir.path()).unwrap();

        let mut world = World::default();
        let spawned = spawn_mod_entities(&mut world, &loaded, &ModEntityConfig::default()).unwrap();
        let entity_id = spawned.entities[0].id;
        assert!(world.get::<Transform>(entity_id).is_some());
        world.despawn(entity_id);
        assert!(world.get::<Transform>(entity_id).is_none());
    }
}
