use ecs_core::world::World;
use rend3::Renderable;
use rollback_net::input::direction;
use rollback_net::input_buffer::FrameInputs;
use rollback_net::schedule::{FIXED_DT, FrameMeta};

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

            if let Some(camera) = world.get_mut::<Camera>(camera_id) {
                if let rend3::camera::CameraMode::Follow {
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
                base_color_texture: None,
            })
        })
        .collect();

    if let Some(queue) = world.get_mut::<RenderQueue>(queue_id) {
        queue.renderables = renderables;
    }

    0
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
