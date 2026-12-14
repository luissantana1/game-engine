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
        let (dx, dy) = direction(input.buttons as u8);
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
        }
    }
    count
}

/// Phase 5 (skeletal): per-frame system that evaluates bone
/// matrices for entities with a `SkeletalMeshComponent` and
/// returns the matrices to be uploaded to the GPU SSBO.
///
/// The current implementation uses one global bone SSBO, so this
/// function evaluates only the FIRST skeletal mesh entity it finds.
/// A future enhancement would track per-mesh SSBOs.
///
/// Returns the bone matrices to upload, or an empty Vec if no
/// skeletal mesh entity exists.
#[cfg(feature = "animation")]
/// Pass `dt = 0.0` from the render loop: playback time is advanced by
/// [`animation_system`] on each fixed simulation step.
pub fn bone_matrices_system(world: &mut World, dt: f32) -> Vec<cgmath::Matrix4<f32>> {
    use animation::Animation;

    let id = match world.query::<SkeletalMeshComponent>().next() {
        Some((id, _)) => id,
        None => return Vec::new(),
    };

    let (animations, times, mesh): (Vec<Animation>, Vec<f32>, animation::SkeletalMesh) = {
        let Some(comp) = world.get_mut::<SkeletalMeshComponent>(id) else {
            return Vec::new();
        };
        comp.time += dt;
        let bone_count = comp.skeletal.bone_count as usize;
        // Use per-bone animations where provided, identity elsewhere.
        // Wrap time so animations loop continuously.
        let animations: Vec<Animation> = (0..bone_count)
            .map(|i| {
                comp.bone_animations
                    .get(i)
                    .and_then(|a| a.clone())
                    .unwrap_or_default()
            })
            .collect();
        // Loop every bone on the whole clip's length. Wrapping per bone would
        // desync bones whose tracks are shorter than the clip (and single-key
        // tracks have a duration of 0).
        let clip_duration = animations.iter().map(|a| a.duration).fold(0.0f32, f32::max);
        let clip_time = if clip_duration > 0.0 {
            comp.time.rem_euclid(clip_duration)
        } else {
            0.0
        };
        let times = vec![clip_time; animations.len()];
        (animations, times, comp.skeletal.clone())
    };

    let anim_refs: Vec<&Animation> = animations.iter().collect();
    let result = mesh
        .evaluate_bone_transforms(&anim_refs, &times)
        .unwrap_or_default();

    // Diagnostic: log bone matrix AABB so we can see if `world * IBM`
    // is producing identity (rest pose, expected) or a wrong scale
    // (if the IBM scale mismatch is present).
    if !result.is_empty() {
        let mut x_min = f32::MAX;
        let mut x_max = f32::MIN;
        let mut y_min = f32::MAX;
        let mut y_max = f32::MIN;
        let mut z_min = f32::MAX;
        let mut z_max = f32::MIN;
        for m in &result {
            let t = m.w;
            x_min = x_min.min(t.x);
            x_max = x_max.max(t.x);
            y_min = y_min.min(t.y);
            y_max = y_max.max(t.y);
            z_min = z_min.min(t.z);
            z_max = z_max.max(t.z);
        }
        tracing::info!(
            "BONE-MATRIX AABB: x=[{:.3},{:.3}] y=[{:.3},{:.3}] z=[{:.3},{:.3}] ({} bones)",
            x_min,
            x_max,
            y_min,
            y_max,
            z_min,
            z_max,
            result.len(),
        );
    }

    // Diagnostic: log animation state for first animated bone.
    let mut found_animated = false;
    for (i, anim) in animations.iter().enumerate() {
        if !anim.is_empty() {
            let has_rot = !anim.rotation_keys.is_empty();
            let has_pos = !anim.position_keys.is_empty();
            let rk = anim.rotation_keys.first().map(|k| (k.time,));
            tracing::info!(
                "SYS-DIAG bone[{}]: time={:.4}s duration={:.3}s rot_keys={} pos_keys={} \
                rot_count={} pos_count={} first_rot_time={:?}",
                i,
                times[i],
                anim.duration,
                has_rot,
                has_pos,
                anim.rotation_keys.len(),
                anim.position_keys.len(),
                rk,
            );
            found_animated = true;
            break;
        }
    }
    if !found_animated {
        tracing::info!("SYS-DIAG: ALL bones have EMPTY animations");
    }

    result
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

    fn frame_inputs_with_buttons(buttons: u8) -> FrameInputs {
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
}
