//! Two players connected through a simulated network (T-654, T-673; spec
//! 001 T020), each running the engine's own session: they play the same
//! match however late or lost the messages are, and notice when their
//! character files differ.

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Random, rules, state};
use ecs_core::world::World;
use fighter_sim::{Fx, Rules, add_systems, register, spawn_match, step};
use ggrs::{DesyncDetection, Message, NonBlockingSocket, PlayerType, SessionState};
use matchbox_socket::PeerId;
use rollback_net::ggrs_session::{GgrsConfig, GgrsGameSession};
use rollback_net::registry::RollbackRegistry;
use rollback_net::schedule::RollbackSchedule;
use rollback_net::{GgrsEvent, PlayerInput};

/// How bad the connection is. Times are in turns: both players try to
/// play one frame per turn.
#[derive(Clone, Copy)]
struct Quality {
    delay: u64,
    /// Up to this much later, at random, so messages also overtake each
    /// other.
    jitter: u64,
    /// Percent of messages that never arrive.
    lost: u64,
}

struct Network {
    turn: u64,
    quality: Quality,
    random: Random,
    /// For each player: when a message arrives, and the message.
    mail: [VecDeque<(u64, Message)>; 2],
}

/// One end of the wire.
struct Wire {
    me: usize,
    network: Arc<Mutex<Network>>,
}

impl NonBlockingSocket<PeerId> for Wire {
    fn send_to(&mut self, msg: &Message, _: &PeerId) {
        let mut n = self.network.lock().unwrap();
        let q = n.quality;
        if n.random.below(100) < q.lost {
            return;
        }
        let at = n.turn + q.delay + n.random.below(q.jitter + 1);
        n.mail[1 - self.me].push_back((at, msg.clone()));
    }

    fn receive_all_messages(&mut self) -> Vec<(PeerId, Message)> {
        let mut n = self.network.lock().unwrap();
        let turn = n.turn;
        let (due, later) = n.mail[self.me].drain(..).partition(|(at, _)| *at <= turn);
        n.mail[self.me] = later;
        let due: VecDeque<_> = due;
        due.into_iter().map(|(_, m)| (id(1 - self.me), m)).collect()
    }
}

fn id(player: usize) -> PeerId {
    let id = format!("\"00000000-0000-0000-0000-00000000000{player}\"");
    serde_json::from_str(&id).unwrap()
}

struct Peer {
    me: usize,
    session: GgrsGameSession,
    desyncs: usize,
    rollbacks: u32,
}

impl Peer {
    fn new(me: usize, network: &Arc<Mutex<Network>>, rules: &Rules) -> Peer {
        let mut builder = ggrs::SessionBuilder::<GgrsConfig>::new()
            .with_num_players(2)
            .with_max_prediction_window(8)
            // A busy computer must not look like a lost connection.
            .with_disconnect_timeout(Duration::from_secs(60))
            .with_desync_detection_mode(DesyncDetection::On { interval: 10 });
        for p in 0..2 {
            let kind = if p == me {
                PlayerType::Local
            } else {
                PlayerType::Remote(id(p))
            };
            builder = builder.add_player(kind, p).unwrap();
        }
        let network = network.clone();
        let session = builder.start_p2p_session(Wire { me, network }).unwrap();
        let mut registry = RollbackRegistry::new();
        register(&mut registry);
        let mut schedule = RollbackSchedule::new();
        add_systems(&mut schedule, rules.clone());
        let mut session = GgrsGameSession::from_p2p(session, schedule, registry);
        spawn_match(session.world_mut(), 2, rules);
        Peer {
            me,
            session,
            desyncs: 0,
            rollbacks: 0,
        }
    }

    /// Play a frame, unless this player has to wait for the other or has
    /// played all of `buttons`. Returns whether it did.
    fn turn(&mut self, buttons: &[Vec<u32>]) -> bool {
        self.session.poll_remote_clients();
        let frame = self.session.current_frame() as usize;
        if self.session.state() != Some(SessionState::Running) || frame >= buttons.len() {
            return false;
        }
        let input = PlayerInput {
            buttons: buttons[frame][self.me],
            ..Default::default()
        };
        self.session.add_local_input(self.me, input);
        let result = self.session.advance_frame();
        self.rollbacks = result.rollback_count;
        self.desyncs += result.desync_detected as usize;
        let lost = |e: &GgrsEvent| matches!(e, GgrsEvent::Disconnected { .. });
        assert!(!result.events.iter().any(lost), "disconnected");
        self.session.current_frame() as usize > frame
    }
}

/// Both players play `buttons` to the end.
fn play(rules: [&Rules; 2], quality: Quality, buttons: &[Vec<u32>]) -> [Peer; 2] {
    let network = Arc::new(Mutex::new(Network {
        turn: 0,
        quality,
        random: Random(7),
        mail: Default::default(),
    }));
    let mut peers = [0, 1].map(|p| Peer::new(p, &network, rules[p]));
    let start = Instant::now();
    let end = buttons.len() as u64;
    while peers.iter().any(|p| p.session.current_frame() < end) {
        let played = peers.each_mut().map(|p| p.turn(buttons));
        network.lock().unwrap().turn += 1;
        if played == [false, false] {
            // Lost messages are sent again after some real time.
            std::thread::sleep(Duration::from_millis(1));
        }
        let at = peers.each_ref().map(|p| p.session.current_frame());
        assert!(start.elapsed() < Duration::from_secs(60), "stuck at {at:?}");
    }
    peers
}

/// Random buttons for both, frame by frame. At the end nobody presses
/// anything, so the last guesses about the other player are right.
fn random_buttons(seed: u64) -> Vec<Vec<u32>> {
    let mut random = Random(seed);
    let (a, b) = (random.buttons(900), random.buttons(900));
    let mut out: Vec<Vec<u32>> = a.iter().zip(b).map(|(a, b)| vec![*a, b]).collect();
    out.extend(vec![vec![0, 0]; 60]);
    out
}

fn both_play_the_same_match(quality: Quality) {
    let rules = rules();
    for seed in 0..4 {
        let buttons = random_buttons(seed);
        let peers = play([&rules, &rules], quality, &buttons);
        // What it should be: the match played without a network.
        let mut plain = World::new();
        spawn_match(&mut plain, 2, &rules);
        for held in &buttons {
            step(&mut plain, held, &rules);
        }
        for p in &peers {
            assert_eq!(state(p.session.world()), state(&plain), "seed {seed}");
            assert_eq!(p.desyncs, 0, "seed {seed}");
            assert!(p.rollbacks > 0, "nothing was ever guessed wrong");
        }
    }
}

#[test]
fn a_short_delay_changes_nothing() {
    both_play_the_same_match(Quality {
        delay: 2,
        jitter: 0,
        lost: 0,
    });
}

#[test]
fn a_bad_connection_changes_nothing() {
    both_play_the_same_match(Quality {
        delay: 4,
        jitter: 5,
        lost: 15,
    });
}

#[test]
fn different_files_are_noticed_even_if_nothing_else_differs() {
    let quality = Quality {
        delay: 2,
        jitter: 0,
        lost: 0,
    };
    // A throw nobody does: nobody presses anything.
    let mut other = rules();
    other.characters[0].grab.up.damage += Fx::from_raw(1);
    let peers = play([&rules(), &other], quality, &vec![vec![0, 0]; 120]);
    assert!(peers.iter().all(|p| p.desyncs > 0));
}
