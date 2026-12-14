use std::any::Any;

use crate::world::World;
use crate::{Archetype, ComponentTypeId, EntityMeta, StableHasher};

/// Computes a deterministic checksum for one component, given its type ID and
/// a type-erased reference to the value. Return `None` to leave the component
/// out of the world checksum.
pub type ComponentChecksumFn = fn(ComponentTypeId, &dyn Any) -> Option<u64>;

/// A full copy of a [`World`] at a given frame, used for rollback.
///
/// Components are cloned with `Clone`, so heap-owning components are deep
/// copies and the snapshot shares no memory with the live world.
#[derive(Debug, Clone)]
pub struct WorldSnapshot {
    pub frame: u64,
    pub checksum: u64,
    pub(crate) archetypes: Vec<Archetype>,
    pub(crate) entity_metadata: Vec<EntityMeta>,
    pub(crate) next_id: u64,
}

fn compute_world_checksum<F>(
    archetypes: &[Archetype],
    entity_metadata: &[EntityMeta],
    next_id: u64,
    component_checksum: Option<&F>,
) -> u64
where
    F: Fn(ComponentTypeId, &dyn Any) -> Option<u64>,
{
    let mut h = StableHasher::new();

    h.write_u64(archetypes.len() as u64);
    for arch in archetypes {
        h.write_u16(arch.id);
        h.write_u64(arch.entities.len() as u64);
        for (row, &entity) in arch.entities.iter().enumerate() {
            h.write_u64(entity);
            let Some(ck_fn) = component_checksum else {
                continue;
            };
            // component_types is sorted by stable ID, so this order is the
            // same on every peer.
            for (col, &type_id) in arch.component_types.iter().enumerate() {
                if let Some(value) = arch.columns[col].get_any(row)
                    && let Some(ck) = ck_fn(type_id, value)
                {
                    h.write_u64(type_id);
                    h.write_u64(ck);
                }
            }
        }
    }

    h.write_u64(entity_metadata.len() as u64);
    for meta in entity_metadata {
        h.write_u64(meta.id);
        h.write_u32(meta.generation);
        match meta.archetype {
            None => h.write_u8(0),
            Some(a) => {
                h.write_u8(1);
                h.write_u16(a);
            }
        }
        h.write_u32(meta.row);
    }

    h.write_u64(next_id);
    h.finish()
}

impl World {
    pub fn save_snapshot(&self) -> WorldSnapshot {
        self.save_snapshot_with_frame(0)
    }

    pub fn save_snapshot_with_frame(&self, frame: u64) -> WorldSnapshot {
        self.save_snapshot_internal(frame, None::<&ComponentChecksumFn>)
    }

    pub fn save_snapshot_with_checksum<F>(
        &self,
        frame: u64,
        component_checksum: &F,
    ) -> WorldSnapshot
    where
        F: Fn(ComponentTypeId, &dyn Any) -> Option<u64>,
    {
        self.save_snapshot_internal(frame, Some(component_checksum))
    }

    /// Checksum of the current state without cloning it.
    pub fn checksum<F>(&self, component_checksum: &F) -> u64
    where
        F: Fn(ComponentTypeId, &dyn Any) -> Option<u64>,
    {
        compute_world_checksum(
            &self.archetypes,
            &self.entity_metadata,
            self.next_id,
            Some(component_checksum),
        )
    }

    fn save_snapshot_internal<F>(&self, frame: u64, component_checksum: Option<&F>) -> WorldSnapshot
    where
        F: Fn(ComponentTypeId, &dyn Any) -> Option<u64>,
    {
        let checksum = compute_world_checksum(
            &self.archetypes,
            &self.entity_metadata,
            self.next_id,
            component_checksum,
        );
        WorldSnapshot {
            frame,
            checksum,
            archetypes: self.archetypes.clone(),
            entity_metadata: self.entity_metadata.clone(),
            next_id: self.next_id,
        }
    }

    /// Replace the world's state with a copy of `snapshot`.
    pub fn restore_snapshot(&mut self, snapshot: &WorldSnapshot) {
        self.restore_snapshot_owned(snapshot.clone());
    }

    /// Replace the world's state with `snapshot`, without an extra clone.
    pub fn restore_snapshot_owned(&mut self, snapshot: WorldSnapshot) {
        self.archetype_map.clear();
        for arch in &snapshot.archetypes {
            self.archetype_map
                .insert(arch.component_types.clone(), arch.id);
        }
        self.archetypes = snapshot.archetypes;
        self.entity_metadata = snapshot.entity_metadata;
        self.next_id = snapshot.next_id;
    }
}

impl WorldSnapshot {
    /// Recompute the checksum with the same component checksum function and
    /// compare it against the stored one.
    pub fn verify_checksum<F>(&self, component_checksum: &F) -> bool
    where
        F: Fn(ComponentTypeId, &dyn Any) -> Option<u64>,
    {
        compute_world_checksum(
            &self.archetypes,
            &self.entity_metadata,
            self.next_id,
            Some(component_checksum),
        ) == self.checksum
    }

    pub fn entity_metadata(&self) -> &[EntityMeta] {
        &self.entity_metadata
    }

