use cgmath::SquareMatrix;
use rend3::{
    CameraMode, CameraParams, FrameResult, Light, MeshData, RenderConfig, Renderable, Scene,
};

#[test]
fn test_render_config_default() {
    let config = RenderConfig::default();
    assert_eq!(config.window_size, (800, 600));
    assert!(config.vsync);
    assert_eq!(config.target_fps, 60);
}

#[test]
fn test_scene_default() {
    let scene = Scene::default();
    assert!(scene.renderables.is_empty());
    assert_eq!(scene.ambient_light, [0.1, 0.1, 0.15]);
}

#[test]
fn test_camera_params_default() {
    let cam = CameraParams::default();
    assert_eq!(cam.position, [0.0, 2.0, 5.0]);
    assert_eq!(cam.target, [0.0, 0.0, 0.0]);
    assert_eq!(cam.up, [0.0, 1.0, 0.0]);
    assert!((cam.fov_y_radians - std::f32::consts::FRAC_PI_4).abs() < 1e-6);
    assert!((cam.near_plane - 0.1).abs() < 1e-6);
    assert!((cam.far_plane - 100.0).abs() < 1e-6);
}

#[test]
fn test_camera_view_matrix() {
    let cam = CameraParams::default();
    let view = cam.view_matrix();
    assert_eq!(view.x.w, 0.0);
    assert_eq!(view.y.w, 0.0);
    assert_eq!(view.z.w, 0.0);
}

#[test]
fn test_camera_projection_matrix() {
    let cam = CameraParams::default();
    let proj = cam.projection_matrix(800.0 / 600.0);
    assert!((proj.x.x - 1.0).abs() > 1e-6);
}

#[test]
fn test_orbit_camera_mode() {
    let mode = CameraMode::orbit(0.0, 0.0, 5.0, [0.0, 0.0, 0.0]);
    let cam = CameraParams::from_mode(&mode);
    assert!((cam.position[2] - 5.0).abs() < 1e-5);
    assert_eq!(cam.target, [0.0, 0.0, 0.0]);
}

#[test]
fn test_orbit_camera_view_matrix() {
    let mode = CameraMode::orbit(0.0, 0.0, 5.0, [0.0, 0.0, 0.0]);
    let cam = CameraParams::from_mode(&mode);
    let view = cam.view_matrix();
    assert_eq!(view.x.w, 0.0);
}

#[test]
fn test_first_person_camera_mode() {
    let mode = CameraMode::first_person(0.0, 0.0, [1.0, 2.0, 3.0]);
    let cam = CameraParams::from_mode(&mode);
    assert_eq!(cam.position, [1.0, 2.0, 3.0]);
}

#[test]
fn test_follow_camera_mode() {
    let mode = CameraMode::follow(0, [0.0, 5.0, 10.0]);
    let cam = CameraParams::from_mode(&mode);
    assert_eq!(cam.target, [0.0, 0.0, 0.0]);
}

#[test]
fn test_mesh_data_create() {
    let mesh = MeshData {
        vertices: vec![],
        indices: vec![],
    };
    assert!(mesh.vertices.is_empty());
    assert!(mesh.indices.is_empty());
}

#[test]
fn test_renderable_struct() {
    let renderable = Renderable {
        mesh: 0,
        transform: cgmath::Matrix4::identity().into(),
        base_color: [1.0, 1.0, 1.0, 1.0],
        metallic: 0.0,
        roughness: 0.5,
        base_color_texture: None,
        ..Default::default()
    };
    assert_eq!(renderable.mesh, 0);
    assert_eq!(renderable.metallic, 0.0);
    assert_eq!(renderable.roughness, 0.5);
}

#[test]
fn test_frame_result_default() {
    let result = FrameResult {
        gpu_time_us: 0,
        triangles_drawn: 0,
        draw_calls: 0,
    };
    assert_eq!(result.gpu_time_us, 0);
    assert_eq!(result.triangles_drawn, 0);
    assert_eq!(result.draw_calls, 0);
}

#[test]
fn test_light_struct() {
    let light = Light {
        position: [0.0, 10.0, 0.0],
        color: [1.0, 1.0, 1.0],
        intensity: 1.0,
        light_type: rend3::LightType::Point,
        casts_shadows: false,
    };
    assert_eq!(light.position, [0.0, 10.0, 0.0]);
}
