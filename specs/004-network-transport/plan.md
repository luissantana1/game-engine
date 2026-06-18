# Implementation Plan: Network Transport Layer

**Date**: 2026-06-18 | **Spec**: [spec.md](spec.md)

**Roadmap alignment**: Phase 4 (Networking & State) of [000-master-roadmap](../000-master-roadmap/plan.md)

## Phase 1: Transport Layer

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-409 | `Transport` trait: `send_to()`, `recv_from()`, `local_addr()`, `set_read_timeout()` | `rollback-net/src/transport.rs` | — | std::net::UdpSocket docs |
| T-410 | `UdpTransport`: native UDP socket impl, `Packet` serde via bincode | `rollback-net/src/transport.rs` | T-409 | bincode crate docs |
| T-411 | `Packet` enum: `JoinRequest`, `JoinAccept`, `InputFrame`, `StateChecksum`, `Ping`, `Pong`, `Disconnect` | `rollback-net/src/transport.rs` | T-409 | — |

## Phase 2: Client Networking

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-412 | `ClientSession`: connection state machine (Disconnected → Connecting → Connected → InGame), send/receive/ping | `rollback-net/src/client.rs` | T-410, T-411 | — |
| T-413 | `NetClient` wrapper in engine-core: `send_local_inputs()`, `poll_remote_inputs()`, integrate with winit loop | `engine-core/src/net/client.rs` | T-412 | — |

## Phase 3: Server Crate

| ID | Task | File(s) | Depends | Guide |
|----|------|---------|---------|-------|
| T-414 | `server/` crate scaffold: Cargo.toml, workspace member registration | `crates/server/` | — | Cargo workspace docs |
| T-415 | `GameServer`: listen on UDP, accept/reject joins via `JoinRequest`/`JoinAccept`, manage sessions | `crates/server/src/server.rs` | T-410, T-411 | — |
| T-416 | `MatchSession`: pair of connected peers, relay `InputFrame` between them, detect disconnects, emit events | `crates/server/src/session.rs` | T-415 | — |

## Dependency Chain

```
T-409 ──► T-410 ──► T-411
                      │
                      ├──► T-412 ──► T-413
                      │
                      └──► T-415 ──► T-416
                            │
                            └──► T-414 (scaffold, independent)
```

## Key Decisions

1. **bincode over postcard/capnp**: bincode integrates directly with serde (already a workspace dep), is minimal-config, and is fast enough for a fighting game's small packets
2. **UDP over TCP**: UDP is required for rollback (no head-of-line blocking, lower latency); reliability and ordering are handled at the application layer
3. **No encryption in v1**: TLS/DTLS adds complexity; v1 assumes trusted LAN/server environments; encryption can be added later via DTLS or Noise protocol
4. **Single-threaded polling**: The server uses a single-threaded poll loop (no async runtime) — matches the deterministic simulation model and avoids async complexity
