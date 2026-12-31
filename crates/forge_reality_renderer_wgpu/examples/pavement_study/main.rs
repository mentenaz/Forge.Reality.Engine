// SPDX-License-Identifier: GPL-3.0-or-later
//! A study: how real can one paving stone look, then a patch of them, then the
//! street beside them, and a path through a park?
//! Steps toward a lifelike pavement, taken as the leaf study took a leaf before
//! a tree. It has its own drawing program and touches nothing else.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example pavement_study`
//!
//! Drag to turn it, right-drag to move the sun, scroll to come nearer. Keys 1
//! to 6 add one thing at a time, T goes round the park path, the street, the
//! patch and one stone, B puts the sun low behind, R starts again. W stops and
//! starts the wind, the up and down arrows change its strength.

mod park;
mod stone;
mod street;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Context as _;
use stone::Ground;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

const SAMPLES: u32 = 4;
/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.55;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Tufts of grass beside the park path, blades to a tuft, and daisies.
const TUFTS: u32 = 9000;
const BLADES: u32 = 16;
const DAISIES: u32 = 220;
/// Fifteen petals, a middle of eight slices and a stem.
const DAISY_VERTICES: u32 = 15 * 6 + 8 * 3 + 6;
/// What can be looked at: a park path, a stretch of street, a patch of stones,
/// and one of them close.
const SUBJECTS: [Subject; 4] = [
    Subject {
        name: "the park path",
        reach: 2.5,
        pixels: 4096,
        grid: 1100,
        level: 4.0,
        distance: 9.0,
        ground: Ground::Park,
        stride: 0.0022,
        view: [0.32, 0.55],
        sun: [-1.25, 0.6],
    },
    Subject {
        name: "the street",
        reach: 2.5,
        pixels: 4096,
        grid: 1400,
        level: 4.0,
        distance: 10.0,
        ground: Ground::Street,
        stride: 0.003,
        view: [0.55, 0.58],
        sun: [-1.75, 0.55],
    },
    Subject {
        name: "a patch",
        reach: 2.5,
        pixels: 4096,
        grid: 1400,
        level: 4.0,
        distance: 10.5,
        ground: Ground::Paving,
        stride: 0.0022,
        view: [0.3, 0.72],
        sun: [-1.15, 0.5],
    },
    Subject {
        name: "one stone",
        reach: 0.68,
        pixels: 2048,
        grid: 900,
        level: 5.0,
        distance: 2.9,
        ground: Ground::Paving,
        stride: 0.0012,
        view: [0.3, 0.72],
        sun: [-1.15, 0.5],
    },
];
const STAGES: [&str; 6] = [
    "1: one flat grey, as the town is drawn",
    "2: with the colours of concrete and grit",
    "3: with the relief of its surface and edges",
    "4: with the shine of its skin",
    "5: with years underfoot",
    "6: with shadows in its hollows",
];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    light: [f32; 4],
    stage: [f32; 4],
    sky_right: [f32; 4],
    sky_up: [f32; 4],
    sky_forward: [f32; 4],
    detail: [f32; 4],
    wind: [f32; 4],
}

struct Subject {
    name: &'static str,
    /// How far it reaches from the middle, a stone being one unit across.
    reach: f32,
    /// Pixels along each side of its pictures, and squares of its grid.
    pixels: u32,
    grid: u32,
    /// Which smaller copy of the heights shows what stands round a point.
    level: f32,
    /// How far off it is first seen from.
    distance: f32,
    ground: Ground,
    /// How far apart the steps toward the sun begin, looking for shadows.
    stride: f32,
    /// Where it is first seen from and lit from, as turn and height.
    view: [f32; 2],
    sun: [f32; 2],
}

struct Study {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    /// The format drawn in: the surface's, encoding sRGB as it is written.
    format: wgpu::TextureFormat,
    stone: wgpu::RenderPipeline,
    grass: wgpu::RenderPipeline,
    grass_bindings: wgpu::BindGroup,
    back: wgpu::RenderPipeline,
    /// The pictures of each thing that can be looked at, painted when it is
    /// first asked for.
    bindings: Vec<Option<wgpu::BindGroup>>,
    sampler: wgpu::Sampler,
    subject: usize,
    back_bindings: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    /// Multisampled colour and depth, the size of the window.
    targets: (wgpu::TextureView, wgpu::TextureView),
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    stage: usize,
    windy: bool,
    /// How hard it blows when it does; 1 is a breeze.
    strength: f32,
    started: Instant,
    pointer: [f64; 2],
    held: Option<MouseButton>,
}

