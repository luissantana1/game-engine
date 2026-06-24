# Implementation Plan: Matchbox/GGRS Rollback Refactor

**Date**: 2026-06-24
**Sources**:
- https://johanhelsing.studio/posts/introducing-matchbox
- https://johanhelsing.studio/posts/extreme-bevy
- https://github.com/johanhelsing/matchbox
**Spec**: [spec-matchbox-rollback.md](spec-matchbox-rollback.md)
**Contract**: [contracts/matchbox-rollback-interface.md](contracts/matchbox-rollback-interface.md)

## Goal

Refactor the rollback netcode subsystem in this repo to align with the
latest matchbox 0.14 + ggrs 0.11 patterns shown in the official
matchbox documentation, the *Extreme Bevy* tutorial, and the matchbox
GitHub repo. The current implementation works but has gaps relative to
the reference patterns (peer state observation, ICE server config,
reconnect policy, matchbox server binary in the workspace, peer
connection UI, etc.).

## Current state (what we have)

✓ `rollback-net::ggrs_session::GgrsGameSession` wraps ggrs synctest and P2P sessions
✓ `GgrsConfig` with `Input = GgrsInput`, `State = WorldSnapshot`, `Address = PeerId`
✓ Save/Load snapshot roundtrip via `GgrsRequest::SaveGameState`/`LoadGameState`
✓ Event mapping: Disconnected, NetworkInterrupted, NetworkResumed, DesyncDetected
✓ `engine-core::main::start_matchbox_session` uses `WebRtcSocketBuilder` correctly
✓ `matchbox_socket = "0.14"` with `ggrs` feature (latest)
✓ 14 unit tests for ggrs session
✓ `SessionBuilder` (in simulation.rs) with `with_num_players`, `with_input_delay`, etc.
✓ Mod-loaded assets (T-502) integrate with rollback world

## Gaps vs. reference patterns

