# Resource Manager Contract

## Design

```rust
pub struct ResourceManager {
    /// Type-erased storage: type_id → (resource_id → Arc<dyn Resource>)
    resources: HashMap<TypeId, HashMap<String, Arc<dyn Resource>>>,
    
    /// Reference counts: (type_id, resource_id) → count
    ref_counts: HashMap<(TypeId, String), u32>,
    
    /// File timestamps for hot-reload
    file_timestamps: HashMap<String, SystemTime>,
    
    /// Vulkan device handle (for GPU resource creation/destruction)
    device: vk::Device,
}
```

## Resource Types

```
Resource trait:
    fn id(&self) -> &str
    fn load(&mut self) -> Result<(), Error>
    fn unload(&mut self)
    fn size_bytes(&self) -> u64  // for memory tracking

Concrete resource types:
    MeshResource { vertex_buffer, index_buffer, vertex_count, index_count }
    TextureResource { image, image_view, sampler, width, height, format }
    ShaderResource { shader_module, stage }
    MaterialResource { params, textures }
```

## Loading Lifecycle

```
ResourceHandle::new(id) 
    → ResourceManager::load::<T>(id) 
        → Check cache (return handle if loaded)
        → Create T::new(id)
        → T::load() (read file, create GPU resources)
        → Cache + increment ref count
        → Return ResourceHandle<T>

ResourceHandle::drop()
    → ResourceManager::release(id)
        → Decrement ref count
        → If 0: T::unload() + remove from cache
```

## Hot-Reload

```
On each frame (if enabled):
    For each loaded resource:
        Check file modification time
        If changed:
            T::unload()
            T::load()
            Update all references
```
