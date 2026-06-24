//! Dependency resolution: topological sort of mod manifests.
//!
//! A mod can declare `dependencies: Vec<String>` listing the names
//! of other mods it requires. `resolve_dependencies` takes a list of
//! manifests and returns them sorted so that each mod's dependencies
//! appear before it in the result.
//!
//! See `specs/006-mod-system/contracts/mod-loader-interface.md`
//! section 5 for the contract.

use std::collections::{HashMap, HashSet};

use thiserror::Error;

use crate::manifest::ModManifest;

#[derive(Error, Debug)]
pub enum ModDependencyError {
    /// One or more mods declared dependencies that aren't in the input.
    /// The first Vec is the missing mod names (deduplicated).
    #[error("missing dependencies: {0:?}")]
    Missing(Vec<String>),

    /// The dependency graph has a cycle. The first Vec is one cycle
    /// path (mod a -> b -> c -> a) for debugging.
    #[error("dependency cycle: {0:?}")]
    Cycle(Vec<String>),
}

/// A resolved set of mod manifests, topologically sorted by
/// dependencies. The first manifest has no dependencies; the
/// last manifest's dependencies (if any) all appear before it.
#[derive(Debug, Clone)]
pub struct ModSet {
    pub manifests: Vec<ModManifest>,
}

impl ModSet {
    /// Create a new ModSet from a pre-sorted Vec.
    pub fn new(manifests: Vec<ModManifest>) -> Self {
        Self { manifests }
    }

    /// Number of mods in the set.
    pub fn len(&self) -> usize {
        self.manifests.len()
    }

    /// True if the set is empty.
    pub fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }

    /// Find a manifest by name.
    pub fn by_name(&self, name: &str) -> Option<&ModManifest> {
        self.manifests.iter().find(|m| m.name == name)
    }
}

/// Topologically sort the manifests so that each mod's dependencies
/// appear before it in the result. Returns `ModDependencyError::Missing`
/// if any declared dependency isn't in the input; `ModDependencyError::Cycle`
/// if the dependency graph has a cycle.
///
/// Algorithm: DFS-based topological sort. Time O(V + E) where V is
/// the number of mods and E is the number of dependency edges.
pub fn resolve_dependencies(
    manifests: Vec<ModManifest>,
) -> Result<ModSet, ModDependencyError> {
    // Build name -> manifest map.
    let by_name: HashMap<String, &ModManifest> =
        manifests.iter().map(|m| (m.name.clone(), m)).collect();

    // Iterate in input order so the topological sort is deterministic
    // (HashMap iteration order is randomized).
    let input_order: Vec<String> = manifests.iter().map(|m| m.name.clone()).collect();

    // Check for missing dependencies.
    let mut missing: HashSet<String> = HashSet::new();
    for m in &manifests {
        for dep in &m.dependencies {
            if !by_name.contains_key(dep) {
                missing.insert(dep.clone());
            }
        }
    }
    if !missing.is_empty() {
        let mut missing: Vec<String> = missing.into_iter().collect();
        missing.sort();
        return Err(ModDependencyError::Missing(missing));
    }

    // DFS topological sort with cycle detection.
    // color: 0 = unvisited, 1 = in-progress (on current DFS path), 2 = done
    let mut color: HashMap<String, u8> = by_name.keys().map(|k| (k.clone(), 0)).collect();
    let mut sorted: Vec<ModManifest> = Vec::with_capacity(manifests.len());
    let mut cycle_path: Vec<String> = Vec::new();

    // Iterative DFS using a stack to avoid stack overflow on large inputs.
    // Visit nodes in input order for deterministic results.
    for name in &input_order {
        if color[name] == 0
            && let Some(cycle) = dfs_visit(name, &by_name, &mut color, &mut sorted)
        {
            cycle_path = cycle;
            break;
        }
    }

    if !cycle_path.is_empty() {
        return Err(ModDependencyError::Cycle(cycle_path));
    }

    Ok(ModSet::new(sorted))
}

