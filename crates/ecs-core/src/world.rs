use crate::{Archetype, ArchetypeId, ComponentTypeId, EntityId, EntityMeta, ComponentBundle};
use std::collections::HashMap;

pub struct World {
    pub archetypes: Vec<Archetype>,
    pub entity_metadata: Vec<EntityMeta>,
    next_id: u64,
    next_archetype_id: ArchetypeId,
    archetype_map: HashMap<Vec<ComponentTypeId>, ArchetypeId>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        Self {
            archetypes: Vec::new(),
            entity_metadata: Vec::new(),
            next_id: 1,
            next_archetype_id: 0,
            archetype_map: HashMap::new(),
        }
    }

    pub fn spawn(&mut self, _components: impl ComponentBundle) -> EntityId {
        let id = self.next_id;
        self.next_id += 1;

        let meta = EntityMeta {
            id,
            generation: 0,
            archetype: None,
        };
        self.entity_metadata.push(meta);

        let archetype_id = self.ensure_archetype(Vec::new());
        let archetype = &mut self.archetypes[archetype_id as usize];
        archetype.entities.push(id);
        if let Some(meta) = self.entity_metadata.iter_mut().find(|m| m.id == id) {
            meta.archetype = Some(archetype_id);
        }

        id
    }

    pub fn despawn(&mut self, entity: EntityId) {
        if let Some(meta) = self.entity_metadata.iter_mut().find(|m| m.id == entity) {
            meta.generation += 1;
            if let Some(archetype_id) = meta.archetype {
                let archetype = &mut self.archetypes[archetype_id as usize];
                archetype.entities.retain(|e| *e != entity);
            }
            meta.archetype = None;
        }
    }

    pub fn archetype(&self, id: ArchetypeId) -> Option<&Archetype> {
        self.archetypes.get(id as usize)
    }

    fn ensure_archetype(&mut self, component_types: Vec<ComponentTypeId>) -> ArchetypeId {
        let mut sorted = component_types;
        sorted.sort();
        sorted.dedup();

        if let Some(&id) = self.archetype_map.get(&sorted) {
            return id;
        }

        let id = self.next_archetype_id;
        self.next_archetype_id += 1;
        let archetype = Archetype::new(id, sorted.clone());
        self.archetypes.push(archetype);
        self.archetype_map.insert(sorted, id);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spawn_entity() {
        let mut world = World::new();
        let id = world.spawn(());
        assert!(id > 0, "Entity ID should be non-zero");
    }

    #[test]
    fn test_spawn_increments_id() {
        let mut world = World::new();
        let id1 = world.spawn(());
        let id2 = world.spawn(());
        assert!(id2 > id1, "Entity IDs should be monotonically increasing");
    }

    #[test]
    fn test_despawn_entity() {
        let mut world = World::new();
        let id = world.spawn(());
        world.despawn(id);
        let meta = world.entity_metadata.iter().find(|m| m.id == id);
        assert!(meta.is_some(), "Metadata should still exist after despawn");
        if let Some(m) = meta {
            assert!(m.archetype.is_none(), "Archetype should be None after despawn");
            assert_eq!(m.generation, 1, "Generation should increment on despawn");
        }
    }

    #[test]
    fn test_world_default() {
        let world = World::default();
        assert!(world.archetypes.is_empty());
        assert!(world.entity_metadata.is_empty());
    }
}
