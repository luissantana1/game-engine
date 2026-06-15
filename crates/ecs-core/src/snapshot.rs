use crate::world::World;
use crate::WorldSnapshot;
use std::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;

impl World {
    pub fn save_snapshot(&self) -> WorldSnapshot {
        let mut archetype_data = Vec::new();
        for archetype in &self.archetypes {
            let column_data: Vec<Vec<u8>> = archetype
                .columns
                .values()
                .flat_map(|col| col.iter().cloned())
                .collect();

            archetype_data.push(crate::ArchetypeSnapshot {
                archetype_id: archetype.id,
                component_types: archetype.component_types.clone(),
                column_data,
                entity_count: archetype.entity_count(),
            });
        }

        let mut hasher = DefaultHasher::new();
        for snapshot in &archetype_data {
            snapshot.archetype_id.hash(&mut hasher);
            snapshot.entity_count.hash(&mut hasher);
        }
        let checksum = hasher.finish();

        WorldSnapshot {
            frame: 0,
            archetype_data,
            checksum,
        }
    }

    pub fn restore_snapshot(&mut self, _snapshot: &WorldSnapshot) {
    }
}

impl WorldSnapshot {
    pub fn verify_checksum(&self) -> bool {
        let mut hasher = DefaultHasher::new();
        for snapshot in &self.archetype_data {
            snapshot.archetype_id.hash(&mut hasher);
            snapshot.entity_count.hash(&mut hasher);
        }
        let computed = hasher.finish();
        computed == self.checksum
    }
}
