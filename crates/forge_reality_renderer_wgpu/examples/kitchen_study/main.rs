// SPDX-License-Identifier: GPL-3.0-or-later
//! A study of kitchen furniture, built of triangles: the cupboards and sink,
//! the range, and the shelves, as the cottage has them, seen close to.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example kitchen_study`
//!
//! 1 shows the cupboards and sink, 2 the range, 3 the worktop close to and 4
//! the shelves. N changes day to lamplight. Drag to look round, right-drag to
//! move the sun, scroll to come nearer. H hides the list of keys, R starts
//! again.

#[allow(dead_code)]
#[path = "../building_triangles/legend.rs"]
mod legend;
mod pieces;
#[allow(dead_code)]
#[path = "../building_triangles/shapes.rs"]
mod shapes;

use std::sync::Arc;

use anyhow::Context as _;
use wgpu::util::DeviceExt as _;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

use shapes::{Builder, Frame, V, Vertex, add, cross, dot, scale, stuff, unit};

/// The shader is the cottage's, so the furniture looks the same in both.
const SHADER: &str = include_str!("../building_triangles/cottage.wgsl");
/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.55;
const SUN: [f32; 2] = [0.45, 0.85];
const SHADOW_SIDE: u32 = 2048;
const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

// The corner of the cottage's kitchen the pieces stand in, which the shader
// knows as indoors: the back wall's face, and from one end to the other.
const WALL: f32 = -1.5;
const LEFT: f32 = 2.844;
const END: f32 = 5.194;
const WINDOW: f32 = 4.144;

/// What the keys from 1 to 4 show, and where each is seen from: what is looked
/// at, how far off, and the turn and height of the eye.
const VIEWS: [(&str, V, f32, [f32; 2]); 4] = [
    ("cupboards and sink", [4.05, 0.92, -1.25], 4.7, [0.3, 0.3]),
    ("range", [4.05, 1.05, -1.2], 4.4, [0.35, 0.26]),
    ("worktop", [3.5, 0.98, -1.2], 2.1, [0.4, 0.45]),
    ("shelves", [3.35, 1.62, -1.38], 2.3, [0.3, 0.12]),
];

const KEYS: &[[&str; 2]] = &[
    ["1", "cupboards and sink"],
    ["2", "range"],
    ["3", "worktop close"],
    ["4", "shelves close"],
    ["N", "day or lamplight"],
    ["Drag", "look round"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["R", "start again"],
    ["H", "hide this"],
];

type Matrix = [[f32; 4]; 4];

/// As the cottage's shader has it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    screen: Matrix,
    shadow: Matrix,
    eye: [f32; 4],
    sun: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    finish: [f32; 4],
    parts: [Matrix; 16],
}

/// The wall, the floor and what is shown before them.
fn scene(view: usize) -> Vec<Vertex> {
    let mut b = Builder::default();
    b.block(
        [(LEFT + END) / 2.0, 1.3, WALL - 0.125],
        [(END - LEFT) / 2.0, 1.3, 0.125],
        0.0,
        stuff::WALL,
        [1.0; 3],
    );
    b.block(
        [(LEFT + END) / 2.0, 0.015, 0.0],
        [(END - LEFT) / 2.0, 0.015, -WALL],
        0.0,
        stuff::BOARDS,
        [1.0; 3],
    );
    let stood = |x: f32| Some(Frame::WORLD.turned([x, 0.03, WALL], 0.0));
    if view == 1 {
        b.frame = stood(4.05);
        pieces::range(&mut b);
    } else {
        let (from, to) = (LEFT + 0.07, END - 0.012);
        let (middle, width) = ((from + to) / 2.0, to - from);
        b.frame = stood(middle);
        pieces::sink_run(&mut b, width, WINDOW - middle);
        pieces::worktop_things(&mut b, width);
        for (from, to) in [(LEFT + 0.09, WINDOW - 0.5), (WINDOW + 0.5, END - 0.03)] {
            b.frame = stood((from + to) / 2.0);
            pieces::shelves(&mut b, to - from);
        }
    }
    b.solid
}

/// The unit vector at a turn about `y` and a height above the flat.
fn direction([turn, height]: [f32; 2]) -> V {
    let (sin, cos) = turn.sin_cos();
    let (up, out) = height.sin_cos();
    [sin * out, up, cos * out]
}

/// Right and up on a screen seen along `forward`.
fn across(forward: V) -> (V, V) {
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    (right, cross(right, forward))
}

fn rows(rows: [[f32; 4]; 4]) -> Matrix {
    std::array::from_fn(|i| rows.map(|row| row[i]))
}

/// A row of a matrix: along `way` from `origin`, scaled.
fn row(way: V, by: f32, origin: V) -> [f32; 4] {
    let way = scale(way, by);
    [way[0], way[1], way[2], -dot(way, origin)]
}

