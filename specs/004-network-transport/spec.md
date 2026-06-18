# Feature Specification: Network Transport Layer

**Feature Branch**: `004-network-transport`
**Created**: 2026-06-18
**Status**: Draft

**Roadmap alignment**: This spec covers **Phase 4 (Networking & State)** of the [master roadmap](../000-master-roadmap/spec.md).
It extends the P2P netcode patterns from [003-rollback-netcoded-game-patterns](../003-rollback-netcoded-game-patterns/) with an actual transport layer,
a dedicated server crate, and a client networking module.

---

## User Scenarios

### User Story 1 — Dedicated Game Server (Priority: P1)

As a server operator, I want to run a dedicated game server so that players can
connect, be matched into sessions, and have their inputs relayed reliably.

**Why this priority**: The server is the central relay that enables multiplayer.
Without it, only LAN-style P2P is possible.

**Independent Test**: A server starts on localhost:8765, two clients connect,
inputs from one client appear on the other within the expected latency bounds.

**Acceptance Scenarios**:
1. **Given** a running server, **When** a client sends a `JoinRequest` with
   a matching version string, **Then** the client receives a `JoinAccept` with
   a `PeerId` within 500ms
2. **Given** two clients connected to the same server, **When** one client sends
   `InputFrame` packets, **Then** the server relays them to the other client
   within the same session
3. **Given** a client that stops sending data, **When** the disconnect timeout
   expires, **Then** the server emits a `PlayerDisconnected` event and notifies
   remaining session members
4. **Given** a server at capacity, **When** a new client tries to join,
   **Then** the server rejects the connection gracefully

### User Story 2 — Client Networking (Priority: P1)

As a player, I want to connect to a game server from the game client so that
I can play multiplayer matches.

**Why this priority**: The client net module is the bridge between the game's
UI/input and the network. Without it, the game cannot participate in multiplayer.

**Independent Test**: The game client connects to a server, sends WASD inputs,
and receives opponent inputs that affect the game state.

**Acceptance Scenarios**:
1. **Given** a game client, **When** the player selects "Connect to Server",
   **Then** the client establishes a UDP connection to the server address
2. **Given** a connected client, **When** the player presses movement keys,
   **Then** the client sends `InputFrame` packets every frame
3. **Given** a connected client, **When** remote inputs arrive from the server,
   **Then** the client feeds them into the rollback simulation
4. **Given** a network interruption, **When** the client detects a timeout,
   **Then** the connection state transitions to `Disconnected` and the UI shows
   a notification

### User Story 3 — Transport Abstraction (Priority: P1)

As a developer, I want a clean `Transport` trait so that I can swap out the
underlying networking (UDP, WebRTC, loopback) without changing higher-level code.

**Why this priority**: Abstraction enables testing (mock transport) and future
platform support (WebRTC for wasm builds) without code duplication.

**Independent Test**: A mock transport that captures sent packets and injects
pre-arranged responses can be used in unit tests for both client and server logic.

**Acceptance Scenarios**:
1. **Given** any implementation of `Transport`, **When** `send_to` is called,
   **Then** the caller receives `Ok(())` on success or a typed `NetError` on failure
2. **Given** any implementation of `Transport`, **When** `recv_from` is called,
   **Then** the caller receives a `(usize, SocketAddr)` or a timeout error
3. **Given** a `UdpTransport` bound to port 8765, **When** bytes are sent to
   that port, **Then** they arrive at the receiving end
