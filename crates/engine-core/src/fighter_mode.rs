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
use fighter_sim::{Facing, Fighter, Rules, StageDef};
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

/// The stage's platform as a mesh: a dirt block with a grass slab on top,
/// coloured with vertex colours.
pub fn platform_mesh(stage: &StageDef) -> MeshData {
    let (lo, hi) = (stage.platform.min(), stage.platform.max());
    let (x0, x1, y0, y1) = (lo.x.to_f32(), hi.x.to_f32(), lo.y.to_f32(), hi.y.to_f32());
    let z = PLATFORM_DEPTH / 2.0;
    let mut mesh = MeshData {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let grass_bottom = (y1 - GRASS_THICKNESS).max(y0);
    push_box(
        &mut mesh,
        [x0, y0, -z],
        [x1, grass_bottom, z],
        [DIRT, DIRT_DARK, DIRT],
    );
    // The grass overhangs the dirt a little, like a cartoon lawn.
    let o = 0.04;
    push_box(
        &mut mesh,
        [x0 - o, grass_bottom, -z - o],
        [x1 + o, y1, z + o],
        [GRASS, GRASS_DARK, GRASS_DARK],
    );
    mesh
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

/// What the view remembers about a fighter between frames: not simulation
/// state, only for animation and sounds.
#[derive(Debug, Clone, Default)]
struct AvatarState {
    clock: f32,
    walk_clock: f32,
    /// Seconds since landing, while the landing pose plays.
    landing: Option<f32>,
    last: Option<Fighter>,
}

struct Avatar {
    player: u8,
    fighter: EntityId,
    character: SpawnedCharacter,
    jump: Option<JumpTimes>,
    state: AvatarState,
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
            avatars.push(Avatar {
                player: player as u8,
                fighter,
                character,
                jump,
                state: AvatarState::default(),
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
    /// Returns the sounds to play (jumps and landings). `dt` is the real
    /// time since the last call, for idle and walk playback.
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
            }
            s.last = Some(f);

            let walk_speed = rules.character.walk_speed.to_f32();
            let moving = f.velocity.x != fighter_sim::Fx::ZERO;
            if moving && f.grounded {
                s.landing = None;
                s.walk_clock += dt * (f.velocity.x.to_f32().abs() / walk_speed).max(0.2);
            }

            let (clip, time) = match (f.grounded, avatar.jump) {
                (false, Some(j)) => {
                    let vy = f.velocity.y.to_f32();
                    let t = if vy > 0.0 {
                        // Rising: takeoff pose at full speed, apex at zero.
                        let v0 = rules.character.jump_velocity.to_f32();
                        j.takeoff + (j.apex - j.takeoff) * (1.0 - vy / v0).clamp(0.0, 1.0)
                    } else {
                        // Falling: reach for the ground as speed builds.
                        let vmax = rules.character.max_fall_speed.to_f32();
                        j.apex + (j.falling - j.apex) * (-vy / vmax).clamp(0.0, 1.0)
                    };
                    ("jump", t)
                }
                (true, Some(j)) if s.landing.is_some() => {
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
                (true, _) if moving => ("walk_inplace", s.walk_clock),
                _ => ("idle", s.clock),
            };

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
                    "P{} x {:.2} y {:.2} {} jumps {}",
                    a.player + 1,
                    f.position.x.to_f32(),
                    f.position.y.to_f32(),
                    if f.grounded { "ground" } else { "air" },
                    f.jumps_left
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
        // Two boxes, six faces each, four corners and two triangles a face.
        assert_eq!(mesh.vertices.len(), 48);
        assert_eq!(mesh.indices.len(), 72);
        let top = mesh
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        assert_eq!(
            top,
            stage.platform.max().y.to_f32(),
            "fighters stand on the top"
        );
        let right = mesh
            .vertices
            .iter()
            .filter(|v| v.color == DIRT)
            .map(|v| v.position[0])
            .fold(f32::MIN, f32::max);
        assert_eq!(right, stage.platform.max().x.to_f32());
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
