use ecs_core::WorldSnapshot;
use ecs_core::world::World;

use crate::error::NetError;
use crate::input_buffer::{FrameInputs, InputBuffer};
use crate::peer::PeerId;
use crate::registry::RollbackRegistry;
use crate::schedule::{FrameMeta, RollbackSchedule};
use crate::state_history::StateHistory;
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

pub struct GameSession {
    config: SessionConfig,
    world: World,
    current_frame: u64,
    input_buffer: InputBuffer,
    state_history: StateHistory<WorldSnapshot>,
    rollback_count: u32,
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
        let window = config.rollback_window;
        Self {
            input_buffer: InputBuffer::new(window),
            state_history: StateHistory::new(window),
            config,
            world: World::new(),
            current_frame: 0,
            rollback_count: 0,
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

    pub fn rollback_count(&self) -> u32 {
        self.rollback_count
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

    /// Advance one frame by running the configured rollback schedule.
    pub fn advance_frame(&mut self, inputs: &FrameInputs) -> FrameResult {
        self.advance_frame_internal(inputs, false)
    }

    /// Advance one frame using a one-shot closure. This is kept for backward
    /// compatibility with existing examples and tests.
    pub fn advance_frame_with_closure<F>(&mut self, inputs: &FrameInputs, update: F) -> FrameResult
    where
        F: FnOnce(&mut World, &FrameInputs) -> u64,
    {
        let snapshot = self
            .world
            .save_snapshot_with_checksum(self.current_frame, &self.registry.world_checksum_fn());
        let pre_checksum = snapshot.checksum;

        self.state_history
            .push(self.current_frame, snapshot, pre_checksum);
        self.input_buffer.push(FrameInputs {
            frame: self.current_frame,
            local: inputs.local.clone(),
            remote: inputs.remote.clone(),
        });

        let checksum = update(&mut self.world, inputs);

        if let Some(entry) = self.state_history.latest_mut() {
            entry.checksum = checksum;
        }

        self.detect_desync(&mut Vec::new())
    }

    fn advance_frame_internal(&mut self, inputs: &FrameInputs, is_rollback: bool) -> FrameResult {
        let snapshot = self
            .world
            .save_snapshot_with_checksum(self.current_frame, &self.registry.world_checksum_fn());
        let pre_checksum = snapshot.checksum;

        self.state_history
            .push(self.current_frame, snapshot, pre_checksum);
        self.input_buffer.push(FrameInputs {
            frame: self.current_frame,
            local: inputs.local.clone(),
            remote: inputs.remote.clone(),
        });

        let meta = FrameMeta {
            frame: self.current_frame,
            is_rollback,
        };
        let checksum = self.schedule.run(&mut self.world, inputs, &meta);

        if let Some(entry) = self.state_history.latest_mut() {
            entry.checksum = checksum;
        }

        let mut events = Vec::new();
        self.detect_desync(&mut events)
    }

    fn detect_desync(&mut self, events: &mut Vec<GgrsEvent>) -> FrameResult {
        let mut desync_detected = false;

        if let DesyncDetection::On { interval } = &self.desync_detection {
            if self.current_frame > 0 && self.current_frame % *interval as u64 == 0 {
                let world_checksum = self
                    .world
                    .save_snapshot_with_checksum(
                        self.current_frame,
                        &self.registry.world_checksum_fn(),
                    )
                    .checksum;
                if let Some(entry) = self.state_history.latest() {
                    if entry.checksum != world_checksum {
                        desync_detected = true;
                        events.push(GgrsEvent::DesyncDetected {
                            frame: self.current_frame,
                            local_checksum: world_checksum,
                            remote_checksum: entry.checksum,
                        });
                    }
                }
            }
        }

        let result = FrameResult {
            frame: self.current_frame,
            rollback_count: self.rollback_count,
            desync_detected,
            confirmed_frame: self
                .current_frame
                .saturating_sub(self.config.rollback_window as u64),
            events: events.clone(),
        };

        self.current_frame += 1;
        result
    }

    pub fn save_state(&self) -> WorldSnapshot {
        self.world
            .save_snapshot_with_checksum(self.current_frame, &self.registry.world_checksum_fn())
    }

    pub fn restore_state(&mut self, frame: u64) -> bool {
        if let Some(entry) = self.state_history.get(frame) {
            self.world.restore_snapshot(&entry.state);
            true
        } else {
            false
        }
    }

    pub fn rollback_to(&mut self, target_frame: u64) {
        let Some(entry) = self.state_history.get(target_frame) else {
            return;
        };
        self.world.restore_snapshot(&entry.state);
        self.rollback_count += 1;
        // Re-simulate from the restored frame up to (but not including) the
        // current frame. Each step uses the inputs stored in the input buffer.
        for frame in target_frame..self.current_frame {
            if let Some(inputs) = self.input_buffer.get(frame) {
                let meta = FrameMeta {
                    frame,
                    is_rollback: true,
                };
                self.schedule.run(&mut self.world, inputs, &meta);
            }
        }
    }

    pub fn stats(&self) -> NetStats {
        NetStats {
            rtt_ms: 0.0,
            jitter_ms: 0.0,
            rollback_percentage: if self.current_frame > 0 {
                self.rollback_count as f64 / self.current_frame as f64 * 100.0
            } else {
                0.0
            },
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
        assert_eq!(snapshot.next_id, 1);
    }

    #[test]
    fn test_restore_state_from_earlier_frame() {
        let mut session = GameSession::new(SessionConfig::default());
        session.advance_frame_with_closure(&dummy_frame_inputs(0), |world, _: &FrameInputs| {
            world.spawn(());
            0
        });
        assert!(session.restore_state(0));
        assert_eq!(session.world().entity_metadata.len(), 0);
    }

    #[test]
    fn test_restore_state_nonexistent_frame() {
        let mut session = GameSession::new(SessionConfig::default());
        assert!(!session.restore_state(999));
    }

    #[test]
    fn test_advance_frame_stores_state_history() {
        let mut session = GameSession::new(SessionConfig::default());
        session.advance_frame_with_closure(&dummy_frame_inputs(0), noop_update);
        session.advance_frame_with_closure(&dummy_frame_inputs(1), noop_update);
        assert!(session.restore_state(0));
        assert!(session.restore_state(1));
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
    fn test_rollback_to_restores_and_re_simulates() {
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

        for _ in 0..5 {
            session.advance_frame(&dummy_frame_inputs(0));
        }
        assert_eq!(
            session.world().get::<TestPos>(id),
            Some(&TestPos { x: 5.0 })
        );

        session.rollback_to(2);
        assert_eq!(
            session.world().get::<TestPos>(id),
            Some(&TestPos { x: 5.0 }),
            "rollback_to should re-simulate to the current frame"
        );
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
            .with_rollback_window(4)
            .with_schedule(schedule)
            .start_synctest_session();

        for _ in 0..3 {
            session.advance_frame(&dummy_frame_inputs(0));
        }
        session.rollback_to(1);

        assert!(
            *saw_rollback.borrow(),
            "rollback re-simulation should set is_rollback"
        );
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct TestPos {
        x: f32,
    }
}
