use std::collections::HashMap;
use std::collections::HashSet;
use std::hash::Hasher;

use ecs_core::Component;
use ecs_core::ComponentTypeId;
use ecs_core::type_to_component_id;

pub type ChecksumFn = fn(&[u8]) -> u64;

pub struct RollbackRegistry {
    pub clone_components: HashSet<ComponentTypeId>,
    pub copy_components: HashSet<ComponentTypeId>,
    pub checksums: HashMap<ComponentTypeId, ChecksumFn>,
}

impl RollbackRegistry {
    pub fn new() -> Self {
        Self {
            clone_components: HashSet::new(),
            copy_components: HashSet::new(),
            checksums: HashMap::new(),
        }
    }

    pub fn register_with_clone<T: Component + Clone>(&mut self) {
        let id = type_to_component_id::<T>();
        self.clone_components.insert(id);
    }

    pub fn register_with_copy<T: Component + Copy>(&mut self) {
        let id = type_to_component_id::<T>();
        self.copy_components.insert(id);
    }

    pub fn register_checksum<T: Component>(&mut self, checksum_fn: ChecksumFn) {
        let id = type_to_component_id::<T>();
        self.checksums.insert(id, checksum_fn);
    }

    pub fn is_registered(&self, type_id: ComponentTypeId) -> bool {
        self.clone_components.contains(&type_id) || self.copy_components.contains(&type_id)
    }

    pub fn checksum_of(&self, type_id: ComponentTypeId, data: &[u8]) -> Option<u64> {
        self.checksums.get(&type_id).map(|f| f(data))
    }

    pub fn component_count(&self) -> usize {
        self.clone_components.len() + self.copy_components.len()
    }

    /// Register a deterministic byte-level checksum for `T` if no custom
    /// checksum has already been provided.
    pub fn register_default_checksum<T: Component>(&mut self) {
        let id = type_to_component_id::<T>();
        if !self.checksums.contains_key(&id) {
            self.register_checksum::<T>(default_component_checksum);
        }
    }

    /// Produce a closure usable with `World::save_snapshot_with_checksum`.
    pub fn world_checksum_fn(&self) -> impl Fn(ComponentTypeId, &[u8]) -> Option<u64> + '_ {
        move |type_id, data| self.checksum_of(type_id, data)
    }
}

fn default_component_checksum(data: &[u8]) -> u64 {
    #[allow(deprecated)]
    let mut hasher =
        std::hash::SipHasher::new_with_keys(0x_1234_5678_9abc_def0, 0x_0fed_cba9_8765_4321);
    std::hash::Hasher::write(&mut hasher, data);
    hasher.finish()
}

impl Default for RollbackRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[macro_export]
macro_rules! rollback_component_with_clone {
    ($registry:expr, $ty:ty) => {
        $registry.register_with_clone::<$ty>();
    };
}

#[macro_export]
macro_rules! rollback_component_with_copy {
    ($registry:expr, $ty:ty) => {
        $registry.register_with_copy::<$ty>();
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test component for Clone-based registration.
    /// The blanket impl in ecs-core handles Component automatically.
    #[derive(Clone, Debug, PartialEq)]
    struct TestComponentA {
        value: u32,
    }

    #[derive(Copy, Clone, Debug, PartialEq)]
    struct TestComponentB {
        value: f32,
    }

    struct UnregisteredComponent {
        _data: u8,
    }

    #[test]
    fn test_empty_registry() {
        let registry = RollbackRegistry::new();
        assert_eq!(registry.component_count(), 0);
    }

    #[test]
    fn test_register_with_clone() {
        let mut registry = RollbackRegistry::new();
        registry.register_with_clone::<TestComponentA>();
        let id = type_to_component_id::<TestComponentA>();
        assert!(registry.clone_components.contains(&id));
        assert!(!registry.copy_components.contains(&id));
        assert!(registry.is_registered(id));
    }

    #[test]
    fn test_register_with_copy() {
        let mut registry = RollbackRegistry::new();
        registry.register_with_copy::<TestComponentB>();
        let id = type_to_component_id::<TestComponentB>();
        assert!(!registry.clone_components.contains(&id));
        assert!(registry.copy_components.contains(&id));
        assert!(registry.is_registered(id));
    }

    #[test]
    fn test_unregistered_not_recognized() {
        let registry = RollbackRegistry::new();
        let id = type_to_component_id::<UnregisteredComponent>();
        assert!(!registry.is_registered(id));
    }

    #[test]
    fn test_register_checksum() {
        let mut registry = RollbackRegistry::new();
        let id = type_to_component_id::<TestComponentA>();
        registry.register_checksum::<TestComponentA>(|data| {
            if data.len() >= 4 {
                u32::from_ne_bytes(data[..4].try_into().unwrap()) as u64
            } else {
                0
            }
        });
        assert!(registry.checksums.contains_key(&id));
    }

    #[test]
    fn test_checksum_of_registered_type() {
        let mut registry = RollbackRegistry::new();
        let id = type_to_component_id::<TestComponentA>();
        registry.register_checksum::<TestComponentA>(|data| {
            if data.len() >= 4 {
                u32::from_ne_bytes(data[..4].try_into().unwrap()) as u64
            } else {
                0
            }
        });
        let data = 42u32.to_ne_bytes();
        let checksum = registry.checksum_of(id, &data);
        assert_eq!(checksum, Some(42));
    }

    #[test]
    fn test_checksum_of_unregistered_type() {
        let registry = RollbackRegistry::new();
        let id = type_to_component_id::<TestComponentA>();
        assert!(registry.checksum_of(id, &[0; 4]).is_none());
    }

    #[test]
    fn test_macro_register_with_clone() {
        let mut registry = RollbackRegistry::new();
        rollback_component_with_clone!(registry, TestComponentA);
        let id = type_to_component_id::<TestComponentA>();
        assert!(registry.is_registered(id));
    }

    #[test]
    fn test_macro_register_with_copy() {
        let mut registry = RollbackRegistry::new();
        rollback_component_with_copy!(registry, TestComponentB);
        let id = type_to_component_id::<TestComponentB>();
        assert!(registry.is_registered(id));
    }

    #[test]
    fn test_multiple_components() {
        let mut registry = RollbackRegistry::new();
        registry.register_with_clone::<TestComponentA>();
        registry.register_with_copy::<TestComponentB>();
        assert_eq!(registry.component_count(), 2);
    }
}
