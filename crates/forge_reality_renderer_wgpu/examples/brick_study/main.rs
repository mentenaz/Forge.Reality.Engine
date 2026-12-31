// SPDX-License-Identifier: GPL-3.0-or-later
//! A study: how real can one brick look? Taken as the leaf study took a leaf
//! before a tree: this one brick first, then a wall of them. Its shape is made
//! once, when it starts, and drawn from then on. It touches nothing else.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example brick_study`
//!
//! Drag to turn it, right-drag to move the sun, scroll to come nearer. Keys 1
//! to 6 add one thing at a time, B puts the sun low, R starts again.

mod brick;

use std::sync::Arc;

use anyhow::Context as _;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADOW_SIZE: u32 = 2048;
/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.55;
/// Where it is first seen from and lit from, as turn and height.
const VIEW: [f32; 2] = [0.55, 0.5];
const SUN: [f32; 2] = [-0.75, 0.7];
const DISTANCE: f32 = 5.6;
const STAGES: [&str; 6] = [
    "1: a plain block of one colour, as the town is drawn",
    "2: with the colours of fired clay",
    "3: with broken edges and uneven faces",
    "4: with grain, pits and grit",
    "5: with years of weather",
    "6: with shadows and the dimness of hollows",
];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_projection: [[f32; 4]; 4],
    sun_view: [[f32; 4]; 4],
    eye: [f32; 4],
    sun: [f32; 4],
    stage: [f32; 4],
}

