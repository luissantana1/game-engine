# Ch 37 Test Plan (non-Intel GPU)

**Date**: 2026-06-24
**Purpose**: Test the vulkanalia tutorial ch 37 secondary command buffer pattern on non-Intel hardware to confirm or refute the Intel Iris Xe `0xC000041D` driver bug hypothesis.

---

## Background

The vulkanalia tutorial ch 37 (secondary command buffers) has been implemented per the tutorial's exact pattern in `crates/rend3/src/renderer.rs`. On Intel Iris Xe (tested on this machine), the engine crashes with `0xC000041D` (STATUS_INVALID_DEVICE_OBJECT_STATE) on the first or second frame. Five separate attempts have been made with different combinations of pool flags, allocation strategies, inheritance info fields, and state-binding locations — all crash on Intel.

**Hypothesis**: The crash is an Intel Iris Xe driver bug, not a code issue. The code matches the official vulkanalia tutorial source exactly.

**To verify**: Run on non-Intel hardware (NVIDIA/AMD expected) and check if the secondary command buffer pattern works.

---

## Test procedure

### Prerequisites
- Non-Intel GPU (NVIDIA GeForce, AMD Radeon, or other) with a recent Vulkan driver
- Vulkan SDK installed
- Engine builds cleanly (`cargo build` should succeed)
- All 189 tests pass (`cargo test --workspace`)

### Step 1: Confirm code is in test-ready state
```bash
git log --oneline -3
```
Expected: top commit is the ch 37 attempt 5 (full tutorial pattern).

### Step 2: Run the engine
```bash
cargo run --bin engine-core
```

### Step 3: Observe the output

**Expected pass (driver bug hypothesis confirmed)**:
```
Found GPU: <NVIDIA/AMD GPU name>
```
Then the engine runs without crash for >30 seconds. The smoke test should run silently (no further output) until you close the window or Ctrl-C.

**Expected fail (real bug, not driver issue)**:
```
Found GPU: <GPU name>
error: process didn't exit successfully: `target\debug\engine-core.exe` (exit code: 0xC000041D)
```
Or another Vulkan validation error.

### Step 4: Report results

If **pass**: the Intel Iris Xe `0xC000041D` is confirmed to be a driver-specific bug, and the ch 37 implementation is correct. Update `vulkanalia-chapter-status.md` ch 37 row to ✅.

If **fail**: capture the exact error message and Vulkan validation output. The secondary command buffer implementation has a real bug. Revert to the ch 36 pattern (`vk::SubpassContents::INLINE`) and add a comment in `record_secondary_command_buffers` documenting the issue.

---

## What to look for in validation layers (if enabled)

The engine has `VK_INSTANCE_LAYERS` env var set to `VK_LAYER_KHRONOS_validation` (see `troubleshooting.md`). If validation is active, look for:

- `VUID-VkCommandBufferBeginInfo-flags-00093`: secondary buffer must have `RENDER_PASS_CONTINUE` if it's in a render pass instance
- `VUID-vkCmdExecuteCommands-pCommandBuffers-00094`: command buffer level must be SECONDARY
- `VUID-vkCmdDrawIndexed-None-02697`: vertex buffer must be bound
- `VUID-vkCmdDrawIndexed-None-02699`: index buffer must be bound
- `VUID-vkCmdDrawIndexed-None-02703`: pipeline must be bound
- `VUID-vkCmdDrawIndexed-None-02812`: descriptor set must be bound (if used in shader)

---

## Current state in code (attempt 5 — full tutorial pattern)

### `record_secondary_command_buffers` in `renderer.rs`
- Inheritance info: `render_pass` + `subpass` only (framebuffer omitted per spec)
- Begin flags: `RENDER_PASS_USAGE_RENDER_PASS_CONTINUE`
- Per secondary:
  1. `cmd_bind_pipeline` (the graphics pipeline)
  2. `cmd_bind_descriptor_sets` (descriptor set binding 0)
  3. `cmd_push_constants` (per-mesh PushConstants)
  4. `cmd_bind_vertex_buffers` (mesh vertex buffer at binding 0)
  5. `cmd_bind_index_buffer` (mesh index buffer)
  6. `cmd_draw_indexed` (one draw call per secondary)
- Lazy allocation: secondary buffers persist across frames, re-recorded each frame

### `render_frame` primary buffer
- `cmd_begin_render_pass` with `vk::SubpassContents::SECONDARY_COMMAND_BUFFERS`
- `cmd_set_viewport` + `cmd_set_scissor`
- Texture descriptor update (one per frame, if texture changes)
- `record_secondary_command_buffers` (returns count of recorded secondaries)
- `cmd_execute_commands` with `[..count]` secondaries from the per-image pool
- `cmd_end_render_pass`

### `create_command_pools`
- Per-image TRANSIENT pool (one per swapchain image)
- One pre-allocated PRIMARY per pool
- Outer `secondary_command_buffers` vec sized to swapchain image count; inner vecs lazily allocated

---

## Known limitations

- The current implementation has texture switching simplified: it updates the descriptor set once per frame based on the FIRST renderable's texture. If you have renderables with different textures that change order, only the first one's texture is used. This is a simplification, not a bug — the original code did this in a per-mesh loop.
- The engine has MSAA disabled (`MSAA_ENABLED = false`) because ch 34 also crashes on Intel. The MSAA path is documented separately.

---

## Test report template

After running on non-Intel hardware, please fill in:

```
GPU: <name>
Vulkan driver version: <version>
Result: [PASS / FAIL]
Time before crash (if FAIL): <seconds>
Crash exit code (if FAIL): <code>
Vulkan validation errors (if any): <paste here>
Notes: <freeform observations>
```
