//! Loads the fighters' and the stage's files (spec 007, T-653): from
//! `assets/`, or from the mod with the highest priority that has the file.
//! A missing or broken file is reported and the built-in definition used
//! instead, so the game always starts.

use std::path::Path;

use fighter_sim::data::{self, DataError};
use fighter_sim::{Rules, default_character, default_stage};
use mod_loader::overlay::AssetOverlay;
use mod_loader::resolver::{resolve_asset, validate_path};

/// What a match runs with, and what went wrong loading it.
pub struct FighterData {
    pub rules: Rules,
    /// One line per file that couldn't be used.
    pub problems: Vec<String>,
}

pub fn character_path(name: &str) -> String {
    format!("assets/characters/{name}/{name}.fighter.json")
}

pub fn stage_path(name: &str) -> String {
    format!("assets/stages/{name}.json")
}

/// Load one character per name, in player order, and a stage. `base` is
/// the folder that has `assets/`.
pub fn load(base: &Path, overlay: &AssetOverlay, characters: &[&str], stage: &str) -> FighterData {
    let mut problems = Vec::new();
    let mut characters: Vec<_> = characters
        .iter()
        .map(|name| {
            let path = character_path(name);
            read(base, overlay, &path, data::character, &mut problems)
                .unwrap_or_else(default_character)
        })
        .collect();
    if characters.is_empty() {
        characters.push(default_character());
    }
    let stage = read(
        base,
        overlay,
        &stage_path(stage),
        data::stage,
        &mut problems,
    )
    .unwrap_or_else(default_stage);
    FighterData {
        rules: Rules {
            characters,
            stage,
            ..Rules::default()
        },
        problems,
    }
}

fn read<T>(
    base: &Path,
    overlay: &AssetOverlay,
    path: &str,
    parse: impl Fn(&str) -> Result<T, DataError>,
    problems: &mut Vec<String>,
) -> Option<T> {
    let mut report = |file: &str, e: String| {
        problems.push(format!("{file} not used, built-in values instead: {e}"));
        None
    };
    if let Err(e) = validate_path(path) {
        return report(path, e.to_string());
    }
    let file = resolve_asset(overlay, path, base);
    let shown = file.display().to_string();
    let json = match std::fs::read_to_string(&file) {
        Ok(json) => json,
        Err(e) => return report(&shown, e.to_string()),
    };
    match parse(&json) {
        Ok(def) => Some(def),
        Err(e) => report(&shown, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_loader::ModManifest;

    fn repo() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn the_shipped_files_load() {
        let names = ["farmer", "fisherman"];
        let d = load(&repo(), &AssetOverlay::new(), &names, "default");
        assert_eq!(d.problems, Vec::<String>::new());
        let loaded: Vec<&str> = d.rules.characters.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(loaded, ["Farmer", "Fisherman"]);
    }

    #[test]
    fn missing_and_broken_files_fall_back_with_a_message() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(character_path("bad"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let json = data::to_json(&default_character()).replace("\"gravity\": 0", "\"gravity\": -0");
        std::fs::write(&path, json).unwrap();
        let d = load(dir.path(), &AssetOverlay::new(), &["bad", "none"], "../x");
        assert_eq!(d.rules.characters, vec![default_character(); 2]);
        assert_eq!(d.rules.stage, default_stage());
        assert_eq!(d.problems.len(), 3, "{:?}", d.problems);
        assert!(d.problems[0].contains("gravity: "), "{}", d.problems[0]);
        assert!(d.problems[0].contains("bad.fighter.json"));
    }

    #[test]
    fn a_mod_can_replace_a_character() {
        let dir = tempfile::tempdir().unwrap();
        let path = character_path("farmer");
        let file = dir.path().join("fast").join(&path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut fast = default_character();
        fast.name = "Fast".into();
        std::fs::write(&file, data::to_json(&fast)).unwrap();
        let manifest = format!(r#"{{"name":"fast","assets":["{path}"]}}"#);
        let mods = [ModManifest::from_json(&manifest).unwrap()];
        let overlay = AssetOverlay::build(&mods, dir.path(), None);
        let d = load(&repo(), &overlay, &["farmer", "fisherman"], "default");
        assert_eq!(d.problems, Vec::<String>::new());
        assert_eq!(d.rules.characters[0], fast);
        assert_eq!(d.rules.characters[1].name, "Fisherman");
    }
}
