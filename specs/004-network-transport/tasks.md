# Tasks: Network Transport Layer

**Format**: `T-NNN [Phase] [004] Description (File) → Deps | Guide`

**Status**: reconciled 2026-12-13 against the code. The master roadmap (`../000-master-roadmap/tasks.md`) is the source of truth for status and notes.

---

## Phase 1: Transport Layer

- [x] T-409 [4] [004] `Transport` trait: `send_to()`, `recv_from()`, `local_addr()`, `set_read_timeout()` (`rollback-net/src/transport.rs`) → — | std::net docs
- [x] T-410 [4] [004] `UdpTransport`: `std::net::UdpSocket` impl + bincode serde helpers (`rollback-net/src/transport.rs`) → T-409 | bincode docs
- [x] T-411 [4] [004] `Packet` enum: `JoinRequest/Accept/InputFrame/Checksum/Ping/Pong/Disconnect` (`rollback-net/src/transport.rs`) → T-409 | —

## Phase 2: Client Networking

- [x] T-412 [4] [004] `ClientSession`: connection state machine + send/recv/ping/disconnect (`rollback-net/src/client.rs`) → T-410, T-411 | —
- [~] T-413 [4] [004] `NetClient` integration in engine-core: `send_local_inputs()`, `poll_remote_inputs()`, winit loop integration (`engine-core/src/net/client.rs`) → T-412 | —
  (Partial: received inputs are ignored by `main.rs`; see master roadmap T-413.)

## Phase 3: Server Crate

- [x] T-414 [4] [004] `server/` crate scaffold: Cargo.toml, workspace member, `--port` CLI (`crates/server/`) → — | —
- [x] T-415 [4] [004] `GameServer`: listen UDP socket, accept/reject `JoinRequest`, manage session lifecycle (`crates/server/src/server.rs`) → T-410, T-411 | —
- [x] T-416 [4] [004] `MatchSession`: relay `InputFrame` between peers, detect disconnects, emit `ServerEvent` (`crates/server/src/session.rs`) → T-415 | —

## Task Dependencies

```
T-409 ──► T-410 ──► T-411
                      │
                      ├──► T-412 ──► T-413
                      │
                      └──► T-415 ──► T-416
```
