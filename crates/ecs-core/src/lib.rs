pub mod error;
pub mod snapshot;
pub mod world;

use serde::{Deserialize, Serialize};
use std::any::TypeId;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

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

/// Iterator over entities with a specific component type.
pub struct QueryIter<'a, T> {
    archetype_index: usize,
    entity_index: usize,
    archetypes: &'a [Archetype],
    type_id: ComponentTypeId,
    _phantom: PhantomData<&'a T>,
}

impl<'a, T: Component> Iterator for QueryIter<'a, T> {
    type Item = (EntityId, &'a T);

    fn next(&mut self) -> Option<Self::Item> {
        while self.archetype_index < self.archetypes.len() {
            let arch = &self.archetypes[self.archetype_index];
            if arch.component_types.contains(&self.type_id)
                && self.entity_index < arch.entities.len()
            {
                let entity_id = arch.entities[self.entity_index];
                if let Some(col) = arch.columns.get(&self.type_id) {
                    let bytes = &col[self.entity_index];
                    let component = unsafe { &*(bytes.as_ptr().cast::<T>()) };
                    self.entity_index += 1;
                    return Some((entity_id, component));
                }
            }
            self.archetype_index += 1;
            self.entity_index = 0;
        }
        None
    }
}

/// Global registry mapping TypeId → ComponentTypeId for runtime component identification.
static COMPONENT_TYPE_REGISTRY: LazyLock<Mutex<HashMap<TypeId, ComponentTypeId>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_TYPE_ID: AtomicU32 = AtomicU32::new(1);

pub fn type_to_component_id<T: 'static>() -> ComponentTypeId {
    let type_id = TypeId::of::<T>();
    let mut map = COMPONENT_TYPE_REGISTRY.lock().unwrap();
    *map.entry(type_id)
        .or_insert_with(|| NEXT_TYPE_ID.fetch_add(1, Ordering::Relaxed))
}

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
    pub entity_ids: Vec<EntityId>,
}

#[derive(Debug, Clone)]
pub struct WorldSnapshot {
    pub frame: u64,
    pub archetype_data: Vec<ArchetypeSnapshot>,
    pub checksum: u64,
    pub next_id: u64,
    pub next_archetype_id: ArchetypeId,
    pub entity_metadata: Vec<EntityMeta>,
}
