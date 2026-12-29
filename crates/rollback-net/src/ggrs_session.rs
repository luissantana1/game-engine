use ecs_core::WorldSnapshot;
use ecs_core::world::World;
use ggrs::{Config, GgrsError, GgrsRequest, PlayerHandle, SessionBuilder, SessionState};
use matchbox_socket::PeerId;
use serde::{Deserialize, Serialize};

use crate::error::NetError;
use crate::input::direction;
use crate::input_buffer::FrameInputs;
use crate::peer::PlayerInput;
use crate::registry::RollbackRegistry;
use crate::schedule::{FrameMeta, RollbackSchedule};
use crate::simulation::{FrameResult, GgrsEvent};

/// Packed input representation sent over the network by ggrs.
#[derive(Copy, Clone, PartialEq, Default, Serialize, Deserialize)]
#[repr(C)]
pub struct GgrsInput {
    pub buttons: u32,
    /// Quantized analog X, scaled by 1000.
    pub analog_x: i16,
    /// Quantized analog Y, scaled by 1000.
    pub analog_y: i16,
    pub _pad: u16,
}

impl From<PlayerInput> for GgrsInput {
    fn from(input: PlayerInput) -> Self {
        Self {
            buttons: input.buttons,
            analog_x: (input.analog_x.clamp(-32.0, 32.0) * 1000.0) as i16,
            analog_y: (input.analog_y.clamp(-32.0, 32.0) * 1000.0) as i16,
            _pad: 0,
        }
    }
}

impl From<GgrsInput> for PlayerInput {
    fn from(input: GgrsInput) -> Self {
        Self {
            buttons: input.buttons,
            analog_x: input.analog_x as f32 / 1000.0,
            analog_y: input.analog_y as f32 / 1000.0,
        }
    }
}

impl GgrsInput {
    /// Convert digital buttons into a normalized `(x, z)` direction.
    pub fn direction(&self) -> [f32; 2] {
        let (dx, dy) = direction(self.buttons as u16);
        [dx, dy]
    }
}

/// ggrs configuration for the engine: packed inputs, `WorldSnapshot` state,
/// matchbox `PeerId` addresses.
pub struct GgrsConfig;

impl Config for GgrsConfig {
    type Input = GgrsInput;
    type State = WorldSnapshot;
    type Address = PeerId;
}

/// Wraps either a ggrs synctest or a ggrs P2P session and drives the rollback
/// schedule against the ECS world.
pub enum GgrsSessionVariant {
    SyncTest(Box<ggrs::SyncTestSession<GgrsConfig>>),
    P2P(Box<ggrs::P2PSession<GgrsConfig>>),
}

/// Game session backed by ggrs (synctest or P2P).
pub struct GgrsGameSession {
    session: GgrsSessionVariant,
    world: World,
    schedule: RollbackSchedule,
    registry: RollbackRegistry,
    rollback_count: u32,
}

impl GgrsGameSession {
    /// Create a ggrs synctest session with the given number of local players.
    pub fn new_synctest(
        num_players: usize,
        input_delay: usize,
        check_distance: usize,
        schedule: RollbackSchedule,
        registry: RollbackRegistry,
    ) -> Result<Self, NetError> {
        let max_prediction = (check_distance + 1).max(2);
        let mut builder = SessionBuilder::<GgrsConfig>::new()
            .with_num_players(num_players)
            .with_input_delay(input_delay)
            .with_check_distance(check_distance)
            .with_max_prediction_window(max_prediction);

        if num_players > 0 {
            builder = builder.with_desync_detection_mode(ggrs::DesyncDetection::On {
                interval: check_distance.max(1) as u32,
            });
        }

        let session = builder.start_synctest_session().map_err(|e| {
            NetError::ConnectionFailed(format!("failed to start ggrs synctest session: {e}"))
        })?;

        Ok(Self {
            session: GgrsSessionVariant::SyncTest(Box::new(session)),
            world: World::new(),
            schedule,
            registry,
            rollback_count: 0,
        })
    }

