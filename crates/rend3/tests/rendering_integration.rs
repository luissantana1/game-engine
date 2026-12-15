use cgmath::SquareMatrix;
use rend3::{CameraParams, Light, LightType, RenderConfig, Renderer, Scene};
use winit::event_loop::EventLoop;

/// Requires a Vulkan-capable display. Run with `cargo test -- --ignored`.
#[test]
#[ignore]
#[allow(deprecated)]
fn test_render_lit_cube() {
    let event_loop = EventLoop::new().unwrap();
    let window_attrs = winit::window::Window::default_attributes().with_title("Render Test");
    let window = event_loop.create_window(window_attrs).unwrap();

    let config = RenderConfig::default();
    let mut renderer = Renderer::new(&window, config).expect("Failed to create renderer");

    let mut scene = Scene::default();
    scene.renderables.push(rend3::Renderable {
        mesh: rend3::DEFAULT_CUBE_HANDLE,
        transform: cgmath::Matrix4::identity().into(),
        base_color: [1.0, 1.0, 1.0, 1.0],
        metallic: 0.0,
        roughness: 0.5,
        base_color_texture: None,
        ..Default::default()
    });

    let camera = CameraParams::default();
    let result = renderer.render_frame(&window, &scene, &camera, None);
    assert!(result.triangles_drawn > 0);
    assert!(result.draw_calls > 0);
}

/// Requires a Vulkan-capable display. Run with `cargo test -- --ignored`.
/// Exercises the Forward+ tile light culling compute path with the maximum
/// supported lights.
#[test]
#[ignore]
#[allow(deprecated)]
fn test_forward_plus_light_culling() {
    let event_loop = EventLoop::new().unwrap();
    let window_attrs = winit::window::Window::default_attributes().with_title("Forward+ Test");
    let window = event_loop.create_window(window_attrs).unwrap();

    let config = RenderConfig::default();
    let mut renderer = Renderer::new(&window, config).expect("Failed to create renderer");

    let mut scene = Scene::default();
    scene.renderables.push(rend3::Renderable {
        mesh: rend3::DEFAULT_CUBE_HANDLE,
        transform: cgmath::Matrix4::identity().into(),
        base_color: [1.0, 1.0, 1.0, 1.0],
        metallic: 0.0,
        roughness: 0.5,
        base_color_texture: None,
        ..Default::default()
    });

    // Fill the UBO with a mix of directional, point, and spot lights.
    for i in 0..8 {
        let ty = match i % 3 {
            0 => LightType::Directional,
            1 => LightType::Point,
            _ => LightType::Spot,
        };
        scene.lights.push(Light {
            position: [(i as f32 - 3.5) * 2.0, 4.0, (i as f32 - 3.5) * 1.5],
            color: [0.5, 0.5, 0.5],
            intensity: 2.0,
            light_type: ty,
            casts_shadows: false,
        });
    }

    let camera = CameraParams::default();
    let result = renderer.render_frame(&window, &scene, &camera, None);
    assert!(result.triangles_drawn > 0);
    assert!(result.draw_calls > 0);
}
