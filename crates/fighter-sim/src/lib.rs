//! Platform-fighter gameplay simulation (spec 007).
//!
//! Everything here is **deterministic**: the same inputs give bit-identical
//! state on every machine, which rollback netcode depends on. So the
//! simulation never uses `f32`/`f64`: numbers are [`Fx`] (Q16.16 fixed
//! point), angles are whole degrees, and `sin`/`cos` come from a fixed
//! table. Floats appear only when handing positions to the renderer
//! ([`Fx::to_f32`]) and when reading files ([`data`]).
//!
//! The crate knows nothing about rendering, windows or animation (spec 007,
//! D2), so it can be tested headless.

#![forbid(unsafe_code)]

pub mod action;
pub mod attack;
pub mod combat;
pub mod data;
pub mod defaults;
pub mod defense;
pub mod ecb;
pub mod fx;
pub mod grab;
pub mod ledge;
pub mod match_flow;
pub mod math;
pub mod movement;
pub mod sim;
pub mod stage;
pub mod state;
mod trig_table;
pub mod validate;

pub use action::Action;
pub use attack::{HitboxDef, MoveDef, MoveInput, MovePhase};
pub use combat::CombatRules;
pub use defaults::{
    CharacterDef, Platform, PlatformKind, StageDef, default_character, default_stage,
};
pub use defense::{DodgeDef, DodgeTiming, ShieldDef};
pub use ecb::Ecb;
pub use fx::{Fx, Vec2Fx};
pub use grab::{GrabDef, ThrowDef, ThrowDir};
pub use ledge::{GetUp, LedgeDef};
pub use match_flow::MatchRules;
pub use math::{Aabb, Facing, cos_deg, sin_deg};
pub use sim::{Rules, add_systems, player_buttons, spawn_match, step};
pub use state::{Fighter, MatchPhase, MatchState, register};
