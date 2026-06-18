use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;

static NEXT_MANAGER_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub struct ResourceHandle<T: ?Sized> {
    pub id: String,
    manager_id: u64,
    _marker: std::marker::PhantomData<T>,
}

impl<T: ?Sized> ResourceHandle<T> {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            manager_id: NEXT_MANAGER_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            _marker: std::marker::PhantomData,
        }
    }
}

impl<T: ?Sized> Clone for ResourceHandle<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            manager_id: self.manager_id,
            _marker: std::marker::PhantomData,
        }
    }
}

impl<T: ?Sized> std::fmt::Debug for ResourceHandle<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResourceHandle")
            .field("id", &self.id)
            .field("manager_id", &self.manager_id)
            .finish()
    }
}

pub trait Resource: Any + Send + Sync {
    fn id(&self) -> &str;
    fn load(&mut self) -> Result<(), Box<dyn std::error::Error>>;
    fn unload(&mut self);
    fn size_bytes(&self) -> u64;
}

struct ResourceEntry {
    inner: Arc<dyn Any + Send + Sync>,
    size_bytes: u64,
}

impl ResourceEntry {
    fn new<T: Resource>(value: T) -> Self {
        let size = value.size_bytes();
        Self {
            inner: Arc::new(value),
            size_bytes: size,
        }
    }

    fn downcast<T: Resource + 'static>(&self) -> Option<Arc<T>> {
        self.inner.clone().downcast::<T>().ok()
    }
}

pub struct ResourceManager {
    resources: HashMap<TypeId, HashMap<String, ResourceEntry>>,
    ref_counts: HashMap<(TypeId, String), u32>,
    hot_reload: bool,
}

impl ResourceManager {
    pub fn new() -> Self {
        Self {
            resources: HashMap::new(),
            ref_counts: HashMap::new(),
            hot_reload: false,
        }
    }

    pub fn enable_hot_reload(&mut self, enabled: bool) {
        self.hot_reload = enabled;
    }

    pub fn hot_reload_enabled(&self) -> bool {
        self.hot_reload
    }

    pub fn load<T: Resource + 'static>(
        &mut self,
        id: impl Into<String>,
        resource: T,
    ) -> ResourceHandle<T> {
        let id_str = id.into();
        let type_id = TypeId::of::<T>();

        self.resources
            .entry(type_id)
            .or_default()
            .entry(id_str.clone())
            .or_insert_with(|| ResourceEntry::new(resource));

        *self
            .ref_counts
            .entry((type_id, id_str.clone()))
            .or_insert(0) += 1;

        ResourceHandle::new(id_str)
    }

    pub fn get<T: Resource + 'static>(&self, handle: &ResourceHandle<T>) -> Option<Arc<T>> {
        let type_id = TypeId::of::<T>();
        self.resources
            .get(&type_id)?
            .get(&handle.id)
            .and_then(|entry| entry.downcast::<T>())
    }

    pub fn release<T: Resource + 'static>(&mut self, handle: &ResourceHandle<T>) {
        let type_id = TypeId::of::<T>();
        let key = (type_id, handle.id.clone());

        if let Some(count) = self.ref_counts.get_mut(&key) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.resources
                    .get_mut(&type_id)
                    .and_then(|m| m.remove(&handle.id));
                self.ref_counts.remove(&key);
            }
        }
    }

    pub fn is_loaded<T: Resource + 'static>(&self, id: &str) -> bool {
        let type_id = TypeId::of::<T>();
        self.resources
            .get(&type_id)
            .and_then(|m| m.get(id))
            .is_some()
    }

    pub fn ref_count<T: Resource + 'static>(&self, id: &str) -> u32 {
        let type_id = TypeId::of::<T>();
        self.ref_counts
            .get(&(type_id, id.to_string()))
            .copied()
            .unwrap_or(0)
    }

    pub fn resource_count(&self) -> usize {
        self.resources.values().map(|m| m.len()).sum()
    }

    pub fn total_memory_bytes(&self) -> u64 {
        self.resources
            .values()
            .flat_map(|m| m.values())
            .map(|e| e.size_bytes)
            .sum()
    }
}

impl Default for ResourceManager {
    fn default() -> Self {
        Self::new()
    }
}