/// From the world to a screen seen from `eye` along `forward`.
fn perspective(eye: V, forward: V, aspect: f32) -> Matrix {
    let (right, up) = across(forward);
    let half = (FIELD / 2.0).tan();
    let (near, far) = (0.05, 60.0);
    let deep = far / (far - near);
    let w = row(forward, 1.0, eye);
    rows([
        row(right, 1.0 / (half * aspect), eye),
        row(up, 1.0 / half, eye),
        [w[0] * deep, w[1] * deep, w[2] * deep, (w[3] - near) * deep],
        w,
    ])
}

/// From the world to the sun's map, which looks along its light at `middle`.
fn sunward(sun: V, middle: V) -> Matrix {
    let forward = scale(sun, -1.0);
    let (right, up) = across(forward);
    let from = add(middle, scale(sun, 6.0));
    rows([
        row(right, 1.0 / 2.2, from),
        row(up, 1.0 / 2.2, from),
        row(forward, 1.0 / 12.0, from),
        [0.0, 0.0, 0.0, 1.0],
    ])
}

fn texture(
    device: &wgpu::Device,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("kitchen_study"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// The colour and depth drawn into, sized to the window.
fn targets(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    size: [u32; 2],
) -> [wgpu::TextureView; 2] {
    let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
    [format, DEPTH].map(|format| texture(device, size, format, SAMPLES, drawn))
}

struct Pipelines {
    shadow: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    keys: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = |source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("kitchen_study"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let shader = module(SHADER);
        let writing = module(legend::SHADER);
        let attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Uint32];
        let corners = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        // The layout is left for each entry to say what it uses.
        let make = |shader: &wgpu::ShaderModule,
                    vertex: &str,
                    fragment: Option<&str>,
                    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                    samples: u32,
                    depth: Option<wgpu::CompareFunction>,
                    blend: Option<wgpu::BlendState>| {
            let targets = [Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("kitchen_study"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(vertex),
                    buffers,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: fragment.map(|entry| wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(entry),
                    targets: &targets,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    cull_mode: (!buffers.is_empty()).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: depth.map(|compare| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(compare == wgpu::CompareFunction::Less),
                    depth_compare: Some(compare),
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
        let less = Some(wgpu::CompareFunction::Less);
        Self {
            shadow: make(&shader, "shadow_vertex", None, &corners, 1, less, None),
            sky: make(
                &shader,
                "sky_vertex",
                Some("sky_fragment"),
                &[],
                SAMPLES,
                Some(wgpu::CompareFunction::LessEqual),
                None,
            ),
            solid: make(
                &shader,
                "solid_vertex",
                Some("solid_fragment"),
                &corners,
                SAMPLES,
                less,
                None,
            ),
            keys: make(
                &writing,
                "legend_vertex",
                Some("legend_fragment"),
                &[],
                1,
                None,
                Some(wgpu::BlendState::ALPHA_BLENDING),
            ),
        }
    }
}

struct Study {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
    pipelines: Pipelines,
    uniforms: wgpu::Buffer,
    /// For the shadows, the sky and the furniture, which use different things.
    bound: [wgpu::BindGroup; 3],
    written: wgpu::BindGroup,
    corners: (wgpu::Buffer, u32),
    targets: [wgpu::TextureView; 2],
    shadow_map: wgpu::TextureView,
    shown: usize,
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    lamplit: bool,
    listed: bool,
    pointer: [f64; 2],
    held: Option<MouseButton>,
}

fn buffer(device: &wgpu::Device, corners: &[Vertex]) -> (wgpu::Buffer, u32) {
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("kitchen_study"),
        contents: bytemuck::cast_slice(corners),
        usage: wgpu::BufferUsages::VERTEX,
    });
    (buffer, corners.len() as u32)
}

impl Study {
    fn new(event_loop: &ActiveEventLoop) -> anyhow::Result<Self> {
        let window = Arc::new(event_loop.create_window(
            Window::default_attributes().with_inner_size(PhysicalSize::new(1100, 850)),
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

        let pipelines = Pipelines::new(&device, format);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kitchen_study"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_map = texture(
            &device,
            [SHADOW_SIDE; 2],
            DEPTH,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let bind = |pipeline: &wgpu::RenderPipeline, used: &[u32]| {
            let entries: Vec<wgpu::BindGroupEntry<'_>> = used
                .iter()
                .map(|&binding| wgpu::BindGroupEntry {
                    binding,
                    resource: match binding {
                        0 => uniforms.as_entire_binding(),
                        1 => wgpu::BindingResource::TextureView(&shadow_map),
                        _ => wgpu::BindingResource::Sampler(&sampler),
                    },
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("kitchen_study"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let bound = [
            bind(&pipelines.shadow, &[0]),
            bind(&pipelines.sky, &[0]),
            bind(&pipelines.solid, &[0, 1, 2]),
        ];

        let ([width, height], pixels) = legend::picture(KEYS);
        let list = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("kitchen_study_keys"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &pixels,
        );
        let written = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kitchen_study_keys"),
            layout: &pipelines.keys.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &list.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            }],
        });

        let targets = targets(&device, format, [configuration.width, configuration.height]);
        let corners = buffer(&device, &scene(0));
        println!(
            "{} triangles, on {}",
            corners.1 / 3,
            adapter.get_info().name
        );
        Ok(Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            pipelines,
            uniforms,
            bound,
            written,
            corners,
            targets,
            shadow_map,
            shown: 0,
            view: VIEWS[0].3,
            sun: SUN,
            distance: VIEWS[0].2,
            lamplit: false,
            listed: true,
            pointer: [0.0; 2],
            held: None,
        })
    }

    fn show(&mut self, shown: usize) {
        self.shown = shown;
        (self.distance, self.view) = (VIEWS[shown].2, VIEWS[shown].3);
        self.corners = buffer(&self.device, &scene(shown));
        self.window.set_title(&format!(
            "Kitchen study - {}, {} triangles",
            VIEWS[shown].0,
            self.corners.1 / 3
        ));
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.configuration.width = size.width;
        self.configuration.height = size.height;
        self.surface.configure(&self.device, &self.configuration);
        self.targets = targets(&self.device, self.format, [size.width, size.height]);
    }

    fn uniforms(&self) -> Uniforms {
        let target = VIEWS[self.shown].1;
        let eye = add(target, scale(direction(self.view), self.distance));
        let forward = scale(direction(self.view), -1.0);
        let (right, up) = across(forward);
        let sun = direction(self.sun);
        let aspect = self.configuration.width as f32 / self.configuration.height as f32;
        let half = (FIELD / 2.0).tan();
        let wide = |v: V, w: f32| [v[0], v[1], v[2], w];
        let lamp = f32::from(u8::from(self.lamplit));
        let unmoved = std::array::from_fn(|i| std::array::from_fn(|j| f32::from(u8::from(i == j))));
        Uniforms {
            screen: perspective(eye, forward, aspect),
            shadow: sunward(sun, target),
            // The shader reads the hour from w: 1 by day, -2 by lamplight.
            eye: wide(eye, if self.lamplit { -2.0 } else { 1.0 }),
            sun: wide(sun, lamp),
            right: wide(scale(right, half * aspect), lamp),
            up: wide(scale(up, half), 0.0),
            forward: wide(forward, 0.0),
            // Painted walls, and no fire or chimney.
            finish: [1.0, 0.0, 0.0, 0.0],
            parts: [unmoved; 16],
        }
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
        self.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&self.uniforms()));
        let shown = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.format),
                ..Default::default()
            });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let depth = |view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kitchen_study_shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(&self.shadow_map)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipelines.shadow);
            pass.set_bind_group(0, &self.bound[0], &[]);
            pass.set_vertex_buffer(0, self.corners.0.slice(..));
            pass.draw(0..self.corners.1, 0..1);
        }
        let [color, deep] = &self.targets;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kitchen_study"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: Some(&shown),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(depth(deep)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipelines.sky);
            pass.set_bind_group(0, &self.bound[1], &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.pipelines.solid);
            pass.set_bind_group(0, &self.bound[2], &[]);
            pass.set_vertex_buffer(0, self.corners.0.slice(..));
            pass.draw(0..self.corners.1, 0..1);
        }
        if self.listed {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kitchen_study_keys"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &shown,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipelines.keys);
            pass.set_bind_group(0, &self.written, &[]);
            pass.draw(0..6, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(surface_texture);
    }

    /// Whether the picture must be drawn again.
    fn handle(&mut self, event: WindowEvent) -> bool {
        match event {
            WindowEvent::RedrawRequested => {
                self.draw();
                return false;
            }
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::MouseInput { state, button, .. } => {
                self.held = (state == ElementState::Pressed).then_some(button);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let now = [position.x, position.y];
                let moved = [0, 1].map(|i| (now[i] - self.pointer[i]) as f32 * 0.006);
                self.pointer = now;
                match self.held {
                    Some(MouseButton::Left) => {
                        // The wall stays in front of the eye.
                        self.view[0] = (self.view[0] - moved[0]).clamp(-1.25, 1.25);
                        self.view[1] = (self.view[1] + moved[1]).clamp(0.0, 1.3);
                    }
                    Some(MouseButton::Right) => {
                        self.sun[0] = (self.sun[0] - moved[0]).clamp(-1.3, 1.3);
                        self.sun[1] = (self.sun[1] + moved[1]).clamp(0.2, 1.4);
                    }
                    _ => return false,
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 40.0,
                };
                self.distance = (self.distance * 0.9_f32.powf(notches)).clamp(0.6, 9.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let Key::Character(key) = event.logical_key else {
                    return false;
                };
                match key.to_lowercase().as_str() {
                    "1" => self.show(0),
                    "2" => self.show(1),
                    "3" => self.show(2),
                    "4" => self.show(3),
                    "n" => self.lamplit = !self.lamplit,
                    "h" => self.listed = !self.listed,
                    "r" => {
                        (self.sun, self.lamplit) = (SUN, false);
                        self.show(0);
                    }
                    _ => return false,
                }
            }
            _ => return false,
        }
        true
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
            Ok(mut study) => {
                study.show(0);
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