    pub fn archetypes(&self) -> &[Archetype] {
        &self.archetypes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{StableHash, type_to_component_id};

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Pos {
        x: f32,
        y: f32,
    }
    crate::impl_stable_hash!(Pos { x, y });

    #[derive(Clone, Debug, PartialEq)]
    struct Inventory(Vec<String>);

    fn pos_checksum(type_id: ComponentTypeId, value: &dyn Any) -> Option<u64> {
        if type_id != type_to_component_id::<Pos>() {
            return None;
        }
        value.downcast_ref::<Pos>().map(StableHash::stable_hash_u64)
    }

    #[test]
    fn test_save_and_restore_round_trip() {
        let mut world = World::new();
        let a = world.spawn(());
        let b = world.spawn(());
        world.add_component(a, Pos { x: 1.0, y: 2.0 });
        world.add_component(b, Pos { x: 3.0, y: 4.0 });

        let snapshot = world.save_snapshot_with_checksum(5, &pos_checksum);
        assert_eq!(snapshot.frame, 5);

        world.add_component(a, Pos { x: 99.0, y: 99.0 });
        world.restore_snapshot(&snapshot);

        assert_eq!(world.get::<Pos>(a), Some(&Pos { x: 1.0, y: 2.0 }));
        assert_eq!(world.get::<Pos>(b), Some(&Pos { x: 3.0, y: 4.0 }));
        assert_eq!(world.checksum(&pos_checksum), snapshot.checksum);
    }

    #[test]
    fn test_restore_clears_prior_world() {
        let mut world = World::new();
        let a = world.spawn(());
        world.add_component(a, Pos { x: 1.0, y: 2.0 });

        let snapshot = world.save_snapshot_with_checksum(0, &pos_checksum);

        let c = world.spawn(());
        world.add_component(c, Pos { x: 5.0, y: 6.0 });
        assert_eq!(world.entity_metadata().len(), 2);

        world.restore_snapshot(&snapshot);
        assert_eq!(world.entity_metadata().len(), 1);
        assert!(world.get::<Pos>(c).is_none());

        // The restored world keeps working (archetype map was rebuilt).
        let d = world.spawn(());
        world.add_component(d, Pos { x: 7.0, y: 8.0 });
        assert_eq!(world.query::<Pos>().count(), 2);
    }

    #[test]
    fn test_checksum_changes_with_component_data() {
        let mut world = World::new();
        let id = world.spawn(());
        world.add_component(id, Pos { x: 1.0, y: 2.0 });
        let snap1 = world.save_snapshot_with_checksum(0, &pos_checksum);

        world.get_mut::<Pos>(id).unwrap().x = 2.0;
        let snap2 = world.save_snapshot_with_checksum(0, &pos_checksum);

        assert_ne!(snap1.checksum, snap2.checksum);
        assert!(snap1.verify_checksum(&pos_checksum));
        assert!(snap2.verify_checksum(&pos_checksum));
    }

    #[test]
    fn test_checksum_unchanged_for_unregistered_component() {
        fn no_checksum(_type_id: ComponentTypeId, _value: &dyn Any) -> Option<u64> {
            None
        }

        let mut world = World::new();
        let id = world.spawn(());
        world.add_component(id, Pos { x: 1.0, y: 2.0 });
        let snap1 = world.save_snapshot_with_checksum(0, &no_checksum);

        world.get_mut::<Pos>(id).unwrap().x = 99.0;
        let snap2 = world.save_snapshot_with_checksum(0, &no_checksum);

        assert_eq!(snap1.checksum, snap2.checksum);
    }

    // Regression: snapshots used to copy the raw bytes of heap-owning
    // components, so the snapshot and the live world shared (and could free)
    // the same buffers. Restoring after the live Vec reallocated was a
    // use-after-free.
    #[test]
    fn test_snapshot_deep_copies_heap_components() {
        let mut world = World::new();
        let id = world.spawn(());
        world.add_component(id, Inventory(vec!["sword".into()]));
        let snapshot = world.save_snapshot();

        {
            let inv = world.get_mut::<Inventory>(id).unwrap();
            inv.0.clear();
            for i in 0..1000 {
                inv.0.push(format!("item-{i}")); // forces reallocation
            }
        }
        world.restore_snapshot(&snapshot);
        assert_eq!(
            world.get::<Inventory>(id),
            Some(&Inventory(vec!["sword".into()]))
        );

        // Restoring repeatedly from the same snapshot must also be safe.
        for _ in 0..3 {
            world.get_mut::<Inventory>(id).unwrap().0.push("x".into());
            world.restore_snapshot(&snapshot);
        }
        assert_eq!(world.get::<Inventory>(id).unwrap().0.len(), 1);
    }

    #[test]
    fn test_checksum_independent_of_snapshot_identity() {
        // Two worlds built the same way have the same checksum.
        let build = || {
            let mut w = World::new();
            for i in 0..10 {
                let e = w.spawn(());
                w.add_component(
                    e,
                    Pos {
                        x: i as f32,
                        y: 0.0,
                    },
                );
            }
            w
        };
        assert_eq!(
            build().checksum(&pos_checksum),
            build().checksum(&pos_checksum)
        );
    }
}
