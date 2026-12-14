use std::any::Any;
use std::collections::HashMap;
use std::collections::HashSet;

use ecs_core::Component;
use ecs_core::ComponentTypeId;
use ecs_core::StableHash;
use ecs_core::type_to_component_id;

/// Typed checksum for one component type.
pub type ChecksumFn<T> = fn(&T) -> u64;

/// Type-erased checksum stored in the registry.
pub type ErasedChecksumFn = Box<dyn Fn(&dyn Any) -> Option<u64> + Send + Sync>;

pub struct RollbackRegistry {
    pub clone_components: HashSet<ComponentTypeId>,
    pub copy_components: HashSet<ComponentTypeId>,
    pub checksums: HashMap<ComponentTypeId, ErasedChecksumFn>,
}

impl RollbackRegistry {
    pub fn new() -> Self {
        Self {
            clone_components: HashSet::new(),
            copy_components: HashSet::new(),
            checksums: HashMap::new(),
        }
    }

    pub fn register_with_clone<T: Component>(&mut self) {
        let id = type_to_component_id::<T>();
        self.clone_components.insert(id);
    }

    pub fn register_with_copy<T: Component + Copy>(&mut self) {
        let id = type_to_component_id::<T>();
        self.copy_components.insert(id);
    }

    /// Include `T` in the world checksum using `checksum_fn`. Replaces any
    /// checksum previously registered for `T`.
    pub fn register_checksum<T: Component>(&mut self, checksum_fn: ChecksumFn<T>) {
        let id = type_to_component_id::<T>();
        self.checksums.insert(
            id,
            Box::new(move |value: &dyn Any| value.downcast_ref::<T>().map(checksum_fn)),
        );
    }

    pub fn is_registered(&self, type_id: ComponentTypeId) -> bool {
        self.clone_components.contains(&type_id) || self.copy_components.contains(&type_id)
    }

    pub fn has_checksum(&self, type_id: ComponentTypeId) -> bool {
        self.checksums.contains_key(&type_id)
    }

    /// Checksum of one component value, or `None` if its type has no
    /// registered checksum (or `value` is not of that type).
    pub fn checksum_of(&self, type_id: ComponentTypeId, value: &dyn Any) -> Option<u64> {
        self.checksums.get(&type_id).and_then(|f| f(value))
    }

    pub fn component_count(&self) -> usize {
        self.clone_components.len() + self.copy_components.len()
    }

    /// Include `T` in the world checksum via its [`StableHash`] impl, unless a
    /// custom checksum was already registered.
    pub fn register_default_checksum<T: Component + StableHash>(&mut self) {
        let id = type_to_component_id::<T>();
        if !self.checksums.contains_key(&id) {
            self.register_checksum::<T>(StableHash::stable_hash_u64);
        }
    }

    /// Produce a closure usable with `World::save_snapshot_with_checksum`.
    pub fn world_checksum_fn(&self) -> impl Fn(ComponentTypeId, &dyn Any) -> Option<u64> + '_ {
        move |type_id, value| self.checksum_of(type_id, value)
    }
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
    ecs_core::impl_stable_hash!(TestComponentB { value });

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
        registry.register_checksum::<TestComponentA>(|c| c.value as u64);
        assert!(registry.has_checksum(id));
    }

    #[test]
    fn test_checksum_of_registered_type() {
        let mut registry = RollbackRegistry::new();
        let id = type_to_component_id::<TestComponentA>();
        registry.register_checksum::<TestComponentA>(|c| c.value as u64);
        let value = TestComponentA { value: 42 };
        assert_eq!(registry.checksum_of(id, &value), Some(42));
    }

    #[test]
    fn test_checksum_of_wrong_type_is_none() {
        let mut registry = RollbackRegistry::new();
        let id = type_to_component_id::<TestComponentA>();
        registry.register_checksum::<TestComponentA>(|c| c.value as u64);
        assert_eq!(registry.checksum_of(id, &7u32), None);
    }

    #[test]
    fn test_checksum_of_unregistered_type() {
        let registry = RollbackRegistry::new();
        let id = type_to_component_id::<TestComponentA>();
        assert!(
            registry
                .checksum_of(id, &TestComponentA { value: 0 })
                .is_none()
        );
    }

    #[test]
    fn test_default_checksum_uses_stable_hash() {
        let mut registry = RollbackRegistry::new();
        registry.register_default_checksum::<TestComponentB>();
        let id = type_to_component_id::<TestComponentB>();
        let a = registry.checksum_of(id, &TestComponentB { value: 1.0 });
        let b = registry.checksum_of(id, &TestComponentB { value: 2.0 });
        assert!(a.is_some());
        assert_ne!(a, b);
        assert_eq!(a, Some(TestComponentB { value: 1.0 }.stable_hash_u64()));
    }

    #[test]
    fn test_default_checksum_does_not_override_custom() {
        let mut registry = RollbackRegistry::new();
        registry.register_checksum::<TestComponentB>(|_| 5);
        registry.register_default_checksum::<TestComponentB>();
        let id = type_to_component_id::<TestComponentB>();
        assert_eq!(
            registry.checksum_of(id, &TestComponentB { value: 1.0 }),
            Some(5)
        );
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
