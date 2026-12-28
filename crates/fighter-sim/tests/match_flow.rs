//! Stocks, the end of a match and rematches (spec 007, T-642).

use ecs_core::world::World;
use fighter_sim::{
    Action, Facing, Fighter, Fx, MatchPhase, MatchState, Rules, Vec2Fx, spawn_match, step,
};
use rollback_net::input::{INPUT_ATTACK, INPUT_JUMP, INPUT_RIGHT};

const ATTACK: u32 = INPUT_ATTACK as u32;
const JUMP: u32 = INPUT_JUMP as u32;
const RIGHT: u32 = INPUT_RIGHT as u32;

struct Match {
    world: World,
    ids: Vec<u64>,
    rules: Rules,
}

impl Match {
    /// Already past the countdown.
    fn new(players: u8) -> Match {
        let mut rules = Rules::default();
        rules.flow.countdown_frames = 0;
        Match::with(players, rules)
    }

    fn with(players: u8, rules: Rules) -> Match {
        let mut world = World::new();
        let ids = spawn_match(&mut world, players, &rules);
        Match { world, ids, rules }
    }

    fn f(&self, p: usize) -> Fighter {
        *self.world.get::<Fighter>(self.ids[p]).unwrap()
    }

    fn state(&self) -> MatchState {
        *self.world.query::<MatchState>().next().unwrap().1
    }

    fn step(&mut self, buttons: &[u32]) {
        step(&mut self.world, buttons, &self.rules);
    }

    /// Put these players outside the arena, and step once.
    fn knock_out(&mut self, players: &[usize]) {
        for &p in players {
            let f = self.world.get_mut::<Fighter>(self.ids[p]).unwrap();
            f.position = Vec2Fx::new(Fx::from_int(100), Fx::ZERO);
            f.grounded = false;
            f.damage = Fx::from_int(80);
        }
        self.step(&[]);
    }

    fn finish(&mut self) {
        for _ in 0..self.rules.flow.stocks {
            self.knock_out(&[1]);
        }
        assert_eq!(self.state().phase, MatchPhase::Finished { winner: Some(0) });
    }

    fn wait(&mut self, frames: u16, buttons: &[u32]) {
        for _ in 0..frames {
            self.step(buttons);
        }
    }
}

#[test]
fn a_knockout_costs_one_stock_and_brings_the_fighter_back() {
    let mut m = Match::new(2);
    assert_eq!((m.f(0).stocks, m.f(1).stocks), (3, 3));
    m.knock_out(&[1]);
    let f = m.f(1);
    assert_eq!((f.stocks, f.damage), (2, Fx::ZERO));
    assert_eq!(f.position, m.rules.stage.spawns[1]);
    assert_eq!(f.invulnerable, m.rules.combat.respawn_invulnerable_frames);
    assert_eq!(m.f(0).stocks, 3);
    assert_eq!(m.state().phase, MatchPhase::Playing);
    m.wait(200, &[]);
    assert_eq!(m.f(1).stocks, 2, "charged once");
}

#[test]
fn the_last_fighter_standing_wins() {
    let mut m = Match::new(2);
    m.finish();
    assert_eq!((m.f(1).stocks, m.f(1).action), (0, Action::Defeated));
    assert_eq!(m.f(0).stocks, 3);
}

#[test]
fn with_three_players_the_match_goes_on_until_one_is_left() {
    let mut m = Match::new(3);
    for _ in 0..3 {
        m.knock_out(&[0]);
    }
    assert_eq!(m.f(0).action, Action::Defeated);
    assert_eq!(m.state().phase, MatchPhase::Playing);
    m.wait(30, &[ATTACK, 0, 0]);
    assert_eq!(m.f(0).action, Action::Defeated, "out is out");
    for _ in 0..3 {
        m.knock_out(&[2]);
    }
    assert_eq!(m.state().phase, MatchPhase::Finished { winner: Some(1) });
}

#[test]
fn going_out_together_on_the_last_stock_is_a_draw() {
    let mut m = Match::new(2);
    for _ in 0..3 {
        m.knock_out(&[0, 1]);
    }
    assert_eq!(m.state().phase, MatchPhase::Finished { winner: None });
}

