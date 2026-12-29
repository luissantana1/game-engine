//! Ledges (spec 007, T-641): the two top corners of the main platform.
//! A falling fighter near a free one catches it, hangs, and then climbs,
//! attacks, rolls, jumps or drops.

use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_SHIELD, INPUT_UP,
};

use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::attack;
use crate::defaults::{CharacterDef, StageDef, of};
use crate::fx::{Fx, Vec2Fx};
use crate::math::Facing;
use crate::movement::{self, set_action};
use crate::state::Fighter;

/// How a character uses ledges. Distances are measured from the ledge
/// corner: "out" is away from the stage, "down" below its floor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedgeDef {
    /// Furthest out the position (feet) can be to catch the ledge.
    pub grab_out: Fx,
    /// The feet must be between these depths below the ledge.
    pub grab_down_min: Fx,
    pub grab_down_max: Fx,
    /// Where the feet are while hanging.
    pub hang_out: Fx,
    pub hang_down: Fx,
    /// Frames after catching the ledge before anything can be done.
    pub catch_frames: u16,
    /// Frames nothing can hit the fighter after catching it. Only once per
    /// trip off the ground, so dropping and catching again isn't a shield.
    pub invulnerable_frames: u16,
    /// Longest hang; then the fighter drops.
    pub max_hang_frames: u16,
    /// Frames after leaving a ledge before one can be caught again.
    pub cooldown_frames: u16,
    /// The ways up onto the stage.
    pub climb: GetUp,
    pub roll: GetUp,
    /// Its `frames` must match the `MoveInput::Ledge` move's.
    pub attack: GetUp,
    /// Speeds of the jump off a ledge: up, and toward the stage.
    pub jump_velocity: Fx,
    pub jump_speed: Fx,
}

/// Getting up from a ledge: up in the first `rise_frames`, then in until
/// `move_frames`, then on the spot until `frames`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetUp {
    pub frames: u16,
    pub rise_frames: u16,
    pub move_frames: u16,
    /// Frames nothing can hit the fighter.
    pub invulnerable_frames: u16,
    /// How far onto the stage it ends.
    pub distance: Fx,
}

impl LedgeDef {
    /// The way up `action` is, if it is one.
    pub fn get_up(&self, action: Action) -> Option<&GetUp> {
        match action {
            Action::LedgeClimb => Some(&self.climb),
            Action::LedgeRoll => Some(&self.roll),
            Action::LedgeAttack { .. } => Some(&self.attack),
            _ => None,
        }
    }
}

/// One of the main platform's top corners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ledge {
    pub corner: Vec2Fx,
    /// The way a fighter hanging on it faces: toward the stage.
    pub inward: Facing,
}

/// The left and right ledges.
pub fn ledges(s: &StageDef) -> [Ledge; 2] {
    let r = &s.platforms[0].rect;
    [
        Ledge {
            corner: Vec2Fx::new(r.min().x, r.max().y),
            inward: Facing::Right,
        },
        Ledge {
            corner: Vec2Fx::new(r.max().x, r.max().y),
            inward: Facing::Left,
        },
    ]
}

/// The ledge a hanging or climbing fighter is on: it faces the stage, so
/// its facing tells which.
fn held(f: &Fighter, s: &StageDef) -> Ledge {
    ledges(s)[(f.facing == Facing::Left) as usize]
}

impl Ledge {
    /// The point `out` away from the stage and `down` below the floor.
    fn at(&self, out: Fx, down: Fx) -> Vec2Fx {
        let c = self.corner;
        Vec2Fx::new(c.x - out * self.inward.sign(), c.y - down)
    }
}

/// How far out and down `f` is from this ledge, if it can catch it.
fn reach(f: &Fighter, ledge: &Ledge, c: &CharacterDef) -> Option<(Fx, Fx)> {
    let l = &c.ledge;
    let can = !f.grounded
        && matches!(f.action, Action::Jump | Action::Fall | Action::Helpless)
        && f.velocity.y < Fx::ZERO
        && f.hitlag == 0
        && f.ledge_cooldown == 0
        // Holding down falls past it.
        && f.prev_buttons & INPUT_DOWN as u32 == 0;
    // Facing away (having just run off, say) only a direction held toward
    // the stage catches it.
    let wants = f.facing == ledge.inward || f.last_dir as i32 == ledge.inward.sign();
    let out = (ledge.corner.x - f.position.x) * ledge.inward.sign();
    let down = ledge.corner.y - f.position.y;
    let near =
        out >= Fx::ZERO && out <= l.grab_out && down >= l.grab_down_min && down <= l.grab_down_max;
    (can && wants && near).then_some((out, down))
}

