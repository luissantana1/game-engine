//! `--fighter`: two players on a platform, driven by the `fighter-sim`
//! rollback simulation and drawn with the N64 characters.
//!
//! Two worlds:
//! - the **rollback world** (inside the session) holds only simulation
//!   state: `Fighter` and `MatchState`, in fixed point;
//! - the **view world** holds what is drawn: the platform and the character
//!   models with their skeletons. It is never snapshotted or checksummed;
//!   every frame it is rebuilt from the simulation (spec 007, D4), so a
//!   rollback can never leave a pose out of step.

use ecs_core::EntityId;
use ecs_core::world::World;
use fighter_sim::{
    Action, CharacterDef, Facing, Fighter, MoveDef, MovePhase, PlatformKind, Rules, StageDef,
};
use rend3::Renderer;
use rend3::mesh::{MeshData, Vertex};
use rend3::renderer::Renderable;
use rollback_net::schedule::{FrameMeta, RollbackSchedule};
use rollback_net::{DesyncDetection, FrameInputs, GameSession, PlayerInput, SessionBuilder};

use crate::characters::{LoadedCharacter, SpawnedCharacter, spawn_character};
use crate::components::{MeshRef, RenderQueue, SkeletalMeshComponent, Transform};
use crate::systems::{bone_matrices_system, world_to_renderables_system};

/// Players in this mode.
pub const PLAYERS: usize = 2;

/// Fixed side camera: (theta, phi, distance, target). Shows the whole 8 m
/// platform with a margin.
pub const CAMERA: (f32, f32, f32, [f32; 3]) = (0.0, 0.12, 8.5, [0.0, 1.2, 0.0]);

/// How far the models turn toward the camera from a pure side view, so
/// faces stay readable. 90 degrees would be a strict profile.
const MODEL_YAW_DEG: f32 = 65.0;

/// N64 vertex-colour material (see `MaterialBlend::VertexColor`).
const MATERIAL_VERTEX_COLOR: u32 = 1;

// Vertex colours are linear light (like glTF COLOR_0). These are the
// sRGB colours in the comments, converted.
const GRASS: [f32; 4] = [0.089, 0.342, 0.047, 1.0]; // sRGB (0.33, 0.62, 0.24)
const GRASS_DARK: [f32; 4] = [0.04, 0.171, 0.022, 1.0]; // sRGB (0.22, 0.45, 0.16)
const DIRT: [f32; 4] = [0.214, 0.089, 0.03, 1.0]; // sRGB (0.5, 0.33, 0.19)
const DIRT_DARK: [f32; 4] = [0.095, 0.04, 0.015, 1.0]; // sRGB (0.34, 0.22, 0.13)
const WOOD: [f32; 4] = [0.342, 0.171, 0.064, 1.0]; // sRGB (0.62, 0.45, 0.28)
const WOOD_DARK: [f32; 4] = [0.147, 0.068, 0.025, 1.0]; // sRGB (0.42, 0.29, 0.17)
const ECB_COLOR: [f32; 4] = [1.0, 0.263, 0.01, 1.0]; // sRGB (1.0, 0.55, 0.1)
/// Depth of pass-through platforms along Z.
const PLANK_DEPTH: f32 = 1.4;
/// `--debug-ecb`: outline thickness, and how far in front of the fighters
/// it is drawn (in front of the models, behind the main platform's face).
const ECB_LINE: f32 = 0.025;
const ECB_Z: f32 = 0.3;

/// Depth of the platform along Z (the simulation is 2D; this is looks only).
const PLATFORM_DEPTH: f32 = 2.0;
const GRASS_THICKNESS: f32 = 0.12;

/// One box face: outward normal, four corners counter-clockwise seen from
/// outside, colour.
type Face = ([f32; 3], [[f32; 3]; 4], [f32; 4]);

