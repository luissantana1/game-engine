# Intel Iris Xe Workarounds — Removal Guide

**Date**: 2026-06-26
**Purpose**: Document every Intel-specific workaround in the codebase so they can be safely removed when developing on a non-Intel GPU.

---

## Why these workarounds exist

The Intel Iris Xe driver (and older Intel iGPU drivers) has known bugs:

1. **`acquire_next_image_khr` ignores Vulkan timeouts** — can block 91+ seconds
2. **`device_wait_idle` returns `DEVICE_LOST` after window resize** — the device is genuinely lost
3. **Global driver lock** — when `acquire_next_image_khr` hangs, the main thread is never scheduled (no `recv_timeout` works)
4. **`device.destroy_*` on lost device → `0xC0000005` (STATUS_ACCESS_VIOLATION)** — cleanup crashes
5. **Secondary command buffers → `0xC000041D` (STATUS_INVALID_DEVICE_OBJECT_STATE)** — Intel-specific bug
6. **MSAA on swapchain images → `0xC000041D`** — Intel-specific bug
7. **Window resize → `DEVICE_LOST` → reinit cycle** — the broken resize path

These bugs are **driver-level**, not code bugs. NVIDIA and AMD Vulkan drivers don't have them.

---

## How to know if you can remove the workarounds

Run this command to check your GPU vendor:

```powershell
Get-WmiObject Win32_VideoController | Select-Object Name, DriverVersion
```

If the name contains **"NVIDIA"** or **"AMD"** or **"Radeon"** or **"GeForce"** or **"Quadro"** or **"Arc"** (Intel Arc is much better than Iris Xe), you can safely remove the workarounds.

If the name contains **"Intel(R) Iris(R) Xe"** or **"Intel(R) UHD"** or **"Intel(R) HD Graphics"**, keep the workarounds.

You can also check the vendor ID programmatically:

```powershell
# Intel: 0x8086
# NVIDIA: 0x10DE
# AMD: 0x1002
```

---

## Workarounds to remove (in order)

### 1. Non-resizable window

**File**: `crates/engine-core/src/main.rs:418-426`

**Current code**:
```rust
let mut window_attrs = Window::default_attributes()
    .with_title(window_title)
    .with_inner_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64))
    // Always non-resizable: the Intel Iris Xe driver has
    // broken resize handling that triggers DEVICE_LOST.
    // The maximize button is disabled. Use --full-screen
    // for borderless fullscreen instead.
    .with_resizable(false);
```

**To remove**: Delete the `.with_resizable(false)` line.

**To re-enable on Intel only** (if you want both):
```rust
let mut window_attrs = Window::default_attributes()
    .with_title(window_title)
    .with_inner_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64))
    .with_resizable(!is_intel); // or check gpu_name
```

**Test after removal**:
1. Run `cargo run --bin engine-core`
2. Manually maximize the window
3. Check the log — should NOT see `WARN: device_wait_idle failed: ... (device lost)`
4. Manually resize the window
5. Check the log — should NOT see `DEVICE_LOST`

---

### 2. MSAA disabled

**File**: `crates/rend3/src/renderer.rs:55-60`

**Current code**:
```rust
// When false, disables MSAA (workaround for Intel Iris Xe driver crash
// 0xC000041D on MSAA color attachment with swapchain images).
const MSAA_ENABLED: bool = false;
```

**To remove**: Change `const MSAA_ENABLED: bool = false;` to `const MSAA_ENABLED: bool = true;`

**Test after removal**:
1. Run `cargo run --bin engine-core`
2. Check the log for `[recreate] msaa_color: creating XxX VkImage`
3. If you see `0xC000041D` on startup, re-enable the workaround

---

### 3. Secondary command buffers disabled

**File**: `crates/rend3/src/renderer.rs:2473-2516` (and related)

**Current state**: The `record_secondary_command_buffers` function exists but is not called. The `secondary_command_buffers` field is allocated but unused. The function has `#[allow(dead_code)]`.

