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

use std::f32::consts::PI;

use ecs_core::EntityId;
use ecs_core::world::World;
use fighter_sim::combat;
use fighter_sim::defaults::of;
use fighter_sim::defense;
use fighter_sim::grab;
use fighter_sim::{
    Aabb, Action, CharacterDef, Facing, Fighter, MatchPhase, MatchState, MoveDef, MovePhase,
    PlatformKind, Rules, StageDef, ThrowDir,
};
use rend3::Renderer;
use rend3::camera::CameraMode;
use rend3::mesh::{MeshData, Vertex};
use rend3::renderer::Renderable;
use rollback_net::schedule::{FrameMeta, RollbackSchedule};
use rollback_net::{DesyncDetection, FrameInputs, GameSession, PlayerInput, SessionBuilder};

use crate::characters::{LoadedCharacter, SpawnedCharacter, spawn_character};
use crate::components::{MeshRef, RenderQueue, SkeletalMeshComponent, Transform};
use crate::fight_camera::{FightCamera, Limits};
use crate::fighter_data::FighterData;
use crate::hud::{Hud, PLAYER_COLORS, PlayerHud, countdown_text};
use crate::systems::{bone_matrices_system, world_to_renderables_system};

/// Players in this mode.
pub const PLAYERS: usize = 2;

/// How far inside the blast zone the camera stops following, in metres
/// (sideways, up and down): the last stretch before a knockout is out of
/// the picture.
const CAMERA_INSET: [f32; 2] = [1.0, 1.5];

/// How far the models turn toward the camera from a pure side view, so
/// faces stay readable. 90 degrees would be a strict profile.
const MODEL_YAW_DEG: f32 = 65.0;

/// N64 vertex-colour material (see `MaterialBlend::VertexColor`).
const MATERIAL_VERTEX_COLOR: u32 = 1;
/// See-through vertex colour (`MODE_BUBBLE` in the shader).
const MATERIAL_BUBBLE: u32 = 4;
/// Frame of a down throw from which its target is drawn lying down: just
/// before it reaches the floor.
const SLAM_FRAME: u16 = 10;

// Vertex colours are linear light (like glTF COLOR_0). These are the
// sRGB colours in the comments, converted.
const GRASS: [f32; 4] = [0.089, 0.342, 0.047, 1.0]; // sRGB (0.33, 0.62, 0.24)
const GRASS_DARK: [f32; 4] = [0.04, 0.171, 0.022, 1.0]; // sRGB (0.22, 0.45, 0.16)
const DIRT: [f32; 4] = [0.214, 0.089, 0.03, 1.0]; // sRGB (0.5, 0.33, 0.19)
const DIRT_DARK: [f32; 4] = [0.095, 0.04, 0.015, 1.0]; // sRGB (0.34, 0.22, 0.13)
const WOOD: [f32; 4] = [0.342, 0.171, 0.064, 1.0]; // sRGB (0.62, 0.45, 0.28)
const WOOD_DARK: [f32; 4] = [0.147, 0.068, 0.025, 1.0]; // sRGB (0.42, 0.29, 0.17)
const ECB_COLOR: [f32; 4] = [1.0, 0.263, 0.01, 1.0]; // sRGB (1.0, 0.55, 0.1)
const HURTBOX_COLOR: [f32; 4] = [0.02, 0.3, 1.0, 1.0]; // sRGB (0.15, 0.58, 1.0)
const HITBOX_COLOR: [f32; 4] = [1.0, 0.01, 0.02, 1.0]; // sRGB (1.0, 0.1, 0.15)
/// Most hitboxes of one fighter drawn at once.
const HITBOX_SLOTS: usize = 4;
/// Where things not to be drawn are put: far below the arena.
const HIDDEN_Y: f32 = -1000.0;
/// Sideways shake of a fighter frozen by a hit, in metres.
const HIT_SHAKE: f32 = 0.025;
/// Pass-through platforms along Z, back and front. They end at the
/// fighters' depth (z = 0): the side of a body the camera sees is nearer
/// than that, so a plank never covers a fighter jumping through it.
const PLANK_Z: [f32; 2] = [-0.7, 0.0];
/// `--debug-ecb` and `--debug-hitboxes`: outline thickness, and how far in front of the fighters
/// it is drawn (in front of the models, behind the main platform's face).
const ECB_LINE: f32 = 0.025;
const ECB_Z: f32 = 0.3;
/// Stands in for the camera's position until it has one.
const START_EYE: [f32; 3] = [0.0, 1.0, 8.0];

