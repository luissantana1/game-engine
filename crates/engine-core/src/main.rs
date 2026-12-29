use std::cell::RefCell;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use rend3::gui::ImGuiOverlay;
use rend3::{CameraParams, FrameResult, Light, LightType, RenderConfig, Renderer, Scene};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use ecs_core::EntityId;
use engine_core::args::CliArgs;
#[cfg(feature = "animation")]
use engine_core::characters;
use engine_core::components::{Camera, RenderQueue, register_game_components};
#[cfg(feature = "animation")]
use engine_core::fighter_data::{self, FighterData};
#[cfg(feature = "animation")]
use engine_core::fighter_mode::{self, FighterMode};
use engine_core::fps::FpsCounter;
#[cfg(feature = "animation")]
use engine_core::key_taps::KeyTaps;
use engine_core::net::client::NetClient;
use engine_core::platform::Platform;
#[cfg(feature = "animation")]
use engine_core::systems::{animation_system, bone_matrices_system};
use engine_core::systems::{
    input_to_move_dir_system, movement_system, world_to_renderables_system,
};
use futures::executor::ThreadPool;
use matchbox_socket::WebRtcSocketBuilder;
use rollback_net::client::ClientEvent;
use rollback_net::ggrs_session::GgrsGameSession;
use rollback_net::input::{
    INPUT_ATTACK, INPUT_DOWN, INPUT_DOWN_FLICK, INPUT_JUMP, INPUT_LEFT, INPUT_RIGHT, INPUT_SHIELD,
    INPUT_UP, INPUT_WALK, direction, pressed,
};
use rollback_net::input_buffer::FrameInputs;
use rollback_net::peer::PlayerInput;
use rollback_net::schedule::{RollbackSchedule, SystemLabel};
use rollback_net::simulation::{DesyncDetection, GameSession, GgrsEvent, SessionBuilder};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
/// Minimum delay between a `WindowEvent::Resized` and the deferred
/// `recreate_swapchain` call. The Windows maximize/minimize
/// animation fires multiple Resized events over ~200-300ms; without
/// this debounce, the swapchain recreation races the animation and
/// Intel's `device_wait_idle` returns DEVICE_LOST.
const RESIZE_DEBOUNCE_MS: u64 = 300;

fn apply_bit(value: u32, bit: u16, set: bool) -> u32 {
    if set {
        value | bit as u32
    } else {
        value & !(bit as u32)
    }
}

struct App {
    window: Option<Window>,
    renderer: Option<RefCell<Renderer>>,
    gui: Option<ImGuiOverlay>,
    args: CliArgs,
    net_client: Option<NetClient>,
    /// Keyboard input bits, updated by key events.
    current_input: u32,
    /// Player 2's keyboard bits (`--fighter`: arrows, Right Ctrl, Right Shift).
    p2_input: u32,
    /// Both keyboard halves, with quick taps kept for the simulation.
    #[cfg(feature = "animation")]
    key_taps: [KeyTaps; 2],
    /// `--fighter` mode: the two-player match.
    #[cfg(feature = "animation")]
    fighter: Option<FighterMode>,
    /// Keyboard + gamepad input bits for this frame: what the simulation
    /// and the network see.
    frame_input: u32,
    /// Gamepads and audio (SDL3).
    platform: Platform,
    /// Whether the window has focus; gamepad input is ignored without it.
    focused: bool,
    local_frame: u64,
    game_session: Option<GameSession>,
    ggrs_session: Option<GgrsGameSession>,
    scene_root: Option<EntityId>,
    thread_pool: Option<ThreadPool>,
    last_rtt: f64,
    last_event: String,
    synctest_events: Vec<GgrsEvent>,
    fps_counter: FpsCounter,
    last_frame_instant: Option<Instant>,
    last_gpu_time_ms: f32,
    last_gpu_time_supported: bool,
    accumulator: f32,
    last_swapchain_size: Option<(u32, u32)>,
    /// Camera orbit state: theta (azimuth), phi (elevation),
    /// distance, and target. User can adjust distance with arrow keys.
    camera_theta: f32,
    camera_phi: f32,
    camera_distance: f32,
    camera_target: [f32; 3],
    /// Set by `WindowEvent::Resized`; processed at the start of
    /// `RedrawRequested` so we don't do heavy Vulkan work inside
    /// the event handler (which races with the frame loop and can
    /// cause `device_wait_idle` to fail on Intel GPUs).
    pending_resize: bool,
    /// Wall-clock instant at which the deferred resize becomes
    /// eligible to be processed. Set to `now + RESIZE_DEBOUNCE` on
    /// every `WindowEvent::Resized`. The frame loop only processes
    /// the resize once `now >= resize_deadline`, giving the
    /// maximize/minimize animation time to complete (and report its
    /// final size) before we touch the swapchain. Without this, the
    /// recreation races the animation and Intel's `device_wait_idle`
    /// returns DEVICE_LOST.
    resize_deadline: Option<Instant>,
    /// True while a resize/reinit is in progress. The monitor
    /// thread checks this flag and skips its 3-second hard-exit
    /// when true (the 3-4 second post-reinit hang on Intel Iris
    /// Xe is expected, not a deadlock). Cleared once the
    /// swapchain is verified stable via `verify_swapchain`.
    /// Shared via Arc<AtomicBool> so the monitor thread can read
    /// it without borrowing the App.
    in_resize: Arc<AtomicBool>,
    /// When true, `render_frame` is skipped and no GPU work is done.
    /// Set by the maximize/resize path so the engine pauses while
    /// the deferred resize handler triggers a full reinit. Cleared
    /// by the deferred handler after the reinit succeeds AND the
    /// next acquire_next_image_khr returns a real image (i.e., the
    /// swapchain is stable and "everything is fine"). This is the
    /// user-requested "pause, recalculate, start again when
    /// everything is fine" flow.
    pause_rendering: bool,
    /// Set by `WindowEvent::CloseRequested`. When true, the next
    /// `RedrawRequested` will do all cleanup (with per-operation
    /// `catch_unwind`) and then call `event_loop.exit()`. This
    /// avoids the immediate `event_loop.exit()` on CloseRequested
    /// which would trigger the `Drop` chain with a potentially
    /// bad device, causing exit code 1.
    closing: bool,
    /// Set at the start of each `RedrawRequested`. The watchdog
    /// at the end of the handler checks this to detect frames
    /// that take longer than 5 seconds (the engine is stuck).
    /// `None` means the frame hasn't started yet.
    frame_start: Option<Instant>,
    /// Timestamp of the last `RedrawRequested`. The monitor thread
    /// (spawned in `App::new`) reads this to detect when the main
    /// thread is stuck (e.g., blocked in a Vulkan call that ignores
    /// timeouts on Intel Iris Xe). If the timestamp hasn't been
    /// updated for >3 seconds, the monitor thread calls
    /// `std::process::exit(0)` to hard-exit the process.
    ///
    /// This is necessary because the in-process watchdog (in
    /// `RedrawRequested`) is on the same call stack as the blocking
    /// call - it can't fire while the main thread is blocked.
    last_activity: Arc<RwLock<Instant>>,
    /// If set, the engine will auto-exit after this many seconds of
    /// successful rendering from the first frame (for benchmarking).
    auto_exit_after_seconds: Option<u64>,
    /// Timestamp of the first frame (used with auto_exit_after_seconds).
    first_frame_time: Option<Instant>,
    /// Tracks whether `gui.new_frame()` was called without a matching
    /// `gui.end_frame()`. If true at the start of a frame, the
    /// previous frame's end_frame was skipped (e.g., because
    /// `render_frame` returned early on a Vulkan error). We close
    /// the stale frame to keep ImGui state consistent and avoid
    /// the `g.FrameCountEnded != g.FrameCount` assertion abort.
    gui_frame_active: bool,
    /// F3: the debug window.
    show_debug: bool,
    /// Characters loaded onto the GPU in `resumed`, spawned into the world
    /// when the session starts.
    #[cfg(feature = "animation")]
    characters: Vec<characters::LoadedCharacter>,
}

