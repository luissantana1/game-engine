use std::cell::RefCell;

use cgmath::Matrix4;
use rend3::{CameraParams, RenderConfig, Renderable, Renderer, Scene};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

struct App {
    window: Option<Window>,
    renderer: Option<RefCell<Renderer>>,
    theta: f32,
    phi: f32,
    distance: f32,
    rotation: f32,
}

impl App {
    fn new() -> Self {
        Self {
            window: None,
            renderer: None,
            theta: 0.0,
            phi: 0.0,
            distance: 3.0,
            rotation: 0.0,
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window_attrs = Window::default_attributes()
            .with_title("Game Engine")
            .with_inner_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64));
        let window = event_loop.create_window(window_attrs).unwrap();

        let config = RenderConfig::default();
        let renderer = Renderer::new(&window, config).expect("Failed to create renderer");
        self.renderer = Some(RefCell::new(renderer));
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                if let Some(ref renderer) = self.renderer {
                    let mut r = renderer.borrow_mut();

                    let mut scene = Scene::default();
                    scene.renderables.push(Renderable {
                        mesh: rend3::renderer::DEFAULT_CUBE_HANDLE,
                        transform: Matrix4::from_angle_y(cgmath::Rad(self.rotation)).into(),
                        base_color: [1.0, 1.0, 1.0, 1.0],
                        metallic: 0.0,
                        roughness: 0.5,
                        base_color_texture: None,
                        ..Default::default()
                    });

                    let camera = CameraParams {
                        position: [
                            self.distance * self.theta.sin() * self.phi.cos(),
                            self.distance * self.phi.sin(),
                            self.distance * self.theta.cos() * self.phi.cos(),
                        ],
                        target: [0.0, 0.0, 0.0],
                        up: [0.0, 1.0, 0.0],
                        fov_y_radians: std::f32::consts::FRAC_PI_4,
                        near_plane: 0.1,
                        far_plane: 100.0,
                    };

                    if let Some(window) = &self.window {
                        r.render_frame(window, &scene, &camera, None);
                    }
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let step = 0.1;
                    match code {
                        KeyCode::ArrowLeft => self.theta -= step,
                        KeyCode::ArrowRight => self.theta += step,
                        KeyCode::ArrowUp => self.phi = (self.phi + step).min(1.5),
                        KeyCode::ArrowDown => self.phi = (self.phi - step).max(-1.5),
                        KeyCode::KeyZ => self.distance = (self.distance - 0.3).max(1.0),
                        KeyCode::KeyX => self.distance = (self.distance + 0.3).min(20.0),
                        KeyCode::KeyC => self.rotation += step,
                        KeyCode::KeyV => self.rotation -= step,
                        _ => {}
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
        self.renderer.take();
    }
}

fn main() {
    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    event_loop.run_app(&mut app).unwrap();
}
