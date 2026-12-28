//! What a fighter is doing: the movement states of spec 007, modelled on
//! Melee's (see the spec's "Melee reference" section). The state picks the
//! physics and the animation.

use ecs_core::{StableHash, StableHasher};

use crate::grab::ThrowDir;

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
    /// Hit: no control until `Fighter::hitstun` runs out, in the air or
    /// sliding on the ground.
    Hitstun,
    /// Holding a ledge (`crate::ledge`), facing the stage.
    LedgeHang,
    /// Climbing from a ledge onto the stage.
    LedgeClimb,
    /// Climbing up into a roll, past whoever waits there.
    LedgeRoll,
    /// Climbing up with an attack.
    LedgeAttack { mv: u8 },
    /// Behind a shield (`crate::defense`), sliding by traction.
    Shield,
    /// Letting go of the shield.
    ShieldDrop,
    /// The shield broke: no control for a while, or until hit.
    Dizzy,
    /// Dodging on the spot.
    SpotDodge,
    /// Rolling away, facing where it came from.
    Roll,
    /// A burst through the air, untouchable for most of it.
    AirDodge,
    /// Falling after an air dodge: drift, but no actions until landing (a
    /// ledge can still be caught).
    Helpless,
    /// Reaching out to grab (`crate::grab`).
    Grab,
    /// Holding a grabbed fighter.
    Hold,
    /// Hitting the held fighter.
    Pummel,
    /// Throwing the held fighter.
    Throw { dir: ThrowDir },
    /// Held by another fighter.
    Grabbed,
    /// Being swung by a throw, until let go.
    Thrown,
    /// Staggering back after a hold was broken.
    GrabRelease,
    /// Out of stocks: gone until the next match.
    Defeated,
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
                | Action::Hitstun
                | Action::LedgeHang
                | Action::LedgeClimb
                | Action::LedgeRoll
                | Action::LedgeAttack { .. }
                | Action::Shield
                | Action::ShieldDrop
                | Action::Dizzy
                | Action::SpotDodge
                | Action::Roll
                | Action::AirDodge
                | Action::Helpless
                | Action::Grab
                | Action::Hold
                | Action::Pummel
                | Action::Throw { .. }
                | Action::Grabbed
                | Action::Thrown
                | Action::GrabRelease
                | Action::Defeated
        )
    }

    /// Ground actions that stop at an edge rather than going off it.
    pub fn teeters(self) -> bool {
        matches!(self, Action::Idle | Action::Walk | Action::Teeter)
    }

    /// Ground actions that stop at an edge and carry on there.
    pub fn stays_on(self) -> bool {
        matches!(
            self,
            Action::Roll | Action::SpotDodge | Action::Dizzy | Action::Grab
        )
    }

    pub fn is_air(self) -> bool {
        matches!(
            self,
            Action::Jump
                | Action::Fall
                | Action::Aerial { .. }
                | Action::AirDodge
                | Action::Helpless
        )
    }

    /// The move being done, as an index into `CharacterDef::moves`.
    pub fn move_index(self) -> Option<u8> {
        match self {
            Action::Attack { mv } | Action::Aerial { mv } | Action::LedgeAttack { mv } => Some(mv),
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
            Action::Hitstun => 13,
            Action::Defeated => 14,
            Action::LedgeHang => 15,
            Action::LedgeClimb => 16,
            Action::Shield => 17,
            Action::ShieldDrop => 18,
            Action::Dizzy => 19,
            Action::SpotDodge => 20,
            Action::Roll => 21,
            Action::AirDodge => 22,
            Action::Helpless => 23,
            Action::Grab => 24,
            Action::Hold => 25,
            Action::Pummel => 26,
            Action::Throw { .. } => 27,
            Action::Grabbed => 28,
            Action::Thrown => 29,
            Action::GrabRelease => 30,
            Action::LedgeRoll => 31,
            Action::LedgeAttack { .. } => 32,
        });
        h.write_u8(match self {
            Action::Throw { dir } => *dir as u8,
            _ => self.move_index().unwrap_or(0),
        });
    }
}
