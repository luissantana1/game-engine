use mod_loader::manifest::ModManifest;

#[test]
fn test_parse_minimal_json() {
    let json = r#"{"name":"minimal","version":"0.1.0"}"#;
    let manifest = ModManifest::from_json(json).unwrap();
    assert_eq!(manifest.name, "minimal");
    assert_eq!(manifest.version, "0.1.0");
    assert!(manifest.author.is_none());
    assert_eq!(manifest.priority, 0);
    assert!(manifest.assets.is_empty());
}

#[test]
fn test_parse_with_all_fields() {
    let json = r#"{
        "name": "full-pack",
        "version": "1.0.0",
        "author": "Dev",
        "description": "A full pack",
        "priority": 50,
        "assets": ["a.gltf", "b.png"],
        "dependencies": ["base"]
    }"#;
    let manifest = ModManifest::from_json(json).unwrap();
    assert_eq!(manifest.name, "full-pack");
    assert_eq!(manifest.author.unwrap(), "Dev");
    assert_eq!(manifest.description.unwrap(), "A full pack");
    assert_eq!(manifest.priority, 50);
    assert_eq!(manifest.assets.len(), 2);
    assert_eq!(manifest.dependencies.len(), 1);
}

#[test]
fn test_parse_empty_name_defaults() {
    let json = r#"{}"#;
    let manifest = ModManifest::from_json(json).unwrap();
    assert_eq!(manifest.name, "");
    assert_eq!(manifest.version, "");
    assert_eq!(manifest.priority, 0);
}

#[test]
fn test_parse_with_config_values() {
    let json = r#"{
        "name": "config-mod",
        "version": "1.0.0",
        "config": {
            "damage_multiplier": 1.5,
            "enabled": true,
            "tags": ["pvp", "arena"]
        }
    }"#;
    let manifest = ModManifest::from_json(json).unwrap();
    let config = &manifest.config;
    assert_eq!(
        config.get("damage_multiplier").and_then(|v| v.as_f64()),
        Some(1.5)
    );
    assert_eq!(config.get("enabled").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(
        config
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| a.len()),
        Some(2)
    );
}

#[test]
fn test_invalid_json_syntax() {
    let result = ModManifest::from_json("{broken");
    assert!(result.is_err());
}

#[test]
fn test_from_file_nonexistent() {
    let result = ModManifest::from_file("nonexistent_mod.json");
    assert!(result.is_err());
}