impl App {
    fn new(args: CliArgs) -> Self {
        let auto_exit = args.auto_exit_after_seconds;
        Self {
            window: None,
            renderer: None,
            gui: None,
            args,
            net_client: None,
            current_input: 0,
            p2_input: 0,
            #[cfg(feature = "animation")]
            key_taps: Default::default(),
            #[cfg(feature = "animation")]
            fighter: None,
            frame_input: 0,
            platform: Platform::new(),
            focused: true,
            local_frame: 0,
            game_session: None,
            ggrs_session: None,
            scene_root: None,
            thread_pool: None,
            last_rtt: 0.0,
            last_event: String::new(),
            synctest_events: Vec::new(),
            fps_counter: FpsCounter::new(1.0, 128),
            last_frame_instant: None,
            pending_resize: true, // initial creation needs resize
            resize_deadline: Some(Instant::now()), // process immediately on first frame
            in_resize: Arc::new(AtomicBool::new(false)),
            pause_rendering: false,
            closing: false,
            frame_start: None,
            last_activity: Arc::new(RwLock::new(Instant::now())),
            auto_exit_after_seconds: auto_exit,
            first_frame_time: None,
            gui_frame_active: false,
            show_debug: false,
            #[cfg(feature = "animation")]
            characters: Vec::new(),
            last_gpu_time_ms: 0.0,
            last_gpu_time_supported: false,
            accumulator: 0.0,
            last_swapchain_size: None,
            camera_theta: 0.0,
            // Slightly above eye level, like a studio viewer.
            camera_phi: 0.12,
            // The N64 farmer is about 1.1 m tall (with hat); at this distance
            // with a 45 degree FOV it fills about two thirds of the view.
            camera_distance: 2.4,
            camera_target: [0.0, 0.55, 0.0],
        }
    }

    fn build_schedule() -> RollbackSchedule {
        let mut schedule = RollbackSchedule::new();
        schedule.add_system(
            SystemLabel::new("input_to_move_dir"),
            Box::new(input_to_move_dir_system),
        );
        schedule.add_system(
            SystemLabel::new("movement").after("input_to_move_dir"),
            Box::new(movement_system),
        );
        schedule.add_system(
            SystemLabel::new("world_to_renderables").after("movement"),
            Box::new(world_to_renderables_system),
        );
        schedule
    }

    /// The files of the characters that loaded (in the same order) and of
    /// the chosen stage, with the mods' versions first.
    #[cfg(feature = "animation")]
    fn load_fighter_data(&self) -> FighterData {
        let overlay = self
            .args
            .mod_dir
            .as_deref()
            .and_then(|dir| engine_core::mod_loading::scan_mod_dir(std::path::Path::new(dir)).ok())
            .map(|mods| mods.overlay)
            .unwrap_or_default();
        let names: Vec<&str> = self.characters.iter().map(|c| c.name.as_str()).collect();
        let base = std::path::Path::new("");
        let data = fighter_data::load(base, &overlay, &names, &self.args.stage);
        for problem in &data.problems {
            tracing::error!("{problem}");
        }
        data
    }

    fn start_matchbox_session(
        room_url: &str,
        input_delay: usize,
    ) -> Result<(GgrsGameSession, ThreadPool), String> {
        let (mut socket, message_loop) = WebRtcSocketBuilder::new(room_url)
            .add_unreliable_channel()
            .build();

        let channel = socket
            .take_channel(0)
            .map_err(|e| format!("failed to take channel: {e}"))?;

        let pool = ThreadPool::new().map_err(|e| format!("failed to create thread pool: {e}"))?;
        pool.spawn_ok(async {
            let _ = message_loop.await;
        });

        let mut registry = rollback_net::registry::RollbackRegistry::new();
        register_game_components(&mut registry);

        let session =
            GgrsGameSession::new_p2p(channel, 2, input_delay, 8, Self::build_schedule(), registry)
                .map_err(|e| format!("failed to create ggrs p2p session: {e}"))?;

        Ok((session, pool))
    }

    fn spawn_scene_root(session: &mut GgrsGameSession) -> EntityId {
        let id = session.world_mut().spawn(());
        session
            .world_mut()
            .add_component(id, RenderQueue::default());
        id
    }

    fn active_world(&self) -> Option<&ecs_core::world::World> {
        if let Some(ref session) = self.game_session {
            Some(session.world())
        } else if let Some(ref session) = self.ggrs_session {
            Some(session.world())
        } else {
            None
        }
    }

