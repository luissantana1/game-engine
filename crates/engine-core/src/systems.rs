use ecs_core::world::World;
use rend3::Renderable;
use rollback_net::input::direction;
use rollback_net::input_buffer::FrameInputs;
use rollback_net::schedule::{FIXED_DT, FrameMeta};

#[cfg(feature = "animation")]
use crate::components::{AnimatorComponent, SkeletalMeshComponent};
use crate::components::{Camera, MeshRef, MoveDir, Player, RenderQueue, Transform, Velocity};

/// Movement speed in world units per second.
pub const PLAYER_SPEED: f32 = 3.0;

/// Reads the local player's digital input and converts it into a normalized
/// `MoveDir` component.
pub fn input_to_move_dir_system(world: &mut World, inputs: &FrameInputs, _meta: &FrameMeta) -> u64 {
    let players: Vec<_> = world
        .query::<Player>()
        .map(|(id, player)| (id, player.handle))
        .collect();

    for (id, handle) in players {
        let input = if handle == 0 {
            &inputs.local
        } else {
            inputs
                .remote
                .iter()
                .find(|(peer, _)| *peer as usize == handle)
                .map(|(_, input)| input)
                .unwrap_or(&inputs.local)
        };
        let (dx, dy) = direction(input.buttons as u16);
        if let Some(move_dir) = world.get_mut::<MoveDir>(id) {
            move_dir.dir = [dx, dy];
        }
    }

    0
}

/// Applies `MoveDir` to `Velocity` and integrates velocity into `Transform`.
pub fn movement_system(world: &mut World, _inputs: &FrameInputs, _meta: &FrameMeta) -> u64 {
    let movers: Vec<_> = world.query::<MoveDir>().map(|(id, _)| id).collect();
    let mut updates: Vec<(ecs_core::EntityId, [f32; 3])> = Vec::new();

    for id in movers {
        let dir = world
            .get::<MoveDir>(id)
            .map(|m| m.dir)
            .unwrap_or([0.0, 0.0]);
        let velocity = [dir[0] * PLAYER_SPEED, 0.0, dir[1] * PLAYER_SPEED];

        if let Some(vel) = world.get_mut::<Velocity>(id) {
            vel.velocity = velocity;
        }

        if let Some(transform) = world.get::<Transform>(id) {
            updates.push((
                id,
                [
                    transform.position[0] + velocity[0] * FIXED_DT,
                    transform.position[1] + velocity[1] * FIXED_DT,
                    transform.position[2] + velocity[2] * FIXED_DT,
                ],
            ));
        }
    }

    for (id, position) in updates {
        if let Some(transform) = world.get_mut::<Transform>(id) {
            transform.position = position;
        }
    }

    0
}

/// Smoothly updates any `CameraMode::Follow` target position to track the
/// targeted entity's `Transform`.
pub fn camera_follow_system(world: &mut World, _inputs: &FrameInputs, _meta: &FrameMeta) -> u64 {
    let cameras: Vec<_> = world
        .query::<Camera>()
        .map(|(id, camera)| (id, camera.mode.clone()))
        .collect();

    for (camera_id, mode) in cameras {
        if let rend3::camera::CameraMode::Follow {
            target_entity,
            lerp_speed,
            ..
        } = mode
        {
            let target_pos = world
                .get::<Transform>(target_entity)
                .map(|t| t.position)
                .unwrap_or([0.0, 0.0, 0.0]);

            if let Some(camera) = world.get_mut::<Camera>(camera_id)
                && let rend3::camera::CameraMode::Follow {
                    ref mut current_target,
                    ..
                } = camera.mode
            {
                let t = (lerp_speed * FIXED_DT).clamp(0.0, 1.0);
                for i in 0..3 {
                    current_target[i] += (target_pos[i] - current_target[i]) * t;
                }
            }
        }
    }

    0
}

