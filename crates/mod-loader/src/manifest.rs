use crate::error::ModError;
use serde::Deserialize;
use std::collections::HashMap;

/// Current engine version, used to check `min_engine_version` on
/// loaded mods. Updated by the build system; for now a const.
pub const CURRENT_ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Deserialize)]
pub struct ModManifest {
    #[serde(default)]
    pub name: String,
    /// Mod version. Currently a `String` for backward compatibility;
    /// future change will make this a `semver::Version` (M4.5
    /// in the integration plan).
    #[serde(default)]
    pub version: String,
    /// Unique mod identifier (UUID v4). Auto-generated on first load
    /// if missing. Used in save data, replay, hot-reload diffs.
    /// Currently a `String` for backward compatibility; future change
    /// will use `uuid::Uuid` (M4.5).
    #[serde(default)]
    pub id: String,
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
    /// Optional semver constraint (as a String for backward compat;
    /// future: `semver::Version`) specifying the minimum engine
    /// version required to run this mod. If `None`, no constraint.
    /// Checked at load time against [`CURRENT_ENGINE_VERSION`].
    #[serde(default)]
    pub min_engine_version: Option<String>,
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Names of mods this mod conflicts with. Both mods in a
    /// conflict pair are skipped (with a warning) at load time.
    /// Currently a `Vec<String>`; future: same shape, just better
    /// tested.
    #[serde(default)]
    pub conflicts: Vec<String>,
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
    fn test_parse_min_engine_version() {
        let json = r#"{
            "name": "x",
            "version": "1.0.0",
            "min_engine_version": "0.5.0"
        }"#;
        let m = ModManifest::from_json(json).unwrap();
        assert_eq!(m.min_engine_version, Some("0.5.0".to_string()));
    }

    #[test]
    fn test_parse_conflicts() {
        let json = r#"{
            "name": "x",
            "version": "1.0.0",
            "conflicts": ["other-mod", "another-mod"]
        }"#;
        let m = ModManifest::from_json(json).unwrap();
        assert_eq!(m.conflicts, vec!["other-mod", "another-mod"]);
    }

    #[test]
    fn test_parse_id_field() {
        let json = r#"{
            "name": "x",
            "version": "1.0.0",
            "id": "550e8400-e29b-41d4-a716-446655440000"
        }"#;
        let m = ModManifest::from_json(json).unwrap();
        assert_eq!(m.id, "550e8400-e29b-41d4-a716-446655440000");
    }

    #[test]
    fn test_current_engine_version_set() {
        // Just check the const is non-empty
        assert!(!CURRENT_ENGINE_VERSION.is_empty());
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
