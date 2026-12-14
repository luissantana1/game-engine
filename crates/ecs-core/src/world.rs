use std::collections::HashMap;

use crate::storage::{Column, TypedColumn};
use crate::{
    Archetype, ArchetypeId, Component, ComponentBundle, ComponentTypeId, EntityId, EntityMeta,
    QueryIter, checked_component_id, type_to_component_id,
};

/// The ECS world: entities, their components grouped by archetype, and the
/// bookkeeping needed to find them in O(1).
///
/// Invariants:
/// - `entity_metadata[i].id == i + 1`, and `next_id == entity_metadata.len() + 1`.
/// - `archetypes[i].id == i`.
/// - A live entity `e` (with `meta.archetype == Some(a)`) sits at
///   `archetypes[a].entities[meta.row]`.
#[derive(Clone)]
pub struct World {
    pub(crate) archetypes: Vec<Archetype>,
    pub(crate) entity_metadata: Vec<EntityMeta>,
    pub(crate) next_id: u64,
    pub(crate) archetype_map: HashMap<Vec<ComponentTypeId>, ArchetypeId>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World")
            .field("archetypes", &self.archetypes)
            .field("entity_metadata", &self.entity_metadata)
            .field("next_id", &self.next_id)
            .finish()
    }
}

impl World {
    pub fn new() -> Self {
        Self {
            archetypes: Vec::new(),
            entity_metadata: Vec::new(),
            next_id: 1,
            archetype_map: HashMap::new(),
        }
    }

    /// Spawn an entity with no components. The bundle argument is ignored;
    /// add components with [`World::add_component`].
    pub fn spawn(&mut self, _components: impl ComponentBundle) -> EntityId {
        let id = self.next_id;
        self.next_id += 1;

        let arch = self.empty_archetype();
        let row = self.archetypes[arch].entities.len();
        self.archetypes[arch].entities.push(id);
        self.entity_metadata.push(EntityMeta {
            id,
            generation: 0,
            archetype: Some(arch as ArchetypeId),
            row: row as u32,
        });
        id
    }

    /// Remove an entity and drop all of its components. No-op if the entity
    /// does not exist or is already despawned.
    pub fn despawn(&mut self, entity: EntityId) {
        let Some((arch, row)) = self.location(entity) else {
            return;
        };
        self.remove_row(arch, row);
        let idx = (entity - 1) as usize;
        let meta = &mut self.entity_metadata[idx];
        meta.archetype = None;
        meta.row = 0;
        meta.generation += 1;
    }

    pub fn is_alive(&self, entity: EntityId) -> bool {
        self.location(entity).is_some()
    }

    pub fn archetype(&self, id: ArchetypeId) -> Option<&Archetype> {
        self.archetypes.get(id as usize)
    }

    pub fn archetypes(&self) -> &[Archetype] {
        &self.archetypes
    }

    /// Metadata for every entity ever spawned (including despawned ones),
    /// ordered by entity ID.
    pub fn entity_metadata(&self) -> &[EntityMeta] {
        &self.entity_metadata
    }