#[test]
fn a_defeated_fighter_cannot_be_hit() {
    let mut m = Match::new(3);
    for _ in 0..3 {
        m.knock_out(&[1]);
    }
    let at = m.f(1).position;
    let a = m.world.get_mut::<Fighter>(m.ids[0]).unwrap();
    a.position = at - Vec2Fx::new(Fx::from_ratio(3, 10), Fx::ZERO);
    a.facing = Facing::Right;
    m.wait(10, &[ATTACK]);
    assert!(matches!(m.f(0).action, Action::Attack { .. }), "swinging");
    assert_eq!((m.f(0).hit_mask, m.f(1).damage), (0, Fx::ZERO));
    assert_eq!(m.f(1).action, Action::Defeated);
}

#[test]
fn nobody_moves_after_the_end_and_the_winner_keeps_their_stocks() {
    let mut m = Match::new(2);
    m.finish();
    let x = m.f(0).position.x;
    m.wait(30, &[RIGHT]);
    assert_eq!(m.f(0).position.x, x);
    m.knock_out(&[0]);
    assert_eq!(m.f(0).stocks, 3);
    assert_eq!(m.state().phase, MatchPhase::Finished { winner: Some(0) });
}

#[test]
fn a_press_starts_a_rematch_after_the_pause() {
    for player in 0..2 {
        let press = |b: u32| if player == 0 { [b, 0] } else { [0, b] };
        let mut m = Match::new(2);
        m.finish();
        let delay = m.rules.flow.rematch_delay_frames;
        // Too early, and then held: neither counts.
        m.wait(delay + 30, &press(ATTACK));
        assert_ne!(m.state().phase, MatchPhase::Playing);
        m.step(&[]);
        m.step(&press(JUMP));
        assert_eq!(m.state().phase, MatchPhase::Playing);
        for p in 0..2 {
            assert_eq!(m.f(p).stocks, 3);
            assert_eq!(m.f(p).position, m.rules.stage.spawns[p]);
        }
        m.step(&press(JUMP));
        assert_eq!(m.f(player).action, Action::Idle, "the press is used up");
        m.finish();
    }
}

#[test]
fn alone_stocks_are_not_counted() {
    let mut m = Match::new(1);
    for _ in 0..5 {
        m.knock_out(&[0]);
    }
    assert_eq!(m.f(0).stocks, 3);
    assert_eq!(m.state().phase, MatchPhase::Playing);
}

#[test]
fn nobody_moves_during_the_countdown() {
    let mut m = Match::with(2, Rules::default());
    let countdown = m.rules.flow.countdown_frames;
    let start = [m.f(0).position, m.f(1).position];
    for n in 0..countdown {
        assert_eq!(m.state().phase, MatchPhase::Countdown, "frame {n}");
        // Mashing everything.
        let b = if n % 2 == 0 { RIGHT | ATTACK } else { JUMP };
        m.step(&[b, b]);
        assert_eq!([m.f(0).position, m.f(1).position], start);
        assert_eq!(m.f(0).action, Action::Idle);
    }
    assert_eq!(m.state().phase, MatchPhase::Playing);
}

#[test]
fn a_direction_held_at_go_dashes_but_a_held_attack_does_nothing() {
    let mut m = Match::with(2, Rules::default());
    m.wait(m.rules.flow.countdown_frames, &[RIGHT, ATTACK]);
    m.step(&[RIGHT, ATTACK]);
    assert_eq!(m.f(0).action, Action::Dash);
    assert_eq!(m.f(1).action, Action::Idle);
}

#[test]
fn a_rematch_counts_down_again() {
    let mut m = Match::with(2, Rules::default());
    m.wait(m.rules.flow.countdown_frames, &[]);
    m.finish();
    m.wait(m.rules.flow.rematch_delay_frames, &[]);
    m.step(&[ATTACK]);
    assert_eq!(m.state().phase, MatchPhase::Countdown);
    m.wait(m.rules.flow.countdown_frames, &[]);
    assert_eq!(m.state().phase, MatchPhase::Playing);
}

#[test]
fn practice_starts_at_once() {
    let m = Match::with(1, Rules::default());
    assert_eq!(m.state().phase, MatchPhase::Playing);
}
