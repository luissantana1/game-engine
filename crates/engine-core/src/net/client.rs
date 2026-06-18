use std::net::SocketAddr;

use rollback_net::client::{ClientEvent, ClientSession, ConnectionState};
use rollback_net::peer::PlayerInput;

pub struct NetClient {
    session: Option<ClientSession>,
    player_name: String,
}

impl NetClient {
    pub fn new(player_name: &str) -> Self {
        Self {
            session: None,
            player_name: player_name.to_string(),
        }
    }

    pub fn connect(&mut self, server_addr: SocketAddr) -> Result<(), rollback_net::NetError> {
        let session = ClientSession::connect(server_addr, &self.player_name)?;
        self.session = Some(session);
        Ok(())
    }

    pub fn send_inputs(&mut self, frame: u64, local: PlayerInput) {
        if let Some(ref mut session) = self.session {
            session.send_inputs(frame, local);
        }
    }

    pub fn poll_events(&mut self) -> Vec<ClientEvent> {
        if let Some(ref mut session) = self.session {
            session.poll_events()
        } else {
            Vec::new()
        }
    }

    pub fn rtt_ms(&self) -> f64 {
        self.session.as_ref().map_or(0.0, |s| s.rtt_ms())
    }

    pub fn state(&self) -> ConnectionState {
        self.session
            .as_ref()
            .map_or(ConnectionState::Disconnected, |s| s.state())
    }

    pub fn disconnect(&mut self) {
        if let Some(ref mut session) = self.session {
            session.disconnect();
        }
        self.session = None;
    }

    pub fn is_connected(&self) -> bool {
        matches!(
            self.state(),
            ConnectionState::Connected | ConnectionState::InGame
        )
    }
}