/// Six faces of a box with flat normals and one colour per face, wound
/// counter-clockwise seen from outside. `colors` = [top, bottom, sides].
fn push_box(mesh: &mut MeshData, min: [f32; 3], max: [f32; 3], colors: [[f32; 4]; 3]) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let faces: [Face; 6] = [
        (
            [0.0, 1.0, 0.0],
            [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
            colors[0],
        ),
        (
            [0.0, -1.0, 0.0],
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            colors[1],
        ),
        (
            [0.0, 0.0, 1.0],
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            colors[2],
        ),
        (
            [0.0, 0.0, -1.0],
            [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
            colors[2],
        ),
        (
            [1.0, 0.0, 0.0],
            [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
            colors[2],
        ),
        (
            [-1.0, 0.0, 0.0],
            [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
            colors[2],
        ),
    ];
    for (normal, corners, color) in faces {
        let base = mesh.vertices.len() as u16;
        for (i, p) in corners.iter().enumerate() {
            let uv = [(i == 1 || i == 2) as u8 as f32, (i >= 2) as u8 as f32];
            let mut v = Vertex::new(*p, normal, uv);
            v.color = color;
            mesh.vertices.push(v);
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
    }
}

/// Every platform of the stage as one mesh, in vertex colours: solid ones
/// are a dirt block with a grass slab on top, pass-through ones a wooden
/// plank.
pub fn platform_mesh(stage: &StageDef) -> MeshData {
    let mut mesh = MeshData {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for platform in &stage.platforms {
        let (lo, hi) = (platform.rect.min(), platform.rect.max());
        let (x0, x1, y0, y1) = (lo.x.to_f32(), hi.x.to_f32(), lo.y.to_f32(), hi.y.to_f32());
        match platform.kind {
            PlatformKind::Solid => push_ground(&mut mesh, [x0, x1, y0, y1]),
            PlatformKind::PassThrough => {
                let z = PLANK_DEPTH / 2.0;
                push_box(
                    &mut mesh,
                    [x0, y0, -z],
                    [x1, y1, z],
                    [WOOD, WOOD_DARK, WOOD_DARK],
                );
            }
        }
    }
    mesh
}

/// A one-unit quad along +X, `ECB_LINE` thick, facing +Z: one edge of the
/// ECB outline, placed by its transform.
fn ecb_edge_mesh() -> MeshData {
    let h = ECB_LINE / 2.0;
    let mut mesh = MeshData {
        vertices: Vec::new(),
        indices: vec![0, 1, 2, 2, 3, 0],
    };
    for (p, uv) in [
        ([0.0, -h, 0.0], [0.0, 0.0]),
        ([1.0, -h, 0.0], [1.0, 0.0]),
        ([1.0, h, 0.0], [1.0, 1.0]),
        ([0.0, h, 0.0], [0.0, 1.0]),
    ] {
        let mut v = Vertex::new(p, [0.0, 0.0, 1.0], uv);
        v.color = ECB_COLOR;
        mesh.vertices.push(v);
    }
    mesh
}

/// Transform that stretches the unit edge from `a` to `b` (on the Z plane
/// `ECB_Z`). Only X is scaled, so the line keeps its thickness.
fn edge_transform(a: [f32; 2], b: [f32; 2]) -> Transform {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let angle = dy.atan2(dx);
    Transform {
        position: [a[0], a[1], ECB_Z],
        rotation: [0.0, 0.0, (angle / 2.0).sin(), (angle / 2.0).cos()],
        scale: [(dx * dx + dy * dy).sqrt() + ECB_LINE / 2.0, 1.0, 1.0],
    }
}

/// Dirt block with an overhanging grass slab.
fn push_ground(mesh: &mut MeshData, [x0, x1, y0, y1]: [f32; 4]) {
    let z = PLATFORM_DEPTH / 2.0;
    let grass_bottom = (y1 - GRASS_THICKNESS).max(y0);
    push_box(
        mesh,
        [x0, y0, -z],
        [x1, grass_bottom, z],
        [DIRT, DIRT_DARK, DIRT],
    );
    // The grass overhangs the dirt a little, like a cartoon lawn.
    let o = 0.04;
    push_box(
        mesh,
        [x0 - o, grass_bottom, -z - o],
        [x1 + o, y1, z + o],
        [GRASS, GRASS_DARK, GRASS_DARK],
    );
}

/// Clip times the jump animation is drawn at, from the clip's events.
#[derive(Debug, Clone, Copy)]
struct JumpTimes {
    takeoff: f32,
    apex: f32,
    /// Legs reaching down, just before landing.
    falling: f32,
    land: f32,
    end: f32,
}

impl JumpTimes {
    fn from_view(view: &World, root: EntityId) -> Option<JumpTimes> {
        let comp = view.get::<SkeletalMeshComponent>(root)?;
        let jump = comp.clips.iter().find(|c| c.name == "jump")?;
        let takeoff = jump.event_time("takeoff").unwrap_or(jump.duration * 0.28);
        let apex = jump.event_time("apex").unwrap_or(jump.duration * 0.43);
        let land = jump.event_time("land").unwrap_or(jump.duration * 0.63);
        Some(JumpTimes {
            takeoff,
            apex,
            falling: apex + (land - apex) * 0.7,
            land,
            end: jump.duration,
        })
    }
}

/// The clip a move is drawn with, by the move's name.
fn move_clip(name: &str) -> &'static str {
    match name {
        "forward_attack" => "chop",
        "up_air" => "up_air",
        _ => "jab",
    }
}

/// One move's clip and the times that split it into startup, active and
/// recovery, from the clip's `hit` and `cancel_window` events.
#[derive(Debug, Clone, Copy, PartialEq)]
struct AttackClip {
    clip: &'static str,
    hit: f32,
    active_end: f32,
    end: f32,
}

impl AttackClip {
    /// One per move, in the order of `CharacterDef::moves`; `None` where
    /// the model lacks the clip.
    fn for_moves(view: &World, root: EntityId, c: &CharacterDef) -> Vec<Option<AttackClip>> {
        let comp = view.get::<SkeletalMeshComponent>(root);
        c.moves
            .iter()
            .map(|m| {
                let name = move_clip(&m.name);
                let clip = comp?.clips.iter().find(|c| c.name == name)?;
                let hit = clip.event_time("hit").unwrap_or(clip.duration * 0.3);
                let active_end = clip.event_time("cancel_window").unwrap_or(hit);
                Some(AttackClip {
                    clip: name,
                    hit,
                    active_end: active_end.max(hit),
                    end: clip.duration,
                })
            })
            .collect()
    }

    /// Clip time for a frame of the move. Each part of the clip is
    /// stretched over the same part of the move, so the hit pose shows on
    /// the first active frame whatever the frame data says.
    fn time(&self, m: &MoveDef, frame: u16) -> f32 {
        let (start, len, from, to) = match m.phase(frame) {
            Some(MovePhase::Startup) => (0, m.startup, 0.0, self.hit),
            Some(MovePhase::Active) => (m.startup, m.active, self.hit, self.active_end),
            Some(MovePhase::Recovery) => {
                (m.startup + m.active, m.recovery, self.active_end, self.end)
            }
            None => return self.end,
        };
        from + (to - from) * (frame - start) as f32 / len.max(1) as f32
    }
}

/// Simulation frames per second (velocities are per frame).
const SIM_HZ: f32 = 60.0;

/// A looping ground-movement clip and how far one cycle travels, from the
/// clip files in `documentation/3d/n64-character-skill/animations/` (root
/// travel and duration). Playing it at `speed / metres_per_cycle` cycles a
/// second keeps the planted foot still on the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Gait {
    clip: &'static str,
    metres_per_cycle: f32,
    seconds_per_cycle: f32,
}

const WALK: Gait = Gait {
    clip: "walk_inplace",
    metres_per_cycle: 0.62,
    seconds_per_cycle: 1.0,
};
/// The long-stride walk for full walking speed (Melee has a slow, middle
/// and fast walk; we use the slow one while speeding up).
const WALK_FAST: Gait = Gait {
    clip: "walk_fast_inplace",
    metres_per_cycle: 1.05,
    seconds_per_cycle: 0.5,
};
const RUN: Gait = Gait {
    clip: "run_inplace",
    metres_per_cycle: 1.4,
    seconds_per_cycle: 0.4,
};

/// What the view remembers about a fighter between frames: not simulation
/// state, only for animation and sounds.
#[derive(Debug, Clone, Default)]
struct AvatarState {
    clock: f32,
    /// Where the feet are in the stride, 0..1: footstep left at 0, right
    /// at 0.5 in both the walk and the run clip, so switching between them
    /// keeps the legs in step.
    stride: f32,
    /// Seconds since landing, while the landing pose plays.
    landing: Option<f32>,
    last: Option<Fighter>,
}

struct Avatar {
    player: u8,
    fighter: EntityId,
    character: SpawnedCharacter,
    jump: Option<JumpTimes>,
    attacks: Vec<Option<AttackClip>>,
    state: AvatarState,
    /// `--debug-ecb`: the four outline edges, bottom→right→top→left.
    ecb_edges: Option<[EntityId; 4]>,
}

/// The walk clip for a walking speed (m/s): the slow walk below the
/// midpoint between the two clips' natural paces, the fast walk above.
/// Both put the left footstep at 0 and the right at half a cycle, so the
/// shared stride phase switches between them in step, as Melee does.
fn walk_gait(speed: f32) -> Gait {
    let pace = |g: Gait| g.metres_per_cycle / g.seconds_per_cycle;
    if speed > (pace(WALK) + pace(WALK_FAST)) / 2.0 {
        WALK_FAST
    } else {
        WALK
    }
}

/// Seconds into a one-shot clip for an action that started
/// `action_frame` simulation frames ago.
fn action_time(f: &Fighter) -> f32 {
    f.action_frame as f32 / SIM_HZ
}

/// The clip and time to draw a fighter with, from its action (spec 007:
/// the simulation's state picks the animation).
fn pick_clip(
    f: &Fighter,
    s: &mut AvatarState,
    jump: Option<JumpTimes>,
    attacks: &[Option<AttackClip>],
    speed: f32,
    dt: f32,
    c: &CharacterDef,
) -> (&'static str, f32) {
    if let Some(m) = fighter_sim::attack::current(f, c)
        && let Some(mv) = f.action.move_index()
        && let Some(Some(a)) = attacks.get(mv as usize)
    {
        s.landing = None;
        return (a.clip, a.time(m, f.action_frame));
    }
    // Ground gaits keep the planted foot still: the stride advances with
    // the distance travelled.
    let gait = match f.action {
        Action::Walk => Some(walk_gait(speed)),
        Action::Run => Some(RUN),
        _ => None,
    };
    if let Some(g) = gait {
        s.landing = None;
        s.stride = (s.stride + dt * speed / g.metres_per_cycle).fract();
        return (g.clip, s.stride * g.seconds_per_cycle);
    }
    match (f.action, jump) {
        // The dash ends on the run's first contact pose: start the run
        // there.
        (Action::Dash, _) => {
            s.landing = None;
            s.stride = 0.0;
            ("dash", action_time(f))
        }
        (Action::RunBrake | Action::RunTurn, _) => {
            s.landing = None;
            ("skid", action_time(f))
        }
        (Action::Teeter, _) => ("teeter", s.clock),
        // Jumpsquat: the jump clip's crouch, reaching takeoff at liftoff.
        (Action::JumpSquat, Some(j)) => {
            s.landing = None;
            let k = (f.action_frame as f32 + 1.0) / c.jumpsquat_frames.max(1) as f32;
            ("jump", j.takeoff * (0.5 + 0.5 * k.min(1.0)))
        }
        (Action::Jump | Action::Fall, Some(j)) => {
            let vy = f.velocity.y.to_f32();
            let t = if vy > 0.0 {
                // Rising: takeoff pose at full speed, apex at zero.
                let v0 = c.jump_velocity.to_f32();
                j.takeoff + (j.apex - j.takeoff) * (1.0 - vy / v0).clamp(0.0, 1.0)
            } else {
                // Falling: reach for the ground as speed builds.
                let vmax = c.max_fall_speed.to_f32();
                j.apex + (j.falling - j.apex) * (-vy / vmax).clamp(0.0, 1.0)
            };
            ("jump", t)
        }
        // Landing lag, then the rest of the landing pose while standing.
        (Action::Landing | Action::Idle, Some(j)) if s.landing.is_some() => {
            let since = s.landing.unwrap_or(0.0) + dt;
            let t = j.land + since;
            if t >= j.end {
                s.landing = None;
                ("idle", s.clock)
            } else {
                s.landing = Some(since);
                ("jump", t)
            }
        }
        _ => ("idle", s.clock),
    }
}

pub struct FighterMode {
    session: GameSession,
    rules: Rules,
    view: World,
    queue: EntityId,
    avatars: Vec<Avatar>,
    /// Sync-test failures seen (only with `--synctest`).
    pub desyncs: u32,
}

impl FighterMode {
    /// Build the match and the view. `characters` are drawn for players
    /// 0, 1, … in order. With `synctest`, every frame is re-simulated from
    /// a snapshot and compared.
    pub fn new(
        renderer: &mut Renderer,
        characters: &[LoadedCharacter],
        synctest: bool,
        debug_ecb: bool,
    ) -> Result<Self, String> {
        let rules = Rules::default();
        let mut schedule = RollbackSchedule::new();
        fighter_sim::add_systems(&mut schedule, rules.clone());
        let mut session = SessionBuilder::new()
            .with_num_players(PLAYERS as u8)
            .with_rollback_window(64)
            .with_desync_detection(DesyncDetection::On {
                interval: if synctest { 1 } else { 60 },
            })
            .with_schedule(schedule)
            .start_synctest_session();
        fighter_sim::register(session.registry_mut());
        let fighters = fighter_sim::spawn_match(session.world_mut(), PLAYERS as u8, &rules);

        let mut view = World::new();
        let queue = view.spawn(());
        view.add_component(queue, RenderQueue::default());

        let instance = renderer
            .instance()
            .cloned()
            .ok_or("renderer has no Vulkan instance")?;
        let platform = renderer
            .upload_mesh(&platform_mesh(&rules.stage), &instance)
            .map_err(|e| format!("platform upload: {e}"))?;
        let p = view.spawn(());
        view.add_component(p, Transform::default());
        view.add_component(
            p,
            MeshRef {
                mesh_handle: platform,
                material_mode: MATERIAL_VERTEX_COLOR,
                ..Default::default()
            },
        );

        let edge_mesh = if debug_ecb {
            Some(
                renderer
                    .upload_mesh(&ecb_edge_mesh(), &instance)
                    .map_err(|e| format!("ECB outline upload: {e}"))?,
            )
        } else {
            None
        };

        if characters.is_empty() {
            return Err("no character models loaded".into());
        }
        let mut avatars = Vec::new();
        for (player, fighter) in fighters.into_iter().enumerate() {
            let model = &characters[player % characters.len()];
            let character = spawn_character(&mut view, model);
            if let Some(c) = view.get_mut::<SkeletalMeshComponent>(character.root) {
                c.auto_cycle = false;
            }
            let jump = JumpTimes::from_view(&view, character.root);
            let attacks = AttackClip::for_moves(&view, character.root, &rules.character);
            let ecb_edges = edge_mesh.map(|mesh| {
                [(); 4].map(|_| {
                    let e = view.spawn(());
                    view.add_component(e, Transform::default());
                    view.add_component(
                        e,
                        MeshRef {
                            mesh_handle: mesh,
                            material_mode: MATERIAL_VERTEX_COLOR,
                            ..Default::default()
                        },
                    );
                    e
                })
            });
            avatars.push(Avatar {
                player: player as u8,
                fighter,
                character,
                jump,
                attacks,
                state: AvatarState::default(),
                ecb_edges,
            });
        }

        let mut mode = FighterMode {
            session,
            rules,
            view,
            queue,
            avatars,
            desyncs: 0,
        };
        mode.present(0.0);
        Ok(mode)
    }

    /// One simulation frame with each player's buttons.
    pub fn advance(&mut self, buttons: [u32; PLAYERS]) {
        let input = |b| PlayerInput {
            buttons: b,
            ..Default::default()
        };
        let frame = self.session.current_frame();
        let result = self.session.advance_frame(&FrameInputs {
            frame,
            local: input(buttons[0]),
            remote: (1..PLAYERS).map(|p| (p as u8, input(buttons[p]))).collect(),
        });
        if result.desync_detected {
            self.desyncs += 1;
            tracing::warn!("fighter sync test: desync on frame {}", result.frame);
        }
    }

    /// Simulation frames run so far.
    pub fn frame(&self) -> u64 {
        self.session.current_frame()
    }

    fn fighter(&self, id: EntityId) -> Option<Fighter> {
        self.session.world().get::<Fighter>(id).copied()
    }

    /// Update the view from the simulation: positions, facing, animation.
    /// Returns the sounds to play (jumps, landings, dashes, fast falls
    /// and attacks). `dt` is the real time since the last call, for idle and walk playback.
    pub fn present(&mut self, dt: f32) -> Vec<&'static str> {
        let mut sounds = Vec::new();
        let rules = self.rules.clone();
        for i in 0..self.avatars.len() {
            let Some(f) = self.fighter(self.avatars[i].fighter) else {
                continue;
            };
            let avatar = &mut self.avatars[i];
            let s = &mut avatar.state;
            s.clock += dt;

            if let Some(last) = s.last {
                let jumped = f.velocity.y > fighter_sim::Fx::ZERO
                    && (last.grounded || f.jumps_left < last.jumps_left);
                if jumped {
                    sounds.push("jump");
                    s.landing = None;
                }
                if f.grounded && !last.grounded {
                    sounds.push("step");
                    s.landing = Some(0.0);
                }
                let new_dash = f.action == Action::Dash
                    && (last.action != Action::Dash || f.action_frame < last.action_frame);
                if new_dash {
                    sounds.push("step");
                }
                if f.fast_falling && !last.fast_falling {
                    sounds.push("fast_fall");
                }
                if f.attack_id != last.attack_id {
                    sounds.push("attack");
                }
            }
            s.last = Some(f);

            let speed = f.velocity.x.to_f32().abs() * SIM_HZ; // m/s
            let (clip, time) = pick_clip(
                &f,
                s,
                avatar.jump,
                &avatar.attacks,
                speed,
                dt,
                &rules.character,
            );
            let view = &mut self.view;
            if let Some(c) = view.get_mut::<SkeletalMeshComponent>(avatar.character.root) {
                if c.current().is_none_or(|cur| cur.name != clip) {
                    c.play(clip);
                }
                c.time = time;
            }

            let yaw = match f.facing {
                Facing::Right => MODEL_YAW_DEG,
                Facing::Left => -MODEL_YAW_DEG,
            }
            .to_radians();
            let [x, y] = f.position.to_f32();
            avatar.character.set_transform(
                view,
                Transform {
                    position: [x, y, 0.0],
                    rotation: [0.0, (yaw / 2.0).sin(), 0.0, (yaw / 2.0).cos()],
                    scale: [1.0, 1.0, 1.0],
                },
            );

            if let Some(edges) = avatar.ecb_edges {
                let e = f.ecb;
                let point =
                    |dx: fighter_sim::Fx, dy: fighter_sim::Fx| [x + dx.to_f32(), y + dy.to_f32()];
                let zero = fighter_sim::Fx::ZERO;
                let diamond = [
                    point(zero, e.bottom),
                    point(e.half_width, e.side_y),
                    point(zero, e.top),
                    point(-e.half_width, e.side_y),
                ];
                for (k, id) in edges.into_iter().enumerate() {
                    let t = edge_transform(diamond[k], diamond[(k + 1) % 4]);
                    if let Some(slot) = view.get_mut::<Transform>(id) {
                        *slot = t;
                    }
                }
            }
        }
        sounds
    }

    /// What to draw this frame.
    pub fn renderables(&mut self) -> Vec<Renderable> {
        let inputs = FrameInputs {
            frame: 0,
            local: PlayerInput::default(),
            remote: Vec::new(),
        };
        let meta = FrameMeta {
            frame: 0,
            is_rollback: false,
        };
        world_to_renderables_system(&mut self.view, &inputs, &meta);
        self.view
            .get::<RenderQueue>(self.queue)
            .map(|q| q.renderables.clone())
            .unwrap_or_default()
    }

    /// Bone matrices for every character, with their buffer offsets.
    pub fn bone_matrices(&mut self) -> Vec<(u32, Vec<cgmath::Matrix4<f32>>)> {
        bone_matrices_system(&mut self.view, 0.0)
    }

    /// The move in progress and its phase, e.g. ` jab Startup 2`.
    fn move_status(&self, f: &Fighter) -> String {
        fighter_sim::attack::current(f, &self.rules.character)
            .and_then(|m| Some((m, m.phase(f.action_frame)?)))
            .map(|(m, phase)| format!(" {} {phase:?} {}", m.name, f.action_frame))
            .unwrap_or_default()
    }

    /// One line per player for the debug overlay.
    pub fn status(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "Fighter frame {}  desyncs {}",
            self.session.current_frame(),
            self.desyncs
        )];
        for a in &self.avatars {
            if let Some(f) = self.fighter(a.fighter) {
                lines.push(format!(
                    "P{} x {:.2} y {:.2} {} jumps {}{}",
                    a.player + 1,
                    f.position.x.to_f32(),
                    f.position.y.to_f32(),
                    if f.grounded { "ground" } else { "air" },
                    f.jumps_left,
                    self.move_status(&f)
                ));
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_mesh_matches_the_stage() {
        let stage = fighter_sim::default_stage();
        let mesh = platform_mesh(&stage);
        // Solid: two boxes; pass-through: one. Each box: 24 corners, 36
        // indices.
        let boxes: usize = stage
            .platforms
            .iter()
            .map(|p| match p.kind {
                PlatformKind::Solid => 2,
                PlatformKind::PassThrough => 1,
            })
            .sum();
        assert_eq!(mesh.vertices.len(), boxes * 24);
        assert_eq!(mesh.indices.len(), boxes * 36);
        // Every platform's walkable top is drawn where fighters stand.
        for p in &stage.platforms {
            let top = p.top().to_f32();
            let (x0, x1) = (p.rect.min().x.to_f32(), p.rect.max().x.to_f32());
            let covered = mesh.vertices.iter().any(|v| {
                v.normal == [0.0, 1.0, 0.0]
                    && v.position[1] == top
                    && (v.position[0] - x0).abs() < 0.05
            }) && mesh.vertices.iter().any(|v| {
                v.normal == [0.0, 1.0, 0.0]
                    && v.position[1] == top
                    && (v.position[0] - x1).abs() < 0.05
            });
            assert!(covered, "top of {p:?} drawn");
        }
    }

    #[test]
    fn ecb_edges_join_the_diamond_points() {
        let a = [1.0, 2.0];
        let b = [1.3, 2.4];
        let t = edge_transform(a, b);
        let m: cgmath::Matrix4<f32> = t.to_matrix().into();
        let end = m * cgmath::Vector4::new(1.0, 0.0, 0.0, 1.0);
        // The unit edge reaches b, plus half a line width of overlap.
        let len = 0.5 + ECB_LINE / 2.0;
        assert!((end.x - (a[0] + 0.3 / 0.5 * len)).abs() < 1e-5);
        assert!((end.y - (a[1] + 0.4 / 0.5 * len)).abs() < 1e-5);
        assert_eq!(end.z, ECB_Z);
    }

    #[test]
    fn actions_pick_their_clips() {
        let c = fighter_sim::default_character();
        let walk = c.walk_speed.to_f32() * SIM_HZ;
        let run = c.run_speed.to_f32() * SIM_HZ;
        let clip = |action, frame| {
            let f = Fighter {
                action,
                action_frame: frame,
                grounded: !matches!(action, Action::Jump | Action::Fall),
                ..Default::default()
            };
            let mut s = AvatarState::default();
            pick_clip(&f, &mut s, None, &[], 1.0, 0.016, &c)
        };
        // `clip` walks at 1 m/s: the slow walk.
        assert_eq!(clip(Action::Walk, 3).0, WALK.clip);
        assert_eq!(walk_gait(walk), WALK_FAST, "full walking speed");
        assert_eq!(walk_gait(0.5), WALK, "speeding up");
        assert_eq!(clip(Action::Run, 3).0, RUN.clip);
        assert_eq!(clip(Action::Dash, 6), ("dash", 0.1));
        assert_eq!(clip(Action::RunBrake, 0).0, "skid");
        assert_eq!(clip(Action::RunTurn, 0).0, "skid");
        assert_eq!(clip(Action::Teeter, 0).0, "teeter");
        assert_eq!(clip(Action::Idle, 0).0, "idle");
        // Each plays at a believable rate: 0.6x to 2x the authored pace.
        for (g, v) in [(WALK_FAST, walk), (RUN, run)] {
            let rate = v / g.metres_per_cycle * g.seconds_per_cycle;
            assert!((0.6..=2.0).contains(&rate), "{} plays at {rate}x", g.clip);
        }
    }

    #[test]
    fn attack_clips_are_retimed_to_the_frame_data() {
        let c = fighter_sim::default_character();
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/characters/farmer/farmer.glb"
        );
        let clips = rend3::gltf_loader::load_gltf_scene(path)
            .unwrap()
            .skeletal_data
            .unwrap()
            .clips;
        for (mv, m) in c.moves.iter().enumerate() {
            let clip = clips.iter().find(|k| k.name == move_clip(&m.name)).unwrap();
            let a = AttackClip {
                clip: move_clip(&m.name),
                hit: clip.event_time("hit").unwrap(),
                active_end: clip.event_time("cancel_window").unwrap(),
                end: clip.duration,
            };
            let at = |frame| a.time(m, frame);
            assert_eq!(at(0), 0.0);
            assert!((at(m.startup) - a.hit).abs() < 1e-6, "{} hit pose", m.name);
            assert!((at(m.startup + m.active) - a.active_end).abs() < 1e-6);
            assert_eq!(at(m.total()), a.end);
            assert!((1..=m.total()).all(|n| at(n) > at(n - 1)), "never stalls");

            // And the fighter's action picks it.
            let mut attacks = vec![None; c.moves.len()];
            attacks[mv] = Some(a);
            let f = Fighter {
                action: Action::Attack { mv: mv as u8 },
                action_frame: m.startup,
                ..Default::default()
            };
            let mut s = AvatarState::default();
            let picked = pick_clip(&f, &mut s, None, &attacks, 0.0, 0.016, &c);
            assert_eq!(picked, (a.clip, at(m.startup)));
        }
    }

    #[test]
    fn faces_wind_counter_clockwise_from_outside() {
        let mesh = platform_mesh(&fighter_sim::default_stage());
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize].position);
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let cross = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let n = mesh.vertices[tri[0] as usize].normal;
            let dot = cross[0] * n[0] + cross[1] * n[1] + cross[2] * n[2];
            assert!(dot > 0.0, "triangle {tri:?} faces inward");
        }
    }
}
