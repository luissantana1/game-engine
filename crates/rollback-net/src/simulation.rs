use ecs_core::WorldSnapshot;
use ecs_core::world::World;

use crate::error::NetError;
use crate::input_buffer::FrameInputs;
use crate::peer::PeerId;
use crate::registry::RollbackRegistry;
use crate::schedule::{FrameMeta, RollbackSchedule};
use crate::{NetStats, SessionConfig};

pub const FIXED_DT: f32 = 1.0 / 60.0;

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerType {
    Local,
    Remote(PeerId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum DesyncDetection {
    Off,
    On { interval: u32 },
}

impl Default for DesyncDetection {
    fn default() -> Self {
        Self::On { interval: 60 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GgrsEvent {
    Disconnected {
        player: usize,
    },
    NetworkInterrupted {
        player: usize,
    },
    NetworkResumed {
        player: usize,
    },
    DesyncDetected {
        frame: u64,
        local_checksum: u64,
        remote_checksum: u64,
    },
}

pub struct FrameResult {
    pub frame: u64,
    pub rollback_count: u32,
    pub desync_detected: bool,
    pub confirmed_frame: u64,
    pub events: Vec<GgrsEvent>,
}

/// Builder for creating game sessions.
pub struct SessionBuilder {
    num_players: u8,
    input_delay: u32,
    rollback_window: u32,
    desync_detection: DesyncDetection,
    schedule: RollbackSchedule,
    registry: RollbackRegistry,
}

impl SessionBuilder {
    pub fn new() -> Self {
        Self {
            num_players: 2,
            input_delay: 2,
            rollback_window: 64,
            desync_detection: DesyncDetection::default(),
            schedule: RollbackSchedule::new(),
            registry: RollbackRegistry::new(),
        }
    }

    pub fn with_num_players(mut self, n: u8) -> Self {
        self.num_players = n;
        self
    }

    pub fn with_input_delay(mut self, delay: u32) -> Self {
        self.input_delay = delay;
        self
    }

    /// Stored in the session config. `GameSession` itself never rolls back,
    /// so this has no effect on it.
    pub fn with_rollback_window(mut self, window: u32) -> Self {
        self.rollback_window = window;
        self
    }

    pub fn with_desync_detection(mut self, detection: DesyncDetection) -> Self {
        self.desync_detection = detection;
        self
    }

    pub fn with_schedule(mut self, schedule: RollbackSchedule) -> Self {
        self.schedule = schedule;
        self
    }

    pub fn with_registry(mut self, registry: RollbackRegistry) -> Self {
        self.registry = registry;
        self
    }

    /// Create a GameSession with all players set to Local (synctest mode).
    pub fn start_synctest_session(self) -> GameSession {
        let config = SessionConfig {
            max_peers: self.num_players,
            input_delay: self.input_delay,
            rollback_window: self.rollback_window,
            sync_test_interval: match &self.desync_detection {
                DesyncDetection::On { interval } => *interval,
                DesyncDetection::Off => 0,
            },
        };
        let mut session = GameSession::new_with_desync(
            config,
            self.desync_detection,
            self.schedule,
            self.registry,
        );
        for _ in 0..self.num_players {
            session.add_local_player();
        }
        session
    }
}

impl Default for SessionBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// A local, non-networked session: single-player and sync-test runs.
///
/// `GameSession` does not do rollback. Every input it receives is treated as
/// final, so there is never anything to roll back. Online play with input
/// prediction and rollback goes through
/// [`GgrsGameSession`](crate::ggrs_session::GgrsGameSession), which wraps GGRS.
///
/// With [`DesyncDetection::On`] it runs a sync test every `interval` frames:
/// the frame is re-simulated from a snapshot and the two results are compared,
/// which catches non-deterministic systems before they cause desyncs online.
pub struct GameSession {
    config: SessionConfig,
    world: World,
    current_frame: u64,
    players: Vec<PlayerType>,
    desync_detection: DesyncDetection,
    schedule: RollbackSchedule,
    registry: RollbackRegistry,
}

impl GameSession {
    pub fn new(config: SessionConfig) -> Self {
        Self::new_with_desync(
            config,
            DesyncDetection::Off,
            RollbackSchedule::new(),
            RollbackRegistry::new(),
        )
    }

    pub fn new_with_desync(
        config: SessionConfig,
        desync_detection: DesyncDetection,
        schedule: RollbackSchedule,
        registry: RollbackRegistry,
    ) -> Self {
        Self {
            config,
            world: World::new(),
            current_frame: 0,
            players: Vec::new(),
            desync_detection,
            schedule,
            registry,
        }
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn registry(&self) -> &RollbackRegistry {
        &self.registry
    }

    pub fn registry_mut(&mut self) -> &mut RollbackRegistry {
        &mut self.registry
    }

    pub fn current_frame(&self) -> u64 {
        self.current_frame
    }

    pub fn players(&self) -> &[PlayerType] {
        &self.players
    }

    pub fn add_local_player(&mut self) -> usize {
        let handle = self.players.len();
        self.players.push(PlayerType::Local);
        handle
    }

    pub fn add_remote_player(&mut self, peer_id: PeerId) -> Result<usize, NetError> {
        if self.players.len() >= self.config.max_peers as usize {
            return Err(NetError::SessionFull(self.config.max_peers));
        }
        let handle = self.players.len();
        self.players.push(PlayerType::Remote(peer_id));
        Ok(handle)
    }

    /// Advance one frame by running the configured schedule.
    pub fn advance_frame(&mut self, inputs: &FrameInputs) -> FrameResult {
        // Only sync-test frames need a pre-frame snapshot.
        let pre_frame = self
            .is_sync_test_frame()
            .then(|| self.world.save_snapshot());

        let meta = FrameMeta {
            frame: self.current_frame,
            is_rollback: false,
        };
        self.schedule.run(&mut self.world, inputs, &meta);

        let mut events = Vec::new();
        let desync_detected = match pre_frame {
            Some(snapshot) => self.sync_test(snapshot, inputs, &mut events),
            None => false,
        };
        self.finish_frame(desync_detected, events)
    }

    /// Advance one frame using a one-shot closure. This is kept for backward
    /// compatibility with existing examples and tests.
    ///
    /// Because the closure can only run once, frames advanced this way are
    /// never re-simulated, so desync detection is skipped for them.
    pub fn advance_frame_with_closure<F>(&mut self, inputs: &FrameInputs, update: F) -> FrameResult
    where
        F: FnOnce(&mut World, &FrameInputs) -> u64,
    {
        update(&mut self.world, inputs);
        self.finish_frame(false, Vec::new())
    }

    fn world_checksum(&self) -> u64 {
        self.world.checksum(&self.registry.world_checksum_fn())
    }

    fn is_sync_test_frame(&self) -> bool {
        match self.desync_detection {
            DesyncDetection::On { interval } => {
                interval > 0
                    && self.current_frame > 0
                    && self.current_frame.is_multiple_of(interval as u64)
            }
            DesyncDetection::Off => false,
        }
    }

    /// Verify the schedule is deterministic: record the post-frame checksum,
    /// restore the pre-frame snapshot, re-run the schedule with the same
    /// inputs (with `is_rollback = true`) and compare. This mirrors GGRS's
    /// `SyncTestSession` with a check distance of 1.
    ///
    /// In the emitted event, `local_checksum` is the first simulation and
    /// `remote_checksum` is the re-simulation.
    fn sync_test(
        &mut self,
        pre_frame: WorldSnapshot,
        inputs: &FrameInputs,
        events: &mut Vec<GgrsEvent>,
    ) -> bool {
        let first_pass = self.world_checksum();

        self.world.restore_snapshot_owned(pre_frame);
        let meta = FrameMeta {
            frame: self.current_frame,
            is_rollback: true,
        };
        self.schedule.run(&mut self.world, inputs, &meta);
        let second_pass = self.world_checksum();

        if first_pass == second_pass {
            return false;
        }
        events.push(GgrsEvent::DesyncDetected {
            frame: self.current_frame,
            local_checksum: first_pass,
            remote_checksum: second_pass,
        });
        true
    }

    fn finish_frame(&mut self, desync_detected: bool, events: Vec<GgrsEvent>) -> FrameResult {
        let result = FrameResult {
            frame: self.current_frame,
            // A local session never rolls back, and every input is final as
            // soon as it is given, so each frame is confirmed immediately.
            rollback_count: 0,
            desync_detected,
            confirmed_frame: self.current_frame,
            events,
        };
        self.current_frame += 1;
        result
    }

    pub fn save_state(&self) -> WorldSnapshot {
        self.world
            .save_snapshot_with_checksum(self.current_frame, &self.registry.world_checksum_fn())
    }

    pub fn stats(&self) -> NetStats {
        NetStats {
            rtt_ms: 0.0,
            jitter_ms: 0.0,
            rollback_percentage: 0.0,
            packets_lost: 0,
        }
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peer::PlayerInput;

    fn dummy_player_input() -> PlayerInput {
        PlayerInput {
            buttons: 0,
            analog_x: 0.0,
            analog_y: 0.0,
        }
    }

    fn dummy_frame_inputs(frame: u64) -> FrameInputs {
        FrameInputs {
            frame,
            local: dummy_player_input(),
            remote: vec![],
        }
    }

    fn noop_update(_world: &mut World, _inputs: &FrameInputs) -> u64 {
        0
    }

    #[test]
    fn test_session_creation() {
        let config = SessionConfig::default();
        let session = GameSession::new(config);
        let stats = session.stats();
        assert_eq!(stats.rollback_percentage, 0.0);
        assert_eq!(session.current_frame(), 0);
    }

    #[test]
    fn test_advance_frame_increases_frame_count() {
        let mut session = GameSession::new(SessionConfig::default());
        let inputs = dummy_frame_inputs(0);
        let result = session.advance_frame_with_closure(&inputs, noop_update);
        assert_eq!(result.frame, 0);
        assert_eq!(session.current_frame(), 1);
    }

    #[test]
    fn test_advance_frame_returns_incrementing_frames() {
        let mut session = GameSession::new(SessionConfig::default());
        for i in 0..5 {
            let r = session.advance_frame_with_closure(&dummy_frame_inputs(i as u64), noop_update);
            assert_eq!(r.frame, i as u64);
        }
        assert_eq!(session.current_frame(), 5);
    }

    #[test]
    fn test_add_local_player() {
        let mut session = GameSession::new(SessionConfig::default());
        let h1 = session.add_local_player();
        assert_eq!(h1, 0);
        let h2 = session.add_local_player();
        assert_eq!(h2, 1);
        assert_eq!(session.player_count(), 2);
    }

    #[test]
    fn test_add_remote_player() {
        let mut session = GameSession::new(SessionConfig::default());
        let result = session.add_remote_player(42);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), 0);
        assert_eq!(session.player_count(), 1);
    }

    #[test]
    fn test_session_rejects_too_many_players() {
        let config = SessionConfig {
            max_peers: 1,
            ..SessionConfig::default()
        };
        let mut session = GameSession::new(config);
        assert!(session.add_remote_player(1).is_ok());
        let result = session.add_remote_player(2);
        assert!(result.is_err());
        match result.unwrap_err() {
            NetError::SessionFull(max) => assert_eq!(max, 1),
            _ => panic!("expected SessionFull"),
        }
    }

    #[test]
    fn test_save_state_returns_world_snapshot() {
        let session = GameSession::new(SessionConfig::default());
        let snapshot = session.save_state();
        assert!(snapshot.entity_metadata().is_empty());
        assert_eq!(snapshot.frame, session.current_frame());
    }

    #[test]
    fn test_player_type_identities() {
        assert_eq!(PlayerType::Local, PlayerType::Local);
        assert_eq!(PlayerType::Remote(1), PlayerType::Remote(1));
        assert_ne!(PlayerType::Remote(1), PlayerType::Remote(2));
    }

    #[test]
    fn test_players_list() {
        let mut session = GameSession::new(SessionConfig::default());
        session.add_local_player();
        session.add_remote_player(5).unwrap();
        let players = session.players();
        assert_eq!(players.len(), 2);
        assert_eq!(players[0], PlayerType::Local);
        assert_eq!(players[1], PlayerType::Remote(5));
    }

    #[test]
    fn test_session_builder_default() {
        let builder = SessionBuilder::new();
        assert_eq!(builder.num_players, 2);
        assert_eq!(builder.input_delay, 2);
        assert_eq!(builder.rollback_window, 64);
    }

    #[test]
    fn test_session_builder_with_num_players() {
        let builder = SessionBuilder::new().with_num_players(4);
        assert_eq!(builder.num_players, 4);
    }

    #[test]
    fn test_session_builder_with_input_delay() {
        let builder = SessionBuilder::new().with_input_delay(5);
        assert_eq!(builder.input_delay, 5);
    }

    #[test]
    fn test_session_builder_with_rollback_window() {
        let builder = SessionBuilder::new().with_rollback_window(128);
        assert_eq!(builder.rollback_window, 128);
    }

    #[test]
    fn test_session_builder_with_desync_detection() {
        let builder =
            SessionBuilder::new().with_desync_detection(DesyncDetection::On { interval: 30 });
        assert_eq!(
            builder.desync_detection,
            DesyncDetection::On { interval: 30 }
        );
    }

    #[test]
    fn test_start_synctest_session() {
        let session = SessionBuilder::new()
            .with_num_players(2)
            .with_input_delay(3)
            .start_synctest_session();
        assert_eq!(session.player_count(), 2);
        for (i, p) in session.players().iter().enumerate() {
            assert_eq!(*p, PlayerType::Local, "player {i} should be Local");
        }
    }

    #[test]
    fn test_synctest_session_advances_frames() {
        let mut session = SessionBuilder::new()
            .with_num_players(2)
            .start_synctest_session();
        for i in 0..10 {
            let r = session.advance_frame_with_closure(&dummy_frame_inputs(i), noop_update);
            assert_eq!(r.frame, i);
            assert!(!r.desync_detected);
        }
        assert_eq!(session.current_frame(), 10);
    }

    #[test]
    fn test_frame_result_events_field() {
        let mut session = GameSession::new(SessionConfig::default());
        let r = session.advance_frame_with_closure(&dummy_frame_inputs(0), noop_update);
        assert!(r.events.is_empty());
    }

    #[test]
    fn test_desync_detection_off_by_default() {
        let session = GameSession::new(SessionConfig::default());
        assert_eq!(session.desync_detection, DesyncDetection::Off);
    }

    #[test]
    fn test_ggrs_event_desync_detected() {
        let event = GgrsEvent::DesyncDetected {
            frame: 42,
            local_checksum: 100,
            remote_checksum: 200,
        };
        match event {
            GgrsEvent::DesyncDetected { frame, .. } => assert_eq!(frame, 42),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_desync_detection_default_on() {
        let d = DesyncDetection::default();
        assert_eq!(d, DesyncDetection::On { interval: 60 });
    }

    #[test]
    fn test_session_builder_chaining() {
        let session = SessionBuilder::new()
            .with_num_players(4)
            .with_input_delay(1)
            .with_rollback_window(32)
            .with_desync_detection(DesyncDetection::On { interval: 120 })
            .start_synctest_session();
        assert_eq!(session.player_count(), 4);
        assert_eq!(session.config.input_delay, 1);
        assert_eq!(session.config.rollback_window, 32);
    }

    #[test]
    fn test_schedule_advances_through_rollback_window() {
        use crate::schedule::{FrameMeta, RollbackSchedule, SystemLabel};

        let mut schedule = RollbackSchedule::new();
        schedule.add_system(
            SystemLabel::new("move"),
            Box::new(
                |world: &mut World, _inputs: &FrameInputs, _meta: &FrameMeta| {
                    let ids: Vec<_> = world.query::<TestPos>().map(|(id, _)| id).collect();
                    for id in ids {
                        if let Some(pos) = world.get_mut::<TestPos>(id) {
                            pos.x += 1.0;
                        }
                    }
                    0
                },
            ),
        );

        let mut session = SessionBuilder::new()
            .with_rollback_window(8)
            .with_schedule(schedule)
            .start_synctest_session();

        let id = session.world_mut().spawn(());
        session.world_mut().add_component(id, TestPos { x: 0.0 });

        for _ in 0..10 {
            session.advance_frame(&dummy_frame_inputs(0));
        }

        assert_eq!(
            session.world().get::<TestPos>(id),
            Some(&TestPos { x: 10.0 })
        );
    }

    #[test]
    fn test_local_session_confirms_every_frame() {
        let mut session = GameSession::new(SessionConfig::default());
        for i in 0..5 {
            let r = session.advance_frame(&dummy_frame_inputs(i));
            assert_eq!(r.confirmed_frame, i);
            assert_eq!(r.rollback_count, 0);
        }
    }

    #[test]
    fn test_schedule_sees_rollback_flag() {
        use crate::schedule::{FrameMeta, RollbackSchedule, SystemLabel};
        use std::cell::RefCell;
        use std::rc::Rc;

        let saw_rollback = Rc::new(RefCell::new(false));
        let saw_clone = saw_rollback.clone();

        let mut schedule = RollbackSchedule::new();
        schedule.add_system(
            SystemLabel::new("flag-reader"),
            Box::new(
                move |_world: &mut World, _inputs: &FrameInputs, meta: &FrameMeta| {
                    if meta.is_rollback {
                        *saw_clone.borrow_mut() = true;
                    }
                    0
                },
            ),
        );

        let mut session = SessionBuilder::new()
            .with_schedule(schedule)
            .with_desync_detection(DesyncDetection::On { interval: 2 })
            .start_synctest_session();

        session.advance_frame(&dummy_frame_inputs(0));
        session.advance_frame(&dummy_frame_inputs(1));
        assert!(
            !*saw_rollback.borrow(),
            "normal frames must not set is_rollback"
        );
        session.advance_frame(&dummy_frame_inputs(2)); // sync-test frame

        assert!(
            *saw_rollback.borrow(),
            "sync-test re-simulation should set is_rollback"
        );
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct TestPos {
        x: f32,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Counter(u64);
    impl ecs_core::StableHash for Counter {
        fn stable_hash(&self, h: &mut ecs_core::StableHasher) {
            h.write_u64(self.0);
        }
    }

    fn counter_session(system: crate::schedule::SystemFn) -> (GameSession, ecs_core::EntityId) {
        let mut schedule = RollbackSchedule::new();
        schedule.add_system(crate::schedule::SystemLabel::new("counter"), system);
        let mut registry = RollbackRegistry::new();
        registry.register_with_copy::<Counter>();
        registry.register_default_checksum::<Counter>();
        let mut session = SessionBuilder::new()
            .with_schedule(schedule)
            .with_registry(registry)
            .with_desync_detection(DesyncDetection::On { interval: 60 })
            .start_synctest_session();
        let e = session.world_mut().spawn(());
        // The test systems address the counter entity by this id.
        assert_eq!(e, 1);
        session.world_mut().add_component(e, Counter(0));
        (session, e)
    }

    #[test]
    fn test_deterministic_schedule_never_reports_desync() {
        // Regression: desync detection used to compare the schedule's
        // returned value against the world checksum, which fired on every
        // check frame even for an empty, no-op simulation.
        let (mut session, e) = counter_session(Box::new(|world, _inputs, _meta| {
            if let Some(c) = world.get_mut::<Counter>(1) {
                c.0 += 1;
            }
            12345 // arbitrary return value must not affect detection
        }));
        for i in 0..181 {
            let r = session.advance_frame(&dummy_frame_inputs(i));
            assert!(!r.desync_detected, "false desync at frame {i}");
            assert!(r.events.is_empty());
        }
        // Re-simulation must not double-apply the frame.
        assert_eq!(session.world().get::<Counter>(e).unwrap().0, 181);
    }

    #[test]
    fn test_empty_session_never_reports_desync() {
        let mut session = SessionBuilder::new().start_synctest_session();
        for i in 0..181 {
            assert!(
                !session
                    .advance_frame(&dummy_frame_inputs(i))
                    .desync_detected
            );
        }
    }

    #[test]
    fn test_non_deterministic_schedule_reports_desync() {
        // The system keeps hidden state outside the world, so the
        // re-simulation produces a different result.
        let mut hidden = 0u64;
        let (mut session, _) = counter_session(Box::new(move |world, _inputs, _meta| {
            hidden += 1;
            if let Some(c) = world.get_mut::<Counter>(1) {
                c.0 = hidden;
            }
            0
        }));
        let mut desync_frames = Vec::new();
        for i in 0..121 {
            let r = session.advance_frame(&dummy_frame_inputs(i));
            if r.desync_detected {
                assert!(matches!(
                    r.events.as_slice(),
                    [GgrsEvent::DesyncDetected { frame, .. }] if *frame == i
                ));
                desync_frames.push(i);
            }
        }
        assert_eq!(desync_frames, vec![60, 120]);
    }
}
