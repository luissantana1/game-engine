//! The frame step and its hookup to the rollback session.

use ecs_core::EntityId;
use ecs_core::world::World;
use rollback_net::FrameInputs;
use rollback_net::input::pressed;
use rollback_net::schedule::{FrameMeta, RollbackSchedule, SystemLabel};

use crate::defaults::{CharacterDef, StageDef, default_character, default_stage};
use crate::movement;
use crate::stage;
use crate::state::{Fighter, MatchState};

/// Most fighters in a match.
pub const MAX_PLAYERS: usize = 4;

/// The definitions a match runs with. Not rollback state: identical on
/// every peer and never changed during a match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    pub character: CharacterDef,
    pub stage: StageDef,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            character: default_character(),
            stage: default_stage(),
        }
    }
}

/// Spawn the match state and `players` fighters at their spawn points.
/// Returns the fighter entities, in player order.
pub fn spawn_match(world: &mut World, players: u8, rules: &Rules) -> Vec<EntityId> {
    let m = world.spawn(());
    world.add_component(m, MatchState::default());
    (0..players.min(MAX_PLAYERS as u8))
        .map(|player| {
            let mut f = Fighter {
                player,
                ..Default::default()
            };
            stage::respawn(&mut f, &rules.character, &rules.stage);
            let e = world.spawn(());
            world.add_component(e, f);
            e
        })
        .collect()
}

/// One fighter, one frame.
pub fn step_fighter(f: &mut Fighter, buttons: u32, rules: &Rules) {
    let mut new = pressed(buttons, f.prev_buttons);
    // Dropping through a platform happens before movement; its down press
    // is used up, so it isn't also a fast fall.
    if stage::drop_through(f, new, &rules.character, &rules.stage) {
        use rollback_net::input::{INPUT_DOWN, INPUT_DOWN_FLICK};
        new &= !((INPUT_DOWN | INPUT_DOWN_FLICK) as u32);
    }
    let (prev_position, prev_ecb) = (f.position, f.ecb);
    movement::apply(f, buttons, new, &rules.character);
    stage::collide(f, prev_position, prev_ecb, &rules.character, &rules.stage);
    stage::check_blast_zone(f, &rules.character, &rules.stage);
    f.prev_buttons = buttons;
}

/// Advance the match one frame. `buttons[p]` is player `p`'s input; missing
/// players get no input. Fighters are processed in player order, so the
/// result never depends on ECS storage order.
pub fn step(world: &mut World, buttons: &[u32], rules: &Rules) {
    let mut fighters: Vec<(u8, EntityId)> = world
        .query::<Fighter>()
        .map(|(id, f)| (f.player, id))
        .collect();
    fighters.sort_unstable();
    for (player, id) in fighters {
        let b = buttons.get(player as usize).copied().unwrap_or(0);
        if let Some(f) = world.get_mut::<Fighter>(id) {
            step_fighter(f, b, rules);
        }
    }
    let ids: Vec<EntityId> = world.query::<MatchState>().map(|(id, _)| id).collect();
    for id in ids {
        if let Some(m) = world.get_mut::<MatchState>(id) {
            m.frame += 1;
        }
    }
}

/// Each player's buttons from a session frame: player 0 is `inputs.local`,
/// player `p` is the remote input with id `p` (GGRS handle order).
pub fn player_buttons(inputs: &FrameInputs) -> [u32; MAX_PLAYERS] {
    let mut out = [0; MAX_PLAYERS];
    out[0] = inputs.local.buttons;
    for (id, input) in &inputs.remote {
        if let Some(slot) = out.get_mut(*id as usize)
            && *id != 0
        {
            *slot = input.buttons;
        }
    }
    out
}

/// Add the fighter simulation to a rollback schedule.
pub fn add_systems(schedule: &mut RollbackSchedule, rules: Rules) {
    schedule.add_system(
        SystemLabel::new("fighter_step"),
        Box::new(
            move |world: &mut World, inputs: &FrameInputs, _: &FrameMeta| {
                step(world, &player_buttons(inputs), &rules);
                0
            },
        ),
    );
}
