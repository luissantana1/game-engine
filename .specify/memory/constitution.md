<!--
  Sync Impact Report
  Version change: (template) → 1.0.0
  Modified principles: N/A (initial fill from template)
  Added sections: All sections filled from template
  Removed sections: None
  Templates requiring updates:
    - .specify/templates/plan-template.md ✅ updated
    - .specify/templates/spec-template.md ✅ updated
    - .specify/templates/tasks-template.md ✅ updated
  Follow-up TODOs: None
-->

# Game Engine Constitution

## Core Principles

### I. Code Quality

Code quality is non-negotiable. All code MUST:
- Compile without warnings under `cargo build` and `cargo clippy` with default settings
- Be formatted with `cargo fmt` before every commit
- Pass all static analysis checks defined by the project's CI pipeline
- Avoid `unsafe` code unless explicitly justified in a comment alongside the unsafe block, and approved during review
- Follow Rust idioms: prefer ownership/borrowing over clones, use enums over raw integers, leverage the type system to make invalid states unrepresentable

Rationale: In a game engine, subtle bugs manifest as visual artifacts, crashes, or
performance degradation. Static guarantees catch entire classes of bugs before they
reach a player.

### II. Testing Standards

Testing is mandatory and follows a strict hierarchy:
- Unit tests MUST cover all public functions and non-trivial private helpers; they MUST be co-located in the same file using the `#[cfg(test)]` module pattern
- Integration tests in the `tests/` directory MUST cover every public API surface and cross-module interaction path
- Property-based testing (via `proptest` or `arbitrary`) MUST be used for any function that processes structured input, serialization, or game-state transformations
- Benchmarks (via `criterion` or `divan`) MUST accompany every performance-sensitive code path; benchmarks MUST be run before and after changes to guard against regression
- `cargo test` and `cargo bench` MUST pass before any merge
- The Red-Green-Refactor cycle applies: tests are written first, confirmed to fail, then implemented

Rationale: Game engines are stateful and event-driven; bugs are expensive to diagnose
at runtime. Property-based testing catches edge cases that example-based tests miss.

### III. Consistency & Style

The project enforces uniform patterns across all code:
- All modules MUST follow the established module hierarchy: `lib.rs` re-exports public API, internal modules use `pub(crate)` visibility
- Error handling MUST use a project-wide error type (via `thiserror`) — no bare `anyhow` in library code, no `unwrap`/`expect` in production paths
- Naming MUST follow Rust standard: `snake_case` for functions/variables, `CamelCase` for types/traits, `SCREAMING_SNAKE_CASE` for constants
- Logging MUST use the `tracing` crate with structured fields; no bare `println!`/`eprintln!` in production code
- Every public item MUST have a doc comment (`///` or `//!`) that is a complete sentence

Rationale: Consistency reduces cognitive load when navigating a rapidly growing
engine codebase. Uniform patterns make code review faster and onboarding smoother.

### IV. Modular Architecture

The engine MUST be composed of independent, loosely coupled crates:
- Core engine crates MUST NOT depend on platform-specific crates; platform abstractions are behind traits with platform-specific implementations in separate crates
- Each subsystem (rendering, physics, audio, input, ECS) MUST be a separate Cargo crate with a well-defined public API
- Crates MAY depend on crates at the same or lower layer but MUST NOT create circular dependencies; the dependency graph MUST be a DAG
- Internal implementation details MUST NOT be leaked through the public API — use `pub(crate)` or opaque wrapper types
- Feature-gated compilation MUST be used for optional subsystems rather than conditional `cfg` blocks scattered across files

Rationale: Modularity enables independent development, testing, and replacement of
subsystems. A game engine evolves rapidly; tight coupling makes change expensive
and risky.

### V. Performance

Performance is a feature. The engine MUST meet the following standards:
- Hot paths (per-frame or per-tick operations) MUST be benchmarked and MUST NOT regress without a documented trade-off
- Heap allocations MUST be minimized in per-frame code; pre-allocate, reuse buffers, and prefer stack allocation where feasible
- The Entity-Component-System (ECS) design MUST use archetype-based or sparse-set storage for cache-friendly iteration
- Profile-guided optimizations (PGO) MUST be considered for release builds
- Every optimization MUST be justified by a benchmark; no speculative optimizations that reduce readability without measured improvement
- Frame budget: the main loop MUST complete within 16.67ms (60 FPS) on the target minimum specification; any violation requires a documented performance budget and owner sign-off

Rationale: Gamers perceive performance directly. A 5% regression in frame time is
immediately visible. Benchmarks keep decisions objective.

## Security & Performance Standards

### Security

- All user-provided input (network, file, controller) MUST be validated at the boundary before reaching engine internals
- Unsafe code blocks MUST be auditable: each MUST be in its own function, documented with safety invariants, and gated behind an explicit opt-in
- Dependencies MUST be audited for known vulnerabilities via `cargo audit`
- Serialization/deserialization of untrusted data MUST use a safe format or a bounded-size parser to prevent DoS

### Performance Budget

- The engine MUST ship with a `benchmark-suite` crate that exercises all critical subsystems
- CI MUST gate on performance: any benchmark regression >5% MUST be reviewed and either fixed or explicitly accepted with a rationale
- Memory budget per subsystem MUST be documented; unbounded growth is a blocking defect

## Development Workflow & Quality Gates

### Pre-Merge Checklist

Every PR MUST pass:
1. `cargo fmt --check` — formatting compliance
2. `cargo clippy --all-targets -- -D warnings` — lint compliance
3. `cargo test --all-targets` — all tests pass
4. `cargo bench --all-targets` — no benchmark regressions compared to `main`
5. `cargo audit` — no known dependency vulnerabilities
6. Code review by at least one maintainer

### Commit Convention

- Commits MUST follow Conventional Commits format: `type(scope): description`
- Types: `feat`, `fix`, `perf`, `test`, `docs`, `refactor`, `chore`
- Breaking changes MUST include `BREAKING CHANGE:` footer or `!` after type/scope

## Governance

### Amendment Procedure

1. A proposal MUST be documented in a GitHub Issue or Discussion
2. The proposal MUST include: rationale, before/after diff, migration plan if applicable
3. Approval requires consensus among active maintainers
4. The constitution file MUST be updated with the new version and amendment date
5. All dependent templates MUST be reviewed for alignment

### Versioning Policy

This constitution follows semantic versioning:
- **MAJOR**: Backward-incompatible governance changes, principle removals, or redefinitions
- **MINOR**: New principles or materially expanded guidance
- **PATCH**: Clarifications, wording fixes, non-semantic refinements

### Compliance Review

- Every spec, plan, and task generation MUST reference the relevant constitutional principles
- The "Constitution Check" gate in the plan template MUST be satisfied before Phase 0 research begins and re-checked after Phase 1 design
- Violations MUST be documented in the Complexity Tracking table with justification

**Version**: 1.0.0 | **Ratified**: 2026-06-14 | **Last Amended**: 2026-06-14
