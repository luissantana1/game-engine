//! What a fighter is doing: the movement states of spec 007, modelled on
//! Melee's (see the spec's "Melee reference" section). The state picks the
//! physics and the animation.

use ecs_core::{StableHash, StableHasher};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Action {
    /// Standing. Speed left over decays by traction.
    #[default]
    Idle,
    /// The walk modifier with a direction: accelerates toward walk speed.
    /// Can't walk off an edge (teeters instead).
    Walk,
    /// A direction without the modifier: an instant burst of speed for
    /// `dash_frames`. Reversing in its first `dash_reverse_frames` (the
    /// whole dash by default) dashes the other way (dash dance).
    Dash,
    /// After a dash with the direction still held.
    Run,
    /// Direction released while running: a skid, slowed by traction.
    RunBrake,
    /// The other direction while running: skid, then turn around.
    RunTurn,
    /// Crouch before a ground jump. Releasing jump during it short hops.
    JumpSquat,
    /// After a jump, for `jump_frames` (about the whole flight of a full
    /// jump). Horizontal momentum from the ground lasts until it ends.
    Jump,
    /// Falling. Entering it clamps horizontal speed to air speed.
    Fall,
    /// Landing lag: no actions, sliding by traction.
    Landing,
    /// Wobbling at a platform edge that walking can't pass.
    Teeter,
    /// A ground attack: no movement input, sliding by traction. `mv` is an
    /// index into `CharacterDef::moves`.
    Attack { mv: u8 },
    /// An attack in the air: drift, gravity and fast fall go on; landing
    /// cuts it short into the move's landing lag.
    Aerial { mv: u8 },
}

impl Action {
    /// Actions a ground fighter can leave freely (jump, dash, walk, drop).
    pub fn actionable_on_ground(self) -> bool {
        !matches!(
            self,
            Action::JumpSquat
                | Action::Landing
                | Action::Jump
                | Action::Fall
                | Action::Attack { .. }
                | Action::Aerial { .. }
        )
    }

    /// Ground actions that stop at an edge rather than going off it.
    pub fn teeters(self) -> bool {
        matches!(self, Action::Idle | Action::Walk | Action::Teeter)
    }

    pub fn is_air(self) -> bool {
        matches!(self, Action::Jump | Action::Fall | Action::Aerial { .. })
    }

    /// The move being done, as an index into `CharacterDef::moves`.
    pub fn move_index(self) -> Option<u8> {
        match self {
            Action::Attack { mv } | Action::Aerial { mv } => Some(mv),
            _ => None,
        }
    }
}

impl StableHash for Action {
    fn stable_hash(&self, h: &mut StableHasher) {
        h.write_u8(match self {
            Action::Idle => 0,
            Action::Walk => 1,
            Action::Dash => 2,
            Action::Run => 3,
            Action::RunBrake => 4,
            Action::RunTurn => 5,
            Action::JumpSquat => 6,
            Action::Jump => 7,
            Action::Fall => 8,
            Action::Landing => 9,
            Action::Teeter => 10,
            Action::Attack { .. } => 11,
            Action::Aerial { .. } => 12,
        });
        h.write_u8(self.move_index().unwrap_or(0));
    }
}