    pub fn query<T: Component>(&self) -> QueryIter<'_, T> {
        QueryIter::new(&self.archetypes)
    }

    pub fn get<T: Component>(&self, entity: EntityId) -> Option<&T> {
        let (arch, row) = self.location(entity)?;
        self.archetypes[arch].column::<T>()?.get(row)
    }

    pub fn get_mut<T: Component>(&mut self, entity: EntityId) -> Option<&mut T> {
        let (arch, row) = self.location(entity)?;
        self.archetypes[arch].column_mut::<T>()?.get_mut(row)
    }

    /// Add `component` to `entity`, replacing any existing component of the
    /// same type. No-op if the entity does not exist or is despawned.
    pub fn add_component<T: Component>(&mut self, entity: EntityId, component: T) {
        let Some((arch, row)) = self.location(entity) else {
            return;
        };

        if let Some(slot) = self.archetypes[arch]
            .column_mut::<T>()
            .and_then(|col| col.get_mut(row))
        {
            *slot = component;
            return;
        }

        let target = self.archetype_with_added::<T>(arch);
        let new_row = self.move_entity(entity, arch, row, target);
        self.archetypes[target]
            .column_mut::<T>()
            .expect("target archetype has the added column")
            .push(component);
        debug_assert_eq!(self.archetypes[target].entities.len(), new_row + 1);
        #[cfg(debug_assertions)]
        self.archetypes[target].assert_consistent();
    }

    /// Remove and drop the `T` component from `entity`, if present.
    pub fn remove_component<T: Component>(&mut self, entity: EntityId) {
        let Some((arch, row)) = self.location(entity) else {
            return;
        };
        let type_id = type_to_component_id::<T>();
        if !self.archetypes[arch].has_component(type_id) {
            return;
        }
        let target = self.archetype_with_removed(arch, type_id);
        self.move_entity(entity, arch, row, target);
        #[cfg(debug_assertions)]
        self.archetypes[target].assert_consistent();
    }

    /// `(archetype index, row)` of a live entity.
    fn location(&self, entity: EntityId) -> Option<(usize, usize)> {
        let idx = usize::try_from(entity.checked_sub(1)?).ok()?;
        let meta = self.entity_metadata.get(idx)?;
        debug_assert_eq!(meta.id, entity);
        Some((meta.archetype? as usize, meta.row as usize))
    }

    fn set_location(&mut self, entity: EntityId, arch: usize, row: usize) {
        let meta = &mut self.entity_metadata[(entity - 1) as usize];
        meta.archetype = Some(arch as ArchetypeId);
        meta.row = row as u32;
    }

    /// Swap-remove `row` from `arch`, dropping its components, and fix up the
    /// row of the entity that was moved into its place.
    fn remove_row(&mut self, arch: usize, row: usize) {
        let a = &mut self.archetypes[arch];
        a.entities.swap_remove(row);
        for col in &mut a.columns {
            col.swap_remove(row);
        }
        if let Some(&moved) = a.entities.get(row) {
            self.set_location(moved, arch, row);
        }
    }

    /// Move `entity` (at `row` in `from`) into archetype `to`, carrying over
    /// every component that `to` also stores and dropping the rest. Returns
    /// the entity's new row. Components that `to` has but `from` lacks must be
    /// pushed by the caller.
    fn move_entity(&mut self, entity: EntityId, from: usize, row: usize, to: usize) -> usize {
        debug_assert_ne!(from, to);
        let (src, dst) = two_mut(&mut self.archetypes, from, to);

        src.entities.swap_remove(row);
        for (i, &type_id) in src.component_types.iter().enumerate() {
            match dst.column_index(type_id) {
                Some(j) => src.columns[i].swap_remove_into(row, dst.columns[j].as_mut()),
                None => src.columns[i].swap_remove(row),
            }
        }
        let new_row = dst.entities.len();
        dst.entities.push(entity);
        let moved = src.entities.get(row).copied();

        if let Some(moved) = moved {
            self.set_location(moved, from, row);
        }
        self.set_location(entity, to, new_row);
        new_row
    }

    fn empty_archetype(&mut self) -> usize {
        if let Some(&id) = self.archetype_map.get(&Vec::new()) {
            return id as usize;
        }
        self.push_archetype(Vec::new(), Vec::new())
    }

    fn archetype_with_added<T: Component>(&mut self, from: usize) -> usize {
        let type_id = checked_component_id::<T>();
        let mut types = self.archetypes[from].component_types.clone();
        let pos = types
            .binary_search(&type_id)
            .expect_err("component already present");
        types.insert(pos, type_id);
        if let Some(&id) = self.archetype_map.get(&types) {
            return id as usize;
        }
        let mut columns: Vec<Box<dyn Column>> = self.archetypes[from]
            .columns
            .iter()
            .map(|c| c.new_empty())
            .collect();
        columns.insert(pos, Box::new(TypedColumn::<T>(Vec::new())));
        self.push_archetype(types, columns)
    }

    fn archetype_with_removed(&mut self, from: usize, type_id: ComponentTypeId) -> usize {
        let src = &self.archetypes[from];
        let pos = src.column_index(type_id).expect("component present");
        let mut types = src.component_types.clone();
        types.remove(pos);
        if let Some(&id) = self.archetype_map.get(&types) {
            return id as usize;
        }
        let mut columns: Vec<Box<dyn Column>> = src.columns.iter().map(|c| c.new_empty()).collect();
        columns.remove(pos);
        self.push_archetype(types, columns)
    }

    fn push_archetype(
        &mut self,
        component_types: Vec<ComponentTypeId>,
        columns: Vec<Box<dyn Column>>,
    ) -> usize {
        let index = self.archetypes.len();
        let id = ArchetypeId::try_from(index).expect("archetype limit exceeded");
        self.archetype_map.insert(component_types.clone(), id);
        self.archetypes.push(Archetype {
            id,
            component_types,
            entities: Vec::new(),
            columns,
        });
        index
    }
}

