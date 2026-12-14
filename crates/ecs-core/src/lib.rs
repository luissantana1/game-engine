//! Archetype-based ECS used by the rollback engine.
//!
//! Components are stored as typed values (`Vec<T>` per archetype column), never
//! as raw bytes, so the crate contains no `unsafe` code. Snapshots `Clone` every
//! component, which keeps heap-owning components (`Vec`, `String`, ...) correct
//! across save/restore cycles.

#![forbid(unsafe_code)]

pub mod error;
pub mod hash;
pub mod snapshot;
pub mod storage;
pub mod world;

use serde::{Deserialize, Serialize};
use std::any::TypeId;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub use hash::{StableHash, StableHasher};
pub use snapshot::{ComponentChecksumFn, WorldSnapshot};
pub use storage::{Archetype, QueryIter};

/// Unique identifier for an entity in the ECS world. IDs start at 1 and are
/// never reused within a world.
pub type EntityId = u64;
/// Identifies a unique archetype (set of component types).
pub type ArchetypeId = u16;
/// Stable identifier for a component type. See [`type_to_component_id`].
pub type ComponentTypeId = u64;

/// Types that can be stored as ECS components.
///
/// `Clone` is required because world snapshots (used for rollback) clone every
/// component.
pub trait Component: 'static + Send + Sync + Clone {}
impl<T: 'static + Send + Sync + Clone> Component for T {}

/// Marker trait for the (currently ignored) bundle argument of
/// [`World::spawn`](world::World::spawn). Pass `()` and add components with
/// [`World::add_component`](world::World::add_component).
pub trait ComponentBundle: 'static + Send + Sync {}
impl<T: 'static + Send + Sync> ComponentBundle for T {}

/// Returns the stable [`ComponentTypeId`] for `T`.
///
/// The ID is a 64-bit FNV-1a hash of [`std::any::type_name`], so it does not
/// depend on the order in which types are first used. Every peer running the
/// same build therefore agrees on archetype column order and checksums.
/// (`type_name` output may change between compiler versions, so peers must run
/// the same build, which rollback netcode requires anyway.)
pub fn type_to_component_id<T: 'static>() -> ComponentTypeId {
    fnv1a_64(std::any::type_name::<T>().as_bytes())
}

/// Like [`type_to_component_id`], but also verifies that no other type hashes
/// to the same ID. Called whenever a new column type is created, which is
/// rare, so the lock is off the hot path.
///
/// # Panics
///
/// Panics if two distinct types share a stable ID.
pub(crate) fn checked_component_id<T: 'static>() -> ComponentTypeId {
    static SEEN: LazyLock<Mutex<HashMap<ComponentTypeId, (TypeId, &'static str)>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    let id = type_to_component_id::<T>();
    let type_id = TypeId::of::<T>();
    let name = std::any::type_name::<T>();
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let (existing, existing_name) = *seen.entry(id).or_insert((type_id, name));
    assert!(
        existing == type_id,
        "component type ID collision: `{existing_name}` and `{name}` both hash to {id:#x}"
    );
    id
}

const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

/// Per-entity bookkeeping. Indexed by `id - 1` inside [`world::World`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityMeta {
    pub id: EntityId,
    /// Incremented each time the entity is despawned.
    pub generation: u32,
    /// `None` once the entity has been despawned.
    pub archetype: Option<ArchetypeId>,
    /// Row of the entity inside its archetype's columns.
    pub row: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_ids_are_stable_and_distinct() {
        struct A;
        struct B;
        assert_eq!(type_to_component_id::<A>(), type_to_component_id::<A>());
        assert_ne!(type_to_component_id::<A>(), type_to_component_id::<B>());
        // Independent of first-use order: the ID is a pure function of the name.
        assert_eq!(
            type_to_component_id::<A>(),
            fnv1a_64(std::any::type_name::<A>().as_bytes())
        );
    }

    #[test]
    fn checked_component_id_matches_unchecked() {
        assert_eq!(checked_component_id::<u32>(), type_to_component_id::<u32>());
    }
}