/// Walks all entities with `Transform` + `MeshRef` and rebuilds the singleton
/// `RenderQueue` for the renderer.
pub fn world_to_renderables_system(
    world: &mut World,
    _inputs: &FrameInputs,
    _meta: &FrameMeta,
) -> u64 {
    let queue_id = match world.query::<RenderQueue>().next() {
        Some((id, _)) => id,
        None => return 0,
    };

    let renderables: Vec<Renderable> = world
        .query::<Transform>()
        .filter_map(|(id, transform)| {
            world.get::<MeshRef>(id).map(|mesh_ref| Renderable {
                mesh: mesh_ref.mesh_handle,
                transform: transform.to_matrix(),
                base_color: mesh_ref.base_color,
                metallic: mesh_ref.metallic,
                roughness: mesh_ref.roughness,
                base_color_texture: mesh_ref.base_color_texture,
                material_mode: mesh_ref.material_mode,
                bone_offset: mesh_ref.bone_offset,
            })
        })
        .collect();

    if let Some(queue) = world.get_mut::<RenderQueue>(queue_id) {
        queue.renderables = renderables;
    }

    0
}

/// Per-frame system that updates all entities with an `AnimatorComponent`
/// and writes the resulting `Transform` back to the ECS world.
///
/// `dt` is the simulation delta in seconds. For deterministic rollback,
/// use a fixed `dt` (e.g., `FIXED_DT`). Returns the number of entities
/// updated.
///
/// Entities with an `AnimatorComponent` but no `Transform` are skipped
/// (no error, just no-op).
///
/// See `specs/005-animation-system/contracts/animation-system-interface.md`
/// section 4.1.
#[cfg(feature = "animation")]
pub fn animation_system(world: &mut World, dt: f32) -> u64 {
    let ids: Vec<_> = world
        .query::<AnimatorComponent>()
        .map(|(id, _)| id)
        .collect();
    let mut count = 0u64;
    for id in ids {
        // Get the model matrix from the animator first (drops the borrow).
        let matrix = match world.get_mut::<AnimatorComponent>(id) {
            Some(animator) => animator.animator.update(dt),
            None => continue,
        };
        // Then write the decomposed transform.
        if let Some(transform) = world.get_mut::<Transform>(id) {
            *transform = decompose_matrix(matrix);
        }
        count += 1;
    }

    // Advance skeletal playback on the same fixed step, so it plays at real
    // speed regardless of render frame rate and is part of the simulated
    // (rollback-checksummed) state.
    let skeletal_ids: Vec<_> = world
        .query::<SkeletalMeshComponent>()
        .map(|(id, _)| id)
        .collect();
    for id in skeletal_ids {
        if let Some(comp) = world.get_mut::<SkeletalMeshComponent>(id) {
            comp.time += dt;
            if comp.auto_cycle && !comp.clips.is_empty() {
                let clip = &comp.clips[comp.current_clip.min(comp.clips.len() - 1)];
                if comp.time >= auto_cycle_show_time(clip) {
                    comp.current_clip = (comp.current_clip + 1) % comp.clips.len();
                    comp.time = 0.0;
                }
            }
        }
    }
    count
}

/// How long the demo shows a clip before moving to the next: looping clips
/// play at least twice (and for 3 s), one-shot clips play once and hold
/// their last pose for half a second.
#[cfg(feature = "animation")]
fn auto_cycle_show_time(clip: &crate::components::SkeletalClip) -> f32 {
    if clip.looping {
        (clip.duration * 2.0).max(3.0)
    } else {
        clip.duration + 0.5
    }
}

/// Phase 5 (skeletal): evaluates the bone matrices of every entity with a
/// `SkeletalMeshComponent`, for upload to the renderer's bone buffer.
///
/// Returns `(bone_offset, matrices)` per skeleton, in entity order. Pass
/// `dt = 0.0` from the render loop: playback time is advanced by
/// [`animation_system`] on each fixed simulation step.
#[cfg(feature = "animation")]
pub fn bone_matrices_system(world: &mut World, dt: f32) -> Vec<(u32, Vec<cgmath::Matrix4<f32>>)> {
    let mut ids: Vec<_> = world
        .query::<SkeletalMeshComponent>()
        .map(|(id, _)| id)
        .collect();
    ids.sort_unstable();

    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(comp) = world.get_mut::<SkeletalMeshComponent>(id) else {
            continue;
        };
        comp.time += dt;
        comp.advance_blend(dt);
        out.push((comp.bone_offset, comp.bone_matrices()));
    }
    out
}