**To remove**:
1. Find the call site of `record_secondary_command_buffers` in `render_frame` (if any) and uncomment it
2. Remove the `#[allow(dead_code)]` from the function
3. Remove the `#[allow(dead_code)]` from the `secondary_command_buffers` field

**Test after removal**:
1. Run `cargo run --bin engine-core`
2. Check the log for any `0xC000041D` crashes
3. Compare FPS with and without secondary CBs (should be similar or better with CBs)

---

### 4. DEVICE_LOST hard-exit on Intel

**File**: `crates/rend3/src/renderer.rs:519-555`

**Current code**:
```rust
if !self.is_device_alive {
    if self.is_intel_gpu {
        eprintln!(
            "FATAL: DEVICE_LOST on Intel Iris Xe — hard-exiting..."
        );
        std::process::exit(0);
    } else {
        eprintln!(
            "FATAL: DEVICE_LOST on non-Intel GPU..."
        );
        self.is_fatal_failure = true;
    }
    ...
}
```

**To remove** (after confirming the new GPU works):
1. Replace the `if self.is_intel_gpu { ... } else { ... }` with just the non-Intel branch
2. Or remove the entire `if self.is_intel_gpu` check and let the reinit path run on all GPUs
3. Remove the `#[allow(dead_code)]` from `try_recover_from_device_lost` and `reinit_after_device_lost`

**Simplified code** (after removal):
```rust
if !self.is_device_alive {
    // DEVICE_LOST is a fatal hardware failure. No retry.
    eprintln!(
        "FATAL: DEVICE_LOST (vendor_id=0x{:04x}) — hardware failure, no recovery possible.",
        self.vendor_id
    );
    self.is_fatal_failure = true;
    return FrameResult { ... };
}
```

**Test after removal**:
1. Run `cargo run --bin engine-core`
2. Manually maximize the window (triggers DEVICE_LOST on broken drivers)
3. Check the log — should see reinit steps, not hard-exit
4. Confirm the engine continues running after reinit

---

### 5. Monitor thread (Intel-only)

**File**: `crates/engine-core/src/main.rs:1216-1245`

**Current code**:
```rust
let is_intel = app.renderer.as_ref()
    .map(|r| r.borrow().is_intel_gpu())
    .unwrap_or(false);
if is_intel {
    let monitor_last_activity = app.last_activity.clone();
    let monitor_in_resize = app.in_resize.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if monitor_in_resize.load(...) { continue; }
            ...
            if elapsed > std::time::Duration::from_secs(3) {
                std::process::exit(0);
            }
        }
    });
}
```

**To remove**:
1. Remove the entire `if is_intel { ... }` block
2. Remove the `is_intel` variable
3. Remove the `last_activity` and `in_resize` fields from `App` (if no other code uses them)
4. Remove the `*self.last_activity.write().unwrap() = Instant::now();` line in `RedrawRequested`

**Test after removal**:
1. Run `cargo run --bin engine-core`
2. The engine should run normally without the monitor thread

---

### 6. `in_resize` flag (Intel-specific workaround)

**File**: `crates/engine-core/src/main.rs:103-110` (field), `722` (set), `834` (cleared), `1010` (cleared)

**Current state**: The `in_resize: Arc<AtomicBool>` flag is used to gate the monitor thread during resize.

**To remove**:
1. Remove the `in_resize` field from `App`
2. Remove the `self.in_resize.store(true, ...)` in the `WindowEvent::Resized` handler
3. Remove the `self.in_resize.store(false, ...)` in the deferred handler and `verify_swapchain` block
4. Remove the `let monitor_in_resize = app.in_resize.clone();` in the monitor thread

**Note**: This is tied to the monitor thread. If you remove the monitor thread, you can also remove this.

---

### 7. Loading screen (already removed)

**Status**: The loading screen was removed in commit `73eaa65`. The sync check that was in the loading screen was moved to `Renderer::new()` and then removed in commit `f1a060d` (it was causing freezes).

