//! Per-name enable/disable filter for mods.
//!
//! A `ModFilter` is a runtime state that tracks which mods are
//! currently enabled. The engine builds it once at startup (or
//! updates it at runtime) and passes it to [`AssetOverlay::build`](crate::overlay::AssetOverlay::build)
//! to exclude disabled mods.
//!
//! The filter starts empty: all mods are considered enabled unless
//! explicitly disabled via [`ModFilter::disable`]. Manifests with
//! `enabled: false` in `mod.json` are disabled by the manifest
//! loader before reaching the filter, so this struct handles
//! runtime toggles only.
//!
//! See `specs/006-mod-system/contracts/mod-loader-interface.md`
//! section 4 for the contract.

use std::collections::HashSet;

use crate::manifest::ModManifest;

/// Per-name enable/disable filter. Start empty (all mods enabled).
/// Call `disable(name)` to remove a mod; call `enable(name)` to
/// re-enable it. Apply to a list of manifests with [`ModFilter::apply`].
#[derive(Debug, Clone, Default)]
pub struct ModFilter {
    disabled: HashSet<String>,
}

impl ModFilter {
    /// Create a new filter with no disabled mods (all enabled).
    pub fn new() -> Self {
        Self::default()
    }

    /// Disable a mod by name. If the mod isn't in the filter, this
    /// is a no-op. Idempotent.
    pub fn disable(&mut self, name: &str) {
        self.disabled.insert(name.to_string());
    }

    /// Re-enable a previously-disabled mod by name. If the mod
    /// wasn't disabled, this is a no-op. Idempotent.
    pub fn enable(&mut self, name: &str) {
        self.disabled.remove(name);
    }

    /// True if the named mod is currently enabled (not in the
    /// disabled set). Mods not in the set are considered enabled.
    pub fn is_enabled(&self, name: &str) -> bool {
        !self.disabled.contains(name)
    }

    /// Filter a list of manifests, returning only the enabled ones.
    /// Mods with `manifest.enabled == false` are also excluded
    /// (the manifest field is the source of truth; the filter is
    /// for runtime toggles on top of that).
    pub fn apply(&self, manifests: Vec<ModManifest>) -> Vec<ModManifest> {
        manifests
            .into_iter()
            .filter(|m| m.enabled && self.is_enabled(&m.name))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn make_manifest(name: &str, enabled: bool) -> ModManifest {
        ModManifest {
            name: name.to_string(),
            version: "1.0".to_string(),
            id: String::new(),
            author: None,
            description: None,
            priority: 0,
            enabled,
            min_engine_version: None,
            assets: vec![],
            dependencies: vec![],
            conflicts: vec![],
            config: HashMap::new(),
        }
    }

    #[test]
    fn test_new_filter_allows_everything() {
        let f = ModFilter::new();
        assert!(f.is_enabled("any-mod"));
    }

    #[test]
    fn test_disable_then_is_enabled() {
        let mut f = ModFilter::new();
        f.disable("foo");
        assert!(!f.is_enabled("foo"));
        assert!(f.is_enabled("bar"));
    }

    #[test]
    fn test_enable_re_enables() {
        let mut f = ModFilter::new();
        f.disable("foo");
        assert!(!f.is_enabled("foo"));
        f.enable("foo");
        assert!(f.is_enabled("foo"));
    }

    #[test]
    fn test_disable_is_idempotent() {
        let mut f = ModFilter::new();
        f.disable("foo");
        f.disable("foo");
        f.disable("foo");
        assert!(!f.is_enabled("foo"));
    }

    #[test]
    fn test_enable_is_idempotent() {
        let mut f = ModFilter::new();
        f.enable("foo"); // not disabled, no-op
        f.disable("foo");
        f.enable("foo");
        f.enable("foo"); // already enabled, no-op
        assert!(f.is_enabled("foo"));
    }

    #[test]
    fn test_apply_filters_out_disabled() {
        let mut f = ModFilter::new();
        f.disable("foo");
        let manifests = vec![
            make_manifest("foo", true),
            make_manifest("bar", true),
            make_manifest("baz", true),
        ];
        let result = f.apply(manifests);
        let names: Vec<&str> = result.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["bar", "baz"]);
    }

    #[test]
    fn test_apply_filters_out_manifest_disabled() {
        // Even if the filter says enabled, a manifest with
        // `enabled: false` is filtered out.
        let f = ModFilter::new();
        let manifests = vec![make_manifest("foo", false), make_manifest("bar", true)];
        let result = f.apply(manifests);
        let names: Vec<&str> = result.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["bar"]);
    }

    #[test]
    fn test_apply_empty() {
        let f = ModFilter::new();
        let result = f.apply(vec![]);
        assert!(result.is_empty());
    }
}