fn dfs_visit(
    start: &str,
    by_name: &HashMap<String, &ModManifest>,
    color: &mut HashMap<String, u8>,
    sorted: &mut Vec<ModManifest>,
) -> Option<Vec<String>> {
    // Iterative DFS. We use an explicit stack of (name, dependency_index).
    // When we encounter a back-edge (in-progress node), we've found a cycle.
    let mut stack: Vec<(String, usize)> = vec![(start.to_string(), 0)];
    let mut path: Vec<String> = vec![start.to_string()];

    while let Some((node, dep_idx)) = stack.last().cloned() {
        let manifest = by_name[&node];
        if dep_idx >= manifest.dependencies.len() {
            // All dependencies processed; mark as done and pop.
            color.insert(node.clone(), 2);
            sorted.push(manifest.clone());
            path.pop();
            stack.pop();
            continue;
        }

        // Advance to the next dependency.
        let dep_name = manifest.dependencies[dep_idx].clone();
        stack.last_mut().unwrap().1 += 1;

        let dep_color = *color.get(&dep_name).unwrap_or(&0);
        match dep_color {
            0 => {
                // Unvisited: recurse.
                color.insert(dep_name.clone(), 1);
                path.push(dep_name.clone());
                stack.push((dep_name, 0));
            }
            1 => {
                // In-progress: cycle. Construct the path.
                if let Some(start_idx) = path.iter().position(|n| n == &dep_name) {
                    let mut cycle = path[start_idx..].to_vec();
                    cycle.push(dep_name);
                    return Some(cycle);
                }
                return Some(vec![dep_name]);
            }
            2 => {
                // Already done: skip.
            }
            _ => unreachable!(),
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn m(name: &str, deps: &[&str]) -> ModManifest {
        ModManifest {
            name: name.to_string(),
            version: "1.0".to_string(),
            id: String::new(),
            author: None,
            description: None,
            priority: 0,
            enabled: true,
            min_engine_version: None,
            assets: vec![],
            dependencies: deps.iter().map(|s| s.to_string()).collect(),
            conflicts: vec![],
            config: HashMap::new(),
        }
    }

    #[test]
    fn test_empty_set_resolves_to_empty() {
        let result = resolve_dependencies(vec![]).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_no_deps_preserves_input_order() {
        let manifests = vec![m("a", &[]), m("b", &[]), m("c", &[])];
        let result = resolve_dependencies(manifests).unwrap();
        let names: Vec<&str> = result.manifests.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["a", "b", "c"]);
    }

    #[test]
    fn test_resolve_simple_chain() {
        // c depends on b, b depends on a
        let manifests = vec![m("c", &["b"]), m("b", &["a"]), m("a", &[])];
        let result = resolve_dependencies(manifests).unwrap();
        let names: Vec<&str> = result.manifests.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["a", "b", "c"]);
    }

    #[test]
    fn test_resolve_diamond() {
        // d depends on b and c; both b and c depend on a
        let manifests = vec![
            m("d", &["b", "c"]),
            m("b", &["a"]),
            m("c", &["a"]),
            m("a", &[]),
        ];
        let result = resolve_dependencies(manifests).unwrap();
        let names: Vec<&str> = result.manifests.iter().map(|m| m.name.as_str()).collect();
        // a must come first; d must come last
        assert_eq!(names[0], "a");
        assert_eq!(names[3], "d");
        // b and c can be in any order between
    }

    #[test]
    fn test_missing_dependency_returns_error() {
        let manifests = vec![m("a", &["nonexistent"])];
        let result = resolve_dependencies(manifests);
        assert!(matches!(result, Err(ModDependencyError::Missing(_))));
    }

    #[test]
    fn test_cycle_returns_error() {
        // a -> b -> a (cycle)
        let manifests = vec![m("a", &["b"]), m("b", &["a"])];
        let result = resolve_dependencies(manifests);
        assert!(matches!(result, Err(ModDependencyError::Cycle(_))));
    }

    #[test]
    fn test_self_loop_is_cycle() {
        let manifests = vec![m("a", &["a"])];
        let result = resolve_dependencies(manifests);
        assert!(matches!(result, Err(ModDependencyError::Cycle(_))));
    }

    #[test]
    fn test_three_cycle() {
        let manifests = vec![
            m("a", &["b"]),
            m("b", &["c"]),
            m("c", &["a"]),
        ];
        let result = resolve_dependencies(manifests);
        assert!(matches!(result, Err(ModDependencyError::Cycle(_))));
    }

    #[test]
    fn test_mod_set_by_name() {
        let manifests = vec![m("alpha", &[]), m("beta", &[])];
        let result = resolve_dependencies(manifests).unwrap();
        assert!(result.by_name("alpha").is_some());
        assert!(result.by_name("beta").is_some());
        assert!(result.by_name("gamma").is_none());
    }
}
