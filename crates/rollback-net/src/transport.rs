use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::NetError;
use crate::peer::{PeerId, PlayerInput};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Packet {
    JoinRequest {
        player_name: String,
        version: String,
    },
    JoinAccept {
        peer_id: PeerId,
        session_id: u64,
        server_tick_rate: u32,
    },
    InputFrame {
        frame: u64,
        local_inputs: PlayerInput,
    },
    StateChecksum {
        frame: u64,
    },
    ChecksumResponse {
        frame: u64,
        checksum: u64,
    },
    Ping(u64),
    Pong(u64),
    Disconnect,
    Kick {
        reason: String,
    },
}

pub trait Transport: Send + Sync {
    fn send_to(&mut self, data: &[u8], addr: SocketAddr) -> Result<(), NetError>;
    fn recv_from(&mut self, buf: &mut [u8]) -> Result<(usize, SocketAddr), NetError>;
    fn local_addr(&self) -> Result<SocketAddr, NetError>;
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> Result<(), NetError>;
}

pub struct UdpTransport {
    socket: UdpSocket,
}

impl UdpTransport {
    pub fn bind(addr: SocketAddr) -> Result<Self, NetError> {
        let socket =
            UdpSocket::bind(addr).map_err(|e| NetError::ConnectionFailed(e.to_string()))?;
        socket.set_read_timeout(Some(Duration::from_millis(1))).ok();
        Ok(Self { socket })
    }

    pub fn send_to(&self, data: &[u8], addr: SocketAddr) -> Result<(), NetError> {
        self.socket
            .send_to(data, addr)
            .map_err(|e| NetError::ConnectionFailed(e.to_string()))?;
        Ok(())
    }

    pub fn recv_from(&self, buf: &mut [u8]) -> Result<(usize, SocketAddr), NetError> {
        self.socket
            .recv_from(buf)
            .map_err(|e| NetError::ConnectionFailed(e.to_string()))
    }

    pub fn local_addr(&self) -> Result<SocketAddr, NetError> {
        self.socket
            .local_addr()
            .map_err(|e| NetError::ConnectionFailed(e.to_string()))
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), NetError> {
        self.socket
            .set_read_timeout(timeout)
            .map_err(|e| NetError::ConnectionFailed(e.to_string()))
    }
}

impl Transport for UdpTransport {
    fn send_to(&mut self, data: &[u8], addr: SocketAddr) -> Result<(), NetError> {
        self.socket
            .send_to(data, addr)
            .map_err(|e| NetError::ConnectionFailed(e.to_string()))?;
        Ok(())
    }

    fn recv_from(&mut self, buf: &mut [u8]) -> Result<(usize, SocketAddr), NetError> {
        self.socket
            .recv_from(buf)
            .map_err(|e| NetError::ConnectionFailed(e.to_string()))
    }

    fn local_addr(&self) -> Result<SocketAddr, NetError> {
        self.socket
            .local_addr()
            .map_err(|e| NetError::ConnectionFailed(e.to_string()))
    }

    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> Result<(), NetError> {
        self.socket
            .set_read_timeout(timeout)
            .map_err(|e| NetError::ConnectionFailed(e.to_string()))
    }
}

pub fn serialize_packet(packet: &Packet) -> Result<Vec<u8>, NetError> {
    bincode::serialize(packet).map_err(|e| NetError::ConnectionFailed(e.to_string()))
}

pub fn deserialize_packet(data: &[u8]) -> Result<Packet, NetError> {
    bincode::deserialize(data).map_err(|e| NetError::ConnectionFailed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(packet: Packet) -> Packet {
        let bytes = serialize_packet(&packet).unwrap();
        deserialize_packet(&bytes).unwrap()
    }

    #[test]
    fn test_join_request_roundtrip() {
        let p = Packet::JoinRequest {
            player_name: "TestPlayer".to_string(),
            version: "1.0.0".to_string(),
        };
        let cloned = p.clone();
        assert_eq!(cloned, roundtrip(p));
    }

    #[test]
    fn test_join_accept_roundtrip() {
        let p = Packet::JoinAccept {
            peer_id: 42,
            session_id: 12345,
            server_tick_rate: 60,
        };
        let cloned = p.clone();
        assert_eq!(cloned, roundtrip(p));
    }

    #[test]
    fn test_input_frame_roundtrip() {
        let p = Packet::InputFrame {
            frame: 99,
            local_inputs: PlayerInput {
                buttons: 0b1010,
                analog_x: 0.5,
                analog_y: -0.3,
            },
        };
        let cloned = p.clone();
        assert_eq!(cloned, roundtrip(p));
    }

    #[test]
    fn test_state_checksum_roundtrip() {
        let p = Packet::StateChecksum { frame: 50 };
        let cloned = p.clone();
        assert_eq!(cloned, roundtrip(p));
    }

    #[test]
    fn test_checksum_response_roundtrip() {
        let p = Packet::ChecksumResponse {
            frame: 50,
            checksum: 0xDEADBEEF,
        };
        let cloned = p.clone();
        assert_eq!(cloned, roundtrip(p));
    }

    #[test]
    fn test_ping_pong_roundtrip() {
        let ping = Packet::Ping(123456789);
        assert_eq!(ping, roundtrip(ping.clone()));
        let pong = Packet::Pong(987654321);
        assert_eq!(pong, roundtrip(pong.clone()));
    }

    #[test]
    fn test_disconnect_roundtrip() {
        let p = Packet::Disconnect;
        assert_eq!(p, roundtrip(p.clone()));
    }

    #[test]
    fn test_kick_roundtrip() {
        let p = Packet::Kick {
            reason: "server full".to_string(),
        };
        let cloned = p.clone();
        assert_eq!(cloned, roundtrip(p));
    }

    #[test]
    fn test_all_variants_have_unique_serialization() {
        let packets = vec![
            Packet::JoinRequest {
                player_name: "a".into(),
                version: "1".into(),
            },
            Packet::JoinAccept {
                peer_id: 1,
                session_id: 1,
                server_tick_rate: 60,
            },
            Packet::InputFrame {
                frame: 1,
                local_inputs: PlayerInput {
                    buttons: 0,
                    analog_x: 0.0,
                    analog_y: 0.0,
                },
            },
            Packet::StateChecksum { frame: 1 },
            Packet::ChecksumResponse {
                frame: 1,
                checksum: 1,
            },
            Packet::Ping(1),
            Packet::Pong(1),
            Packet::Disconnect,
            Packet::Kick { reason: "x".into() },
        ];
        let serialized: Vec<Vec<u8>> = packets
            .iter()
            .map(|p| serialize_packet(p).unwrap())
            .collect();
        for i in 1..serialized.len() {
            assert_ne!(
                serialized[0], serialized[i],
                "variant {} should differ from variant 0",
                i
            );
        }
    }

    #[test]
    fn test_deserialize_invalid_data_returns_error() {
        let result = deserialize_packet(&[0xFF; 64]);
        assert!(result.is_err());
    }
}
