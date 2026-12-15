//! Rollback state: the components that are saved, restored and checksummed
//! every frame. Only integers and [`Fx`](crate::Fx), so they hash and replay
//! exactly.

use ecs_core::{StableHash, StableHasher};
use rollback_net::registry::RollbackRegistry;

use crate::fx::Vec2Fx;
use crate::math::Facing;

/// One per fighter entity. `position` is the point between the feet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Fighter {
    /// 0..4: which input slot drives this fighter. Systems process fighters
    /// in ascending `player` order.
    pub player: u8,
    pub position: Vec2Fx,
    /// Per frame (1/60 s).
    pub velocity: Vec2Fx,
    pub facing: Facing,
    pub grounded: bool,
    /// Jumps available: refilled on landing; the ground jump uses one.
    pub jumps_left: u8,
    /// Last frame's buttons, for press detection (spec 007, D9).
    pub prev_buttons: u32,
}

impl StableHash for Fighter {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_u8(self.player);
        self.position.stable_hash(h);
        self.velocity.stable_hash(h);
        self.facing.stable_hash(h);
        h.write_u8(self.grounded as u8);
        h.write_u8(self.jumps_left);
        h.write_u32(self.prev_buttons);
    }
}

/// One per match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MatchState {
    /// Simulation frames since the match started.
    pub frame: u32,
}

impl StableHash for MatchState {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_u32(self.frame);
    }
}

/// Register the fighter components for rollback snapshots and checksums.
pub fn register(registry: &mut RollbackRegistry) {
    registry.register_with_copy::<Fighter>();
    registry.register_default_checksum::<Fighter>();
    registry.register_with_copy::<MatchState>();
    registry.register_default_checksum::<MatchState>();
}
