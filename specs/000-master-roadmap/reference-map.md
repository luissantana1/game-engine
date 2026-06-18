# Master Reference Map

Every task → source spec + external guide.

| Task | 001 | 002 | 003 | vulkanalia | BSE | Extr Bevy |
|------|-----|-----|-----|------------|-----|-----------|
| T-001 | T007 | — | — | — | — | — |
| T-002 | T034 | — | — | — | — | — |
| T-101 | T014 | — | — | ch.4 VB/IB | — | — |
| T-102 | T014 | — | — | — | — | — |
| T-103 | T016 | — | — | — | ch.1.5 Pipeline | — |
| T-104 | T015 | — | — | — | ch.2 Camera | — |
| T-105 | — | — | — | ch.3.4 Swapchain | — | — |
| T-106 | T009-010 | — | — | — | — | — |
| T-107 | T017 | — | — | ch.8 Models | ch.5.4 glTF | — |
| T-111 | — | ✓ | — | — | ch.1.4 Resource | — |
| T-112 | — | ✓ | — | — | ch.1.6 Events | — |
| T-113 | — | ✓ | — | — | ch.1.3 Components | — |
| T-201 | — | — | ✓ | — | — | pt1 input |
| T-202 | T026 | — | ✓ | — | — | pt1 sim |
| T-203 | — | — | ✓ | — | — | pt1 schedule |
| T-204 | — | — | ✓ | — | — | pt3 add_rollback |
| T-205 | — | — | ✓ | — | — | pt3.5 component reg |
| T-206 | — | — | ✓ | — | — | pt3.5 synctest |
| T-207 | — | — | ✓ | — | — | pt3.5 checksum |
| T-208 | — | — | ✓ | — | — | pt3.5 desync |
| T-209 | — | — | ✓ | — | — | pt3.5 clap |
| T-301 | — | ✓ | — | — | ch.3 PBR | — |
| T-302 | — | ✓ | — | — | ch.3.3 PushConst | — |
| T-303 | — | ✓ | — | — | ch.3.4 Lights | — |
| T-304 | — | ✓ | — | — | ch.3.7 Shadows | — |
| T-305 | — | ✓ | — | — | ch.2 Camera | — |
| T-306 | — | ✓ | — | — | ch.5.4-5.5 PBR | — |
| T-307 | — | ✓ | — | — | ch.5.3,5.7 Scene | — |
| T-308 | — | ✓ | — | — | ch.4 GUI | — |
| T-309 | — | ✓ | — | — | ch.9 Forward+ | — |
| T-310 | — | ✓ | — | — | ch.9 Culling | — |
| T-311 | — | ✓ | — | — | ch.9 Mipmaps | — |
| T-401 | — | — | ✓ | — | — | pt1 webrtc |
| T-402 | — | — | ✓ | — | — | pt1 session |
| T-403 | — | — | ✓ | — | — | pt1 p2p |
| T-404 | — | — | ✓ | — | — | pt2 cam follow |
| T-405 | — | — | ✓ | — | — | pt3 bullets |
| T-406 | — | — | ✓ | — | — | pt4 scoring |
| T-407 | — | — | ✓ | — | — | pt5 rng |
| T-408 | — | — | ✓ | — | — | pt6 anim |
| T-501 | ALL | — | — | — | — | — |
| T-502 | US3 | — | — | — | — | — |
| T-503 | — | — | — | — | — | pt3.5 clap |
| T-504 | — | — | — | — | ch.7 CI/CD | — |
| T-505 | — | — | — | — | — | — |
| T-506 | — | — | — | — | ch.7.6 Package | — |
| T-507 | — | — | — | — | — | — |

## External Guide URLs