impl Study {
    fn new(event_loop: &ActiveEventLoop) -> anyhow::Result<Self> {
        let window = Arc::new(event_loop.create_window(
            Window::default_attributes().with_inner_size(PhysicalSize::new(1100, 900)),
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
            label: Some("pavement_study"),
            source: wgpu::ShaderSource::Wgsl(include_str!("stone.wgsl").into()),
        });
        let pipeline = |vertex: &str, fragment: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    targets: &[Some(format.into())],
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
                    count: SAMPLES,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let stone_pipeline = pipeline("stone_vertex", "stone_fragment");
        let back = pipeline("back_vertex", "back_fragment");
        let grass = pipeline("grass_vertex", "grass_fragment");

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pavement_study_uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let whole = wgpu::BindGroupEntry {
            binding: 0,
            resource: uniforms.as_entire_binding(),
        };
        let back_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pavement_study_background_bindings"),
            layout: &back.get_bind_group_layout(0),
            entries: &[whole],
        });
        let grass_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pavement_study_grass_bindings"),
            layout: &grass.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let targets = targets(&device, &configuration, format);
        println!("Drag: turn | Right drag: sun | Scroll: nearer | Keys 1-6: add detail");
        println!("W: wind on or off | Up/Down: stronger or gentler");
        println!(
            "T: park path, street, patch or one stone | B: sun low behind | R: start again | Esc: close"
        );
        println!("Drawing on {}", adapter.get_info().name);
        let mut study = Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            stone: stone_pipeline,
            grass,
            grass_bindings,
            back,
            bindings: SUBJECTS.iter().map(|_| None).collect(),
            sampler,
            subject: 0,
            back_bindings,
            uniforms,
            targets,
            view: [0.0; 2],
            sun: [0.0; 2],
            distance: 0.0,
            stage: 0,
            windy: true,
            strength: 1.0,
            started: Instant::now(),
            pointer: [0.0; 2],
            held: None,
        };
        study.paint();
        study.reset();
        Ok(study)
    }

    /// Paints the pictures of what is looked at, the first time it is.
    fn paint(&mut self) {
        let subject = &SUBJECTS[self.subject];
        if self.bindings[self.subject].is_some() {
            return;
        }
        self.window
            .set_title(&format!("Pavement study - painting {}...", subject.name));
        println!("Painting {}...", subject.name);
        // One painting at a time: each is large and uses every processor.
        let pictures: Vec<_> = [false, true]
            .into_iter()
            .flat_map(|aged| {
                let painted = stone::pictures(aged, subject.pixels, subject.reach, subject.ground);
                [
                    (wgpu::TextureFormat::Rgba8UnormSrgb, painted.color),
                    (wgpu::TextureFormat::Rgba8Unorm, painted.relief),
                ]
                .map(|(format, pixels)| {
                    picture(&self.device, &self.queue, format, pixels, subject.pixels)
                })
            })
            .collect();
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: self.uniforms.as_entire_binding(),
        }];
        entries.extend(
            pictures
                .iter()
                .zip(1..)
                .map(|(view, binding)| wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(view),
                }),
        );
        entries.push(wgpu::BindGroupEntry {
            binding: 5,
            resource: wgpu::BindingResource::Sampler(&self.sampler),
        });
        let bindings = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pavement_study_bindings"),
            layout: &self.stone.get_bind_group_layout(0),
            entries: &entries,
        });
        self.bindings[self.subject] = Some(bindings);
    }

    fn reset(&mut self) {
        self.view = SUBJECTS[self.subject].view;
        self.sun = SUBJECTS[self.subject].sun;
        self.distance = SUBJECTS[self.subject].distance;
        self.set_stage(STAGES.len());
    }

    fn set_stage(&mut self, stage: usize) {
        self.stage = stage;
        self.window.set_title(&format!(
            "Pavement study - {}  (keys 1-6, T) - {}",
            STAGES[stage - 1],
            SUBJECTS[self.subject].name
        ));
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
        let [right, up, forward] = basis(eye);
        let subject = &SUBJECTS[self.subject];
        let Some(bindings) = &self.bindings[self.subject] else {
            return;
        };
        let uniforms = Uniforms {
            view_projection: view_projection(eye, aspect),
            eye: [eye[0], eye[1], eye[2], 1.0],
            light: {
                let [x, y, z] = direction(self.sun);
                [x, y, z, 0.0]
            },
            stage: [
                self.stage as f32,
                subject.reach,
                subject.ground.heights()[0],
                subject.ground.heights()[1],
            ],
            sky_right: [right[0], right[1], right[2], 0.0],
            sky_up: [up[0], up[1], up[2], 0.0],
            sky_forward: [
                forward[0],
                forward[1],
                forward[2],
                1.0 / self.configuration.height as f32,
            ],
            detail: [
                subject.grid as f32,
                subject.level,
                subject.stride,
                match subject.ground {
                    Ground::Paving => 0.0,
                    Ground::Street => 1.0,
                    Ground::Park => 2.0,
                },
            ],
            wind: [
                self.started.elapsed().as_secs_f32(),
                if self.windy { self.strength } else { 0.0 },
                0.0,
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
                label: Some("pavement_study"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.0,
                    depth_slice: None,
                    resolve_target: Some(&shown),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.1,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.back);
            pass.set_bind_group(0, &self.back_bindings, &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.stone);
            pass.set_bind_group(0, bindings, &[]);
            // The grid's squares and its four sides, two triangles each.
            let grid = subject.grid;
            pass.draw(0..(grid * grid + 4 * grid) * 6, 0..1);
            // Grass grows where the relief does, three squares to a blade.
            let blades = TUFTS * BLADES;
            if subject.ground == Ground::Park && self.stage >= 3 {
                pass.set_pipeline(&self.grass);
                pass.set_bind_group(0, &self.grass_bindings, &[]);
                pass.draw(0..18, 0..blades);
                pass.draw(0..DAISY_VERTICES, blades..blades + DAISIES);
            }
            // Loose leaves come with the years, as many as the ground has room
            // for.
            if self.windy && self.stage >= 5 {
                pass.set_pipeline(&self.grass);
                pass.set_bind_group(0, &self.grass_bindings, &[]);
                let loose = (subject.reach * subject.reach * 6.0) as u32;
                let first = blades + DAISIES;
                pass.draw(0..6, first..first + loose);
            }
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
                    (position.x - self.pointer[0]) as f32 * 0.008,
                    (position.y - self.pointer[1]) as f32 * 0.008,
                ];
                self.pointer = [position.x, position.y];
                match self.held {
                    // Dragging turns the stone with the hand, never to below it.
                    Some(MouseButton::Left) => {
                        self.view[0] -= by[0];
                        self.view[1] = (self.view[1] + by[1]).clamp(0.12, 1.5);
                    }
                    Some(MouseButton::Right) => {
                        self.sun[0] += by[0];
                        self.sun[1] = (self.sun[1] - by[1]).clamp(0.08, 1.5);
                    }
                    _ => return false,
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 60.0,
                };
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(0.35, 30.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Character(key) if key.eq_ignore_ascii_case("r") => self.reset(),
                    Key::Character(key) if key.eq_ignore_ascii_case("t") => {
                        self.subject = (self.subject + 1) % SUBJECTS.len();
                        self.paint();
                        self.reset();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("w") => {
                        self.windy = !self.windy;
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        self.windy = true;
                        self.strength = (self.strength + 0.25).min(3.0);
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        self.strength = (self.strength - 0.25).max(0.25);
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("b") => {
                        self.sun = [self.view[0] + std::f32::consts::PI - 0.35, 0.22];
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

/// Right, up and forward for someone at `eye` looking at the middle.
fn basis(eye: [f32; 3]) -> [[f32; 3]; 3] {
    let forward = unit(eye.map(|value| -value));
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    [right, cross(right, forward), forward]
}

/// A perspective view from `eye` toward the middle, for wgpu's depth of 0 to 1.
fn view_projection(eye: [f32; 3], aspect: f32) -> [[f32; 4]; 4] {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let [right, up, forward] = basis(eye);
    let focal = 1.0 / (FIELD / 2.0).tan();
    let (near, far) = (0.05_f32, 40.0_f32);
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

/// A texture of the pictures' size, with every smaller copy of it.
fn picture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    mut pixels: Vec<u8>,
    mut size: u32,
) -> wgpu::TextureView {
    let levels = size.ilog2() + 1;
    let extent = |size| wgpu::Extent3d {
        width: size,
        height: size,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("pavement_study_picture"),
        size: extent(size),
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for level in 0..levels {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: Some(size),
            },
            extent(size),
        );
        (pixels, size) = stone::halve(&pixels, size);
    }
    texture.create_view(&Default::default())
}

fn targets(
    device: &wgpu::Device,
    configuration: &wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
) -> (wgpu::TextureView, wgpu::TextureView) {
    let target = |format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("pavement_study_target"),
                size: wgpu::Extent3d {
                    width: configuration.width,
                    height: configuration.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: SAMPLES,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
    };
    (target(format), target(DEPTH))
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

    // With wind there is always a new picture to draw, about 60 a second.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        match &self.study {
            Some(study) if study.windy => {
                study.window.request_redraw();
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    Instant::now() + Duration::from_millis(16),
                ));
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
        let source = include_str!("stone.wgsl");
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