**No action needed**.

---

### 8. Debug instrumentation (timestamps)

**File**: `crates/rend3/src/renderer.rs` (many places)

**Current state**: Timestamps like `eprintln!("DEBUG: render_frame: wait_for_fences took {:.3}s", ...)` are sprinkled throughout the code.

**To remove** (optional, for production):
1. Remove all `eprintln!("DEBUG: ...")` lines
2. Remove the `Instant::now()` variables that are only used for these debug lines
3. Keep the `Instant` import if it's used elsewhere

**Note**: The debug instrumentation is harmless and useful for future debugging. Consider keeping it.

---

## Quick reference: what to keep vs remove

| Workaround | File | Line | Keep on Intel? | Remove on non-Intel? |
|---|---|---|---|---|
| Non-resizable window | `main.rs` | 425 | ✅ Yes | ✅ Yes |
| MSAA disabled | `renderer.rs` | 60 | ✅ Yes | ✅ Yes (set to true) |
| Secondary CBs disabled | `renderer.rs` | 2473+ | ✅ Yes | ✅ Yes (uncomment call) |
| DEVICE_LOST hard-exit | `renderer.rs` | 530-535 | ✅ Yes | ✅ Yes (use reinit path) |
| Monitor thread (Intel-only) | `main.rs` | 1216-1245 | ✅ Yes | ✅ Yes |
| `in_resize` flag | `main.rs` | 103 | ✅ Yes | ✅ Yes (with monitor thread) |
| Debug timestamps | `renderer.rs` | many | ⚠️ Optional | ⚠️ Optional |

---

## Step-by-step removal plan

When you confirm your new GPU is not Intel Iris Xe (e.g., NVIDIA, AMD, or Intel Arc):

### Step 1: Verify the new GPU
```powershell
Get-WmiObject Win32_VideoController | Select-Object Name, DriverVersion
```

### Step 2: Test the engine as-is
```bash
cargo run --bin engine-core
```
Should work without freezes. If it freezes, your new GPU has similar issues — keep the workarounds.

### Step 3: Re-enable MSAA
Edit `crates/rend3/src/renderer.rs:60`:
```rust
const MSAA_ENABLED: bool = true;
```
Test:
```bash
cargo run --bin engine-core
```

### Step 4: Re-enable window resizing
Edit `crates/engine-core/src/main.rs:425` and delete the `.with_resizable(false)` line.
Test:
```bash
cargo run --bin engine-core
# Manually maximize the window
```

### Step 5: Re-enable the reinit path
Edit `crates/rend3/src/renderer.rs:519-555` to use the reinit path on all GPUs (not just non-Intel).
Test:
```bash
cargo run --bin engine-core
# Manually maximize the window
```

### Step 6: Remove the monitor thread
Edit `crates/engine-core/src/main.rs:1216-1245` to remove the entire `if is_intel { ... }` block.
Test:
```bash
cargo run --bin engine-core
```

### Step 7: (Optional) Re-enable secondary command buffers
Edit `crates/rend3/src/renderer.rs:2473+` to call `record_secondary_command_buffers` in `render_frame`. Remove the `#[allow(dead_code)]`.
Test:
```bash
cargo run --bin engine-core
```

### Step 8: (Optional) Remove debug timestamps
Edit `crates/rend3/src/renderer.rs` to remove all `eprintln!("DEBUG: ...")` lines.

---

## What to do if a removal causes issues

If removing a workaround causes crashes or freezes:

1. **Re-add the workaround** (git checkout the specific lines)
2. **Document the issue** in this file
3. **Open a GitHub issue** with the GPU model, driver version, and crash log

---

## Related documentation

- `specs/001-rollback-netcode-engine/troubleshooting.md` — full Intel driver bug history
- `specs/001-rollback-netcode-engine/vulkanalia-chapter-status.md` — ch 34 (MSAA) and ch 37 (secondary CBs) status
- `specs/005-animation-system/spec-animation-system.md` — animation system (not Intel-specific)