/// Depth of the platform along Z (the simulation is 2D; this is looks only).
const PLATFORM_DEPTH: f32 = 2.0;
const GRASS_THICKNESS: f32 = 0.12;
/// How much narrower its front is on each side.
const CORNER_CUT: f32 = 0.7;

/// A box with flat normals. `colors` = [top, bottom, sides].
fn push_box(mesh: &mut MeshData, min: [f32; 3], max: [f32; 3], colors: [[f32; 4]; 3]) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let outline = [[x0, z1], [x1, z1], [x1, z0], [x0, z0]];
    push_prism(mesh, &outline, [y0, y1], colors);
}

/// An upright block with flat normals and a convex outline of `[x, z]`
/// points, going front left, front right, and round the back (faces are
/// wound counter-clockwise seen from outside). `colors` = [top, bottom,
/// sides].
fn push_prism(mesh: &mut MeshData, outline: &[[f32; 2]], y: [f32; 2], colors: [[f32; 4]; 3]) {
    let [y0, y1] = y;
    let mut face = |normal: [f32; 3], corners: &[[f32; 3]], color: [f32; 4]| {
        let base = mesh.vertices.len() as u16;
        for (i, p) in corners.iter().enumerate() {
            let uv = [(i == 1 || i == 2) as u8 as f32, (i >= 2) as u8 as f32];
            let mut v = Vertex::new(*p, normal, uv);
            v.color = color;
            mesh.vertices.push(v);
        }
        for i in 1..corners.len() as u16 - 1 {
            mesh.indices
                .extend_from_slice(&[base, base + i, base + i + 1]);
        }
    };
    let at = |y: f32| move |&[x, z]: &[f32; 2]| [x, y, z];
    let top: Vec<_> = outline.iter().map(at(y1)).collect();
    let bottom: Vec<_> = outline.iter().rev().map(at(y0)).collect();
    face([0.0, 1.0, 0.0], &top, colors[0]);
    face([0.0, -1.0, 0.0], &bottom, colors[1]);
    for (i, &[ax, az]) in outline.iter().enumerate() {
        let [bx, bz] = outline[(i + 1) % outline.len()];
        let (dx, dz) = (bx - ax, bz - az);
        let len = (dx * dx + dz * dz).sqrt();
        face(
            [-dz / len, 0.0, dx / len],
            &[[ax, y0, az], [bx, y0, bz], [bx, y1, bz], [ax, y1, az]],
            colors[2],
        );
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
                let [back, front] = PLANK_Z;
                push_box(
                    &mut mesh,
                    [x0, y0, back],
                    [x1, y1, front],
                    [WOOD, WOOD_DARK, WOOD_DARK],
                );
            }
        }
    }
    mesh
}

