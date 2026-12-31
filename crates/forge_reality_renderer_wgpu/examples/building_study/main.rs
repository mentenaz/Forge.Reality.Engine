// SPDX-License-Identifier: GPL-3.0-or-later
//! A study: how real can a window in a brick wall look? The first of the
//! building elements, taken as the leaf study took a leaf before a tree. It has
//! its own drawing program and touches nothing else.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example building_study`
//!
//! Drag to look round it, right-drag to move the sun, scroll to come nearer.
//! It starts with six kinds in one wall; T goes through them one by one. Keys 1
//! to 6 add one thing at a time, B puts the sun low, R starts again.
//! While it is being moved it is drawn quickly, without shadows and with rough
//! edges; the whole picture follows when it comes to rest.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Context as _;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.55;
/// Where it is first seen from and lit from, as turn and height.
const VIEW: [f32; 2] = [0.42, 0.08];
const SUN: [f32; 2] = [-0.6, 0.75];
const DISTANCE: f32 = 4.4;
/// How far off all of them are seen from, and turned how far.
const ALL_DISTANCE: f32 = 12.2;
const ALL_TURN: f32 = 0.2;
/// How long after the last movement the whole picture is drawn.
const REST: Duration = Duration::from_millis(250);
/// The kinds of window, in the order the drawing program numbers them, and last
/// all of them in one wall.
const KINDS: [&str; 7] = [
    "casement",
    "sash",
    "arched",
    "cottage with shutters",
    "modern",
    "round",
    "all six",
];
const ALL: usize = 6;
const STAGES: [&str; 6] = [
    "1: a cut-out in a wall, as the town is drawn",
    "2: with the colours of brick, mortar, stone and paint",
    "3: with the depth of joints, sill, lintel and frame",
    "4: with glass that mirrors the street and shows the room",
    "5: with years of weather",
    "6: with shadows and the dimness of corners",
];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    light: [f32; 4],
    stage: [f32; 4],
}

struct Study {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    /// The format drawn in: the surface's, encoding sRGB as it is written.
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    bindings: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    stage: usize,
    kind: usize,
    pointer: [f64; 2],
    held: Option<MouseButton>,
    /// When it was last moved, while it is still drawn quickly for that.
    moved: Option<Instant>,
}

