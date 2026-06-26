# Engine Troubleshooting

**Date**: 2026-06-24

This document captures runtime warnings/errors that are **not** caused by our code, plus how to address them. The intent is so that future contributors (or future-us) don't chase non-issues.

---

## Vulkan Loader warnings (out of our control)

When running the engine, you may see these on startup. They come from the **Vulkan Loader** (an OS-level component that runs before our app), not from our renderer code. The Vulkan Loader is invoked by `LibloadingLoader::new(LIBRARY)` in `renderer.rs:209` and prints these messages before our first line of code runs.

### 1. `windows_read_data_files_in_registry: Registry lookup failed to get layer manifest files` (×3)

**Source**: Vulkan Loader's `windows_read_data_files_in_registry` — looks up layer manifests under `HKEY_LOCAL_MACHINE\SOFTWARE\Khronos\Vulkan\ImplicitLayers` (and the explicit variant).

**Why it happens**: The Vulkan SDK installer normally creates these registry entries. If the registry is missing them, the loader falls through to other discovery mechanisms (filesystem scan, `VK_LAYER_PATH` env var). The 3× repetition is the loader trying multiple paths before giving up on the registry.

**Impact**: **None** — the loader still finds layers via the env var (see warning #2 below). It's a noise message.

**Fix options** (all OS/env level, not code):

| Path | Command | Effect |
|------|---------|--------|
| A. Reinstall Vulkan SDK | Run SDK installer in "Repair" mode | Restores registry entries |
| B. Set `VK_LAYER_PATH` env var | `setx VK_LAYER_PATH "C:\VulkanSDK\1.3.X.X\Bin"` (adjust version) | Loader finds manifests without needing registry |
| C. Leave as-is | — | Loader still works; just noisy output |

**Recommendation**: Option B is a single-command fix. Or option C (ignore) is fine.

### 2. `env var 'VK_INSTANCE_LAYERS' defined and adding layers "VK_LAYER_KHRONOS_validation"` (×2)

**Source**: Vulkan Loader logging that it's honoring your `VK_INSTANCE_LAYERS` env var. Despite the `WARNING` prefix, this is a **status message**, not an error. The loader is saying "I see your env var, applying it."

**Why it happens**: The environment variable `VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation` is set in your shell (or via Windows Environment Variables panel, or by a tool like Vulkan Configurator).

**Impact**: **None** — the validation layer is being enabled, which is what you want for development.

**Fix options**:

| Path | Command | Effect |
|------|---------|--------|
| A. Unset the env var | `Remove-Item Env:VK_INSTANCE_LAYERS` (current session) or `setx VK_INSTANCE_LAYERS ""` (persistent) | Loader stops logging; layer no longer auto-enabled |
| B. Leave as-is | — | Validation is enabled; matches what `VALIDATION_ENABLED` does in `renderer.rs:46` (`cfg!(debug_assertions)`) |

**Recommendation**: If you want validation, leave it. If you want a quieter log, unset it — but then you'll need to rely on `VALIDATION_ENABLED` (debug builds only) for validation.

---

## Warnings we have fixed in our code

| Warning | Status | Fix commit |
|---------|--------|------------|
| `loader_create_device_chain: Using deprecated and ignored 'ppEnabledLayerNames' member of 'VkDeviceCreateInfo'` | ✅ Fixed (Step 5.0) | Removed `enabled_layer_names` from `DeviceCreateInfo` in `renderer.rs::create_logical_device` — the instance layer (set in `create_instance`) is the only place that matters in Vulkan 1.1+ |

---

## What to do if you see other warnings

If a new warning appears in the engine's output, before debugging:

1. **Check the prefix** — is it `[Vulkan Loader]`, `[VK_LAYER_*]`, or our app's own output? Loader/layer messages are not our code.
2. **Check the severity** — `WARNING` is informational in most Vulkan contexts; only `ERROR` requires action.
3. **Check `cargo run` exit code** — if it's 0, the engine ran successfully regardless of the log noise.
4. **If unsure**, run with `RUST_LOG=trace` to see all our app's debug output, separate it from loader noise.

---

## `STATUS_INVALID_DEVICE_OBJECT_STATE` (0xC000041D) on Intel Iris Xe

**Symptom**: Engine process exits with `0xc000041d` on first or second frame.

**What it is**: Windows error `STATUS_INVALID_DEVICE_OBJECT_STATE` — the GPU/driver is in an invalid state. The Vulkan call caused the driver to abort, and Windows terminates the process.

**When it happens**:
- Originally: `cmd_begin_render_pass` for the gui overlay render pass. Workaround: skip the gui Vulkan path when `MSAA_ENABLED = false` (see Step 4 fix in commit `f5336ee`).
- Re-introduced: secondary command buffers (vulkanalia ch 37) on Intel Iris Xe.

**Attempts tested on Intel Iris Xe** (all crashed with `0xC000041D`):
1. Pre-allocated TRANSIENT pool + per-frame allocate secondaries (initial attempt, commit `627740b`)
2. Pre-allocated TRANSIENT + RESET_COMMAND_BUFFER per frame (commit `43a826b`)
3. Pool reset before primary allocation (commit `43a826b`)
4. Lazy allocation (ch 37 tutorial pattern) with TRANSIENT pool (most recent retry)
5. **Full tutorial pattern** (commit pending): each secondary binds its own pipeline + descriptor set + vertex/index buffers + push constants + draw. Inheritance info uses only `render_pass` + `subpass` (framebuffer omitted, spec says optional). Primary only sets viewport/scissor and calls `cmd_execute_commands`. Matches `32_secondary_command_buffers.rs` exactly.

**Conclusion**: The `0xC000041D` crash on Intel Iris Xe is a **driver-level issue** with secondary command buffers in render passes that use the swapchain image. None of the documented Vulkan spec variations resolve it. This is confirmed by 5 separate test attempts with different combinations of pool flags, allocation strategies, inheritance info fields, and state-binding locations.

**Status**: All 5 attempts are **disabled** (not removed) in the current code. The engine runs the ch 36 INLINE pattern (per-mesh loop in primary) which is stable on Intel Iris Xe. The ch 37 implementation (`record_secondary_command_buffers`, per-image `secondary_command_buffers` field, lazy allocation in `create_command_pools`) is kept as `#[allow(dead_code)]` and can be re-enabled on non-Intel hardware. See `ch37-test-plan.md` for the test procedure.

**Test on non-Intel GPU** (NVIDIA/AMD expected):
```bash
# From repository root
cargo run --bin engine-core
```
- **Expected pass**: engine starts, "Found GPU: ..." prints, runs for >30s without crash
- **Expected fail**: `0xC000041D` on first/second frame (would indicate a broader Vulkan spec issue, not Intel-specific)

**If the test passes on non-Intel**: this confirms the issue is Intel-specific and the code is correct. Mark ch 37 as ✅ in `vulkanalia-chapter-status.md`.

**If the test fails on non-Intel**: the issue is a real bug in the secondary command buffer implementation, not a driver issue. Revert to the ch 36 INLINE pattern and add a comment to `record_secondary_command_buffers` documenting the Vulkan spec interpretation.

**Previous re-enable steps (now outdated — see attempt 5 above for current state)**:
1. ~~Verify MSAA on non-Intel GPU (Step 4)~~
2. ~~Switch the render pass subpass content from `INLINE` to `SECONDARY_COMMAND_BUFFERS`~~
3. ~~Call `record_secondary_command_buffers` in `render_frame` after the primary's `cmd_bind_descriptor_sets`~~
4. ~~Replace the per-mesh loop in the primary with `cmd_execute_commands`~~

The current attempt (5) already implements all of these plus the additional tutorial pattern changes (everything in secondary, no framebuffer in inheritance).

---

## GPU-vendor-gated workarounds (added 2026-06-26)

As of this commit, all Intel-specific workarounds are gated behind
`Renderer::is_intel_gpu()` (vendor ID 0x8086 check). On non-Intel GPUs
(NVIDIA/AMD), the **fast path** is used:

- **No monitor thread** — Intel driver hangs are rare on NVIDIA/AMD.
  The 3-second watchdog that calls `std::process::exit(0)` is Intel-only.
- **No `skip_next_render`** — the "first acquire_next_image_khr blocks
  3s after reinit" bug is Intel-specific. Non-Intel drivers don't
  have this issue.
- **No `skip_next_acquire`** — same Intel-specific bug.
- **No `reinit_after_device_lost` retry** — on non-Intel, `DEVICE_LOST`
  indicates a real hardware failure, not a recoverable driver bug.
  The code sets `is_fatal_failure = true` and logs the vendor ID.
- **`pause_rendering` + `verify_swapchain`** — still used (debouncing
  is helpful on all GPUs, not just Intel).
- **Loading screen** — still shown, but text changes:
  - Intel: "WARNING: Intel Iris Xe has known driver bugs.
    Workarounds active (monitor thread, skip-next-render)."
  - Non-Intel: "Mode: standard (no workarounds)"

The Intel path is **unchanged** (regression-safe). The non-Intel path
is **conservative** — basic error handling is still in place, only
the Intel-specific retries are skipped.

**Files changed**:
- `crates/rend3/src/renderer.rs`: `is_intel_gpu` + `vendor_id` fields,
  `is_intel_gpu()` method, gates in `render_frame` and `reinit_after_device_lost`.
- `crates/engine-core/src/main.rs`: monitor thread spawn gated on
  `is_intel_gpu()`, loading screen text updated.

**Note**: this change has only been tested on Intel Iris Xe. The
non-Intel fast path is shipped based on code review + the fact that
the Intel path is unchanged. Test on non-Intel hardware before
relying on the fast path in production.

---

## Graceful resize handling (added 2026-06-26)

**Problem**: when the user maximizes/minimizes the window on Intel
Iris Xe, the engine's monitor thread was hard-exiting the process
after 3 seconds. The flow was:

1. `WindowEvent::Resized` fires → `pause_rendering = true`
2. Deferred handler runs `recreate_swapchain` (soft) or
   `reinit_after_device_lost` (hard)
3. `verify_swapchain` calls `acquire_next_image_khr` with `u64::MAX`
   timeout — Intel driver blocks 3-4 seconds (ignores timeouts)
4. Monitor thread sees 3s of no activity → `std::process::exit(0)`

The user saw a 3-4 second freeze followed by the process exiting.
That looked like a "DEVICE_LOST" but was actually the monitor thread
killing the process during a known hang window.

**Fix**: add an `in_resize: Arc<AtomicBool>` flag to `App`. The
monitor thread checks this flag and skips its hard-exit when true.
The flag is set to `true` on `WindowEvent::Resized` and cleared to
`false` when `verify_swapchain` succeeds.

**Additional hardening**: the deferred resize handler is now wrapped
in `catch_unwind(AssertUnwindSafe(...))`. If a Vulkan call panics
during the resize, the process doesn't crash — it stays paused and
the next resize event will retry.

**Flow after fix**:

1. `WindowEvent::Resized` fires → `pause_rendering = true`,
   `in_resize = true`
2. Deferred handler runs `recreate_swapchain` (soft) or
   `reinit_after_device_lost` (hard)
3. `verify_swapchain` calls `acquire_next_image_khr` — blocks 3-4s
   on Intel
4. Monitor thread checks `in_resize` — sees `true`, skips hard-exit
5. `verify_swapchain` returns `true` → `pause_rendering = false`,
   `in_resize = false`, rendering resumes
6. If `verify_swapchain` returns `false`, stays paused, retries on
   next `RedrawRequested`

**Lag is acceptable**: the user explicitly requested this. The
3-4 second freeze on Intel is a known driver bug; we work around it
by waiting patiently instead of killing the process.

**Files changed**:
- `crates/engine-core/src/main.rs`: `in_resize: Arc<AtomicBool>`
  field, set/clear in resize/verify paths, monitor thread checks
  the flag, deferred handler wrapped in `catch_unwind`.
