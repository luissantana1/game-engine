use ecs_core::EntityId;
use ecs_core::world::World;

#[derive(Debug, Clone, Copy)]
pub struct Rollback {
    pub id: u64,
}

#[derive(Debug, Default)]
pub struct RollbackIdProvider {
    next_id: u64,
}

impl RollbackIdProvider {
    pub fn new() -> Self {
        Self { next_id: 1 }
    }

    pub fn with_start(start: u64) -> Self {
        Self { next_id: start }
    }

    pub fn next_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn current(&self) -> u64 {
        self.next_id
    }

    pub fn reset(&mut self) {
        self.next_id = 1;
    }
}

pub trait RollbackExt {
    fn add_rollback(&mut self, id_provider: &mut RollbackIdProvider) -> EntityId;
}

impl RollbackExt for World {
    fn add_rollback(&mut self, id_provider: &mut RollbackIdProvider) -> EntityId {
        let id = self.spawn(());
        let rollback_id = id_provider.next_id();
        self.add_component(id, Rollback { id: rollback_id });
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rollback_id_provider_starts_at_one() {
        let mut provider = RollbackIdProvider::new();
        assert_eq!(provider.next_id(), 1);
        assert_eq!(provider.next_id(), 2);
        assert_eq!(provider.next_id(), 3);
    }

    #[test]
    fn test_rollback_id_provider_custom_start() {
        let mut provider = RollbackIdProvider::with_start(100);
        assert_eq!(provider.next_id(), 100);
        assert_eq!(provider.next_id(), 101);
    }

    #[test]
    fn test_rollback_id_provider_reset() {
        let mut provider = RollbackIdProvider::new();
        provider.next_id();
        provider.next_id();
        provider.reset();
        assert_eq!(provider.next_id(), 1);
    }

    #[test]
    fn test_add_rollback_creates_entity_with_component() {
        let mut world = World::new();
        let mut provider = RollbackIdProvider::new();
        let entity = world.add_rollback(&mut provider);
        assert!(entity > 0);
        let rb: &Rollback = world.get(entity).unwrap();
        assert_eq!(rb.id, 1);
    }

    #[test]
    fn test_add_rollback_incrementing_ids() {
        let mut world = World::new();
        let mut provider = RollbackIdProvider::new();
        let e1 = world.add_rollback(&mut provider);
        let e2 = world.add_rollback(&mut provider);
        let rb1: &Rollback = world.get(e1).unwrap();
        let rb2: &Rollback = world.get(e2).unwrap();
        assert_eq!(rb1.id, 1);
        assert_eq!(rb2.id, 2);
        assert_ne!(rb1.id, rb2.id);
    }

    #[test]
    fn test_rollback_marker_is_copy() {
        let a = Rollback { id: 5 };
        let b = a;
        assert_eq!(a.id, b.id);
    }
}
