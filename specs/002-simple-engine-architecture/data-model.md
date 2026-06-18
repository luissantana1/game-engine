# Data Model: Simple Engine Architecture

Extends the [unified data model](../000-master-roadmap/data-model.md) with rendering-specific types.

## Scene Graph

```
SceneNode {
    name: String,
    local_transform: Transform,     // relative to parent
    world_transform: Matrix4<f32>,  // computed (parent * local)
    parent: Option<SceneNodeId>,
    children: Vec<SceneNodeId>,
    mesh: Option<MeshHandle>,
    material: Option<MaterialHandle>,
}

Transform {
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
}
    → matrix() -> Matrix4<f32>  // T * R * S
```

## PBR Material

```
PbrMaterial {
    base_color: [f32; 4],            // albedo (sRGB)
    metallic: f32,                    // 0.0 = dielectric, 1.0 = metal
    roughness: f32,                   // 0.0 = mirror, 1.0 = rough
    emissive: [f32; 3],               // emissive color
    ambient_occlusion: f32,           // AO multiplier
    alpha_mode: AlphaMode,            // Opaque | Mask | Blend
    alpha_cutoff: f32,                // for Mask mode
    
    // Textures (optional)
    albedo_texture: Option<TextureHandle>,
    normal_texture: Option<TextureHandle>,
    metallic_roughness_texture: Option<TextureHandle>,
    occlusion_texture: Option<TextureHandle>,
    emissive_texture: Option<TextureHandle>,
}

enum AlphaMode { Opaque, Mask(f32), Blend }
```

## Light Types

```
Light {
    position: [f32; 3],          // for Point/Spot
    direction: [f32; 3],         // for Directional/Spot
    color: [f32; 3],             // RGB intensity
    intensity: f32,               // lumens or lux
    light_type: LightType,
    range: f32,                   // for Point/Spot
    inner_cone_angle: f32,        // for Spot
    outer_cone_angle: f32,        // for Spot
    casts_shadows: bool,
    shadow_map_size: u32,
}

enum LightType {
    Directional,
    Point,
    Spot,
}
```

## Camera Modes

```
enum CameraMode {
    Orbit {
        theta: f32,      // horizontal angle (radians)
        phi: f32,        // vertical angle (radians)
        distance: f32,
        target: [f32; 3],
    },
    FirstPerson {
        pitch: f32,
        yaw: f32,
        position: [f32; 3],
    },
    Follow {
        target_entity: EntityId,
        offset: [f32; 3],
        lerp_speed: f32,
    },
}
```

## Resource Manager

```
ResourceHandle<T> {
    id: ResourceId,           // string-based
    manager_id: u64,          // for validation
}

ResourceManager {
    resources: HashMap<TypeId, HashMap<ResourceId, Arc<dyn Resource>>>,
    ref_counts: HashMap<(TypeId, ResourceId), u32>,
    hot_reload: bool,
}

trait Resource: Send + Sync {
    fn id(&self) -> &str;
    fn load(&mut self) -> bool;
    fn unload(&mut self);
    fn on_hot_reload(&mut self) -> bool;  // optional
}
```
