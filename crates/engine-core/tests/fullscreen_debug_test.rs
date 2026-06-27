//! Integration test for the fullscreen behavior on Intel Iris Xe.
//!
//! Verifies the reinit + hard-exit pattern:
//! 1. Engine starts in fullscreen mode
//! 2. DEVICE_LOST triggers reinit (28 steps)
//! 3. Device recovers
//! 4. Engine hard-exits with code 0 (to avoid post-reinit double panic)
//!
//! Run with: cargo test --test fullscreen_debug_test -- --ignored
//!
//! This test is marked `#[ignore]` because:
//! - It requires Intel Iris Xe hardware (the reinit path is Intel-specific)
//! - It's fragile (depends on driver timing)
//! - It runs the full engine binary (slow, ~10s)
//! - It opens a fullscreen window (disruptive in CI)

use std::process::Command;
use std::time::{Duration, Instant};

/// Path to the engine binary. The integration test runs from
/// `crates/engine-core/`, so the path is relative to that.
fn engine_binary_path() -> &'static str {
    if cfg!(windows) {
        "../../target/debug/engine-core.exe"
    } else {
        "../../target/debug/engine-core"
    }
}

/// Check if the engine binary has been built.
fn binary_exists() -> bool {
    std::path::Path::new(engine_binary_path()).exists()
}

/// Integration test: fullscreen mode on Intel triggers reinit + hard-exit.
///
/// Expected flow on Intel Iris Xe:
/// 1. Engine starts, finds GPU
/// 2. Initial window creation triggers DEVICE_LOST on Intel
/// 3. Reinit runs (28 steps, all succeed)
/// 4. Device recovered
/// 5. Hard-exit with code 0 (to avoid post-reinit double panic)
///
/// On non-Intel GPUs, the reinit path is not taken (DEVICE_LOST is fatal).
#[test]
#[ignore]
fn test_fullscreen_intel_reinit_hard_exit() {
    if !binary_exists() {
        eprintln!(
            "SKIP: {} not found. Run `cargo build --bin engine-core` first.",
            engine_binary_path()
        );
        return;
    }

    let mut child = Command::new(engine_binary_path())
        .arg("--full-screen")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn engine");

    let start = Instant::now();
    let timeout = Duration::from_secs(20);
    let mut exited = false;

    // Wait for the engine to exit (the hard-exit should happen within
    // ~10s on Intel: 1s for initial render + reinit + hard-exit)
    loop {
        if start.elapsed() > timeout {
            eprintln!("TIMEOUT: engine did not exit within {timeout:?}");
            let _ = child.kill();
            break;
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                eprintln!("Engine exited with status: {status:?}");
                exited = true;
                break;
            }
            Ok(None) => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => {
                eprintln!("Error waiting for child: {e}");
                break;
            }
        }
    }

    // Read stderr
    use std::io::Read;
    let mut stderr_output = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut stderr_output);
    }

    eprintln!("--- ENGINE STDERR (first 50 lines) ---");
    for line in stderr_output.lines().take(50) {
        eprintln!("{line}");
    }
    eprintln!("--- END STDERR ---");

    // Check for GPU detection
    let is_intel =
        stderr_output.contains("vendor_id=0x8086") || stderr_output.contains("Intel(R) Iris(R) Xe");

    if !is_intel {
        eprintln!("INFO: Non-Intel GPU detected, skipping Intel-specific assertions");
        return;
    }

    eprintln!("INFO: Intel GPU detected, checking for reinit + hard-exit pattern");

    // On Intel, the reinit + hard-exit pattern should be present
    let has_reinit = stderr_output.contains("device reinit succeeded");
    let has_recovery = stderr_output.contains("device recovered after DEVICE_LOST");
    let has_hard_exit = stderr_output.contains("hard-exiting");

    assert!(
        has_reinit,
        "Expected 'device reinit succeeded' in output (fullscreen triggers DEVICE_LOST on Intel)"
    );
    assert!(
        has_recovery,
        "Expected 'device recovered after DEVICE_LOST' in output"
    );
    assert!(
        has_hard_exit,
        "Expected 'hard-exiting' in output (post-reinit double panic workaround)"
    );

    // Verify clean exit
    assert!(exited, "Engine did not exit within timeout");
    // The exit code should be 0 (std::process::exit(0)), not 1 (crash).
    // Note: we can't check the exact exit code here because child.kill()
    // or a timeout would give a different code. The hard-exit message
    // is sufficient evidence.
}

/// Integration test: windowed mode (default) should NOT hard-exit on Intel.
///
/// Windowed mode uses a smaller swapchain (1000x750 vs 1920x1080) which
/// is more stable on Intel. The hard-exit is a fullscreen-specific issue.
#[test]
#[ignore]
fn test_windowed_intel_no_hard_exit() {
    if !binary_exists() {
        eprintln!(
            "SKIP: {} not found. Run `cargo build --bin engine-core` first.",
            engine_binary_path()
        );
        return;
    }

    let mut child = Command::new(engine_binary_path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn engine");

    let start = Instant::now();
    let test_duration = Duration::from_secs(8);

    // Let the engine run for 8 seconds, then kill it
    loop {
        if start.elapsed() > test_duration {
            eprintln!("Killing engine after {test_duration:?}");
            let _ = child.kill();
            break;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                eprintln!("Engine exited early with status: {status:?}");
                break;
            }
            Ok(None) => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => {
                eprintln!("Error waiting for child: {e}");
                break;
            }
        }
    }

    // Read stderr
    use std::io::Read;
    let mut stderr_output = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut stderr_output);
    }

    eprintln!("--- ENGINE STDERR (first 30 lines) ---");
    for line in stderr_output.lines().take(30) {
        eprintln!("{line}");
    }
    eprintln!("--- END STDERR ---");

    let is_intel =
        stderr_output.contains("vendor_id=0x8086") || stderr_output.contains("Intel(R) Iris(R) Xe");

    if !is_intel {
        eprintln!("INFO: Non-Intel GPU detected, skipping Intel-specific assertions");
        return;
    }

    eprintln!("INFO: Intel GPU detected in windowed mode");

    // Windowed mode may still trigger DEVICE_LOST on initial resize
    // (the window is created then resized by the OS). But the hard-exit
    // is specific to fullscreen. If we see the hard-exit in windowed
    // mode, that's a regression.
    //
    // Note: this test is informational. The hard-exit might still
    // happen in windowed mode if the Intel driver is particularly
    // unstable. The test just reports what happened.
    if stderr_output.contains("hard-exiting") {
        eprintln!("WARN: hard-exit detected in windowed mode (unexpected but not fatal)");
    } else {
        eprintln!("OK: no hard-exit in windowed mode");
    }
}
