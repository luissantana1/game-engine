pub type LightHandle = u64;

#[derive(Debug, Clone)]
pub struct LightParams {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Default for LightParams {
    fn default() -> Self {
        Self {
            position: [0.0, 10.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Light {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
}

impl From<LightParams> for Light {
    fn from(p: LightParams) -> Self {
        Self { position: p.position, color: p.color, intensity: p.intensity }
    }
}
