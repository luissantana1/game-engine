use std::path::Path;

use asset_pipe::AssetServer;
use mod_loader::manifest::ModManifest;
use mod_loader::overlay::AssetOverlay;

fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn write_mod_json(dir: &Path, name: &str, priority: u32, assets: &[&str]) {
    let manifest = serde_json::json!({
        "name": name,
        "version": "1.0.0",
        "priority": priority,
        "assets": assets,
    });
    let mod_dir = dir.join(name);
    std::fs::create_dir_all(&mod_dir).unwrap();
    std::fs::write(
        mod_dir.join("mod.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    for asset in assets {
        let asset_path = mod_dir.join(asset);
        if let Some(parent) = asset_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(asset_path, b"dummy").unwrap();
    }
}

fn ensure_parents(path: &Path) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
}

#[test]
fn test_asset_server_creation_with_base_path() {
    let dir = temp_dir();
    let server = AssetServer::new(dir.path());
    assert!(!server.has_overlay());
}

#[test]
fn test_resolve_with_mod_overlay() {
    let dir = temp_dir();
    write_mod_json(dir.path(), "mod-a", 10, &["models/cube.gltf"]);

    let manifest =
        ModManifest::from_file(&dir.path().join("mod-a/mod.json").to_string_lossy()).unwrap();
    let overlay = AssetOverlay::build(&[manifest], dir.path(), None);
    let mut server = AssetServer::new(dir.path());
    server.set_mod_overlay(overlay);

    let resolved = server.resolve_path("models/cube.gltf");
    let expected = dir.path().join("mod-a/models/cube.gltf");
    assert_eq!(resolved, expected);
    assert!(resolved.exists());
}

#[test]
fn test_resolve_falls_back_to_base() {
    let dir = temp_dir();
    write_mod_json(dir.path(), "mod-a", 10, &["models/hero.gltf"]);
    let base_asset = dir.path().join("models/cube.gltf");
    ensure_parents(&base_asset);
    std::fs::write(base_asset, b"base").unwrap();

    let manifest =
        ModManifest::from_file(&dir.path().join("mod-a/mod.json").to_string_lossy()).unwrap();
    let overlay = AssetOverlay::build(&[manifest], dir.path(), None);
    let mut server = AssetServer::new(dir.path());
    server.set_mod_overlay(overlay);

    let resolved = server.resolve_path("models/cube.gltf");
    assert_eq!(resolved, dir.path().join("models/cube.gltf"));
}

#[test]
fn test_higher_priority_wins() {
    let dir = temp_dir();
    write_mod_json(dir.path(), "mod-low", 10, &["models/hero.gltf"]);
    write_mod_json(dir.path(), "mod-high", 100, &["models/hero.gltf"]);

    let manifest_low =
        ModManifest::from_file(&dir.path().join("mod-low/mod.json").to_string_lossy()).unwrap();
    let manifest_high =
        ModManifest::from_file(&dir.path().join("mod-high/mod.json").to_string_lossy()).unwrap();

    let overlay = AssetOverlay::build(&[manifest_low, manifest_high], dir.path(), None);
    let mut server = AssetServer::new(dir.path());
    server.set_mod_overlay(overlay);

    let resolved = server.resolve_path("models/hero.gltf");
    let expected = dir.path().join("mod-high/models/hero.gltf");
    assert_eq!(resolved, expected);
}

#[test]
fn test_resolve_without_overlay() {
    let dir = temp_dir();
    let base_asset = dir.path().join("models/cube.gltf");
    ensure_parents(&base_asset);
    std::fs::write(base_asset, b"base").unwrap();
    let server = AssetServer::new(dir.path());
    let resolved = server.resolve_path("models/cube.gltf");
    assert_eq!(resolved, dir.path().join("models/cube.gltf"));
}