    /// Create a ggrs P2P session over the provided matchbox channel.
    pub fn new_p2p<S>(
        socket: S,
        num_players: usize,
        input_delay: usize,
        max_prediction: usize,
        schedule: RollbackSchedule,
        registry: RollbackRegistry,
    ) -> Result<Self, NetError>
    where
        S: ggrs::NonBlockingSocket<PeerId> + 'static,
    {
        let session = SessionBuilder::<GgrsConfig>::new()
            .with_num_players(num_players)
            .with_input_delay(input_delay)
            .with_max_prediction_window(max_prediction)
            .with_desync_detection_mode(ggrs::DesyncDetection::On { interval: 60 })
            .start_p2p_session(socket)
            .map_err(|e| {
                NetError::ConnectionFailed(format!("failed to start ggrs p2p session: {e}"))
            })?;

        Ok(Self::from_p2p(session, schedule, registry))
    }

    /// Drive a ggrs P2P session that was built elsewhere, with its players
    /// already added.
    pub fn from_p2p(
        session: ggrs::P2PSession<GgrsConfig>,
        schedule: RollbackSchedule,
        registry: RollbackRegistry,
    ) -> Self {
        Self {
            session: GgrsSessionVariant::P2P(Box::new(session)),
            world: World::new(),
            schedule,
            registry,
            rollback_count: 0,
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
        match &self.session {
            GgrsSessionVariant::SyncTest(s) => s.current_frame() as u64,
            GgrsSessionVariant::P2P(p) => p.current_frame() as u64,
        }
    }

    pub fn player_count(&self) -> usize {
        match &self.session {
            GgrsSessionVariant::SyncTest(s) => s.num_players(),
            GgrsSessionVariant::P2P(p) => p.num_players(),
        }
    }

    pub fn state(&self) -> Option<SessionState> {
        match &self.session {
            GgrsSessionVariant::SyncTest(_) => Some(SessionState::Running),
            GgrsSessionVariant::P2P(p) => Some(p.current_state()),
        }
    }

    /// Add a local player's input for the current frame. Must be called before
    /// `advance_frame` for each local player.
    pub fn add_local_input(&mut self, player_handle: PlayerHandle, input: PlayerInput) {
        let ggrs_input = GgrsInput::from(input);
        let _ = match &mut self.session {
            GgrsSessionVariant::SyncTest(s) => s.add_local_input(player_handle, ggrs_input),
            GgrsSessionVariant::P2P(p) => p.add_local_input(player_handle, ggrs_input),
        };
    }

    /// Poll the network layer (P2P only).
    pub fn poll_remote_clients(&mut self) {
        if let GgrsSessionVariant::P2P(p) = &mut self.session {
            p.poll_remote_clients();
        }
    }

    /// Advance the simulation by one frame, handling ggrs requests.
    pub fn advance_frame(&mut self) -> FrameResult {
        let requests = match &mut self.session {
            GgrsSessionVariant::SyncTest(s) => s.advance_frame(),
            GgrsSessionVariant::P2P(p) => p.advance_frame(),
        };

        let requests = match requests {
            Ok(reqs) => reqs,
            Err(e) => {
                // Still connecting, or too far ahead of the other player:
                // nothing is wrong, the frame is just not played yet.
                let waiting = matches!(
                    e,
                    GgrsError::NotSynchronized | GgrsError::PredictionThreshold
                );
                // The sync test replayed a frame with a different result.
                let desync_detected = matches!(e, GgrsError::MismatchedChecksum { .. });
                let events = if waiting || desync_detected {
                    Vec::new()
                } else {
                    vec![GgrsEvent::Disconnected { player: 0 }]
                };
                return FrameResult {
                    frame: self.current_frame(),
                    rollback_count: self.rollback_count,
                    desync_detected,
                    confirmed_frame: 0,
                    events,
                };
            }
        };

        let checksum_fn = self.registry.world_checksum_fn();
        let mut is_rollback = false;

        for request in requests {
            match request {
                GgrsRequest::SaveGameState { cell, frame } => {
                    let snapshot = self
                        .world
                        .save_snapshot_with_checksum(frame as u64, &checksum_fn);
                    let checksum = snapshot.checksum;
                    cell.save(frame, Some(snapshot), Some(checksum as u128));
                }
                GgrsRequest::LoadGameState { cell, frame: _ } => {
                    if let Some(snapshot) = cell.load() {
                        self.world.restore_snapshot_owned(snapshot);
                        self.rollback_count += 1;
                        is_rollback = true;
                    }
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let frame_inputs = Self::convert_inputs(&inputs);
                    let meta = FrameMeta {
                        frame: self.current_frame(),
                        is_rollback,
                    };
                    self.schedule.run(&mut self.world, &frame_inputs, &meta);
                    is_rollback = false;
                }
            }
        }

        let mut events = Vec::new();
        let mut desync_detected = false;

        if let GgrsSessionVariant::P2P(p) = &mut self.session {
            for ev in p.events() {
                if let Some(mapped) = map_ggrs_event(&ev) {
                    if matches!(mapped, GgrsEvent::DesyncDetected { .. }) {
                        desync_detected = true;
                    }
                    events.push(mapped);
                }
            }
        }

        let confirmed_frame = match &self.session {
            GgrsSessionVariant::SyncTest(s) => s.current_frame().saturating_sub(1).max(0) as u64,
            GgrsSessionVariant::P2P(p) => p.confirmed_frame().max(0) as u64,
        };

        FrameResult {
            frame: self.current_frame().saturating_sub(1),
            rollback_count: self.rollback_count,
            desync_detected,
            confirmed_frame,
            events,
        }
    }

    fn convert_inputs(inputs: &[(GgrsInput, ggrs::InputStatus)]) -> FrameInputs {
        let local = inputs
            .first()
            .map(|(i, _)| PlayerInput::from(*i))
            .unwrap_or_default();
        let remote: Vec<_> = inputs
            .iter()
            .enumerate()
            .skip(1)
            .map(|(handle, (input, _))| (handle as u8, PlayerInput::from(*input)))
            .collect();

        FrameInputs {
            frame: 0,
            local,
            remote,
        }
    }
}

fn map_ggrs_event<T>(event: &ggrs::GgrsEvent<T>) -> Option<GgrsEvent>
where
    T: Config<Address = PeerId>,
{
    match event {
        ggrs::GgrsEvent::Disconnected { .. } => Some(GgrsEvent::Disconnected { player: 0 }),
        ggrs::GgrsEvent::NetworkInterrupted { .. } => {
            Some(GgrsEvent::NetworkInterrupted { player: 0 })
        }
        ggrs::GgrsEvent::NetworkResumed { .. } => Some(GgrsEvent::NetworkResumed { player: 0 }),
        ggrs::GgrsEvent::DesyncDetected {
            frame,
            local_checksum,
            remote_checksum,
            ..
        } => Some(GgrsEvent::DesyncDetected {
            frame: *frame as u64,
            local_checksum: *local_checksum as u64,
            remote_checksum: *remote_checksum as u64,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::RollbackSchedule;

    fn noop_schedule() -> RollbackSchedule {
        RollbackSchedule::new()
    }

    fn noop_registry() -> RollbackRegistry {
        RollbackRegistry::new()
    }

    #[test]
    fn test_ggrs_input_roundtrip() {
        let input = PlayerInput {
            buttons: 0b1010,
            analog_x: 0.5,
            analog_y: -0.25,
        };
        let ggrs = GgrsInput::from(input.clone());
        let back = PlayerInput::from(ggrs);
        assert_eq!(back.buttons, input.buttons);
        assert!((back.analog_x - input.analog_x).abs() < 0.001);
        assert!((back.analog_y - input.analog_y).abs() < 0.001);
    }

    #[test]
    fn test_synctest_session_advances_frames() {
        let mut session = GgrsGameSession::new_synctest(2, 0, 2, noop_schedule(), noop_registry())
            .expect("synctest session should start");

        for _ in 0..5 {
            session.add_local_input(0, PlayerInput::default());
            session.add_local_input(1, PlayerInput::default());
            let result = session.advance_frame();
            assert!(!result.desync_detected);
        }

        assert_eq!(session.current_frame(), 5);
    }
}