/// A shape on the graphics card.
struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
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
    shadow_pipeline: wgpu::RenderPipeline,
    bindings: wgpu::BindGroup,
    shadow_bindings: wgpu::BindGroup,
    seen_bindings: wgpu::BindGroup,
    shadow_map: wgpu::TextureView,
    /// The plain block and the shaped brick.
    meshes: [Mesh; 2],
    /// Multisampled colour and depth, the size of the window.
    targets: (wgpu::TextureView, wgpu::TextureView),
    uniforms: wgpu::Buffer,
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    stage: usize,
    pointer: [f64; 2],
    held: Option<MouseButton>,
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
            label: Some("brick_study"),
            source: wgpu::ShaderSource::Wgsl(include_str!("brick.wgsl").into()),
        });
        let corners = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<brick::Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, 1 => Float32x3, 2 => Float32, 3 => Float32
            ],
        })];
        let colors = [Some(format.into())];
        let pipeline = |vertex: &str, fragment: Option<&str>, samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vertex),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers: &corners,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: fragment.map(|fragment| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    targets: &colors,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let drawing = pipeline("brick_vertex", Some("brick_fragment"), SAMPLES);
        let shadow_pipeline = pipeline("shadow_vertex", None, 1);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("brick_study_uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_map = texture(&device, [SHADOW_SIZE; 2], DEPTH, 1);
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let bind = |pipeline: &wgpu::RenderPipeline, group, entries: &[wgpu::BindGroupEntry]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("brick_study_bindings"),
                layout: &pipeline.get_bind_group_layout(group),
                entries,
            })
        };
        let whole = [wgpu::BindGroupEntry {
            binding: 0,
            resource: uniforms.as_entire_binding(),
        }];
        let bindings = bind(&drawing, 0, &whole);
        let shadow_bindings = bind(&shadow_pipeline, 0, &whole);
        let seen_bindings = bind(
            &drawing,
            1,
            &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_map),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&compare),
                },
            ],
        );
        println!("Making the brick...");
        let meshes = [false, true].map(|shaped| upload(&device, &queue, &brick::brick(shaped)));
        let targets = targets(&device, &configuration, format);
        println!("Drag: look round | Right drag: sun | Scroll: nearer | Keys 1-6: add detail");
        println!("B: sun low | R: start again | Esc: close");
        println!("Drawing on {}", adapter.get_info().name);
        let mut study = Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            pipeline: drawing,
            shadow_pipeline,
            bindings,
            shadow_bindings,
            seen_bindings,
            shadow_map,
            meshes,
            targets,
            uniforms,
            view: VIEW,
            sun: SUN,
            distance: DISTANCE,
            stage: STAGES.len(),
            pointer: [0.0; 2],
            held: None,
        };
        study.reset();
        Ok(study)
    }

    fn reset(&mut self) {
        self.view = VIEW;
        self.sun = SUN;
        self.distance = DISTANCE;
        self.set_stage(STAGES.len());
    }

    fn set_stage(&mut self, stage: usize) {
        self.stage = stage;
        self.window
            .set_title(&format!("Brick study - {}  (keys 1-6)", STAGES[stage - 1]));
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.configuration.width = size.width;
        self.configuration.height = size.height;
        self.surface.configure(&self.device, &self.configuration);
        self.targets = targets(&self.device, &self.configuration, self.format);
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
        let aspect = self.configuration.width as f32 / self.configuration.height as f32;
        let eye = direction(self.view).map(|value| value * self.distance);
        let sun = direction(self.sun);
        let uniforms = Uniforms {
            view_projection: view_projection(eye, aspect),
            sun_view: sun_view(sun),
            eye: [eye[0], eye[1], eye[2], 1.0],
            sun: [sun[0], sun[1], sun[2], 0.0],
            stage: [self.stage as f32, 0.0, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        let shown = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.format),
                ..Default::default()
            });
        let mesh = &self.meshes[usize::from(self.stage >= 3)];
        let mut encoder = self.device.create_command_encoder(&Default::default());
        // First what the sun sees, then what the eye does.
        for from_sun in [true, false] {
            let colors = [Some(wgpu::RenderPassColorAttachment {
                view: &self.targets.0,
                depth_slice: None,
                resolve_target: Some(&shown),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.035,
                        g: 0.038,
                        b: 0.045,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Discard,
                },
            })];
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("brick_study"),
                color_attachments: if from_sun { &[] } else { &colors },
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: if from_sun {
                        &self.shadow_map
                    } else {
                        &self.targets.1
                    },
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if from_sun {
                pass.set_pipeline(&self.shadow_pipeline);
                pass.set_bind_group(0, &self.shadow_bindings, &[]);
            } else {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bindings, &[]);
                pass.set_bind_group(1, &self.seen_bindings, &[]);
            }
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.count, 0, 0..1);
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
                return false;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let by = [
                    (position.x - self.pointer[0]) as f32 * 0.006,
                    (position.y - self.pointer[1]) as f32 * 0.006,
                ];
                self.pointer = [position.x, position.y];
                match self.held {
                    // All the way round it, never to below the floor.
                    Some(MouseButton::Left) => {
                        self.view[0] -= by[0];
                        self.view[1] = (self.view[1] + by[1]).clamp(0.02, 1.5);
                    }
                    Some(MouseButton::Right) => {
                        self.sun[0] += by[0];
                        self.sun[1] = (self.sun[1] - by[1]).clamp(0.08, 1.45);
                    }
                    _ => return false,
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 60.0,
                };
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(1.2, 14.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Character(key) if key.eq_ignore_ascii_case("r") => self.reset(),
                    Key::Character(key) if key.eq_ignore_ascii_case("b") => {
                        self.sun = [-1.4, 0.22];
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

/// A perspective view from `eye` toward the middle, for wgpu's depth of 0 to 1.
fn view_projection(eye: [f32; 3], aspect: f32) -> [[f32; 4]; 4] {
    let forward = unit(eye.map(|value| -value));
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    let up = cross(right, forward);
    let focal = 1.0 / (FIELD / 2.0).tan();
    let (near, far) = (0.1_f32, 60.0_f32);
    let depth = far / (far - near);
    // Column by column.
    let column = |i: usize| {
        [
            right[i] * focal / aspect,
            up[i] * focal,
            forward[i] * depth,
            forward[i],
        ]
    };
    [
        column(0),
        column(1),
        column(2),
        [
            -dot(right, eye) * focal / aspect,
            -dot(up, eye) * focal,
            -dot(forward, eye) * depth - near * depth,
            -dot(forward, eye),
        ],
    ]
}

/// What the sun sees: straight along its light, over the brick and the floor
/// round it.
fn sun_view(toward_sun: [f32; 3]) -> [[f32; 4]; 4] {
    let forward = toward_sun.map(|value| -value);
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    let up = cross(right, forward);
    // Half the width seen, and the depth.
    let (reach, depth) = (2.6_f32, 30.0_f32);
    let column = |i: usize| [right[i] / reach, up[i] / reach, forward[i] / depth, 0.0];
    [column(0), column(1), column(2), [0.0, 0.0, 0.5, 1.0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn texture(
    device: &wgpu::Device,
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("brick_study_texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn targets(
    device: &wgpu::Device,
    configuration: &wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
) -> (wgpu::TextureView, wgpu::TextureView) {
    let size = [configuration.width, configuration.height];
    (
        texture(device, size, format, SAMPLES),
        texture(device, size, DEPTH, SAMPLES),
    )
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, model: &brick::Model) -> Mesh {
    let buffer = |bytes: &[u8], usage| {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("brick_study_mesh"),
            size: bytes.len() as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, bytes);
        buffer
    };
    Mesh {
        vertices: buffer(
            bytemuck::cast_slice(&model.vertices),
            wgpu::BufferUsages::VERTEX,
        ),
        indices: buffer(
            bytemuck::cast_slice(&model.indices),
            wgpu::BufferUsages::INDEX,
        ),
        count: model.indices.len() as u32,
    }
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
        let source = include_str!("brick.wgsl");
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
