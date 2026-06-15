# ECS Interface (ecs-core crate)

## Public API Surface

```rust
/// Create a new ECS world.
pub fn create_world() -> World;

/// Spawn a new entity with components.
pub fn spawn(&mut self, components: impl ComponentBundle) -> EntityId;

/// Despawn an entity and remove all its components.
pub fn despawn(&mut self, entity: EntityId) -> Result<(), EcsError>;

/// Query entities matching a component filter.
pub fn query<'a, T: Component>(&'a self) -> QueryIter<'a, T>;

/// Get a single component from an entity.
pub fn get<T: Component>(&self, entity: EntityId) -> Option<&T>;

/// Get mutable access to a single component.
pub fn get_mut<T: Component>(&mut self, entity: EntityId) -> Option<&mut T>;

/// Add a component to an existing entity (may change archetype).
pub fn add_component<T: Component>(&mut self, entity: EntityId, component: T);

/// Remove a component from an entity (may change archetype).
pub fn remove_component<T: Component>(&mut self, entity: EntityId);

/// Save complete world state for rollback.
pub fn save_snapshot(&self) -> WorldSnapshot;

/// Restore world state from a snapshot (rollback).
pub fn restore_snapshot(&mut self, snapshot: &WorldSnapshot);

/// Run a system (function that operates on queries) for the current frame.
pub fn run_system(&mut self, system: &mut dyn FnMut(&mut World));
```

## Key Types

```rust
pub struct World {
    archetypes: Vec<Archetype>,
    entity_metadata: Vec<EntityMeta>,
    next_id: u64,
}

pub struct WorldSnapshot {
    pub frame: u64,
    pub archetype_data: Vec<Vec<u8>>, // raw component data
    pub checksum: u64,
}

pub trait Component: 'static + Send + Sync {}
pub trait ComponentBundle: 'static + Send + Sync {}
```

## Performance Guarantees

- `query<T>` returns an iterator over contiguous slices in O(1) amortized
- `get` / `get_mut` is O(log a) where a = number of archetypes
- `save_snapshot` clones archetype column data — tunable via frame budget
- Archetype changes (add/remove component) are deferred to end of frame
