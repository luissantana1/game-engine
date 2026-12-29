//! Rollback state: the components that are saved, restored and checksummed
//! every frame. Only integers and [`Fx`], so they hash and replay
//! exactly.

use ecs_core::{StableHash, StableHasher};
use rollback_net::registry::RollbackRegistry;

use crate::action::Action;
use crate::ecb::Ecb;
use crate::fx::{Fx, Vec2Fx};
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
    /// What the fighter is doing (Melee-style movement states).
    pub action: Action,
    /// Frames since `action` started (0 on its first frame).
    pub action_frame: u16,
    /// Counts this fighter's attacks, so each one can be told apart from
    /// the last (with `player`, unique in the match).
    pub attack_id: u32,
    /// Frames the current landing lasts: the character's normal lag, or
    /// the move's when an aerial was cut short.
    pub landing_lag: u16,
    /// Buttons pressed during landing lag or while catching a ledge: they
    /// act on the first free frame.
    pub queued_presses: u32,
    /// Frames left before a ledge can be caught again.
    pub ledge_cooldown: u16,
    /// Caught a ledge since last on the ground (or hit): the next catch
    /// gives no invulnerability.
    pub ledge_used: bool,
    /// Lives left in this match.
    pub stocks: u8,
    /// Percent taken so far: the higher, the further hits launch.
    pub damage: Fx,
    /// Frames left frozen by a hit landing (attacker and target).
    pub hitlag: u16,
    /// Frames left without control after being hit (counts after hitlag).
    pub hitstun: u16,
    /// Players the current attack has already hit (bit n = player n), so
    /// it hits each only once (D5). Cleared when an attack starts.
    pub hit_mask: u8,
    /// Frames left in which nothing can hit this fighter.
    pub invulnerable: u16,
    /// Shield strength left.
    pub shield: Fx,
    /// Frames left stunned behind the shield by a blocked hit.
    pub shield_stun: u16,
    /// The fighter held or holding this one: its player number + 1, or 0.
    pub partner: u8,
    /// Frames until a held fighter breaks free.
    pub held_frames: u16,
    /// Hits in this fighter's latest combo: hits on a target that was
    /// still in hitstun from the one before.
    pub combo: u16,
    /// Fast falling: falls at `fast_fall_speed` until it lands or jumps.
    pub fast_falling: bool,
    /// Frames since down was flicked, while it is still held (0 on the
    /// flick's frame); 255 when not held or used up (by a jump, a drop or a
    /// fast fall), as Melee's stick timer.
    pub down_flick_frames: u8,
    /// The horizontal direction last read (−1, 0, +1): during a key roll
    /// (left and right both held for a few frames) the one pressed last
    /// wins, so rolling between keys doesn't read as "no direction".
    pub last_dir: i8,
    /// Frames left and right have both been held; past
    /// `movement::KEY_ROLL_FRAMES` they cancel out (neutral).
    pub both_frames: u8,
    /// Last frame's buttons, for press detection (spec 007, D9).
    pub prev_buttons: u32,
    /// Stage-collision diamond this frame (D11).
    pub ecb: Ecb,
    /// Frames the ECB **bottom point** stays frozen (after leaving the
    /// ground); the other points keep following the state's shape.
    pub ecb_lock: u8,
    /// A pass-through platform being dropped through: its index + 1, or 0.
    /// Landing ignores it until the fighter is below it.
    pub skip_platform: u8,
    /// Index into `StageDef::platforms` of the platform stood on; only
    /// meaningful while `grounded`.
    pub ground: u8,
}

impl StableHash for Fighter {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_u8(self.player);
        self.position.stable_hash(h);
        self.velocity.stable_hash(h);
        self.facing.stable_hash(h);
        h.write_u8(self.grounded as u8);
        h.write_u8(self.jumps_left);
        self.action.stable_hash(h);
        h.write_u16(self.action_frame);
        h.write_u32(self.attack_id);
        h.write_u16(self.landing_lag);
        h.write_u32(self.queued_presses);
        h.write_u16(self.ledge_cooldown);
        h.write_u8(self.ledge_used as u8);
        h.write_u8(self.stocks);
        self.damage.stable_hash(h);
        h.write_u16(self.hitlag);
        h.write_u16(self.hitstun);
        h.write_u8(self.hit_mask);
        h.write_u16(self.invulnerable);
        self.shield.stable_hash(h);
        h.write_u16(self.shield_stun);
        h.write_u8(self.partner);
        h.write_u16(self.held_frames);
        h.write_u16(self.combo);
        h.write_u8(self.fast_falling as u8);
        h.write_u8(self.down_flick_frames);
        h.write_u8(self.last_dir as u8);
        h.write_u8(self.both_frames);
        h.write_u32(self.prev_buttons);
        self.ecb.stable_hash(h);
        h.write_u8(self.ecb_lock);
        h.write_u8(self.skip_platform);
        h.write_u8(self.ground);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MatchPhase {
    /// "3, 2, 1": nobody can move yet.
    Countdown,
    #[default]
    Playing,
    /// Over: the player who won, or `None` when the last fighters went out
    /// on the same frame.
    Finished { winner: Option<u8> },
}

/// One per match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MatchState {
    /// Simulation frames since the session started (rematches included).
    pub frame: u32,
    pub phase: MatchPhase,
    /// Frames since `phase` started.
    pub phase_frames: u16,
    /// `data::fingerprint` of the rules: players with different character
    /// or stage files differ here from the first frame on, so the session
    /// reports them as out of sync.
    pub rules_hash: u64,
}

impl StableHash for MatchState {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_u32(self.frame);
        h.write_u8(match self.phase {
            MatchPhase::Playing => 0,
            MatchPhase::Finished { winner: None } => 1,
            MatchPhase::Countdown => 2,
            MatchPhase::Finished { winner: Some(p) } => 3 + p,
        });
        h.write_u16(self.phase_frames);
        h.write_u64(self.rules_hash);
    }
}

/// Register the fighter components for rollback snapshots and checksums.
pub fn register(registry: &mut RollbackRegistry) {
    registry.register_with_copy::<Fighter>();
    registry.register_default_checksum::<Fighter>();
    registry.register_with_copy::<MatchState>();
    registry.register_default_checksum::<MatchState>();
}
