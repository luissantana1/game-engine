use crate::error::ModError;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct ModManifest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub priority: u32,
    /// Whether this mod is enabled. Defaults to `true` (mods are
    /// enabled by default unless the manifest says otherwise).
    /// Disabled mods are excluded from the asset overlay at build
    /// time.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub config: HashMap<String, serde_json::Value>,
}

fn default_enabled() -> bool {
    true
}

impl ModManifest {
    pub fn from_json(json: &str) -> Result<Self, ModError> {
        serde_json::from_str(json).map_err(|e| ModError::ManifestParse(e.to_string()))
    }

    pub fn from_file(path: &str) -> Result<Self, ModError> {
        let content =
            std::fs::read_to_string(path).map_err(|e| ModError::ManifestParse(e.to_string()))?;
        Self::from_json(&content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_minimal_manifest() {
        let json = r#"{"name":"test-mod","version":"1.0.0"}"#;
        let manifest = ModManifest::from_json(json).unwrap();
        assert_eq!(manifest.name, "test-mod");
        assert_eq!(manifest.version, "1.0.0");
        assert_eq!(manifest.priority, 0);
        assert!(manifest.enabled, "enabled should default to true");
    }

    #[test]
    fn test_parse_disabled_manifest() {
        let json = r#"{"name":"x","version":"1","enabled":false}"#;
        let m = ModManifest::from_json(json).unwrap();
        assert!(!m.enabled);
    }

    #[test]
    fn test_parse_full_manifest() {
        let json = r#"{
            "name": "weapon-pack",
            "version": "2.1.0",
            "author": "Modder",
            "priority": 100,
            "assets": ["weapons/sword.gltf", "weapons/sword_texture.png"],
            "dependencies": ["core-lib"]
        }"#;
        let manifest = ModManifest::from_json(json).unwrap();
        assert_eq!(manifest.name, "weapon-pack");
        assert_eq!(manifest.priority, 100);
        assert_eq!(manifest.assets.len(), 2);
    }

    #[test]
    fn test_invalid_json_returns_error() {
        let result = ModManifest::from_json("not valid json");
        assert!(result.is_err());
    }
}