impl Study {
    fn new(event_loop: &ActiveEventLoop) -> anyhow::Result<Self> {
        let window = Arc::new(event_loop.create_window(
            Window::default_attributes().with_inner_size(PhysicalSize::new(1000, 900)),
        )?);
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .context("No graphics adapter")?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
        let size = window.inner_size();
        let mut configuration = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("The window cannot be drawn to")?;
        let format = configuration.format.add_srgb_suffix();
        configuration.view_formats = vec![format];
        surface.configure(&device, &configuration);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("building_study"),
            source: wgpu::ShaderSource::Wgsl(include_str!("window.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("building_study"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("window_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("window_fragment"),
                targets: &[Some(format.into())],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("building_study_uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("building_study_bindings"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        println!("Drag: look round | Right drag: sun | Scroll: nearer | Keys 1-6: add detail");
        println!("T: kind of window | B: sun low | R: start again | Esc: close");
        println!("Drawing on {}", adapter.get_info().name);
        let mut study = Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            pipeline,
            bindings,
            uniforms,
            view: VIEW,
            sun: SUN,
            distance: DISTANCE,
            stage: STAGES.len(),
            kind: ALL,
            pointer: [0.0; 2],
            held: None,
            moved: None,
        };
        study.reset();
        Ok(study)
    }

    fn reset(&mut self) {
        self.view = VIEW;
        self.sun = SUN;
        self.distance = DISTANCE;
        if self.kind == ALL {
            self.view[0] = ALL_TURN;
            self.distance = ALL_DISTANCE;
        }
        self.set_stage(STAGES.len());
    }

    fn set_stage(&mut self, stage: usize) {
        self.stage = stage;
        self.window.set_title(&format!(
            "Building study - {}: {}  (keys 1-6, T)",
            KINDS[self.kind],
            STAGES[stage - 1]
        ));
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.configuration.width = size.width;
        self.configuration.height = size.height;
        self.surface.configure(&self.device, &self.configuration);
    }

    fn draw(&mut self) {
        let surface_texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.resize(self.window.inner_size());
                self.window.request_redraw();
                return;
            }
            _ => return,
        };
        let size = [self.configuration.width, self.configuration.height].map(|side| side as f32);
        let out = direction(self.view);
        let eye = out.map(|value| value * self.distance);
        let forward = out.map(|value| -value);
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        let half = (FIELD / 2.0).tan();
        let wide = half * size[0] / size[1];
        let [sun_x, sun_y, sun_z] = direction(self.sun);
        let uniforms = Uniforms {
            eye: [eye[0], eye[1], eye[2], size[1]],
            right: [right[0] * wide, right[1] * wide, right[2] * wide, 0.0],
            up: [up[0] * half, up[1] * half, up[2] * half, 0.0],
            forward: [forward[0], forward[1], forward[2], 0.0],
            light: [sun_x, sun_y, sun_z, size[0]],
            stage: [
                self.stage as f32,
                if self.moved.is_some() { 1.0 } else { 0.0 },
                self.kind as f32,
                0.0,
            ],
        };
        self.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        let shown = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.format),
                ..Default::default()
            });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("building_study"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &shown,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bindings, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(surface_texture);
    }

    /// Whether anything changed that needs drawing.
    fn handle(&mut self, event: WindowEvent) -> bool {
        match event {
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::MouseInput { state, button, .. } => {
                self.held = (state == ElementState::Pressed).then_some(button);
                // Letting go brings the whole picture at once.
                return self.held.is_none() && self.moved.take().is_some();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let by = [
                    (position.x - self.pointer[0]) as f32 * 0.006,
                    (position.y - self.pointer[1]) as f32 * 0.006,
                ];
                self.pointer = [position.x, position.y];
                match self.held {
                    // Never round to behind the wall.
                    Some(MouseButton::Left) => {
                        self.view[0] = (self.view[0] - by[0]).clamp(-1.25, 1.25);
                        self.view[1] = (self.view[1] + by[1]).clamp(-0.6, 1.0);
                    }
                    Some(MouseButton::Right) => {
                        self.sun[0] = (self.sun[0] + by[0]).clamp(-1.5, 1.5);
                        self.sun[1] = (self.sun[1] - by[1]).clamp(0.05, 1.45);
                    }
                    _ => return false,
                }
                self.moved = Some(Instant::now());
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 60.0,
                };
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(0.5, 20.0);
                self.moved = Some(Instant::now());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Character(key) if key.eq_ignore_ascii_case("r") => self.reset(),
                    Key::Character(key) if key.eq_ignore_ascii_case("t") => {
                        self.kind = (self.kind + 1) % KINDS.len();
                        let stage = self.stage;
                        self.reset();
                        self.set_stage(stage);
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("b") => {
                        self.sun = [-1.15, 0.25];
                    }
                    Key::Character(key) => match key.parse::<usize>() {
                        Ok(stage) if (1..=STAGES.len()).contains(&stage) => self.set_stage(stage),
                        _ => return false,
                    },
                    _ => return false,
                }
            }
            WindowEvent::RedrawRequested => {
                self.draw();
                return false;
            }
            _ => return false,
        }
        true
    }
}

/// The unit vector at a turn about `y` and a height above the flat.
fn direction([turn, height]: [f32; 2]) -> [f32; 3] {
    let (sin, cos) = turn.sin_cos();
    let (up, out) = height.sin_cos();
    [sin * out, up, cos * out]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1.0e-9);
    v.map(|x| x / length)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[derive(Default)]
struct App {
    study: Option<Study>,
    failed: Option<anyhow::Error>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.study.is_some() {
            return;
        }
        match Study::new(event_loop) {
            Ok(study) => {
                study.window.request_redraw();
                self.study = Some(study);
            }
            Err(error) => {
                self.failed = Some(error);
                event_loop.exit();
            }
        }
    }

    // Once it has come to rest, the whole picture is drawn.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(study) = self.study.as_mut() else {
            return;
        };
        match study.moved {
            Some(at) if study.held.is_none() && at.elapsed() >= REST => {
                study.moved = None;
                study.window.request_redraw();
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            Some(_) if study.held.is_none() => {
                event_loop.set_control_flow(ControlFlow::wait_duration(REST));
            }
            _ => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(study) = self.study.as_mut() else {
            return;
        };
        let escape = matches!(
            &event,
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == Key::Named(NamedKey::Escape)
        );
        if escape || matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
        } else if study.handle(event) {
            study.window.request_redraw();
        }
    }
}

fn main() -> anyhow::Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::default();
    event_loop.run_app(&mut app)?;
    app.failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    // There is no GPU in the tests, so the shader is checked on its own.
    #[test]
    fn the_shader_is_valid() -> Result<(), String> {
        let source = include_str!("window.wgsl");
        let module =
            naga::front::wgsl::parse_str(source).map_err(|error| error.emit_to_string(source))?;
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .map_err(|error| error.emit_to_string(source))?;
        Ok(())
    }
}