/// Mutable references to two distinct elements of a slice.
fn two_mut<T>(slice: &mut [T], a: usize, b: usize) -> (&mut T, &mut T) {
    assert_ne!(a, b);
    if a < b {
        let (lo, hi) = slice.split_at_mut(b);
        (&mut lo[a], &mut hi[0])
    } else {
        let (lo, hi) = slice.split_at_mut(a);
        (&mut hi[0], &mut lo[b])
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

    #[derive(Clone, Debug, PartialEq)]
    struct Name(String);

    #[test]
    fn test_spawn_entity() {
        let mut world = World::new();
        let id = world.spawn(());
        assert!(id > 0, "Entity ID should be non-zero");
        assert!(world.is_alive(id));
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
        let meta = world.entity_metadata().iter().find(|m| m.id == id).unwrap();
        assert!(meta.archetype.is_none());
        assert_eq!(meta.generation, 1);
        assert!(!world.is_alive(id));
        // Despawning twice is a no-op.
        world.despawn(id);
        assert_eq!(world.entity_metadata()[0].generation, 1);
    }

    #[test]
    fn test_world_default() {
        let world = World::default();
        assert!(world.archetypes().is_empty());
        assert!(world.entity_metadata().is_empty());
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
        world.add_component(b, Vel { dx: 0.0, dy: 0.0 });

        let mut found: Vec<_> = world.query::<Pos>().map(|(id, _)| id).collect();
        found.sort();
        assert_eq!(found, vec![a, b]);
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

    // Regression: adding a component the entity already had pushed a second
    // value, desynchronising the column from the entity list.
    #[test]
    fn test_add_existing_component_replaces_value() {
        let mut world = World::new();
        let a = world.spawn(());
        let b = world.spawn(());
        world.add_component(a, Pos { x: 1.0, y: 1.0 });
        world.add_component(b, Pos { x: 2.0, y: 2.0 });
        world.add_component(a, Pos { x: 9.0, y: 9.0 });
        assert_eq!(world.get::<Pos>(a), Some(&Pos { x: 9.0, y: 9.0 }));
        assert_eq!(world.get::<Pos>(b), Some(&Pos { x: 2.0, y: 2.0 }));
        assert_eq!(world.query::<Pos>().count(), 2);
    }

    // Regression: removing the last component used to orphan the entity so
    // it could never receive components again.
    #[test]
    fn test_entity_usable_after_removing_last_component() {
        let mut world = World::new();
        let id = world.spawn(());
        world.add_component(id, Pos { x: 1.0, y: 1.0 });
        world.remove_component::<Pos>(id);
        assert!(world.is_alive(id));
        world.add_component(id, Vel { dx: 1.0, dy: 2.0 });
        assert_eq!(world.get::<Vel>(id), Some(&Vel { dx: 1.0, dy: 2.0 }));
    }

    #[test]
    fn test_swap_remove_keeps_other_entities_addressable() {
        let mut world = World::new();
        let ids: Vec<_> = (0..5).map(|_| world.spawn(())).collect();
        for (i, &id) in ids.iter().enumerate() {
            world.add_component(
                id,
                Pos {
                    x: i as f32,
                    y: 0.0,
                },
            );
        }
        world.despawn(ids[1]);
        world.remove_component::<Pos>(ids[0]);
        for (i, &id) in ids.iter().enumerate().skip(2) {
            assert_eq!(
                world.get::<Pos>(id),
                Some(&Pos {
                    x: i as f32,
                    y: 0.0
                })
            );
        }
        assert_eq!(world.get::<Pos>(ids[1]), None);
        assert_eq!(world.get::<Pos>(ids[0]), None);
    }

    #[test]
    fn test_heap_owning_components() {
        let mut world = World::new();
        let id = world.spawn(());
        world.add_component(id, Name("alpha".into()));
        world.add_component(id, Pos { x: 0.0, y: 0.0 }); // forces a move
        world.get_mut::<Name>(id).unwrap().0.push_str("-beta");
        assert_eq!(world.get::<Name>(id), Some(&Name("alpha-beta".into())));
        world.despawn(id);
    }

    #[test]
    fn test_operations_on_unknown_entity_are_noops() {
        let mut world = World::new();
        world.add_component(42, Pos { x: 0.0, y: 0.0 });
        world.remove_component::<Pos>(42);
        world.despawn(42);
        world.despawn(0);
        assert_eq!(world.get::<Pos>(42), None);
        assert!(world.entity_metadata().is_empty());
    }

    #[test]
    fn test_alignment_sensitive_component() {
        // u64/f64 need 8-byte alignment; the old byte storage was UB here.
        #[derive(Clone, Debug, PartialEq)]
        struct Wide(u64, f64);
        let mut world = World::new();
        let ids: Vec<_> = (0..16).map(|_| world.spawn(())).collect();
        for &id in &ids {
            world.add_component(id, Wide(id, id as f64 * 0.5));
        }
        for &id in &ids {
            assert_eq!(world.get::<Wide>(id), Some(&Wide(id, id as f64 * 0.5)));
        }
    }
}
