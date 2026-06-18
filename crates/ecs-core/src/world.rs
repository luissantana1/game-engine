use crate::{
    Archetype, ArchetypeId, Component, ComponentBundle, ComponentTypeId, EntityId, EntityMeta,
    QueryIter, type_to_component_id,
};
use std::collections::HashMap;
use std::marker::PhantomData;

pub struct World {
    pub archetypes: Vec<Archetype>,
    pub entity_metadata: Vec<EntityMeta>,
    pub(crate) next_id: u64,
    pub(crate) next_archetype_id: ArchetypeId,
    pub(crate) archetype_map: HashMap<Vec<ComponentTypeId>, ArchetypeId>,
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
                if let Some(pos) = archetype.entities.iter().position(|e| *e == entity) {
                    archetype.entities.remove(pos);
                    for col in archetype.columns.values_mut() {
                        if pos < col.len() {
                            col.remove(pos);
                        }
                    }
                }
            }
            meta.archetype = None;
        }
    }

    pub fn archetype(&self, id: ArchetypeId) -> Option<&Archetype> {
        self.archetypes.get(id as usize)
    }

    pub fn query<T: Component>(&self) -> QueryIter<'_, T> {
        QueryIter {
            archetype_index: 0,
            entity_index: 0,
            archetypes: &self.archetypes,
            type_id: type_to_component_id::<T>(),
            _phantom: PhantomData,
        }
    }

    pub fn get<T: Component>(&self, entity: EntityId) -> Option<&T> {
        let meta = self.entity_metadata.iter().find(|m| m.id == entity)?;
        let arch = self.archetypes.get(meta.archetype? as usize)?;
        let pos = arch.entities.iter().position(|e| *e == entity)?;
        let col = arch.columns.get(&type_to_component_id::<T>())?;
        let bytes = col.get(pos)?;
        Some(unsafe { &*(bytes.as_ptr().cast::<T>()) })
    }

    pub fn get_mut<T: Component>(&mut self, entity: EntityId) -> Option<&mut T> {
        let type_id = type_to_component_id::<T>();
        let pos = self.entity_metadata.iter().position(|m| m.id == entity)?;
        let meta = &self.entity_metadata[pos];
        let arch_id = meta.archetype?;
        let arch = &mut self.archetypes[arch_id as usize];
        let entity_pos = arch.entities.iter().position(|e| *e == entity)?;
        let col = arch.columns.get_mut(&type_id)?;
        let bytes = col.get_mut(entity_pos)?;
        Some(unsafe { &mut *(bytes.as_mut_ptr().cast::<T>()) })
    }

    pub fn add_component<T: Component>(&mut self, entity: EntityId, component: T) {
        let type_id = type_to_component_id::<T>();
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&component as *const T).cast::<u8>(),
                std::mem::size_of::<T>(),
            )
            .to_vec()
        };
        std::mem::forget(component);

        let meta_pos = self.entity_metadata.iter().position(|m| m.id == entity);
        let meta_pos = match meta_pos {
            Some(p) => p,
            None => return,
        };

        let old_arch_id = self.entity_metadata[meta_pos].archetype;
        let old_types: Vec<ComponentTypeId> = old_arch_id
            .map(|id| self.archetypes[id as usize].component_types.clone())
            .unwrap_or_default();

        let mut new_types = old_types.clone();
        if !new_types.contains(&type_id) {
            new_types.push(type_id);
        }

        let new_types_clone = new_types.clone();
        let new_arch_id = self.ensure_archetype(new_types);

        if old_arch_id != Some(new_arch_id) {
            if let Some(old_id) = old_arch_id {
                let old_entity_pos = {
                    let old_arch = &self.archetypes[old_id as usize];
                    old_arch.entities.iter().position(|e| *e == entity)
                };

                let mut old_component_data: Vec<(ComponentTypeId, Vec<u8>)> = Vec::new();
                if let Some(pos) = old_entity_pos {
                    let old_arch = &self.archetypes[old_id as usize];
                    for &tid in &old_arch.component_types {
                        if tid != type_id
                            && new_types_clone.contains(&tid)
                            && let Some(col) = old_arch.columns.get(&tid)
                            && pos < col.len()
                        {
                            old_component_data.push((tid, col[pos].clone()));
                        }
                    }
                }

                let old_arch = &mut self.archetypes[old_id as usize];
                if let Some(pos) = old_arch.entities.iter().position(|e| *e == entity) {
                    old_arch.entities.remove(pos);
                    for col in old_arch.columns.values_mut() {
                        if pos < col.len() {
                            col.remove(pos);
                        }
                    }
                }

                if old_id != new_arch_id {
                    let new_arch = &mut self.archetypes[new_arch_id as usize];
                    for (tid, data) in old_component_data {
                        new_arch.columns.entry(tid).or_default().push(data);
                    }
                    new_arch.columns.entry(type_id).or_default().push(bytes);
                    new_arch.entities.push(entity);
                }
            }
        } else {
            let arch = &mut self.archetypes[new_arch_id as usize];
            arch.columns.entry(type_id).or_default().push(bytes);
        }

        self.entity_metadata[meta_pos].archetype = Some(new_arch_id);
    }

    pub fn remove_component<T: Component>(&mut self, entity: EntityId) {
        let type_id = type_to_component_id::<T>();

        let meta_pos = self.entity_metadata.iter().position(|m| m.id == entity);
        let meta_pos = match meta_pos {
            Some(p) => p,
            None => return,
        };

        let old_arch_id = match self.entity_metadata[meta_pos].archetype {
            Some(id) => id,
            None => return,
        };

        let old_types = self.archetypes[old_arch_id as usize]
            .component_types
            .clone();
        if !old_types.contains(&type_id) {
            return;
        }

        let new_types: Vec<ComponentTypeId> = old_types
            .iter()
            .copied()
            .filter(|t| *t != type_id)
            .collect();

        if new_types.is_empty() {
            if let Some(pos) = self.archetypes[old_arch_id as usize]
                .entities
                .iter()
                .position(|e| *e == entity)
            {
                let arch = &mut self.archetypes[old_arch_id as usize];
                arch.entities.remove(pos);
                for col in arch.columns.values_mut() {
                    if pos < col.len() {
                        col.remove(pos);
                    }
                }
            }
            self.entity_metadata[meta_pos].archetype = None;
            return;
        }

        let new_arch_id = self.ensure_archetype(new_types);

        let mut component_bytes: Vec<(ComponentTypeId, Vec<u8>)> = Vec::new();
        {
            let old_arch = &self.archetypes[old_arch_id as usize];
            if let Some(pos) = old_arch.entities.iter().position(|e| *e == entity) {
                for &tid in &old_arch.component_types {
                    if tid != type_id
                        && let Some(col) = old_arch.columns.get(&tid)
                        && pos < col.len()
                    {
                        component_bytes.push((tid, col[pos].clone()));
                    }
                }
            }
        }

        {
            let old_arch = &mut self.archetypes[old_arch_id as usize];
            if let Some(pos) = old_arch.entities.iter().position(|e| *e == entity) {
                old_arch.entities.remove(pos);
                for col in old_arch.columns.values_mut() {
                    if pos < col.len() {
                        col.remove(pos);
                    }
                }
            }
        }

        if old_arch_id != new_arch_id {
            let new_arch = &mut self.archetypes[new_arch_id as usize];
            for (tid, data) in component_bytes {
                new_arch.columns.entry(tid).or_default().push(data);
            }
            new_arch.entities.push(entity);
        }

        self.entity_metadata[meta_pos].archetype = Some(new_arch_id);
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

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Pos {
        x: f32,
        y: f32,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Vel {
        dx: f32,
        dy: f32,
    }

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
            assert!(
                m.archetype.is_none(),
                "Archetype should be None after despawn"
            );
            assert_eq!(m.generation, 1, "Generation should increment on despawn");
        }
    }

    #[test]
    fn test_world_default() {
        let world = World::default();
        assert!(world.archetypes.is_empty());
        assert!(world.entity_metadata.is_empty());
    }

    #[test]
    fn test_add_component_and_get() {
        let mut world = World::new();
        let id = world.spawn(());
        world.add_component(id, Pos { x: 1.0, y: 2.0 });
        assert_eq!(world.get::<Pos>(id), Some(&Pos { x: 1.0, y: 2.0 }));
    }

    #[test]
    fn test_get_mut_modifies_value() {
        let mut world = World::new();
        let id = world.spawn(());
        world.add_component(id, Pos { x: 0.0, y: 0.0 });
        if let Some(pos) = world.get_mut::<Pos>(id) {
            pos.x = 5.0;
        }
        assert_eq!(world.get::<Pos>(id), Some(&Pos { x: 5.0, y: 0.0 }));
    }

    #[test]
    fn test_query_iterates_matching_entities() {
        let mut world = World::new();
        let a = world.spawn(());
        let b = world.spawn(());
        let c = world.spawn(());
        world.add_component(a, Pos { x: 0.0, y: 0.0 });
        world.add_component(b, Pos { x: 1.0, y: 1.0 });
        world.add_component(c, Vel { dx: 0.0, dy: 0.0 });

        let mut found = Vec::new();
        for (id, _) in world.query::<Pos>() {
            found.push(id);
        }
        found.sort();
        let mut expected = vec![a, b];
        expected.sort();
        assert_eq!(found, expected);
    }

    #[test]
    fn test_remove_component_migrates_archetype() {
        let mut world = World::new();
        let id = world.spawn(());
        world.add_component(id, Pos { x: 1.0, y: 2.0 });
        world.add_component(id, Vel { dx: 3.0, dy: 4.0 });
        world.remove_component::<Pos>(id);
        assert_eq!(world.get::<Pos>(id), None);
        assert_eq!(world.get::<Vel>(id), Some(&Vel { dx: 3.0, dy: 4.0 }));
    }
}
