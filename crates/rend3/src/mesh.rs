pub type MeshHandle = u64;
pub type TextureHandle = u64;

pub const TILE_SIZE: u32 = 16;
pub const MAX_LIGHTS_PER_TILE: u32 = 256;
/// Maximum number of bones per skeletal mesh. Matches the
/// `MAX_BONES` constant in `crates/animation/src/skeletal.rs`.
pub const MAX_BONES: u32 = 256;

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tex_coord: [f32; 2],
    /// Bone indices for skeletal animation (Phase 5).
    /// Defaults to `[0, 0, 0, 0]` for non-skeletal meshes.
    /// The skinning shader checks `weights`; if all zero, no
    /// skinning is applied.
    pub bone_ids: [u32; 4],
    /// Bone weights for skeletal animation (Phase 5).
    /// Defaults to `[0, 0, 0, 0]` for non-skeletal meshes.
    pub weights: [f32; 4],
    /// Linear vertex colour (glTF `COLOR_0`). White when the mesh has none.
    pub color: [f32; 4],
}

impl Vertex {
    /// Create a vertex without bone attributes (non-skeletal mesh).
    /// Sets `bone_ids = [0; 4]` and `weights = [0; 4]` so the
    /// skinning shader skips this vertex.
    pub const fn new(position: [f32; 3], normal: [f32; 3], tex_coord: [f32; 2]) -> Self {
        Self {
            position,
            normal,
            tex_coord,
            bone_ids: [0, 0, 0, 0],
            weights: [0.0, 0.0, 0.0, 0.0],
            color: [1.0, 1.0, 1.0, 1.0],
        }
    }

    /// Create a vertex with bone attributes (skeletal mesh).
    /// `weights` should sum to 1.0 for a properly-skinned vertex.
    #[allow(clippy::too_many_arguments)]
    pub const fn with_bones(
        position: [f32; 3],
        normal: [f32; 3],
        tex_coord: [f32; 2],
        bone_ids: [u32; 4],
        weights: [f32; 4],
    ) -> Self {
        Self {
            position,
            normal,
            tex_coord,
            bone_ids,
            weights,
            color: [1.0, 1.0, 1.0, 1.0],
        }
    }
}

#[derive(Debug, Clone)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
}

pub fn generate_cube_mesh() -> MeshData {
    let vertices = vec![
        Vertex::new([-0.5, -0.5, -0.5], [0.0, 0.0, -1.0], [0.0, 0.0]),
        Vertex::new([0.5, -0.5, -0.5], [0.0, 0.0, -1.0], [1.0, 0.0]),
        Vertex::new([0.5, 0.5, -0.5], [0.0, 0.0, -1.0], [1.0, 1.0]),
        Vertex::new([-0.5, 0.5, -0.5], [0.0, 0.0, -1.0], [0.0, 1.0]),
        Vertex::new([-0.5, -0.5, 0.5], [0.0, 0.0, 1.0], [0.0, 0.0]),
        Vertex::new([0.5, -0.5, 0.5], [0.0, 0.0, 1.0], [1.0, 0.0]),
        Vertex::new([0.5, 0.5, 0.5], [0.0, 0.0, 1.0], [1.0, 1.0]),
        Vertex::new([-0.5, 0.5, 0.5], [0.0, 0.0, 1.0], [0.0, 1.0]),
    ];

    let indices = vec![
        0, 1, 2, 2, 3, 0, 1, 5, 6, 6, 2, 1, 5, 4, 7, 7, 6, 5, 4, 0, 3, 3, 7, 4, 3, 2, 6, 6, 7, 3,
        4, 5, 1, 1, 0, 4,
    ];

    MeshData { vertices, indices }
}