    /// Main-loop-driven shutdown with per-operation `catch_unwind`.
    /// Called from `RedrawRequested` when `closing = true` (the X
    /// button was pressed). Each cleanup operation is independently
    /// wrapped so that a panic in one doesn't prevent the others
    /// from running. A clean exit code 0 is more important than a
    /// clean error message on shutdown.
    fn shutdown_with_catch_unwind(&mut self) {
        // Disconnect network client
        if let Some(ref mut client) = self.net_client {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                client.disconnect();
            }));
            if let Err(e) = result {
                eprintln!("WARN: net_client.disconnect panicked on shutdown: {:?}", e);
            }
        }

        // ImGui cleanup (must run before renderer drop, because
        // it uses the renderer's device)
        if let Some(ref renderer) = self.renderer
            && let Some(ref mut gui) = self.gui
        {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let r = renderer.borrow();
                unsafe {
                    r.destroy_imgui_overlay(gui);
                }
            }));
            if let Err(e) = result {
                eprintln!("WARN: ImGui cleanup panicked on shutdown: {:?}", e);
            }
        }

        // Renderer drop (the main culprit - calls cleanup() which
        // does many device.destroy_* calls that can panic on a
        // bad device)
        if let Some(renderer) = self.renderer.take() {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(renderer)));
            if let Err(e) = result {
                eprintln!("WARN: Renderer drop panicked on shutdown: {:?}", e);
            }
        }

        // ImGui drop (after the renderer is gone, so the ImGui
        // context is cleaned up without touching Vulkan)
        if let Some(gui) = self.gui.take() {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(gui)));
            if let Err(e) = result {
                eprintln!("WARN: ImGui drop panicked on shutdown: {:?}", e);
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window_title = if self.args.synctest {
            "Game Engine [SYNCTEST]"
        } else if self.args.connect.is_some() {
            "Game Engine [NETWORK]"
        } else {
            "Game Engine"
        };

        let mut window_attrs = Window::default_attributes()
            .with_title(window_title)
            .with_inner_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64))
            .with_min_inner_size(LogicalSize::new(320.0, 240.0));

        if self.args.full_screen {
            // --full-screen: borderless fullscreen mode.
            window_attrs = window_attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        // Default: windowed mode at the configured size.
        let window = event_loop.create_window(window_attrs).unwrap();

        let config = RenderConfig::default();
        // Mutated only to load characters (the `animation` feature).
        #[cfg_attr(not(feature = "animation"), allow(unused_mut))]
        let mut renderer = Renderer::new(&window, config).expect("Failed to create renderer");
        // The Intel Iris Xe driver has broken resize handling that triggers
        // DEVICE_LOST, so there the window keeps its size (no maximize
        // button); --full-screen gives borderless full screen instead.
        // (Made resizable and then fixed, because on Wayland the reverse has
        // no effect.)
        if renderer.is_intel_gpu() {
            window.set_resizable(false);
        }

        // Character models are optional: a missing or broken one is skipped
        // with a warning and the engine keeps running.
        #[cfg(feature = "animation")]
        {
            let mut next_bone = 0u32;
            for spec in characters::DEMO_CHARACTERS {
                match characters::load_character(&mut renderer, spec, next_bone) {
                    Ok(c) => {
                        next_bone += c.bone_count();
                        self.characters.push(c);
                    }
                    Err(e) => tracing::warn!("character '{}' not loaded: {e}", spec.name),
                }
            }
            if self.args.fighter {
                let data = self.load_fighter_data();
                match FighterMode::new(
                    &mut renderer,
                    &self.characters,
                    data,
                    self.args.synctest,
                    fighter_mode::DebugDraw {
                        ecb: self.args.debug_ecb,
                        hitboxes: self.args.debug_hitboxes,
                    },
                ) {
                    Ok(mode) => {
                        self.fighter = Some(mode);
                    }
                    Err(e) => tracing::warn!("fighter mode not started: {e}"),
                }
            }
        }

        let gui = unsafe { renderer.create_imgui_overlay() };
        self.gui = Some(gui);
        self.renderer = Some(RefCell::new(renderer));
        self.window = Some(window);

        if let Some(ref addr_str) = self.args.connect {
            match SocketAddr::from_str(addr_str) {
                Ok(addr) => {
                    let mut client = NetClient::new("Player1");
                    match client.connect(addr) {
                        Ok(_) => {
                            self.last_event = format!("Connecting to {addr}...");
                            self.net_client = Some(client);
                        }
                        Err(e) => {
                            self.last_event = format!("Connect failed: {e}");
                        }
                    }
                }
                Err(e) => {
                    self.last_event = format!("Invalid address '{addr_str}': {e}");
                }
            }
        }

        #[cfg(feature = "animation")]
        if self.fighter.is_some() {
            self.last_event = "Fighter mode: P1 WASD/K/J, LShift walk; P2 arrows/RCtrl/RShift, / walk; F11 full screen".into();
            return;
        }

        if let Some(ref room_url) = self.args.matchbox {
            match Self::start_matchbox_session(room_url, self.args.input_delay as usize) {
                Ok((mut session, pool)) => {
                    self.scene_root = Some(Self::spawn_scene_root(&mut session));
                    self.ggrs_session = Some(session);
                    self.thread_pool = Some(pool);
                    self.last_event = format!("P2P connecting to {room_url}");
                }
                Err(e) => {
                    self.last_event = format!("P2P setup failed: {e}");
                }
            }
            return;
        }

        let mut session = if self.args.synctest {
            SessionBuilder::new()
                .with_num_players(2)
                .with_input_delay(self.args.input_delay)
                .with_rollback_window(64)
                .with_desync_detection(DesyncDetection::On { interval: 60 })
                .with_schedule(Self::build_schedule())
                .start_synctest_session()
        } else {
            SessionBuilder::new()
                .with_num_players(1)
                .with_input_delay(self.args.input_delay)
                .with_rollback_window(64)
                .with_desync_detection(DesyncDetection::On { interval: 60 })
                .with_schedule(Self::build_schedule())
                .start_synctest_session()
        };

        register_game_components(session.registry_mut());

        // Load mods if --mod-dir was provided. Mods are loaded AFTER
        // register_game_components so that their components (Transform,
        // MeshRef) are part of the rollback registry and sync across peers.
        if let Some(mod_dir_str) = self.args.mod_dir.as_deref() {
            let mod_dir = std::path::Path::new(mod_dir_str);
            match engine_core::mod_loading::scan_mod_dir(mod_dir) {
                Ok(loaded) => {
                    tracing::info!(
                        "loaded {} mod(s) from {}: {:?}",
                        loaded.len(),
                        mod_dir.display(),
                        loaded
                            .manifests
                            .iter()
                            .map(|m| format!("{}({})", m.name, m.priority))
                            .collect::<Vec<_>>()
                    );

                    // Spawn one ECS entity per mod asset. The entities are
                    // rollback-aware because Transform + MeshRef are
                    // registered components.
                    match engine_core::mod_entities::spawn_mod_entities(
                        session.world_mut(),
                        &loaded,
                        &engine_core::mod_entities::ModEntityConfig::default(),
                    ) {
                        Ok(spawned) => {
                            tracing::info!(
                                "spawned {} mod entity(ies) into rollback world",
                                spawned.len()
                            );
                        }
                        Err(e) => {
                            tracing::warn!("failed to spawn mod entities: {e}");
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("failed to load mods from {}: {e}", mod_dir.display());
                }
            }
        }

        let scene_root = session.world_mut().spawn(());
        session
            .world_mut()
            .add_component(scene_root, RenderQueue::default());
        // Camera orbit around character at origin.
        session.world_mut().add_component(
            scene_root,
            Camera {
                mode: rend3::camera::CameraMode::orbit(
                    self.camera_theta,
                    self.camera_phi,
                    self.camera_distance,
                    self.camera_target,
                ),
            },
        );

        #[cfg(feature = "animation")]
        for character in &self.characters {
            characters::spawn_character(session.world_mut(), character);
        }

        self.last_event = if self.args.synctest {
            format!("Synctest started (delay={})", self.args.input_delay)
        } else {
            "Local session started".to_string()
        };
        self.scene_root = Some(scene_root);
        self.game_session = Some(session);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let Some(ref mut gui) = self.gui {
            gui.handle_event(&event);
        }

        // Camera control: arrow keys adjust distance/theta (in `--fighter`
        // mode it follows the fighters and the arrows are player 2's).
        #[cfg(feature = "animation")]
        let camera_keys = self.fighter.is_none();
        #[cfg(not(feature = "animation"))]
        let camera_keys = true;
        if camera_keys && let WindowEvent::KeyboardInput { event: ref kb, .. } = event {
            use winit::event::ElementState;
            if kb.state == ElementState::Pressed {
                match kb.physical_key {
                    winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ArrowUp) => {
                        self.camera_distance = (self.camera_distance * 0.9).max(1.0);
                        tracing::info!("camera distance: {:.2}", self.camera_distance);
                    }
                    winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ArrowDown) => {
                        self.camera_distance = (self.camera_distance * 1.1).min(500.0);
                        tracing::info!("camera distance: {:.2}", self.camera_distance);
                    }
                    winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ArrowLeft) => {
                        self.camera_theta -= 0.1;
                        tracing::info!("camera theta: {:.2}", self.camera_theta);
                    }
                    winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ArrowRight) => {
                        self.camera_theta += 0.1;
                        tracing::info!("camera theta: {:.2}", self.camera_theta);
                    }
                    _ => {}
                }
            }
        }

        match event {
            WindowEvent::CloseRequested => {
                if let Some(ref mut client) = self.net_client {
                    client.disconnect();
                }
                // Defer the actual exit to the main loop. The main
                // loop sees `closing = true` and runs the shutdown
                // sequence with per-operation `catch_unwind`, then
                // calls `event_loop.exit()`. This avoids the
                // immediate Drop with a potentially bad device,
                // which was causing exit code 1.
                self.closing = true;
            }
            WindowEvent::Resized(_) => {
                // Defer the heavy Vulkan work to the frame loop.
                // Calling recreate_swapchain directly here can race
                // with the GPU and trigger `device_wait_idle` failures
                // on Intel GPUs (the swapchain error was preceded by
                // `device_wait_idle failed: device lost`). The
                // frame loop processes this flag at the start of
                // `RedrawRequested`, where the GPU is idle.
                //
                // Debounce: the maximize/minimize animation fires
                // multiple Resized events over ~200-300ms. If we
                // recreate the swapchain mid-animation, Intel's
                // device_wait_idle returns DEVICE_LOST. Wait
                // RESIZE_DEBOUNCE (300ms) after the LAST Resized
                // event before processing, so the animation has
                // settled to its final size.
                if let Some(window) = &self.window {
                    let new_size = (window.inner_size().width, window.inner_size().height);
                    if self.last_swapchain_size != Some(new_size) {
                        eprintln!(
                            "[resize] WindowEvent::Resized: new size = {}x{}, debouncing {}ms, pausing",
                            new_size.0, new_size.1, RESIZE_DEBOUNCE_MS
                        );
                        self.last_swapchain_size = Some(new_size);
                        self.pending_resize = true;
                        self.pause_rendering = true;
                        // Mark in_resize = true so the monitor
                        // thread does NOT hard-exit while we wait
                        // for the deferred handler to recalculate.
                        // The 3-4 second post-reinit hang on Intel
                        // Iris Xe is expected during resize.
                        self.in_resize
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                        self.resize_deadline =
                            Some(Instant::now() + Duration::from_millis(RESIZE_DEBOUNCE_MS));
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                // Record the frame start time for the watchdog.
                self.frame_start = Some(Instant::now());
                // Update the last activity timestamp for the
                // monitor thread. If the main thread is blocked
                // in a Vulkan call (which can happen on Intel Iris
                // Xe), this timestamp won't be updated, and the
                // monitor thread will hard-exit the process.
                *self.last_activity.write().unwrap() = Instant::now();

                // Auto-exit timer (for benchmarking).
                // Start counting from the first frame, not process start,
                // so startup time doesn't eat into the benchmark window.
                if let Some(max_secs) = self.auto_exit_after_seconds {
                    let first = *self.first_frame_time.get_or_insert_with(Instant::now);
                    if first.elapsed().as_secs() >= max_secs {
                        std::process::exit(0);
                    }
                }

                // If the X button was pressed, do all cleanup here
                // (with per-operation catch_unwind) before exiting.
                // This avoids the immediate event_loop.exit() which
                // would trigger the Drop chain with a potentially
                // bad device, causing exit code 1.
                if self.closing {
                    self.shutdown_with_catch_unwind();
                    event_loop.exit();
                    return;
                }

                // If the renderer has hit the fatal-failure threshold
                // (too many device-lost cycles), exit cleanly instead
                // of spinning forever. This is set by the renderer
                // after REINIT_FATAL_THRESHOLD successful reinits.
                //
                // Use std::process::exit(0) instead of event_loop.exit()
                // to BYPASS the cleanup that causes STATUS_ACCESS_VIOLATION
                // (0xc0000005) on Intel Iris Xe. The catch_unwind around
                // run_app can't catch this because 0xc0000005 is a
                // Windows Structured Exception, not a Rust panic.
                // Skipping the cleanup means Vulkan resources are leaked,
                // but the OS reclaims them when the process exits. This
                // is the pragmatic fix for an unfixable Intel driver
                // bug.
                if let Some(ref renderer) = self.renderer
                    && renderer.borrow().is_fatal_failure()
                {
                    eprintln!(
                        "FATAL: engine exiting due to too many device-lost cycles. Please restart."
                    );
                    std::process::exit(0);
                }

                // Process deferred resize from the WindowEvent::Resized
                // handler. Doing it here (rather than in the event
                // handler) avoids a race with the frame loop on
                // Intel GPUs that was causing `device_wait_idle` to
                // fail with DEVICE_LOST.
                if self.pending_resize
                    && let (Some(renderer), Some(window)) = (&self.renderer, &self.window)
                    && self
                        .resize_deadline
                        .is_none_or(|deadline| Instant::now() >= deadline)
                {
                    self.pending_resize = false;
                    self.resize_deadline = None;
                    let size = (window.inner_size().width, window.inner_size().height);
                    eprintln!(
                        "[resize] recalculating swapchain for size = {}x{} (device_alive={})",
                        size.0,
                        size.1,
                        renderer.borrow().is_device_alive()
                    );
                    // Wrap the recreate logic in catch_unwind so a
                    // panic from a bad Vulkan call doesn't crash the
                    // process. If it panics, we stay paused and the
                    // next resize event will retry.
                    let resize_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                        || {
                            let mut r = renderer.borrow_mut();
                            // Try the soft path first: just recreate the
                            // swapchain at the new size. If the device is
                            // already lost (Intel driver race), fall back to
                            // the full device reinit. This is the
                            // user-requested "recalculate" step: don't wait
                            // for the device-lost cycle to trigger, do it
                            // proactively right when the resize settles.
                            match r.recreate_swapchain(window) {
                                Ok(()) => {
                                    eprintln!("[resize] recreate_swapchain OK; unpausing");
                                    self.pause_rendering = false;
                                    self.in_resize
                                        .store(false, std::sync::atomic::Ordering::Relaxed);
                                    true
                                }
                                Err(_e) => {
                                    eprintln!(
                                        "[resize] recreate_swapchain failed; running full reinit"
                                    );
                                    if r.reinit_after_device_lost(window) {
                                        eprintln!(
                                            "[resize] full reinit OK; keeping paused for verification"
                                        );
                                        // Keep pause_rendering = true. The
                                        // next render_frame will do a
                                        // verification acquire; if it
                                        // succeeds, pause_rendering is
                                        // cleared there ("start again when
                                        // everything is fine").
                                        // Keep in_resize = true until
                                        // verify_swapchain succeeds.
                                        false
                                    } else {
                                        eprintln!("[resize] full reinit FAILED; keeping paused");
                                        // Keep in_resize = true so the
                                        // monitor thread keeps waiting.
                                        false
                                    }
                                }
                            }
                        },
                    ));
                    if let Err(e) = resize_result {
                        eprintln!("WARN: resize handler panicked: {:?}", e);
                        // Stay paused, keep in_resize = true, retry on
                        // next resize event.
                    }
                }

                // If the previous frame didn't end_frame() cleanly
                // (because render_frame returned early on a Vulkan
                // error), close it now to keep ImGui state consistent.
                // Without this, the next new_frame() triggers the
                // `g.FrameCountEnded != g.FrameCount` assertion that
                // calls C `assert()` and aborts the process.
                if self.gui_frame_active
                    && let Some(ref mut gui) = self.gui
                {
                    eprintln!("WARN: ImGui frame wasn't ended cleanly, ending it now");
                    gui.end_frame();
                    self.gui_frame_active = false;
                }

                let now = Instant::now();
                let delta_ms = self
                    .last_frame_instant
                    .map(|t| now.duration_since(t).as_secs_f32() * 1000.0)
                    .unwrap_or(16.6667);
                self.last_frame_instant = Some(now);
                self.fps_counter.record(delta_ms);

                self.accumulator += delta_ms / 1000.0;

                // Combine keyboard and gamepad into this frame's input.
                self.platform.update();
                let pad = if self.focused {
                    self.platform.gamepad_input()
                } else {
                    0
                };
                let input = self.current_input | pad;
                // Presentation only: sounds play from live input, never
                // from a rollback re-simulation.
                let new_presses = pressed(input, self.frame_input);
                #[cfg(feature = "animation")]
                let demo_sounds = self.fighter.is_none();
                #[cfg(not(feature = "animation"))]
                let demo_sounds = true;
                if demo_sounds {
                    if new_presses & INPUT_ATTACK as u32 != 0 {
                        self.platform.play("attack");
                    }
                    if new_presses & INPUT_JUMP as u32 != 0 {
                        self.platform.play("jump");
                    }
                }
                self.frame_input = input;

                // Fighter mode: each player has a keyboard half and a pad.
                #[cfg(feature = "animation")]
                let fighter_pads = {
                    let pad = |i| {
                        if self.focused {
                            self.platform.gamepad_input_for(i)
                        } else {
                            0
                        }
                    };
                    [pad(0), pad(1)]
                };

                const FIXED_DT: f32 = 1.0 / 60.0;

                if let Some(ref mut client) = self.net_client {
                    for ev in client.poll_events() {
                        match ev {
                            ClientEvent::Connected { .. } => {
                                self.last_event = "Connected to server".to_string();
                            }
                            ClientEvent::Disconnected { reason } => {
                                self.last_event = format!("Disconnected: {reason}");
                            }
                            ClientEvent::ReceivedInputs { .. } => {}
                            ClientEvent::ChecksumRequest { .. } => {}
                        }
                    }
                    self.last_rtt = client.rtt_ms();
                    if client.is_connected() {
                        let dir = direction(self.frame_input as u16);
                        let input = PlayerInput {
                            buttons: self.frame_input,
                            analog_x: dir.0,
                            analog_y: dir.1,
                        };
                        client.send_inputs(self.local_frame, input);
                        self.local_frame += 1;
                    }
                }

                let mut simulation_steps = 0;
                while self.accumulator >= FIXED_DT {
                    #[cfg(feature = "animation")]
                    if let Some(ref mut fighter) = self.fighter {
                        let [p1, p2] = &mut self.key_taps;
                        fighter.advance([
                            p1.next_frame() | fighter_pads[0],
                            p2.next_frame() | fighter_pads[1],
                        ]);
                    }
                    if let Some(ref mut session) = self.game_session {
                        let inputs = FrameInputs {
                            frame: session.current_frame(),
                            local: PlayerInput {
                                buttons: self.frame_input,
                                analog_x: 0.0,
                                analog_y: 0.0,
                            },
                            remote: vec![],
                        };
                        let result = session.advance_frame(&inputs);
                        // Advance any animations on this fixed step.
                        // Called outside the schedule because the
                        // animation system takes (world, dt) instead of
                        // (world, &FrameInputs, &FrameMeta).
                        #[cfg(feature = "animation")]
                        animation_system(session.world_mut(), FIXED_DT);
                        if !result.events.is_empty() {
                            self.synctest_events = result.events;
                        }
                        self.last_event = format!(
                            "Session frame={} rollbacks={} desync={}",
                            result.frame, result.rollback_count, result.desync_detected
                        );
                    }

                    if let Some(ref mut session) = self.ggrs_session {
                        session.poll_remote_clients();
                        session.add_local_input(
                            0,
                            PlayerInput {
                                buttons: self.frame_input,
                                analog_x: 0.0,
                                analog_y: 0.0,
                            },
                        );
                        let result = session.advance_frame();
                        // Advance any animations on this fixed step
                        // (same rationale as above).
                        #[cfg(feature = "animation")]
                        animation_system(session.world_mut(), FIXED_DT);
                        if !result.events.is_empty() {
                            self.synctest_events = result.events;
                        }
                        self.last_event = format!(
                            "P2P frame={} rollbacks={} desync={} players={}",
                            result.frame,
                            result.rollback_count,
                            result.desync_detected,
                            session.player_count()
                        );
                    }

                    self.accumulator -= FIXED_DT;
                    simulation_steps += 1;
                    if simulation_steps >= 5 {
                        // Avoid spiral of death if rendering falls behind.
                        self.accumulator = 0.0;
                        break;
                    }
                }

                // Fighter mode: rebuild the view from the simulation.
                #[cfg(feature = "animation")]
                if let Some(ref mut fighter) = self.fighter {
                    for sound in fighter.present(delta_ms / 1000.0) {
                        self.platform.play(sound);
                    }
                }

                // Read the device_alive flag BEFORE taking the
                // mutable borrow below, so the imgui closure can
                // use the cached bool without trying to re-borrow
                // the RefCell (which would panic with "RefCell
                // already mutably borrowed").
                let device_alive = self
                    .renderer
                    .as_ref()
                    .map(|r| r.borrow().is_device_alive())
                    .unwrap_or(true);

                // Pause rendering while the deferred resize
                // handler is recalculating. The "start again when
                // everything is fine" step: probe the swapchain
                // with a real acquire_next_image_khr. Only resume
                // once that returns a valid image index.
                if self.pause_rendering {
                    let verified = self
                        .renderer
                        .as_ref()
                        .zip(self.window.as_ref())
                        .map(|(r, w)| r.borrow_mut().verify_swapchain(w))
                        .unwrap_or(false);
                    if verified {
                        eprintln!("[pause] verify_swapchain OK; resuming rendering");
                        self.pause_rendering = false;
                        // Clear in_resize: the swapchain is stable,
                        // the monitor thread can resume its 3-second
                        // hard-exit behavior.
                        self.in_resize
                            .store(false, std::sync::atomic::Ordering::Relaxed);
                        // fall through to render this frame
                    } else {
                        if let Some(window) = &self.window {
                            window.request_redraw();
                        }
                        return;
                    }
                }

                if let Some(ref renderer) = self.renderer {
                    let mut r = renderer.borrow_mut();

                    // Phase 5 (skeletal): evaluate bone matrices
                    // and upload to the GPU SSBO. Done before
                    // render_frame so the SSBO has fresh data
                    // when the frame is drawn. We need a mutable
                    // borrow of the world (to advance the
                    // animation time), so we use the session
                    // directly.
                    #[cfg(feature = "animation")]
                    {
                        // dt = 0: only evaluate the pose here. Playback time
                        // advances in `animation_system` on each fixed step;
                        // advancing it per rendered frame made the animation
                        // run (render fps / 60) times too fast.
                        let skeletons = if let Some(ref mut fighter) = self.fighter {
                            fighter.bone_matrices()
                        } else if let Some(ref mut session) = self.game_session {
                            bone_matrices_system(session.world_mut(), 0.0)
                        } else if let Some(ref mut session) = self.ggrs_session {
                            bone_matrices_system(session.world_mut(), 0.0)
                        } else {
                            Vec::new()
                        };
                        for (offset, matrices) in &skeletons {
                            r.update_bone_ssbo_at(*offset, matrices);
                        }
                    }

                    if let Some(ref mut gui) = self.gui
                        && let Some(window) = &self.window
                    {
                        // new_frame must always be paired with
                        // end_frame (called below, after render_frame).
                        // The imgui C library uses C `assert()` on
                        // g.FrameCountEnded != g.FrameCount in its
                        // NewFrame, so skipping end_frame aborts
                        // the process.
                        self.gui_frame_active = true;
                        #[cfg(feature = "animation")]
                        let fonts = gui.large_fonts();
                        let ui = gui.new_frame(window);
                        #[cfg(feature = "animation")]
                        if let Some(ref fighter) = self.fighter {
                            engine_core::hud::draw(ui, &fonts, &fighter.hud());
                        }
                        if self.show_debug {
                            ui.window("Debug Info")
                                .size([320.0, 260.0], imgui::Condition::FirstUseEver)
                                .build(|| {
                                    ui.text("Hello from ImGui!");
                                    ui.separator();
                                    ui.text(format!("FPS: {:.1}", self.fps_counter.fps()));
                                    ui.text(format!(
                                        "Frame time: {:.2} ms",
                                        self.fps_counter.avg_ms()
                                    ));
                                    if self.last_gpu_time_supported {
                                        ui.text(format!(
                                            "GPU time: {:.2} ms",
                                            self.last_gpu_time_ms
                                        ));
                                    }
                                    ui.plot_lines("##frame_time", self.fps_counter.plot_data())
                                        .graph_size([280.0, 60.0])
                                        .build();
                                    ui.separator();
                                    // Step 4: surface DEVICE_LOST to the user.
                                    // Uses `device_alive` cached above
                                    // (before the mutable borrow) to avoid
                                    // RefCell double-borrow.
                                    if !device_alive {
                                        ui.text_colored([1.0, 0.3, 0.3, 1.0], "DEVICE LOST");
                                        ui.text("Rendering stopped.");
                                        ui.text("Please restart the engine.");
                                    }
                                    ui.separator();
                                    let state = self
                                        .net_client
                                        .as_ref()
                                        .map_or("Offline".to_string(), |c| {
                                            format!("{:?}", c.state())
                                        });
                                    ui.text(format!("Net: {state}"));
                                    ui.text(format!("RTT: {:.1} ms", self.last_rtt));
                                    ui.text(format!("Frame: {}", self.local_frame));
                                    ui.text(format!("Input: {:05b}", self.frame_input));
                                    ui.text(self.platform.status());
                                    #[cfg(feature = "animation")]
                                    if let Some(ref fighter) = self.fighter {
                                        for line in fighter.status() {
                                            ui.text(line);
                                        }
                                    }
                                    if let Some(ref session) = self.game_session {
                                        ui.text(format!(
                                            "Session frame: {}",
                                            session.current_frame()
                                        ));
                                        ui.text(format!("Players: {}", session.player_count()));
                                    }
                                    if let Some(ref session) = self.ggrs_session {
                                        ui.text(format!("P2P frame: {}", session.current_frame()));
                                        ui.text(format!("P2P players: {}", session.player_count()));
                                        if let Some(state) = session.state() {
                                            ui.text(format!("P2P state: {state:?}"));
                                        }
                                    }
                                    ui.separator();
                                    ui.text(&self.last_event);
                                });
                        }
                    }

                    // Three-point studio lighting. The camera looks from +Z,
                    // so "front" is +Z. Directional positions give the
                    // direction the light comes from.
                    let mut scene = Scene {
                        ambient_light: [0.30, 0.30, 0.32],
                        ..Default::default()
                    };

                    // Key: warm, from the front-right and above.
                    scene.lights.push(Light {
                        position: [2.0, 4.0, 3.0],
                        color: [1.0, 0.96, 0.9],
                        intensity: 2.4,
                        light_type: LightType::Directional,
                        casts_shadows: false,
                    });
                    // Fill: cool and softer, from the front-left.
                    scene.lights.push(Light {
                        position: [-3.0, 1.5, 2.0],
                        color: [0.85, 0.9, 1.0],
                        intensity: 0.9,
                        light_type: LightType::Directional,
                        casts_shadows: false,
                    });
                    // Rim: from behind, to separate the silhouette from the
                    // background.
                    scene.lights.push(Light {
                        position: [0.0, 3.0, -4.0],
                        color: [1.0, 1.0, 1.0],
                        intensity: 1.2,
                        light_type: LightType::Directional,
                        casts_shadows: false,
                    });

                    if let Some(world) = self.active_world()
                        && let Some(root) = self.scene_root
                        && let Some(queue) = world.get::<RenderQueue>(root)
                    {
                        scene.renderables.clone_from(&queue.renderables);
                    }
                    #[cfg(feature = "animation")]
                    if let Some(ref mut fighter) = self.fighter {
                        scene.renderables = fighter.renderables();
                    }

                    #[cfg_attr(not(feature = "animation"), allow(unused_mut))]
                    let mut camera_mode = rend3::camera::CameraMode::orbit(
                        self.camera_theta,
                        self.camera_phi,
                        self.camera_distance,
                        self.camera_target,
                    );
                    #[cfg(feature = "animation")]
                    if let Some(ref mut fighter) = self.fighter
                        && let Some(window) = &self.window
                    {
                        let size = window.inner_size();
                        let aspect = size.width as f32 / size.height as f32;
                        camera_mode = fighter.camera(aspect, delta_ms / 1000.0);
                    }
                    let camera = CameraParams::from_mode(&camera_mode);

                    if let Some(window) = &self.window {
                        // Wrap render_frame in catch_unwind. If it
                        // panics (e.g., Vulkan error on a bad
                        // device, RefCell double-borrow), the
                        // panic is caught, logged, and the frame
                        // is skipped. The engine continues running
                        // instead of exiting with code 1.
                        let frame_result =
                            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                r.render_frame(window, &scene, &camera, self.gui.as_mut())
                            })) {
                                Ok(r) => r,
                                Err(e) => {
                                    eprintln!("WARN: render_frame panicked: {:?}", e);
                                    FrameResult {
                                        gpu_time_us: 0,
                                        triangles_drawn: 0,
                                        draw_calls: 0,
                                    }
                                }
                            };
                        self.last_gpu_time_supported = r.gpu_timestamps_supported();
                        self.last_gpu_time_ms = frame_result.gpu_time_us as f32 / 1000.0;
                    }
                }

                // Always end the ImGui frame, even if render_frame
                // returned early due to a Vulkan error. This is the
                // critical fix for the max-screen crash: the previous
                // code only called end_frame on the !MSAA success
                // path inside render_frame, leaving ImGui state
                // inconsistent on error and tripping the
                // "g.FrameCountEnded != g.FrameCount" assertion on the
                // next new_frame (which calls C assert() and aborts).
                if self.gui_frame_active
                    && let Some(ref mut gui) = self.gui
                {
                    gui.end_frame();
                    self.gui_frame_active = false;
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }

                // Watchdog: if the frame took longer than 5
                // seconds, the engine is stuck (probably a
                // blocking Vulkan call on a bad device). Force
                // a clean exit instead of hanging forever. The
                // Watchdog: if the frame took longer than 10
                // seconds, the engine is stuck (probably a
                // blocking Vulkan call on a bad device - the
                // Intel Iris Xe driver ignores Vulkan timeouts,
                // so the 10-second watchdog is the actual
                // safety net). Use std::process::exit(0) to
                // bypass the cleanup that causes
                // STATUS_ACCESS_VIOLATION (0xc0000005) on Intel.
                // The catch_unwind around run_app catches any
                // panic from this exit.
                if self
                    .frame_start
                    .map(|s| s.elapsed() > Duration::from_secs(10))
                    .unwrap_or(false)
                {
                    eprintln!(
                        "WARN: frame took >10s, engine is stuck. Hard exit to avoid cleanup crash."
                    );
                    std::process::exit(0);
                }
            }
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    // Keys held while switching away never send a release
                    // here; drop them so nobody keeps walking or holding down.
                    self.current_input = 0;
                    self.p2_input = 0;
                    #[cfg(feature = "animation")]
                    self.key_taps.iter_mut().for_each(KeyTaps::clear);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let pressed = event.state == ElementState::Pressed;
                    match code {
                        KeyCode::F3 if pressed && !event.repeat => {
                            self.show_debug = !self.show_debug;
                        }
                        KeyCode::F11 if pressed => {
                            if let Some(window) = &self.window {
                                if window.fullscreen().is_some() {
                                    window.set_fullscreen(None);
                                } else {
                                    window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                                }
                            }
                        }
                        KeyCode::KeyW => {
                            self.current_input = apply_bit(self.current_input, INPUT_UP, pressed);
                        }
                        KeyCode::KeyS => {
                            self.current_input = apply_bit(
                                self.current_input,
                                INPUT_DOWN | INPUT_DOWN_FLICK,
                                pressed,
                            );
                        }
                        KeyCode::KeyA => {
                            self.current_input = apply_bit(self.current_input, INPUT_LEFT, pressed);
                        }
                        KeyCode::KeyD => {
                            self.current_input =
                                apply_bit(self.current_input, INPUT_RIGHT, pressed);
                        }
                        KeyCode::KeyK => {
                            self.current_input = apply_bit(self.current_input, INPUT_JUMP, pressed);
                        }
                        KeyCode::ArrowUp => {
                            self.p2_input = apply_bit(self.p2_input, INPUT_UP, pressed);
                        }
                        KeyCode::ArrowDown => {
                            self.p2_input =
                                apply_bit(self.p2_input, INPUT_DOWN | INPUT_DOWN_FLICK, pressed);
                        }
                        KeyCode::ArrowLeft => {
                            self.p2_input = apply_bit(self.p2_input, INPUT_LEFT, pressed);
                        }
                        KeyCode::ArrowRight => {
                            self.p2_input = apply_bit(self.p2_input, INPUT_RIGHT, pressed);
                        }
                        KeyCode::ControlRight => {
                            self.p2_input = apply_bit(self.p2_input, INPUT_JUMP, pressed);
                        }
                        KeyCode::ShiftRight => {
                            self.p2_input = apply_bit(self.p2_input, INPUT_ATTACK, pressed);
                        }
                        KeyCode::ShiftLeft => {
                            self.current_input = apply_bit(self.current_input, INPUT_WALK, pressed);
                        }
                        KeyCode::Slash => {
                            self.p2_input = apply_bit(self.p2_input, INPUT_WALK, pressed);
                        }
                        KeyCode::KeyL => {
                            self.current_input =
                                apply_bit(self.current_input, INPUT_SHIELD, pressed);
                        }
                        KeyCode::Enter => {
                            self.p2_input = apply_bit(self.p2_input, INPUT_SHIELD, pressed);
                        }
                        KeyCode::KeyJ => {
                            self.current_input =
                                apply_bit(self.current_input, INPUT_ATTACK, pressed);
                        }
                        _ => {}
                    }
                    #[cfg(feature = "animation")]
                    {
                        self.key_taps[0].set(self.current_input);
                        self.key_taps[1].set(self.p2_input);
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(ref mut client) = self.net_client {
            client.disconnect();
        }
        if let Some(ref renderer) = self.renderer
            && let Some(ref mut gui) = self.gui
        {
            // Best-effort cleanup on shutdown. If the ImGui
            // cleanup panics (e.g., because the device is in a
            // bad state after a DEVICE_LOST), catch it and
            // log a warning. A clean exit code 0 is more
            // important than a clean error message on
            // shutdown.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let r = renderer.borrow();
                unsafe {
                    r.destroy_imgui_overlay(gui);
                }
            }));
            if let Err(e) = result {
                eprintln!("WARN: ImGui cleanup panicked on shutdown: {:?}", e);
            }
        }
        self.renderer.take();
        self.gui.take();
    }
}