| # | Gap | Reference source | Effort |
|---|-----|------------------|--------|
| 1 | No matchbox signaling server in workspace | matchbox repo: `matchbox_server` | M |
| 2 | No peer connection state observation in `GgrsGameSession` | extreme-bevy: `wait_for_players` system | S |
| 3 | No reconnect policy on `NetworkInterrupted` | matchbox README: "improving error handling" | S |
| 4 | No ICE server config (TURN/STUN) | matchbox 0.14: `RtcIceServerConfig` | S |
| 5 | No `ChannelConfig` for ordering/retransmits | matchbox 0.14: `ChannelConfig` | S |
| 6 | No `WebRtcSocket::update_peers()` polling in main loop | extreme-bevy: `socket.update_peers()` | S |
| 7 | `start_matchbox_session` is monolithic in `main.rs` | — (refactor) | S |
| 8 | No `?next=N` dynamic room support | matchbox blog | S |
| 9 | No matchbox server binary in workspace (will go in new `crates/matchbox-signaling/`) | matchbox repo | M |
| 10 | No wasm32-unknown-unknown target | extreme-bevy | M |
| 11 | `p.current_frame()` is not saturating-safe in synctest branch | matchbox `current_frame() -> i32` | XS |
| 12 | `map_ggrs_event` hardcodes `player: 0` for all events | matchbox event payloads carry the player handle | S |
| 13 | `GgrsSessionVariant::SyncTest` returns `Some(Running)` always | should reflect real synctest state | XS |
| 14 | `peer_count` / `player_count` are not consistently used | matchbox `players()` API | XS |
| 15 | No `PeerState` enum in our public API (users can't observe connection state) | matchbox: `PeerState` | S |

**Effort scale**: XS = < 30 min, S = 30 min – 2 hr, M = 2 – 4 hr, L = 4+ hr

## Implementation phases

### Phase 1: Observe peer state (S, 4 sub-steps)

**Goal**: Expose peer connection state so the application can drive a
"waiting for players" UI and report connection events.

1. **1.1** — Add `PeerState` re-export + a `peer_state(peer_id: PeerId) ->
   PeerState` method on `GgrsGameSession` (delegates to the underlying
   ggrs `P2PSession`).
2. **1.2** — Add `connected_peers() -> Vec<PeerId>` method (queries
   `WebRtcSocket` peers when not yet started, or ggrs players after).
3. **1.3** — Refactor `map_ggrs_event` to use the real `player: u8` from
   the ggrs event payload instead of hardcoding `0`.
4. **1.4** — Add `tests::test_peer_state_observation` using a synctest
   session (1-player variant).

### Phase 2: WebRtcSocket lifecycle helpers (S, 3 sub-steps)

**Goal**: Extract the monolithic `start_matchbox_session` in `main.rs`
into reusable helpers in a new `matchbox_session` module in
`engine-core`.

1. **2.1** — Create `crates/engine-core/src/matchbox_session.rs` with
   `pub struct MatchboxSessionConfig { room_url, input_delay,
   channel_config: ChannelConfig }`.
2. **2.2** — Add `pub fn connect_matchbox(config: &MatchboxSessionConfig)
   -> Result<(WebRtcSocket, MessageLoopFuture, WebRtcChannel)>`. The
   function builds the socket with the configured channel options and
   returns the three pieces (socket, future, channel) without starting
   the ggrs session yet.
3. **2.3** — Refactor `main::start_matchbox_session` to use the new
   helper, then add `matchbox_session::spawn_message_loop_on(pool,
   future)` for the thread-pool spawn.

### Phase 3: Network interruption / reconnect policy (S, 3 sub-steps)

**Goal**: Implement a sane reconnect policy when ggrs reports
`NetworkInterrupted`.

1. **3.1** — Add `enum NetworkResilience { Strict, Resilient, Offline }`
   in `ggrs_session.rs` with a `resilience: NetworkResilience` field on
   `GgrsGameSession`.
2. **3.2** — In `advance_frame`, when `NetworkInterrupted` is reported:
   - `Strict`: immediately return a `Disconnected` event (current
     behavior).
   - `Resilient`: log a warning, continue the session; if the network
     stays interrupted for more than `input_delay * 4` frames,
     downgrade to `Strict`.
   - `Offline`: ignore the event, advance the session locally.
3. **3.3** — Add tests using the synctest path (which can simulate
   interrupted states).

### Phase 4: ICE server config + ChannelConfig (S, 2 sub-steps)

**Goal**: Let users configure ICE servers and channel reliability.

1. **4.1** — Add `pub ice_servers: Vec<RtcIceServerConfig>` to
   `MatchboxSessionConfig`. Forward to the builder.
2. **4.2** — Add `pub channel: ChannelConfig` (with default values) to
   the config, applied via the builder. Document the trade-offs
   (unreliable vs reliable, ordered vs unordered).

### Phase 5: Matchbox signaling server in workspace (M, 4 sub-steps)

**Goal**: Add the matchbox server as a binary we can run locally
(currently the user has to install `matchbox_server` separately).

1. **5.1** — Add `matchbox_server = "0.5"` (latest matchbox server
   crate) to a new `crates/matchbox-signaling/` crate or as a
   `[bin]` in the existing `crates/server/` crate.
2. **5.2** — Wire it as `cargo run --bin matchbox-signaling-server` with
   a default port (e.g. 3536).
3. **5.3** — Add a startup script or Makefile target `make matchbox`
   that starts the server and the engine in two windows.
4. **5.4** — Document in the quickstart how to start the matchbox server
   alongside the engine.

### Phase 6: Wasm target support (M, 2 sub-steps, **LAST — after native + signaling are done**)

**Goal**: Make the engine buildable to wasm32 (per the *Extreme Bevy*
tutorial). This is the **last** phase — done after native + matchbox
signaling are stable.

1. **6.1** — Add a `.cargo/config.toml` block (already exists for
   `rustflags`; extend it) for `[target.wasm32-unknown-unknown]` with
   optional `runner = "wasm-server-runner"`.
2. **6.2** — Resolve any native-only dependencies that don't compile
   for wasm (likely `winit`'s native windowing — investigate and either
   gate behind a feature flag or use `wasm-bindgen` shims). Browser
   focus loss handling (per extreme-bevy warning) is included in this
   phase if the wasm build succeeds.

### Phase 7: Documentation + roadmap updates (S, 2 sub-steps)

1. **7.1** — Update `vulkanalia-remaining-work.md` (T-401 was deferred;
   this refactor reduces the scope of remaining work).
2. **7.2** — Add a new `MATCHBOX_USAGE.md` in `docs/` showing how to
   run a local matchbox server + 2 engine instances side-by-side.

## Estimated total effort

| Phase | Effort | Sub-steps |
|-------|--------|-----------|
| 1 — Peer state | S | 4 |
| 2 — Lifecycle helpers | S | 3 |
| 3 — Reconnect policy | S | 3 |
| 4 — ICE + channel config | S | 2 |
| 5 — Matchbox server binary | M | 4 |
| 6 — Wasm target | M | 2 |
| 7 — Docs | S | 2 |
| **Total** | **~2 days** | **20 sub-steps** |

## Order of execution

1. Phase 1 (peer state) — foundation for everything else
2. Phase 2 (lifecycle helpers) — refactor enabled by phase 1
3. Phase 3 (reconnect) — builds on phase 1+2
4. Phase 4 (ICE config) — independent, can run in parallel
5. Phase 5 (matchbox server) — independent
6. Phase 6 (wasm) — independent, can be deferred
7. Phase 7 (docs) — last

## Per-step workflow (matches user preference)

For each sub-step:
1. **build** — `cargo build` to verify compilation
2. **debug** — show output, fix any errors
3. **fix** — address issues
4. **test** — wait for user to test
5. **commit + push** — on user "yes"

## Out of scope (deferred)

- Bevy 0.x integration (we use a custom ecs-core, not bevy)
- WASM builds beyond just `cargo check` working (full browser integration
  is a separate, larger task)
- Matchbox server production deployment (Docker, TLS, etc.)
- Replacing `bytemuck` / `bincode` with newer codecs
- Replacing `ggrs` with a newer netcode library if one becomes available
- P2P NAT traversal improvements (rely on matchbox for now)

## Risks

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| Matchbox 0.14 API change in newer version | L | M | Pin version, document |
| ggrs 0.11 desync detection may behave differently on win32 vs wasm | M | L | Test in CI, fall back to synctest |
| ICE server config (STUN/TURN) breaks local testing | M | M | Document and provide example config |
| Wasm dependencies (vulkan/winit) don't compile | H | M | Phase 6 may need to split into multiple sub-steps |
| Matchbox server crate API change | L | M | Pin version, simple binary |

## References

- https://johanhelsing.studio/posts/introducing-matchbox — matchbox project intro
- https://johanhelsing.studio/posts/extreme-bevy — full Bevy+GGRS+matchbox tutorial
- https://github.com/johanhelsing/matchbox — matchbox source
- https://docs.rs/matchbox_socket — current API docs
- https://docs.rs/ggrs — current ggrs API docs
- `crates/rollback-net/src/ggrs_session.rs` — current implementation
- `crates/engine-core/src/main.rs:139-164` — current `start_matchbox_session`

## Open questions

1. ~~Should we add a `?next=N` URL parser for dynamic room pairing? (extreme-bevy uses this)~~ **Yes, add `?next=N` parser** (Q1).
2. ~~Should we make `ChannelConfig::unreliable()` the default or `reliable()`?~~ **Default: `unreliable()`** (Q2 — low-latency for rollback).
3. ~~Should the matchbox server be a separate crate (`crates/matchbox-signaling/`) or a binary in `crates/server/`?~~ **New crate `crates/matchbox-signaling/`** (Q3 — clean separation, matches matchbox GitHub workspace).
4. ~~Do we want a "lobby" abstraction that handles multi-room pairing, or is `--matchbox` URL enough?~~ **No lobby, just `--matchbox <url>`** (Q4 — simpler, v1).
5. ~~For wasm support, do we want browser focus loss handling (extreme-bevy warns about it)?~~ **Wasm is an optional last step** (Q5 — do native + signaling server first; add wasm after everything is done; browser focus handling as part of that final step).
