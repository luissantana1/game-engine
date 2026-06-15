pub mod error;
pub mod world;
pub mod snapshot;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Unique identifier for an entity in the ECS world.
pub type EntityId = u64;
/// Identifies a unique archetype (set of component types).
pub type ArchetypeId = u16;
/// Identifies a component type for archetype column mapping.
pub type ComponentTypeId = u32;

/// Marker trait for types that can be stored as ECS components.
pub trait Component: 'static + Send + Sync {}
/// Marker trait for bundles of components used during entity spawning.
pub trait ComponentBundle: 'static + Send + Sync {}

impl<T: 'static + Send + Sync> Component for T {}
impl<T: 'static + Send + Sync> ComponentBundle for T {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityMeta {
    pub id: EntityId,
    pub generation: u32,
    pub archetype: Option<ArchetypeId>,
}

#[derive(Debug, Clone)]
pub struct Archetype {
    pub id: ArchetypeId,
    pub component_types: Vec<ComponentTypeId>,
    pub entities: Vec<EntityId>,
    pub columns: HashMap<ComponentTypeId, Vec<Vec<u8>>>,
}

impl Archetype {
    pub fn new(id: ArchetypeId, component_types: Vec<ComponentTypeId>) -> Self {
        Self {
            id,
            component_types: {
                let mut types = component_types;
                types.sort();
                types.dedup();
                types
            },
            entities: Vec::new(),
            columns: HashMap::new(),
        }
    }

    pub fn entity_count(&self) -> u32 {
        self.entities.len() as u32
    }
}

#[derive(Debug, Clone)]
pub struct ArchetypeSnapshot {
    pub archetype_id: ArchetypeId,
    pub component_types: Vec<ComponentTypeId>,
    pub column_data: Vec<Vec<u8>>,
    pub entity_count: u32,
}

#[derive(Debug, Clone)]
pub struct WorldSnapshot {
    pub frame: u64,
    pub archetype_data: Vec<ArchetypeSnapshot>,
    pub checksum: u64,
}