/// After everyone has moved: catch free ledges. One fighter per ledge; of
/// two arriving on the same frame the closer one gets it (the first in
/// player order on a tie).
pub fn catch(fighters: &mut [Fighter], cast: &[CharacterDef], s: &StageDef) {
    for ledge in ledges(s) {
        let taken = |f: &Fighter| f.action == Action::LedgeHang && f.facing == ledge.inward;
        if fighters.iter().any(taken) {
            continue;
        }
        let closest = fighters
            .iter_mut()
            .filter_map(|f| {
                let c = of(cast, f);
                let l = &c.ledge;
                let (out, down) = reach(f, &ledge, c)?;
                Some(((out - l.hang_out).abs() + (down - l.hang_down).abs(), f))
            })
            .min_by_key(|(distance, _)| *distance);
        let Some((_, f)) = closest else { continue };
        let c = of(cast, f);
        let l = &c.ledge;
        f.position = ledge.at(l.hang_out, l.hang_down);
        f.velocity = Vec2Fx::ZERO;
        f.facing = ledge.inward;
        f.jumps_left = c.max_jumps;
        f.fast_falling = false;
        f.skip_platform = 0;
        f.ecb = c.ecb_air;
        f.ecb_lock = 0;
        f.queued_presses = 0;
        if !f.ledge_used {
            f.invulnerable = f.invulnerable.max(l.invulnerable_frames);
            f.ledge_used = true;
        }
        set_action(f, Action::LedgeHang);
    }
}

/// One frame of hanging or getting up. Returns whether it handled the frame;
/// otherwise the fighter moves normally.
pub fn step(f: &mut Fighter, buttons: u32, pressed: u32, c: &CharacterDef, s: &StageDef) -> bool {
    f.ledge_cooldown = f.ledge_cooldown.saturating_sub(1);
    match f.action {
        Action::LedgeHang => hang(f, buttons, pressed, c, s),
        _ => match c.ledge.get_up(f.action) {
            Some(up) => get_up(f, buttons, pressed, up, c, s),
            None => false,
        },
    }
}

fn hang(f: &mut Fighter, buttons: u32, pressed: u32, c: &CharacterDef, s: &StageDef) -> bool {
    let l = &c.ledge;
    f.action_frame = f.action_frame.saturating_add(1);
    f.last_dir = movement::horizontal(buttons) as i8;
    // Only new presses count: a direction held while flying back to the
    // stage doesn't climb by itself. Ones made while catching the ledge
    // wait until the fighter is free.
    if pressed != 0 {
        f.queued_presses = pressed;
    }
    if f.action_frame < l.catch_frames {
        return true;
    }
    let pressed = std::mem::take(&mut f.queued_presses);
    let has = |b: u16| pressed & b as u32 != 0;
    let toward = match f.facing {
        Facing::Right => INPUT_RIGHT,
        Facing::Left => INPUT_LEFT,
    };
    let away = (INPUT_LEFT | INPUT_RIGHT) & !toward;

    if has(INPUT_JUMP) {
        let inward = f.facing.sign();
        leave(f, c);
        set_action(f, Action::Jump);
        f.velocity = Vec2Fx::new(l.jump_speed * inward, l.jump_velocity);
        f.position += f.velocity;
    } else if has(INPUT_ATTACK)
        && let Some(mv) = attack::ledge_move(c)
    {
        f.attack_id = f.attack_id.wrapping_add(1);
        f.hit_mask = 0;
        start_get_up(f, Action::LedgeAttack { mv }, &l.attack, c, s);
    } else if has(INPUT_SHIELD) {
        start_get_up(f, Action::LedgeRoll, &l.roll, c, s);
    } else if has(toward) || has(INPUT_UP) {
        start_get_up(f, Action::LedgeClimb, &l.climb, c, s);
    } else if has(away) || has(INPUT_DOWN) || f.action_frame >= l.max_hang_frames {
        leave(f, c);
        set_action(f, Action::Fall);
    }
    true
}

/// Let go, with the air jump still to use.
fn leave(f: &mut Fighter, c: &CharacterDef) {
    f.ledge_cooldown = c.ledge.cooldown_frames;
    f.jumps_left = c.max_jumps.saturating_sub(1);
    // The press that let go isn't also a fast fall.
    f.down_flick_frames = movement::USED_UP;
}

fn start_get_up(f: &mut Fighter, action: Action, up: &GetUp, c: &CharacterDef, s: &StageDef) {
    f.invulnerable = f.invulnerable.max(up.invulnerable_frames);
    set_action(f, action);
    f.position = get_up_position(f, up, c, s);
}

fn get_up_position(f: &Fighter, up: &GetUp, c: &CharacterDef, s: &StageDef) -> Vec2Fx {
    let l = &c.ledge;
    let share = |n: u16, of: u16| Fx::from_ratio(n.min(of) as i32, of.max(1) as i32);
    let risen = share(f.action_frame, up.rise_frames);
    let across = share(
        f.action_frame.saturating_sub(up.rise_frames),
        up.move_frames.saturating_sub(up.rise_frames),
    );
    held(f, s).at(
        l.hang_out - (l.hang_out + up.distance) * across,
        l.hang_down * (Fx::ONE - risen),
    )
}

fn get_up(
    f: &mut Fighter,
    buttons: u32,
    pressed: u32,
    up: &GetUp,
    c: &CharacterDef,
    s: &StageDef,
) -> bool {
    f.action_frame = f.action_frame.saturating_add(1);
    f.position = get_up_position(f, up, c, s);
    if f.action_frame >= up.move_frames && !f.grounded {
        f.grounded = true;
        f.ground = 0;
        f.jumps_left = c.max_jumps;
        f.ledge_used = false;
        f.ecb = c.ecb_ground;
    }
    if f.action_frame < up.frames {
        movement::track(f, buttons, pressed);
        return true;
    }
    // Free to act on this very frame.
    set_action(f, Action::Idle);
    false
}