| Guide | URL |
|-------|-----|
| vulkanalia tutorial | https://kylemayes.github.io/vulkanalia/ |
| Building a Simple Engine | https://docs.vulkan.org/tutorial/latest/Building_a_Simple_Engine/introduction.html |
| Extreme Bevy pt 1 | https://johanhelsing.studio/posts/extreme-bevy |
| Extreme Bevy pt 2 | https://johanhelsing.studio/posts/extreme-bevy-2 |
| Extreme Bevy pt 3 | https://johanhelsing.studio/posts/extreme-bevy-3 |
| Extreme Bevy pt 3.5 | https://johanhelsing.studio/posts/extreme-bevy-desync-detection |
| Extreme Bevy pt 4 | https://johanhelsing.studio/posts/extreme-bevy-4 |
| Extreme Bevy pt 5 | https://johanhelsing.studio/posts/extreme-bevy-5 |
| Extreme Bevy pt 6 | https://johanhelsing.studio/posts/extreme-bevy-6 |

## File Map

| Task | Primary File(s) | New Module? |
|------|-----------------|-------------|
| T-001 | `ecs-core/src/snapshot.rs` | No |
| T-002 | `asset-pipe/src/loader.rs` | No |
| T-101 | `rend3/src/renderer.rs`, `mesh.rs` | No |
| T-102 | `rend3/src/renderer.rs` | No |
| T-103 | `rend3/src/renderer.rs`, `lib.rs` | No |
| T-104 | `rend3/src/camera.rs` | No |
| T-105 | `rend3/src/renderer.rs`, `engine-core/src/main.rs` | No |
| T-106 | `engine-core/src/main.rs` | No |
| T-107 | `rend3/src/gltf_loader.rs` | No |
| T-111 | `rend3/src/resource.rs` | Yes |
| T-112 | `rend3/src/event.rs` | Yes |
| T-113 | `rend3/src/components.rs` | Yes |
| T-201 | `rollback-net/src/input.rs` | Yes |
| T-202 | `rollback-net/src/simulation.rs` | No |
| T-203 | `rollback-net/src/schedule.rs` | Yes |
| T-204 | `rollback-net/src/rollback.rs` | Yes |
| T-205 | `rollback-net/src/registry.rs` | Yes |
| T-206 | `rollback-net/src/simulation.rs` | No |
| T-207 | `rollback-net/src/checksum.rs` | Yes |
| T-208 | `rollback-net/src/simulation.rs` | No |
| T-209 | `engine-core/src/args.rs` | Yes |
| T-301 | `rend3/shaders/triangle.frag`, `.vert` | No |
| T-302 | `rend3/shaders/`, `renderer.rs` | No |
| T-303 | `rend3/src/light.rs`, `shaders/` | No |
| T-304 | `rend3/shaders/`, `renderer.rs` | No |
| T-305 | `rend3/src/camera.rs` | No |
| T-306 | `rend3/src/gltf_loader.rs`, `renderer.rs` | No |
| T-307 | `rend3/src/scene.rs` | Yes |
| T-308 | `rend3/src/gui.rs` | Yes |
| T-309 | `rend3/shaders/`, `renderer.rs` | No |
| T-310 | `rend3/src/culling.rs` | Yes |
| T-311 | `rend3/src/renderer.rs` | No |
| T-401 | `rollback-net/src/transport.rs` | Yes |
| T-402 | `rollback-net/src/session.rs` | Yes |
| T-403 | `rollback-net/src/session.rs` | Yes |
| T-404 | `engine-core/src/systems.rs` | Yes |
| T-405 | `engine-core/src/systems.rs` | Yes |
| T-406 | `engine-core/src/systems.rs` | Yes |
| T-407 | `rollback-net/src/rng.rs` | Yes |
| T-408 | `engine-core/src/animation.rs` | Yes |
| T-501 | `engine-core/src/main.rs` | No |
| T-502 | `engine-core/src/` | No |
| T-503 | `engine-core/src/args.rs` | No |
| T-504 | `.github/workflows/` | Yes |
| T-505 | All crates | No |
| T-506 | — | — |
| T-507 | `benches/` | Yes |
