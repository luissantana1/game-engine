use crate::world::World;
use crate::{ArchetypeSnapshot, ComponentTypeId, WorldSnapshot};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// Function that computes a deterministic checksum for a single component's
/// bytes, or `None` if the component type should not contribute to the world
/// checksum.
pub type ComponentChecksumFn = fn(ComponentTypeId, &[u8]) -> Option<u64>;

#[allow(deprecated)]
fn new_sip_hasher() -> std::hash::SipHasher {
    std::hash::SipHasher::new_with_keys(0x_1234_5678_9abc_def0, 0x_0fed_cba9_8765_4321)
}

fn compute_world_checksum<F>(world: &World, component_checksum: Option<&F>) -> u64
where
    F: Fn(ComponentTypeId, &[u8]) -> Option<u64>,
{
    #[allow(deprecated)]
    let mut hasher = new_sip_hasher();

    // Hash archetype structure and entity/component contents.
    for archetype in &world.archetypes {
        archetype.id.hash(&mut hasher);
        archetype.entity_count().hash(&mut hasher);
        for (i, &entity_id) in archetype.entities.iter().enumerate() {
            entity_id.hash(&mut hasher);
            for &type_id in &archetype.component_types {
                if let Some(ck_fn) = component_checksum {
                    if let Some(col) = archetype.columns.get(&type_id) {
                        if let Some(bytes) = col.get(i) {
                            if let Some(ck) = ck_fn(type_id, bytes) {
                                ck.hash(&mut hasher);
                            }
                        }
                    }
                }
            }
        }
    }

    // Hash entity metadata so creation/destruction is captured.
    world.entity_metadata.len().hash(&mut hasher);
    for meta in &world.entity_metadata {
        meta.id.hash(&mut hasher);
        meta.generation.hash(&mut hasher);
        meta.archetype.hash(&mut hasher);
    }

    world.next_id.hash(&mut hasher);
    world.next_archetype_id.hash(&mut hasher);

    hasher.finish()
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
        F: Fn(ComponentTypeId, &[u8]) -> Option<u64>,
    {
        self.save_snapshot_internal(frame, Some(component_checksum))
    }

    fn save_snapshot_internal<F>(&self, frame: u64, component_checksum: Option<&F>) -> WorldSnapshot
    where
        F: Fn(ComponentTypeId, &[u8]) -> Option<u64>,
    {
        let mut archetype_data = Vec::new();
        for archetype in &self.archetypes {
            let mut column_data: Vec<Vec<u8>> = Vec::new();
            for type_id in &archetype.component_types {
                if let Some(col) = archetype.columns.get(type_id) {
                    column_data.extend(col.iter().cloned());
                }
            }

            archetype_data.push(ArchetypeSnapshot {
                archetype_id: archetype.id,
                component_types: archetype.component_types.clone(),
                column_data,
                entity_count: archetype.entity_count(),
                entity_ids: archetype.entities.clone(),
            });
        }

        let checksum = compute_world_checksum(self, component_checksum);

        WorldSnapshot {
            frame,
            archetype_data,
            checksum,
            next_id: self.next_id,
            next_archetype_id: self.next_archetype_id,
            entity_metadata: self.entity_metadata.clone(),
        }
    }

    pub fn restore_snapshot(&mut self, snapshot: &WorldSnapshot) {
        self.archetypes.clear();
        self.archetype_map.clear();
        self.entity_metadata = snapshot.entity_metadata.clone();
        self.next_id = snapshot.next_id;
        self.next_archetype_id = snapshot.next_archetype_id;

        for arch_snap in &snapshot.archetype_data {
            let num_entities = arch_snap.entity_count as usize;

            let mut columns: HashMap<crate::ComponentTypeId, Vec<Vec<u8>>> = HashMap::new();
            for (i, &type_id) in arch_snap.component_types.iter().enumerate() {
                let start = i * num_entities;
                let end = start + num_entities;
                let col: Vec<Vec<u8>> = if end <= arch_snap.column_data.len() {
                    arch_snap.column_data[start..end].to_vec()
                } else {
                    Vec::new()
                };
                columns.insert(type_id, col);
            }

            let archetype = crate::Archetype {
                id: arch_snap.archetype_id,
                component_types: arch_snap.component_types.clone(),
                entities: arch_snap.entity_ids.clone(),
                columns,
            };

            let sorted_key = {
                let mut types = arch_snap.component_types.clone();
                types.sort();
                types.dedup();
                types
            };
            self.archetype_map
                .insert(sorted_key, arch_snap.archetype_id);
            self.archetypes.push(archetype);
        }
    }
}

impl WorldSnapshot {
    /// Recompute the checksum using the same component-hasher and compare it
    /// against the stored checksum.
    pub fn verify_checksum<F>(&self, component_checksum: &F) -> bool
    where
        F: Fn(ComponentTypeId, &[u8]) -> Option<u64>,
    {
        // Reconstruct a minimal World from the snapshot data so we can reuse
        // the deterministic checksum function.
        let mut world = World::new();
        world.restore_snapshot(self);
        let computed = compute_world_checksum(&world, Some(component_checksum));
        computed == self.checksum
    }

    /// Legacy verify that only checks structural equality (archetype ids and
    /// entity counts). This matches the old, weak checksum behaviour and is
    /// kept only for callers that do not have a component checksum function.
    pub fn verify_checksum_structure(&self) -> bool {
        #[allow(deprecated)]
        let mut hasher = new_sip_hasher();
        for snapshot in &self.archetype_data {
            snapshot.archetype_id.hash(&mut hasher);
            snapshot.entity_count.hash(&mut hasher);
        }
        let computed = hasher.finish();
        computed == self.checksum
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Pos {
        x: f32,
        y: f32,
    }

    fn pos_checksum(type_id: ComponentTypeId, data: &[u8]) -> Option<u64> {
        let _ = type_id;
        #[allow(deprecated)]
        let mut hasher = std::hash::SipHasher::new_with_keys(1, 2);
        std::hash::Hasher::write(&mut hasher, data);
        Some(hasher.finish())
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
    }

    #[test]
    fn test_restore_clears_prior_world() {
        let mut world = World::new();
        let a = world.spawn(());
        world.add_component(a, Pos { x: 1.0, y: 2.0 });

        let snapshot = world.save_snapshot_with_checksum(0, &pos_checksum);

        let c = world.spawn(());
        world.add_component(c, Pos { x: 5.0, y: 6.0 });
        assert_eq!(world.entity_metadata.len(), 2);

        world.restore_snapshot(&snapshot);
        assert_eq!(world.entity_metadata.len(), 1);
        assert!(world.get::<Pos>(c).is_none());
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
        fn no_checksum(_type_id: ComponentTypeId, _data: &[u8]) -> Option<u64> {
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
}