/// A sphere of radius 1: a shield, sized and placed by its transform.
fn bubble_mesh(color: [f32; 4]) -> MeshData {
    const AROUND: u16 = 20;
    const UP: u16 = 12;
    let mut mesh = MeshData {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for j in 0..=UP {
        let (up, out) = (PI * (j as f32 / UP as f32 - 0.5)).sin_cos();
        for i in 0..=AROUND {
            let (x, z) = (2.0 * PI * i as f32 / AROUND as f32).sin_cos();
            let p = [x * out, up, z * out];
            let mut v = Vertex::new(p, p, [0.0, 0.0]);
            v.color = color;
            mesh.vertices.push(v);
        }
    }
    for j in 0..UP {
        for i in 0..AROUND {
            let a = j * (AROUND + 1) + i;
            let b = a + AROUND + 1;
            mesh.indices
                .extend_from_slice(&[a, a + 1, b + 1, b + 1, b, a]);
        }
    }
    mesh
}

/// A one-unit quad along +X, `ECB_LINE` thick, facing +Z: one edge of a
/// debug outline, placed by its transform.
fn edge_mesh(color: [f32; 4]) -> MeshData {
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
        v.color = color;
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

/// Where the line from the camera at `eye` to `p` (at the fighters' depth)
/// crosses `ECB_Z`: an outline drawn there covers `p` on screen.
fn toward_eye([x, y]: [f32; 2], eye: [f32; 3]) -> [f32; 2] {
    let share = ECB_Z / eye[2];
    [x + (eye[0] - x) * share, y + (eye[1] - y) * share]
}

/// Which debug outlines to draw.
#[derive(Debug, Clone, Copy, Default)]
pub struct DebugDraw {
    /// `--debug-ecb`
    pub ecb: bool,
    /// `--debug-hitboxes`
    pub hitboxes: bool,
}

/// A debug outline: four edge entities in the view world.
#[derive(Debug, Clone, Copy)]
struct Outline([EntityId; 4]);

impl Outline {
    fn spawn(view: &mut World, mesh: u64) -> Outline {
        let outline = Outline([(); 4].map(|_| {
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
        }));
        outline.hide(view);
        outline
    }

    /// Join four corners, in order, as seen from the camera at `eye`.
    fn place(&self, view: &mut World, corners: [[f32; 2]; 4], eye: [f32; 3]) {
        let corners = corners.map(|p| toward_eye(p, eye));
        for (k, id) in self.0.into_iter().enumerate() {
            if let Some(slot) = view.get_mut::<Transform>(id) {
                *slot = edge_transform(corners[k], corners[(k + 1) % 4]);
            }
        }
    }

    fn place_box(&self, view: &mut World, area: &Aabb, eye: [f32; 3]) {
        let ([x0, y0], [x1, y1]) = (area.min().to_f32(), area.max().to_f32());
        self.place(view, [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], eye);
    }

    fn hide(&self, view: &mut World) {
        self.place(view, [[0.0, HIDDEN_Y]; 4], START_EYE);
    }
}

/// `--debug-hitboxes` outlines of one fighter.
struct HitOutlines {
    hurtbox: Outline,
    hitboxes: [Outline; HITBOX_SLOTS],
}

/// Dirt block with an overhanging grass slab. The front corners are cut
/// off: the camera looks from the middle, so square ones would stand in
/// front of a fighter hanging on a ledge. At the fighters' depth (z = 0)
/// the block is its full width.
fn push_ground(mesh: &mut MeshData, [x0, x1, y0, y1]: [f32; 4]) {
    let z = PLATFORM_DEPTH / 2.0;
    let grass_bottom = (y1 - GRASS_THICKNESS).max(y0);
    let outline = |o: f32| {
        [
            [x0 + CORNER_CUT, z + o],
            [x1 - CORNER_CUT, z + o],
            [x1 + o, 0.0],
            [x1 + o, -z - o],
            [x0 - o, -z - o],
            [x0 - o, 0.0],
        ]
    };
    push_prism(
        mesh,
        &outline(0.0),
        [y0, grass_bottom],
        [DIRT, DIRT_DARK, DIRT],
    );
    // The grass overhangs the dirt a little, like a cartoon lawn.
    push_prism(
        mesh,
        &outline(0.04),
        [grass_bottom, y1],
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

/// The clips a move can be drawn with, by the move's name: the first one
/// the model has is used, so a character can have its own version.
fn move_clips(name: &str) -> &'static [&'static str] {
    match name {
        // The fisherman casts his rod.
        "forward_attack" => &["cast", "chop"],
        "up_air" => &["up_air"],
        "down_attack" => &["down_attack"],
        "ledge_attack" => &["ledge_attack"],
        "up_attack" => &["cast_up", "up_attack"],
        "back_air" => &["back_air"],
        "down_air" => &["down_air"],
        "neutral_air" => &["neutral_air"],
        // His rod is held at another angle than a blade.
        "forward_air" => &["cast_air", "forward_air"],
        _ => &["jab"],
    }
}

fn move_clip(name: &str, has: impl Fn(&str) -> bool) -> Option<&'static str> {
    move_clips(name).iter().copied().find(|n| has(n))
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
                let find = |n: &str| comp?.clips.iter().find(|c| c.name == n);
                let name = move_clip(&m.name, |n| find(n).is_some())?;
                let clip = find(name)?;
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

/// How long the landing crouch and stand-up is drawn. Short, so a fighter
/// doesn't look stuck long after the landing lag is over.
const LANDING_SECONDS: f32 = 0.2;

/// Frames "GO!" stays on screen once the match starts.
const GO_FRAMES: u16 = 40;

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
    metres_per_cycle: 1.1,
    seconds_per_cycle: 1.0,
};
/// The long-stride walk for full walking speed (Melee has a slow, middle
/// and fast walk; we use the slow one while speeding up).
const WALK_FAST: Gait = Gait {
    clip: "walk_fast_inplace",
    metres_per_cycle: 1.28,
    seconds_per_cycle: 0.5,
};
const RUN: Gait = Gait {
    clip: "run_inplace",
    metres_per_cycle: 1.8,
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
    /// The shield's bubble, out of sight while it isn't up.
    bubble: EntityId,
    /// `--debug-ecb`
    ecb_outline: Option<Outline>,
    /// `--debug-hitboxes`
    hit_outlines: Option<HitOutlines>,
}

/// The walk clip for a walking speed (m/s): whichever is played closer to
/// its natural pace, so neither is sped up or slowed down much.
/// Both put the left footstep at 0 and the right at half a cycle, so the
/// shared stride phase switches between them in step, as Melee does.
fn walk_gait(speed: f32) -> Gait {
    let pace = |g: Gait| g.metres_per_cycle / g.seconds_per_cycle;
    if speed * speed > pace(WALK) * pace(WALK_FAST) {
        WALK_FAST
    } else {
        WALK
    }
}

/// Seconds to ease from the clip on screen into the next one. Attacks and
/// being hit cut straight in: their first frames must be readable at once.
/// Only the drawing blends; the simulation switches on the same frame.
fn blend_seconds(from: &str, to: &str) -> f32 {
    match (from, to) {
        (_, "chop" | "cast" | "jab" | "hurt") => 0.0,
        (_, "down_attack" | "up_attack" | "cast_up") => 0.0,
        (_, "back_air" | "down_air") => 0.0,
        (_, "up_air" | "neutral_air" | "forward_air" | "cast_air") => 0.0,
        // Both are the same stride pose where they meet.
        ("dash", "run_inplace") => 0.0,
        // The climb starts on the hanging pose.
        (_, "ledge_climb" | "ledge_roll" | "ledge_attack") => 0.0,
        (_, "dash" | "skid" | "jump" | "ledge_hang") => 3.0 / SIM_HZ,
        (_, "shield" | "spot_dodge" | "roll" | "air_dodge") => 2.0 / SIM_HZ,
        // The pummel starts and ends on the holding pose.
        ("hold", "pummel") | ("pummel", "hold") => 0.0,
        (_, "grab" | "hold" | "grabbed" | "thrown" | "slammed" | "grab_release") => 2.0 / SIM_HZ,
        _ => 5.0 / SIM_HZ,
    }
}

/// How long the action lasts, for clips made to last just as long: they are
/// stretched to it, so a character file can change these times.
fn timed_frames(f: &Fighter, c: &CharacterDef) -> Option<u16> {
    let (d, g, l) = (&c.dodge, &c.grab, &c.ledge);
    match f.action {
        Action::SpotDodge => Some(d.spot.frames),
        Action::Roll => Some(d.roll.frames),
        Action::AirDodge => Some(d.air.frames),
        Action::Grab => Some(g.total()),
        Action::Pummel => Some(g.pummel_frames),
        Action::Throw { dir } => Some(g.throw(dir).frames),
        Action::GrabRelease => Some(g.release_frames),
        Action::LedgeClimb => Some(l.climb.frames),
        Action::LedgeRoll => Some(l.roll.frames),
        _ => None,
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
        (
            Action::Shield
            | Action::Dizzy
            | Action::SpotDodge
            | Action::Roll
            | Action::AirDodge
            | Action::Helpless
            | Action::Grab
            | Action::Hold
            | Action::Pummel
            | Action::Throw { .. }
            | Action::Grabbed
            | Action::Thrown
            | Action::GrabRelease,
            _,
        ) => {
            s.landing = None;
            let clip = match f.action {
                Action::Shield => "shield",
                Action::Dizzy => "dizzy",
                Action::SpotDodge => "spot_dodge",
                Action::Roll => "roll",
                Action::AirDodge => "air_dodge",
                Action::Grab => "grab",
                Action::Hold => "hold",
                Action::Pummel => "pummel",
                Action::Throw { dir } => match dir {
                    ThrowDir::Forward => "throw_forward",
                    ThrowDir::Back => "throw_back",
                    ThrowDir::Up => "throw_up",
                    ThrowDir::Down => "throw_down",
                },
                Action::Grabbed => "grabbed",
                Action::Thrown => "thrown",
                Action::GrabRelease => "grab_release",
                _ => "helpless",
            };
            (clip, action_time(f))
        }
        // The simulation carries the climbing fighter up and in, and the
        // clip keeps its hands on the ledge meanwhile.
        (Action::LedgeHang, _) => {
            s.landing = None;
            ("ledge_hang", action_time(f))
        }
        (Action::LedgeClimb, _) => {
            s.landing = None;
            ("ledge_climb", action_time(f))
        }
        (Action::LedgeRoll, _) => {
            s.landing = None;
            ("ledge_roll", action_time(f))
        }
        // Flying: snapped back while frozen, then folded up. Sliding on
        // the ground keeps the first pose, whose feet are on the floor.
        (Action::Hitstun, _) => {
            s.landing = None;
            let t = if f.grounded { 0.0 } else { action_time(f) };
            ("hurt", t)
        }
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
            let t = j.land + (j.end - j.land) * since / LANDING_SECONDS;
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
    camera: FightCamera,
    /// Where the camera was last, to line the debug outlines up with it.
    eye: [f32; 3],
    /// Sync-test failures seen (only with `--synctest`).
    pub desyncs: u32,
    /// Files that couldn't be used, for the debug window.
    problems: Vec<String>,
}

impl FighterMode {
    /// Build the match and the view. `characters` are drawn for players
    /// 0, 1, … in order. With `synctest`, every frame is re-simulated from
    /// a snapshot and compared.
    pub fn new(
        renderer: &mut Renderer,
        characters: &[LoadedCharacter],
        data: FighterData,
        synctest: bool,
        debug: DebugDraw,
    ) -> Result<Self, String> {
        let FighterData { rules, problems } = data;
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

        let mut outline_mesh = |on: bool, color| {
            on.then(|| {
                renderer
                    .upload_mesh(&edge_mesh(color), &instance)
                    .map_err(|e| format!("debug outline upload: {e}"))
            })
            .transpose()
        };
        let ecb_mesh = outline_mesh(debug.ecb, ECB_COLOR)?;
        let hurt_mesh = outline_mesh(debug.hitboxes, HURTBOX_COLOR)?;
        let hit_mesh = outline_mesh(debug.hitboxes, HITBOX_COLOR)?;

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
            let attacks = AttackClip::for_moves(
                &view,
                character.root,
                &rules.characters[player % rules.characters.len()],
            );
            let ecb_outline = ecb_mesh.map(|m| Outline::spawn(&mut view, m));
            let hit_outlines = hurt_mesh.zip(hit_mesh).map(|(hurt, hit)| HitOutlines {
                hurtbox: Outline::spawn(&mut view, hurt),
                hitboxes: [(); HITBOX_SLOTS].map(|_| Outline::spawn(&mut view, hit)),
            });
            let color = PLAYER_COLORS[player % PLAYER_COLORS.len()];
            let mesh = renderer
                .upload_mesh(&bubble_mesh(color), &instance)
                .map_err(|e| format!("shield upload: {e}"))?;
            let bubble = view.spawn(());
            view.add_component(bubble, Transform::default());
            view.add_component(
                bubble,
                MeshRef {
                    mesh_handle: mesh,
                    material_mode: MATERIAL_BUBBLE,
                    ..Default::default()
                },
            );
            avatars.push(Avatar {
                player: player as u8,
                fighter,
                character,
                jump,
                attacks,
                state: AvatarState::default(),
                bubble,
                ecb_outline,
                hit_outlines,
            });
        }

        let mut mode = FighterMode {
            session,
            rules,
            view,
            queue,
            avatars,
            camera: FightCamera::default(),
            eye: START_EYE,
            desyncs: 0,
            problems,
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
    /// Returns the sounds to play (jumps, landings, dashes, fast falls,
    /// attacks and hits). `dt` is the real time since the last call, for idle and walk playback.
    pub fn present(&mut self, dt: f32) -> Vec<&'static str> {
        let mut sounds = Vec::new();
        let eye = self.eye;
        let rules = self.rules.clone();
        for i in 0..self.avatars.len() {
            let Some(f) = self.fighter(self.avatars[i].fighter) else {
                continue;
            };
            let def = of(&rules.characters, &f);
            let slammed = f.action == Action::Thrown && self.slams(f.partner);
            let avatar = &mut self.avatars[i];
            let s = &mut avatar.state;
            s.clock += dt;

            if let Some(last) = s.last {
                let jumped = f.action != Action::Hitstun
                    && f.velocity.y > fighter_sim::Fx::ZERO
                    && (last.grounded || f.jumps_left < last.jumps_left);
                if jumped {
                    sounds.push("jump");
                    s.landing = None;
                }
                let getting_up = def.ledge.get_up(last.action).is_some();
                if f.grounded && !last.grounded && !getting_up {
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
                // (A rematch starts the count again.)
                if f.attack_id > last.attack_id {
                    sounds.push("attack");
                }
                if f.damage > last.damage {
                    sounds.push("hit");
                }
            }
            s.last = Some(f);

            let speed = f.velocity.x.to_f32().abs() * SIM_HZ; // m/s
            let (clip, time) = pick_clip(&f, s, avatar.jump, &avatar.attacks, speed, dt, def);
            let clip = if slammed { "slammed" } else { clip };
            let view = &mut self.view;
            if let Some(c) = view.get_mut::<SkeletalMeshComponent>(avatar.character.root) {
                let blend = match c.current() {
                    Some(cur) if cur.name == clip => None,
                    Some(cur) => Some(blend_seconds(&cur.name, clip)),
                    None => Some(0.0),
                };
                if let Some(seconds) = blend {
                    c.play_blended(clip, seconds);
                }
                c.time = match (timed_frames(&f, def), c.current()) {
                    (Some(n), Some(cur)) => time * cur.duration * SIM_HZ / n.max(1) as f32,
                    _ => time,
                };
                c.advance_blend(dt);
            }

            let yaw = match f.facing {
                Facing::Right => MODEL_YAW_DEG,
                Facing::Left => -MODEL_YAW_DEG,
            }
            .to_radians();
            let [x, y] = f.position.to_f32();
            // Presentation only: a hit fighter shakes while frozen, and one
            // that can't be hit blinks.
            let shake = match (f.action, f.hitlag) {
                (Action::Hitstun | Action::Shield, n) if n > 0 => {
                    HIT_SHAKE * if n % 2 == 0 { 1.0 } else { -1.0 }
                }
                _ => 0.0,
            };
            // (Not on a ledge or dodging: those should be easy to follow.)
            let steady = matches!(
                f.action,
                Action::LedgeHang
                    | Action::LedgeClimb
                    | Action::LedgeRoll
                    | Action::LedgeAttack { .. }
                    | Action::SpotDodge
                    | Action::Roll
                    | Action::AirDodge
            );
            let blinking = !steady && (f.invulnerable / 4) % 2 == 1;
            let hidden = f.action == Action::Defeated || blinking;
            avatar.character.set_transform(
                view,
                Transform {
                    position: [x + shake, if hidden { HIDDEN_Y } else { y }, 0.0],
                    rotation: [0.0, (yaw / 2.0).sin(), 0.0, (yaw / 2.0).cos()],
                    scale: [1.0, 1.0, 1.0],
                },
            );

            if let Some(slot) = view.get_mut::<Transform>(avatar.bubble) {
                let (position, radius) = match defense::bubble(&f, def) {
                    Some((at, r)) => {
                        let [x, y] = at.to_f32();
                        ([x + shake, y, 0.0], r.to_f32())
                    }
                    None => ([0.0, HIDDEN_Y, 0.0], 1.0),
                };
                slot.position = position;
                slot.scale = [radius; 3];
            }

            if let Some(outline) = avatar.ecb_outline {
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
                outline.place(view, diamond, eye);
            }
            if let Some(o) = &avatar.hit_outlines {
                o.hurtbox.place_box(view, &combat::hurtbox(&f, def), eye);
                let mut areas = combat::active_hitboxes(&f, def)
                    .map(|(area, _)| area)
                    .chain(grab::reach(&f, def));
                for slot in &o.hitboxes {
                    match areas.next() {
                        Some(area) => slot.place_box(view, &area, eye),
                        None => slot.hide(view),
                    }
                }
            }
        }
        sounds
    }

    /// Whether this partner (`Fighter::partner`) has its down throw's
    /// target on the floor.
    fn slams(&self, partner: u8) -> bool {
        let down = Action::Throw {
            dir: ThrowDir::Down,
        };
        self.avatars
            .iter()
            .filter(|a| a.player + 1 == partner)
            .filter_map(|a| self.fighter(a.fighter))
            .any(|f| f.action == down && f.action_frame >= SLAM_FRAME)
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
        fighter_sim::attack::current(f, of(&self.rules.characters, f))
            .and_then(|m| Some((m, m.phase(f.action_frame)?)))
            .map(|(m, phase)| format!(" {} {phase:?} {}", m.name, f.action_frame))
            .or_else(|| (f.hitstun > 0).then(|| format!(" hitstun {}", f.hitstun)))
            .unwrap_or_default()
    }

    /// Move the camera with the fighters. `aspect` is the window's width
    /// over its height, `dt` the real time since the last call.
    pub fn camera(&mut self, aspect: f32, dt: f32) -> CameraMode {
        let zone = &self.rules.stage.blast_zone;
        let (lo, hi) = (zone.min().to_f32(), zone.max().to_f32());
        let [x, y] = CAMERA_INSET;
        let limits = Limits {
            x: [lo[0] + x, hi[0] - x],
            y: [lo[1] + y, hi[1] - y],
        };
        let at: Vec<Option<[f32; 2]>> = self
            .avatars
            .iter()
            .map(|a| self.fighter(a.fighter))
            .map(|f| f.filter(|f| f.action != Action::Defeated))
            .map(|f| f.map(|f| f.position.to_f32()))
            .collect();
        let mode = self.camera.update(&at, limits, aspect, dt);
        self.eye = mode.compute_view().0;
        mode
    }

    /// Damage, lives and the result, for the match display.
    pub fn hud(&self) -> Hud {
        let world = self.session.world();
        let state = world.query::<MatchState>().next().map(|(_, m)| *m);
        let state = state.unwrap_or_default();
        let countdown = self.rules.flow.countdown_frames;
        let counted_down = self.avatars.len() > 1 && countdown > 0;
        let banner = match state.phase {
            MatchPhase::Countdown => Some(countdown_text(state.phase_frames, countdown)),
            MatchPhase::Playing if counted_down && state.phase_frames < GO_FRAMES => {
                Some("GO!".to_string())
            }
            MatchPhase::Playing => None,
            MatchPhase::Finished { winner: Some(p) } => Some(format!("PLAYER {} WINS!", p + 1)),
            MatchPhase::Finished { winner: None } => Some("DRAW!".to_string()),
        };
        Hud {
            players: self
                .avatars
                .iter()
                .filter_map(|a| self.fighter(a.fighter))
                .map(|f| PlayerHud {
                    player: f.player,
                    damage: f.damage.to_f32(),
                    stocks: f.stocks,
                    max_stocks: self.rules.flow.stocks,
                })
                .collect(),
            can_rematch: matches!(state.phase, MatchPhase::Finished { .. })
                && state.phase_frames >= self.rules.flow.rematch_delay_frames,
            banner,
        }
    }

    /// One line per player for the debug overlay.
    pub fn status(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "Fighter frame {}  desyncs {}",
            self.session.current_frame(),
            self.desyncs
        )];
        lines.extend(self.problems.iter().cloned());
        for a in &self.avatars {
            if let Some(f) = self.fighter(a.fighter) {
                lines.push(format!(
                    "P{} {:.0}% combo {} x {:.2} y {:.2} {} jumps {}{}",
                    a.player + 1,
                    f.damage.to_f32(),
                    f.combo,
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
        // Solid: two six-sided blocks (top, bottom, six sides);
        // pass-through: one box.
        let (vertices, indices) = stage
            .platforms
            .iter()
            .map(|p| match p.kind {
                PlatformKind::Solid => (2 * 36, 2 * 60),
                PlatformKind::PassThrough => (24, 36),
            })
            .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        assert_eq!(mesh.vertices.len(), vertices);
        assert_eq!(mesh.indices.len(), indices);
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
    fn thin_platforms_stay_behind_the_fighters() {
        let stage = fighter_sim::default_stage();
        let thin = |y: f32| {
            stage.platforms.iter().any(|p| {
                let (lo, hi) = (p.rect.min().y.to_f32(), p.rect.max().y.to_f32());
                p.kind == PlatformKind::PassThrough && (y == lo || y == hi)
            })
        };
        let mesh = platform_mesh(&stage);
        let mut planks = mesh.vertices.iter().filter(|v| thin(v.position[1]));
        assert!(planks.clone().count() > 0);
        assert!(planks.all(|v| v.position[2] <= 0.0));
    }

    #[test]
    fn outlines_cover_their_points_from_the_camera() {
        let eye = [1.0, 2.0, 6.0];
        let p = [-3.0, 0.5];
        let q = toward_eye(p, eye);
        // Same direction from the camera, at both depths.
        for i in 0..2 {
            let far = (p[i] - eye[i]) / eye[2];
            let near = (q[i] - eye[i]) / (eye[2] - ECB_Z);
            assert!((far - near).abs() < 1e-5);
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
        assert_eq!(clip(Action::Hitstun, 6), ("hurt", 0.0), "on the ground");
        assert_eq!(clip(Action::Idle, 0).0, "idle");
        // Each plays at a believable rate: 0.6x to 2x the authored pace.
        for (g, v) in [(WALK_FAST, walk), (RUN, run)] {
            let rate = v / g.metres_per_cycle * g.seconds_per_cycle;
            assert!((0.6..=2.0).contains(&rate), "{} plays at {rate}x", g.clip);
        }
    }

    #[test]
    fn attacks_cut_in_and_movement_blends() {
        for m in &fighter_sim::default_character().moves {
            for clip in move_clips(&m.name) {
                assert_eq!(blend_seconds("idle", clip), 0.0, "{clip}");
            }
        }
        assert_eq!(blend_seconds("run_inplace", "hurt"), 0.0);
        for (from, to) in [("idle", "jump"), ("jump", "idle"), ("chop", "idle")] {
            let s = blend_seconds(from, to);
            assert!(s > 0.0 && s <= 0.1, "{from} to {to}: {s}");
        }
    }

    #[test]
    fn the_landing_pose_is_over_quickly() {
        let c = fighter_sim::default_character();
        let jump = JumpTimes {
            takeoff: 0.32,
            apex: 0.5,
            falling: 0.66,
            land: 0.73,
            end: 1.15,
        };
        let f = Fighter {
            grounded: true,
            ..Default::default()
        };
        let mut s = AvatarState {
            landing: Some(0.0),
            ..Default::default()
        };
        let dt = 1.0 / SIM_HZ;
        let frames = (0..60)
            .take_while(|_| pick_clip(&f, &mut s, Some(jump), &[], 0.0, dt, &c).0 == "jump")
            .count();
        assert!((10..=12).contains(&frames), "{frames} frames");
    }

    fn character_clips(name: &str) -> Vec<rend3::gltf_loader::GltfClip> {
        let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/characters");
        rend3::gltf_loader::load_gltf_scene(&format!("{assets}/{name}/{name}.glb"))
            .unwrap()
            .skeletal_data
            .unwrap()
            .clips
    }

    #[test]
    fn a_character_can_have_its_own_clip_for_a_move() {
        for (name, clip) in [("farmer", "chop"), ("fisherman", "cast")] {
            let clips = character_clips(name);
            let has = |n: &str| clips.iter().any(|c| c.name == n);
            assert_eq!(move_clip("forward_attack", has), Some(clip));
        }
        assert!(move_clip("forward_attack", |_| false).is_none());
    }

    #[test]
    fn ledge_clips_last_as_long_as_the_ways_up() {
        let ledge = fighter_sim::default_character().ledge;
        for name in ["farmer", "fisherman"] {
            let clips = character_clips(name);
            let find = |n: &str| clips.iter().find(|c| c.name == n).unwrap();
            for (clip, up) in [
                ("ledge_climb", ledge.climb),
                ("ledge_roll", ledge.roll),
                ("ledge_attack", ledge.attack),
            ] {
                let seconds = up.frames as f32 / SIM_HZ;
                assert!((find(clip).duration - seconds).abs() < 1e-3, "{clip}");
                // The hands were solved for this rise.
                assert_eq!(up.rise_frames, 16, "{clip}");
            }
            assert!(find("ledge_hang").looping);
        }
    }

    #[test]
    fn dodge_and_throw_clips_last_as_long_as_the_actions() {
        let c = fighter_sim::default_character();
        let (d, g) = (c.dodge, c.grab);
        for name in ["farmer", "fisherman"] {
            let clips = character_clips(name);
            let find = |n: &str| clips.iter().find(|c| c.name == n).unwrap();
            for (clip, frames) in [
                ("spot_dodge", d.spot.frames),
                ("roll", d.roll.frames),
                ("air_dodge", d.air.frames),
                ("grab", g.total()),
                ("pummel", g.pummel_frames),
                ("throw_forward", g.forward.frames),
                ("throw_back", g.back.frames),
                ("throw_up", g.up.frames),
                ("throw_down", g.down.frames),
                ("grab_release", g.release_frames),
            ] {
                let seconds = frames as f32 / SIM_HZ;
                assert!((find(clip).duration - seconds).abs() < 1e-3, "{clip}");
            }
            for clip in ["shield", "dizzy", "helpless", "hold", "grabbed", "thrown"] {
                assert!(find(clip).looping, "{clip}");
            }
        }
    }

    #[test]
    fn attack_clips_are_retimed_to_the_frame_data() {
        for name in ["farmer", "fisherman"] {
            check_retiming(&character_clips(name));
        }
    }

    fn check_retiming(clips: &[rend3::gltf_loader::GltfClip]) {
        let c = fighter_sim::default_character();
        for (mv, m) in c.moves.iter().enumerate() {
            let name = move_clip(&m.name, |n| clips.iter().any(|c| c.name == n)).unwrap();
            let clip = clips.iter().find(|c| c.name == name).unwrap();
            let a = AttackClip {
                clip: name,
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
        check_winding(&platform_mesh(&fighter_sim::default_stage()));
        check_winding(&bubble_mesh([1.0; 4]));
    }

    fn check_winding(mesh: &MeshData) {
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
            // (At the bubble's poles one side of a quad has no length.)
            let area = cross.iter().map(|c| c * c).sum::<f32>().sqrt();
            assert!(dot > 0.0 || area < 1e-6, "triangle {tri:?} faces inward");
        }
    }
}