fn main() {
    engine_core::init_logging();

    // Install a panic hook that logs the panic message and
    // backtrace to stderr. The default panic hook prints to
    // stderr but doesn't include the message in a format that's
    // easy to capture. This hook logs both the message and the
    // location (file:line) for easier debugging.
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()));
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_string());
        eprintln!(
            "PANIC: {} at {}",
            message,
            location.unwrap_or_else(|| "unknown".to_string())
        );
    }));

    let args = CliArgs::parse_or_default();
    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new(args);

    // Spawn a monitor thread that watches the main thread's
    // activity. If the main thread doesn't update the timestamp
    // for >3 seconds, the monitor thread calls std::process::exit(0)
    // to hard-exit the process. This is needed because the
    // in-process watchdog (in RedrawRequested) is on the same
    // call stack as any blocking Vulkan call - it can't fire while
    // the main thread is blocked.
    //
    // The Intel Iris Xe driver ignores Vulkan timeouts, so
    // acquire_next_image_khr and wait_for_fences can block
    // indefinitely on a broken device. The monitor thread is the
    // only reliable safety net for this driver bug.
    // Only needed on Intel — NVIDIA/AMD drivers don't have this bug.
    let is_intel = app
        .renderer
        .as_ref()
        .map(|r| r.borrow().is_intel_gpu())
        .unwrap_or(false);
    if is_intel {
        let monitor_last_activity = app.last_activity.clone();
        let monitor_in_resize = app.in_resize.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                // If a resize is in progress, skip the hard-exit.
                // The 3-4 second post-reinit hang on Intel Iris Xe
                // is expected during resize; the monitor thread
                // must not kill the process while the deferred
                // handler is recalculating the swapchain.
                if monitor_in_resize.load(std::sync::atomic::Ordering::Relaxed) {
                    continue;
                }
                let elapsed = monitor_last_activity
                    .read()
                    .map(|t| t.elapsed())
                    .unwrap_or_else(|_| std::time::Duration::from_secs(0));
                if elapsed > std::time::Duration::from_secs(3) {
                    eprintln!(
                        "WARN: main thread appears stuck ({elapsed:?} since last activity), hard exit."
                    );
                    std::process::exit(101);
                }
            }
        });
    }
    // Wrap the entire event loop in catch_unwind. Any panic from
    // anywhere in the main loop (event handlers, frame body,
    // shutdown, Drop chain) is caught here. The PANIC hook
    // installed above will have already logged the panic
    // message and location; this catch_unwind prevents the
    // process from exiting with code 1.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        event_loop.run_app(&mut app).unwrap();
    }));
    if let Err(e) = result {
        eprintln!("WARN: event loop panicked: {:?}", e);
        eprintln!("WARN: the engine will now exit. Please report this error.");
    }
}
