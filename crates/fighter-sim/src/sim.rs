//! The frame step and its hookup to the rollback session.

use ecs_core::EntityId;
use ecs_core::world::World;
use rollback_net::FrameInputs;
use rollback_net::input::pressed;
use rollback_net::schedule::{FrameMeta, RollbackSchedule, SystemLabel};

use crate::action::Action;
use crate::combat::{self, CombatRules};
use crate::defaults::{CharacterDef, StageDef, default_character, default_stage, of};
use crate::defense;
use crate::grab;
use crate::ledge;
use crate::match_flow::{self, MatchRules};
use crate::movement;
use crate::stage;
use crate::state::{Fighter, MatchPhase, MatchState};

/// Most fighters in a match.
pub const MAX_PLAYERS: usize = 4;

/// The definitions a match runs with. Not rollback state: identical on
/// every peer and never changed during a match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// One per player, in player order; never empty (see
    /// [`crate::defaults::of`]).
    pub characters: Vec<CharacterDef>,
    pub stage: StageDef,
    pub combat: CombatRules,
    pub flow: MatchRules,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            characters: vec![default_character()],
            stage: default_stage(),
            combat: CombatRules::default(),
            flow: MatchRules::default(),
        }
    }
}

/// Spawn the match state and `players` fighters at their spawn points.
/// Returns the fighter entities, in player order.
pub fn spawn_match(world: &mut World, players: u8, rules: &Rules) -> Vec<EntityId> {
    let players = players.min(MAX_PLAYERS as u8);
    let m = world.spawn(());
    let state = MatchState {
        phase: match_flow::first_phase(players as usize, rules),
        rules_hash: crate::data::fingerprint(rules),
        ..Default::default()
    };
    world.add_component(m, state);
    (0..players)
        .map(|player| {
            let e = world.spawn(());
            world.add_component(e, match_flow::new_fighter(player, rules));
            e
        })
        .collect()
}

/// One fighter, one frame, before hits.
pub fn step_fighter(f: &mut Fighter, buttons: u32, rules: &Rules) {
    let c = of(&rules.characters, f);
    let mut new = pressed(buttons, f.prev_buttons);
    f.prev_buttons = buttons;
    f.invulnerable = f.invulnerable.saturating_sub(1);
    if f.hitlag > 0 {
        combat::tick_hitlag(f, buttons, new, c, &rules.combat);
        return;
    }
    defense::regrow(f, c);
    if grab::step(f, buttons, new, c) {
        return;
    }
    if ledge::step(f, buttons, new, c, &rules.stage) {
        return;
    }
    // Dropping through a platform happens before movement; its down press
    // is used up, so it isn't also a fast fall.
    if stage::drop_through(f, new, c, &rules.stage) {
        use rollback_net::input::{INPUT_DOWN, INPUT_DOWN_FLICK};
        new &= !((INPUT_DOWN | INPUT_DOWN_FLICK) as u32);
    }
    let (prev_position, prev_ecb) = (f.position, f.ecb);
    movement::apply(f, buttons, new, c);
    stage::collide(f, prev_position, prev_ecb, c, &rules.stage);
}

/// Advance the match one frame. `buttons[p]` is player `p`'s input; missing
/// players get no input. Fighters are processed in player order, so the
/// result never depends on ECS storage order.
pub fn step(world: &mut World, buttons: &[u32], rules: &Rules) {
    let mut order: Vec<(u8, EntityId)> = world
        .query::<Fighter>()
        .map(|(id, f)| (f.player, id))
        .collect();
    order.sort_unstable();
    let mut fighters: Vec<Fighter> = order
        .iter()
        .filter_map(|(_, id)| world.get::<Fighter>(*id).copied())
        .collect();
    let match_id = world.query::<MatchState>().map(|(id, _)| id).min();
    let mut m = match_id
        .and_then(|id| world.get::<MatchState>(id).copied())
        .unwrap_or_default();

    let rematch = match_flow::wants_rematch(&m, &fighters, buttons, rules);
    if rematch {
        m.phase = match_flow::first_phase(fighters.len(), rules);
        m.phase_frames = 0;
    }
    for f in &mut fighters {
        let held = buttons.get(f.player as usize).copied().unwrap_or(0);
        if rematch {
            *f = match_flow::new_fighter(f.player, rules);
        } else if f.action != Action::Defeated {
            // Nobody controls their fighter before the match or after it.
            let playing = m.phase == MatchPhase::Playing;
            step_fighter(f, if playing { held } else { 0 }, rules);
        }
        // The real buttons, so one held through the end (or the press that
        // starts a rematch) isn't a new press later.
        f.prev_buttons = match_flow::remembered_buttons(&m, held, rules);
    }
    if !rematch {
        // Ledges, hits and grabs come after everyone has moved.
        ledge::catch(&mut fighters, &rules.characters, &rules.stage);
        combat::resolve(&mut fighters, &rules.characters, &rules.combat);
        grab::resolve(&mut fighters, &rules.characters, &rules.combat);
        match_flow::end_frame(&mut m, &mut fighters, rules);
    }
    m.frame += 1;

    for ((_, id), f) in order.iter().zip(fighters) {
        if let Some(slot) = world.get_mut::<Fighter>(*id) {
            *slot = f;
        }
    }
    if let Some(slot) = match_id.and_then(|id| world.get_mut::<MatchState>(id)) {
        *slot = m;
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
