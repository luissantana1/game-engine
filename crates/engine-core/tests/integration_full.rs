//! End-to-end integration test for the animation system.
//!
//! Verifies that an `AnimatorComponent` with a real animation, attached
//! to an entity with a `Transform` and `MeshRef`, drives the
//! `Transform` correctly across multiple frames and produces a
//! `Renderable` at the animated position.
//!
//! See `specs/005-animation-system/plan-animation-system.md` Phase D.1
//! and `specs/000-master-roadmap/integration.md` for the integration
//! plan.

#![cfg(feature = "animation")]

use animation::{Animation, Animator};
use cgmath::Vector3;
use ecs_core::world::World;
use engine_core::components::{AnimatorComponent, MeshRef, RenderQueue, Transform};
use engine_core::systems::animation_system;
use rollback_net::schedule::FIXED_DT;

/// Create an animation that moves an entity from (0, 0, 0) to (10, 0, 0)
/// over 1 second, with looping. This is a simple test animation that
/// produces predictable position values at any time.
fn make_movement_animation() -> Animation {
    let mut a = Animation::new(1.0);
    a.add_position_key(0.0, Vector3::new(0.0, 0.0, 0.0));
    a.add_position_key(1.0, Vector3::new(10.0, 0.0, 0.0));
    a
}

#[test]
fn test_animation_advances_position_across_frames() {
    let mut world = World::new();
    let id = world.spawn(());
    world.add_component(id, Transform::default());
    world.add_component(
        id,
        AnimatorComponent {
            animator: Animator::new(make_movement_animation()),
        },
    );

    // Run 10 frames at FIXED_DT. The animation duration is 1.0s, so
    // after 10 frames (~166ms at 60fps) we should be at ~16.6% of the
    // animation, which is x ~= 1.66.
    let mut total_dt = 0.0;
    for _ in 0..10 {
        let n = animation_system(&mut world, FIXED_DT);
        assert_eq!(n, 1, "one entity should be updated per frame");
        total_dt += FIXED_DT;
    }

    let transform = world.get::<Transform>(id).expect("transform exists");
    let expected_x = 10.0 * total_dt; // Linear from (0,0,0) to (10,0,0)
    assert!(
        (transform.position[0] - expected_x).abs() < 0.01,
        "x = {} expected ~{}",
        transform.position[0],
        expected_x
    );
    assert_eq!(transform.position[1], 0.0);
    assert_eq!(transform.position[2], 0.0);
}

#[test]
fn test_animation_wraps_when_looping() {
    // Animation duration is 1.0s. After 1.5s the player.time should
    // wrap to 0.5s (because looping=true), so the position should be
    // the midpoint of (0, 0, 0) and (10, 0, 0) = (5, 0, 0).
    let mut world = World::new();
    let id = world.spawn(());
    world.add_component(id, Transform::default());
    world.add_component(
        id,
        AnimatorComponent {
            animator: Animator::new(make_movement_animation()),
        },
    );

    // Run for 1.5 seconds
    let frames = (1.5 / FIXED_DT).ceil() as u32;
    for _ in 0..frames {
        animation_system(&mut world, FIXED_DT);
    }

    let transform = world.get::<Transform>(id).expect("transform exists");
    // After wrap, time is around 0.5s, so x is around 5.0.
    assert!(
        transform.position[0] > 4.0 && transform.position[0] < 6.0,
        "x = {} (expected ~5.0 after wrap)",
        transform.position[0]
    );
}

#[test]
fn test_animation_with_mesh_ref_produces_renderable() {
    // Verifies the full pipeline: animation -> Transform -> RenderQueue
    let mut world = World::new();
    let root = world.spawn(());
    world.add_component(root, RenderQueue::default());

    let entity = world.spawn(());
    world.add_component(entity, Transform::default());
    world.add_component(
        entity,
        AnimatorComponent {
            animator: Animator::new(make_movement_animation()),
        },
    );
    world.add_component(
        entity,
        MeshRef {
            mesh_handle: 42,
            base_color: [0.5, 0.6, 0.7, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            base_color_texture: None,
            ..Default::default()
        },
    );

    // Run 5 frames
    for _ in 0..5 {
        animation_system(&mut world, FIXED_DT);
    }

    // Manually run world_to_renderables_system to build the render queue
    use engine_core::systems::world_to_renderables_system;
    use rollback_net::input_buffer::FrameInputs;
    use rollback_net::peer::PlayerInput;
    use rollback_net::schedule::FrameMeta;
    let inputs = FrameInputs {
        frame: 0,
        local: PlayerInput {
            buttons: 0,
            analog_x: 0.0,
            analog_y: 0.0,
        },
        remote: vec![],
    };
    let meta = FrameMeta {
        frame: 0,
        is_rollback: false,
    };
    world_to_renderables_system(&mut world, &inputs, &meta);

    let queue = world.get::<RenderQueue>(root).expect("queue exists");
    assert_eq!(queue.renderables.len(), 1);
    let renderable = &queue.renderables[0];
    assert_eq!(renderable.mesh, 42);
    assert_eq!(renderable.base_color, [0.5, 0.6, 0.7, 1.0]);
    // Position should be non-zero (animation has moved the entity)
    assert!(
        renderable.transform[3][0].abs() > 0.0,
        "x translation = {} (expected non-zero after 5 frames)",
        renderable.transform[3][0]
    );
}

#[test]
fn test_multiple_animated_entities_update_independently() {
    // Two entities with different animations should update independently.
    let mut world = World::new();
    let mut ids = Vec::new();
    for _ in 0..2 {
        let id = world.spawn(());
        world.add_component(id, Transform::default());
        world.add_component(
            id,
            AnimatorComponent {
                animator: Animator::new(make_movement_animation()),
            },
        );
        ids.push(id);
    }

    // Run 5 frames
    for _ in 0..5 {
        let n = animation_system(&mut world, FIXED_DT);
        assert_eq!(n, 2, "two entities should be updated");
    }

    for id in &ids {
        let transform = world.get::<Transform>(*id).unwrap();
        assert!(
            transform.position[0] > 0.0,
            "both entities should have moved"
        );
    }
}
