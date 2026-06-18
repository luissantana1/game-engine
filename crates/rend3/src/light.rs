pub type LightHandle = u64;

pub const LIGHT_TYPE_DIRECTIONAL: f32 = 0.0;
pub const LIGHT_TYPE_POINT: f32 = 1.0;
pub const LIGHT_TYPE_SPOT: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LightType {
    Directional,
    Point,
    Spot,
}

#[derive(Debug, Clone)]
pub struct LightParams {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub light_type: LightType,
}

impl Default for LightParams {
    fn default() -> Self {
        Self {
            position: [0.0, 10.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
            light_type: LightType::Point,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Light {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub light_type: LightType,
    pub casts_shadows: bool,
}

impl Light {
    pub fn type_code(&self) -> f32 {
        match self.light_type {
            LightType::Directional => LIGHT_TYPE_DIRECTIONAL,
            LightType::Point => LIGHT_TYPE_POINT,
            LightType::Spot => LIGHT_TYPE_SPOT,
        }
    }

    pub fn spot_cos_inner(&self) -> f32 {
        0.95
    }

    pub fn spot_cos_outer(&self) -> f32 {
        0.85
    }

    pub fn spot_direction(&self) -> [f32; 3] {
        [0.0, -1.0, 0.0]
    }
}

impl From<LightParams> for Light {
    fn from(p: LightParams) -> Self {
        Self {
            position: p.position,
            color: p.color,
            intensity: p.intensity,
            light_type: p.light_type,
            casts_shadows: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_directional_type_code() {
        let light = Light {
            position: [0.0; 3],
            color: [1.0; 3],
            intensity: 1.0,
            light_type: LightType::Directional,
            casts_shadows: false,
        };
        assert!((light.type_code() - LIGHT_TYPE_DIRECTIONAL).abs() < f32::EPSILON);
    }

    #[test]
    fn test_point_type_code() {
        let light = Light {
            position: [0.0; 3],
            color: [1.0; 3],
            intensity: 1.0,
            light_type: LightType::Point,
            casts_shadows: false,
        };
        assert!((light.type_code() - LIGHT_TYPE_POINT).abs() < f32::EPSILON);
    }

    #[test]
    fn test_spot_type_code() {
        let light = Light {
            position: [0.0; 3],
            color: [1.0; 3],
            intensity: 1.0,
            light_type: LightType::Spot,
            casts_shadows: false,
        };
        assert!((light.type_code() - LIGHT_TYPE_SPOT).abs() < f32::EPSILON);
    }

    #[test]
    fn test_spot_defaults() {
        let light = Light {
            position: [0.0; 3],
            color: [1.0; 3],
            intensity: 1.0,
            light_type: LightType::Spot,
            casts_shadows: false,
        };
        assert_eq!(light.spot_cos_inner(), 0.95);
        assert_eq!(light.spot_cos_outer(), 0.85);
        assert_eq!(light.spot_direction(), [0.0, -1.0, 0.0]);
    }
}