/// Decompose a TRS model matrix back into `Transform { position, rotation,
/// scale }`. Inverse of `Transform::to_matrix()`.
///
/// Algorithm (column-major, T = translation matrix, R = rotation,
/// S = scale):
/// - `position` = matrix.w.xyz() (4th column, first 3 entries)
/// - `scale` = column-vector magnitudes of the upper-left 3x3
/// - `rotation` = upper-left 3x3 with scale divided out, then
///   converted to a quaternion
#[cfg(feature = "animation")]
fn decompose_matrix(m: cgmath::Matrix4<f32>) -> Transform {
    use cgmath::{InnerSpace, Matrix3, Vector3};

    let pos = Vector3::new(m.w.x, m.w.y, m.w.z);
    // Matrix3 doesn't have a direct constructor from Matrix4 in cgmath
    // 0.18, so build it column-by-column from the upper-left 3x3.
    let upper = Matrix3::new(
        m.x.x, m.x.y, m.x.z, m.y.x, m.y.y, m.y.z, m.z.x, m.z.y, m.z.z,
    );

    let scale = Vector3::new(
        upper.x.magnitude(),
        upper.y.magnitude(),
        upper.z.magnitude(),
    );

    // Guard against zero scale (would cause NaN).
    let safe_scale = Vector3::new(scale.x.max(1e-8), scale.y.max(1e-8), scale.z.max(1e-8));

    let rx = Vector3::new(upper.x.x, upper.x.y, upper.x.z) / safe_scale.x;
    let ry = Vector3::new(upper.y.x, upper.y.y, upper.y.z) / safe_scale.y;
    let rz = Vector3::new(upper.z.x, upper.z.y, upper.z.z) / safe_scale.z;
    let rotation_matrix = Matrix3::from_cols(rx, ry, rz);
    let quat: cgmath::Quaternion<f32> = rotation_matrix.into();

    Transform {
        position: [pos.x, pos.y, pos.z],
        rotation: [quat.v.x, quat.v.y, quat.v.z, quat.s],
        scale: [scale.x, scale.y, scale.z],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Rotation3;
    use ecs_core::world::World;
    use rend3::camera::CameraMode;
    use rollback_net::input::{INPUT_RIGHT, INPUT_UP};
    use rollback_net::peer::PlayerInput;

    fn frame_inputs_with_buttons(buttons: u16) -> FrameInputs {
        FrameInputs {
            frame: 0,
            local: PlayerInput {
                buttons: buttons as u32,
                analog_x: 0.0,
                analog_y: 0.0,
            },
            remote: vec![],
        }
    }

    fn spawn_player(world: &mut World, handle: usize, pos: [f32; 3]) -> ecs_core::EntityId {
        let id = world.spawn(());
        world.add_component(id, Player { handle });
        world.add_component(id, Transform::new(pos));
        world.add_component(id, MoveDir::default());
        world.add_component(id, Velocity::default());
        world.add_component(id, MeshRef::default());
        id
    }

    #[test]
    fn test_input_to_move_dir_right() {
        let mut world = World::new();
        let id = spawn_player(&mut world, 0, [0.0, 0.0, 0.0]);

        let meta = FrameMeta {
            frame: 0,
            is_rollback: false,
        };
        input_to_move_dir_system(&mut world, &frame_inputs_with_buttons(INPUT_RIGHT), &meta);

        let dir = world.get::<MoveDir>(id).unwrap();
        assert!(dir.dir[0] > 0.9, "expected right movement");
        assert!(dir.dir[1].abs() < 0.01, "expected no z movement");
    }

    #[test]
    fn test_input_to_move_dir_uses_remote_input_for_remote_player() {
        let mut world = World::new();
        let local = spawn_player(&mut world, 0, [0.0, 0.0, 0.0]);
        let remote = spawn_player(&mut world, 1, [0.0, 0.0, 0.0]);

        let mut inputs = frame_inputs_with_buttons(INPUT_UP);
        inputs.remote.push((
            1,
            PlayerInput {
                buttons: INPUT_RIGHT as u32,
                analog_x: 0.0,
                analog_y: 0.0,
            },
        ));

        let meta = FrameMeta {
            frame: 0,
            is_rollback: false,
        };
        input_to_move_dir_system(&mut world, &inputs, &meta);

        let local_dir = world.get::<MoveDir>(local).unwrap().dir;
        let remote_dir = world.get::<MoveDir>(remote).unwrap().dir;

        assert!(local_dir[1] > 0.9, "local player should move up (z+)");
        assert!(remote_dir[0] > 0.9, "remote player should move right (x+)");
    }

    #[test]
    fn test_movement_system_updates_position() {
        let mut world = World::new();
        let id = spawn_player(&mut world, 0, [0.0, 0.0, 0.0]);

        world.get_mut::<MoveDir>(id).unwrap().dir = [1.0, 0.0];

        let meta = FrameMeta {
            frame: 0,
            is_rollback: false,
        };
        movement_system(&mut world, &frame_inputs_with_buttons(0), &meta);

        let pos = world.get::<Transform>(id).unwrap().position;
        assert!(pos[0] > 0.0, "expected x movement");
        assert_eq!(pos[2], 0.0);
    }

    #[test]
    fn test_camera_follow_system_tracks_target() {
        let mut world = World::new();
        let target = world.spawn(());
        world.add_component(target, Transform::new([5.0, 0.0, 5.0]));

        let camera_id = world.spawn(());
        world.add_component(
            camera_id,
            Camera {
                mode: CameraMode::Follow {
                    target_entity: target,
                    offset: [0.0, 2.0, 5.0],
                    lerp_speed: 1000.0,
                    current_target: [0.0, 0.0, 0.0],
                },
            },
        );

        let meta = FrameMeta {
            frame: 0,
            is_rollback: false,
        };
        camera_follow_system(&mut world, &frame_inputs_with_buttons(0), &meta);

        let camera = world.get::<Camera>(camera_id).unwrap();
        if let CameraMode::Follow { current_target, .. } = camera.mode {
            assert!(
                (current_target[0] - 5.0).abs() < 0.01,
                "camera should track target x"
            );
            assert!(
                (current_target[2] - 5.0).abs() < 0.01,
                "camera should track target z"
            );
        } else {
            panic!("expected follow mode");
        }
    }

    #[test]
    fn test_world_to_renderables_system_populates_queue() {
        let mut world = World::new();
        let root = world.spawn(());
        world.add_component(root, RenderQueue::default());

        let player = spawn_player(&mut world, 0, [1.0, 0.0, 0.0]);
        world.get_mut::<MeshRef>(player).unwrap().base_color = [1.0, 0.0, 0.0, 1.0];

        let meta = FrameMeta {
            frame: 0,
            is_rollback: false,
        };
        world_to_renderables_system(&mut world, &frame_inputs_with_buttons(0), &meta);

        let queue = world.get::<RenderQueue>(root).unwrap();
        assert_eq!(queue.renderables.len(), 1);
        assert_eq!(queue.renderables[0].base_color, [1.0, 0.0, 0.0, 1.0]);
    }

    #[cfg(feature = "animation")]
    fn spawn_animated_entity(world: &mut World, pos: [f32; 3]) -> ecs_core::EntityId {
        let id = world.spawn(());
        world.add_component(id, Transform::new(pos));
        world.add_component(id, AnimatorComponent::default());
        id
    }

    #[cfg(feature = "animation")]
    #[test]
    fn test_animation_system_advances_player_time() {
        let mut world = World::new();
        let id = spawn_animated_entity(&mut world, [0.0, 0.0, 0.0]);

        let n = animation_system(&mut world, FIXED_DT);
        assert_eq!(n, 1, "one entity should be updated");

        let anim = world.get::<AnimatorComponent>(id).unwrap();
        assert!(
            anim.animator.player.time > 0.0,
            "player.time should advance after animation_system"
        );
    }

    #[cfg(feature = "animation")]
    #[test]
    fn test_animation_system_with_no_animators_returns_zero() {
        let mut world = World::new();
        let _id = world.spawn(());
        world.add_component(_id, Transform::new([0.0, 0.0, 0.0]));
        let n = animation_system(&mut world, FIXED_DT);
        assert_eq!(n, 0);
    }

    #[cfg(feature = "animation")]
    #[test]
    fn test_animation_system_writes_transform_from_animator() {
        // The default Animator has an empty Animation, so evaluate
        // returns identity. The resulting Transform should be the
        // identity transform.
        let mut world = World::new();
        let id = spawn_animated_entity(&mut world, [0.0, 0.0, 0.0]);

        // Force a real animation with a non-identity position.
        let anim_comp = world.get_mut::<AnimatorComponent>(id).unwrap();
        anim_comp.animator.current = {
            let mut a = animation::Animation::new(1.0);
            a.add_position_key(0.0, cgmath::Vector3::new(3.0, 4.0, 5.0));
            a.add_position_key(1.0, cgmath::Vector3::new(7.0, 8.0, 9.0));
            a
        };
        anim_comp.animator.player.time = 0.5;

        animation_system(&mut world, 0.0); // dt=0 to avoid advancing time

        let transform = world.get::<Transform>(id).unwrap();
        // At time=0.5, position should be midpoint of (3,4,5) and (7,8,9)
        // = (5, 6, 7). Default rotation is identity, default scale is
        // (1, 1, 1).
        assert!(
            (transform.position[0] - 5.0).abs() < 1e-4,
            "x = {}",
            transform.position[0]
        );
        assert!(
            (transform.position[1] - 6.0).abs() < 1e-4,
            "y = {}",
            transform.position[1]
        );
        assert!(
            (transform.position[2] - 7.0).abs() < 1e-4,
            "z = {}",
            transform.position[2]
        );
        // Scale: empty scale track, default (1, 1, 1).
        assert!((transform.scale[0] - 1.0).abs() < 1e-4);
    }

    #[cfg(feature = "animation")]
    #[test]
    fn test_decompose_matrix_round_trip_with_transform() {
        // For a TRS matrix built from a Transform, decompose should
        // recover the same Transform (modulo quaternion sign
        // ambiguity).
        let original = Transform {
            position: [1.0, 2.0, 3.0],
            rotation: {
                // 90 deg about z
                let q = cgmath::Quaternion::from_angle_z(cgmath::Deg(90.0));
                [q.v.x, q.v.y, q.v.z, q.s]
            },
            scale: [2.0, 0.5, 1.5],
        };
        let m: cgmath::Matrix4<f32> = original.to_matrix().into();
        let decomposed = decompose_matrix(m);

        // Position should match exactly.
        for i in 0..3 {
            assert!(
                (decomposed.position[i] - original.position[i]).abs() < 1e-4,
                "position[{}] = {} expected {}",
                i,
                decomposed.position[i],
                original.position[i]
            );
        }
        // Scale should match exactly.
        for i in 0..3 {
            assert!(
                (decomposed.scale[i] - original.scale[i]).abs() < 1e-4,
                "scale[{}] = {} expected {}",
                i,
                decomposed.scale[i],
                original.scale[i]
            );
        }
        // Rotation: compare via the resulting matrix.
        let original_mat: cgmath::Matrix4<f32> = original.to_matrix().into();
        let decomposed_mat: cgmath::Matrix4<f32> = decomposed.to_matrix().into();
        for col in 0..4 {
            for row in 0..4 {
                let a = original_mat[col][row];
                let b = decomposed_mat[col][row];
                assert!(
                    (a - b).abs() < 1e-3,
                    "matrix[{}][{}] = {} expected {}",
                    col,
                    row,
                    b,
                    a
                );
            }
        }
    }

    #[cfg(feature = "animation")]
    fn one_bone_skeleton(
        offset: u32,
        clips: Vec<crate::components::SkeletalClip>,
    ) -> SkeletalMeshComponent {
        let mut mesh = animation::SkeletalMesh::new();
        let _ = mesh.add_bone_with_parent(
            <cgmath::Matrix4<f32> as cgmath::SquareMatrix>::identity(),
            None,
        );
        SkeletalMeshComponent {
            skeletal: mesh,
            clips,
            bone_offset: offset,
            ..Default::default()
        }
    }

    #[cfg(feature = "animation")]
    fn clip(name: &str, duration: f32, looping: bool) -> crate::components::SkeletalClip {
        let mut a = animation::Animation::new(duration);
        a.add_position_key(0.0, cgmath::Vector3::new(0.0, 0.0, 0.0));
        a.add_position_key(duration, cgmath::Vector3::new(1.0, 0.0, 0.0));
        crate::components::SkeletalClip {
            name: name.into(),
            bones: vec![Some(a)],
            duration,
            looping,
            events: Vec::new(),
        }
    }

    // Changing clips eases out of the pose on screen, also when the change
    // comes in the middle of another blend; a plain `play` cuts.
    #[cfg(feature = "animation")]
    #[test]
    fn clip_changes_blend_from_the_pose_on_screen() {
        let mut c = one_bone_skeleton(0, vec![clip("a", 1.0, false), clip("b", 1.0, false)]);
        let x = |c: &SkeletalMeshComponent| c.bone_matrices()[0].w.x;
        c.time = 1.0;
        assert!((x(&c) - 1.0).abs() < 1e-6, "end of a");

        assert!(c.play_blended("b", 0.1));
        assert!((x(&c) - 1.0).abs() < 1e-6, "still a's pose");
        c.advance_blend(0.05);
        assert!((x(&c) - 0.5).abs() < 1e-5, "halfway to b's start");

        assert!(c.play_blended("a", 0.1));
        assert!((x(&c) - 0.5).abs() < 1e-5, "no jump when interrupted");
        c.advance_blend(0.1);
        assert!(c.blend.is_none());
        assert!(x(&c).abs() < 1e-6, "all a");

        c.time = 1.0;
        assert!(!c.play_blended("missing", 0.1));
        assert!((x(&c) - 1.0).abs() < 1e-6, "unknown clip changes nothing");
        assert!(c.play("b"));
        assert!(x(&c).abs() < 1e-6, "play cuts");
    }

    // Two characters on screen: each skeleton is evaluated and keeps its own
    // offset in the shared bone buffer (only the first one used to be).
    #[cfg(feature = "animation")]
    #[test]
    fn bone_matrices_for_every_skeleton() {
        let mut world = World::new();
        let a = world.spawn(());
        world.add_component(a, one_bone_skeleton(0, vec![clip("idle", 1.0, true)]));
        let b = world.spawn(());
        world.add_component(b, one_bone_skeleton(16, vec![clip("idle", 1.0, true)]));

        let out = bone_matrices_system(&mut world, 0.0);
        let offsets: Vec<u32> = out.iter().map(|(o, _)| *o).collect();
        assert_eq!(offsets, [0, 16]);
        assert!(out.iter().all(|(_, m)| m.len() == 1));
    }

    #[cfg(feature = "animation")]
    #[test]
    fn one_shot_clip_holds_last_pose_and_looping_clip_wraps() {
        let once = clip("chop", 0.8, false);
        assert_eq!(once.sample_time(5.0), 0.8);
        let looped = clip("idle", 2.0, true);
        assert!((looped.sample_time(5.0) - 1.0).abs() < 1e-6);
    }

    #[cfg(feature = "animation")]
    #[test]
    fn auto_cycle_moves_to_next_clip() {
        let mut world = World::new();
        let id = world.spawn(());
        let mut comp =
            one_bone_skeleton(0, vec![clip("chop", 0.8, false), clip("idle", 2.0, true)]);
        comp.auto_cycle = true;
        world.add_component(id, comp);

        // chop (one-shot) is shown for 0.8 s + 0.5 s hold.
        for _ in 0..60 {
            animation_system(&mut world, 1.0 / 60.0);
        }
        assert_eq!(
            world.get::<SkeletalMeshComponent>(id).unwrap().current_clip,
            0
        );
        for _ in 0..30 {
            animation_system(&mut world, 1.0 / 60.0);
        }
        let comp = world.get::<SkeletalMeshComponent>(id).unwrap();
        assert_eq!(comp.current().unwrap().name, "idle");
        assert!(comp.time < 0.5);
    }

    #[cfg(feature = "animation")]
    #[test]
    fn play_switches_clip_by_name() {
        let mut comp =
            one_bone_skeleton(0, vec![clip("idle", 2.0, true), clip("jump", 1.0, false)]);
        comp.time = 1.5;
        assert!(comp.play("jump"));
        assert_eq!((comp.current_clip, comp.time), (1, 0.0));
        assert!(!comp.play("missing"));
        assert_eq!(comp.current_clip, 1);
    }
}
