// SPDX-License-Identifier: GPL-3.0-or-later
//! A small building: a cottage of one room, with no roof yet, using the windows
//! and doors designed in `building_study`, furnished
//! with pieces from `furniture_study`.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example building`
//!
//! Tab walks about: W A S D, Shift to run; drag or the side arrows to look.
//! Open a door to go through it.
//!
//! Drag to look round, right-drag to move the sun, scroll to come nearer. Click
//! a window or a door to open or shut it; O does all of them. P changes the
//! wall from brick to plaster of several colours. Keys 1 to 6 add one thing at
//! a time, B puts the sun low, R starts again. While it is moving it is drawn
//! at half size, without shadows, and stretched; once still, the whole picture
//! replaces that a strip at a time, so that it stays ready to be moved.

#[path = "../building_triangles/walk.rs"]
mod walk;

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
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::{Window, WindowId},
};

use walk::Walker;

/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.55;
/// Where it is first seen from, as turn and height, and from how far.
const VIEW: [f32; 2] = [0.5, 0.62];
const DISTANCE: f32 = 13.5;
const SUN: [f32; 2] = [0.95, 0.8];
/// The point looked at.
const TARGET: [f32; 3] = [0.0, 0.9, 0.0];
/// How long after the last movement the whole picture is drawn.
const REST: Duration = Duration::from_millis(250);
/// How many strips the whole picture is drawn in.
const STRIPS: u32 = 32;
/// Lays one picture over the whole of another, stretching it to fit.
const STRETCH: &str = "
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smoothly: sampler;
struct Corner { @builtin(position) at: vec4<f32>, @location(0) on: vec2<f32> }
@vertex
fn stretch_vertex(@builtin(vertex_index) vertex: u32) -> Corner {
    let on = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return Corner(vec4<f32>(on.x * 2.0 - 1.0, 1.0 - on.y * 2.0, 0.0, 1.0), on);
}
@fragment
fn stretch_fragment(corner: Corner) -> @location(0) vec4<f32> {
    return textureSample(picture, smoothly, corner.on);
}
";
/// How long a window or door takes to open.
const SWING: f32 = 0.7;

// These match house.wgsl.
const HALF_WIDTH: f32 = 2.844;
const HALF_DEPTH: f32 = 2.133;
const HEIGHT: f32 = 2.61;
const WINDOW_AT: f32 = 1.392;
const DOOR_AT: f32 = 1.044;

/// A window or a door in one of the walls.
struct Opening {
    name: &'static str,
    /// 0 is the front; then the right, the back and the left.
    wall: usize,
    /// Where along the wall, from its middle, left to right seen from outside.
    along: f32,
    /// Which of the study's designs.
    design: u32,
    door: bool,
    /// Half its width and height, for clicking on.
    half: [f32; 2],
}

const OPENINGS: [Opening; 6] = [
    Opening {
        name: "panelled front door",
        wall: 0,
        along: 0.0,
        design: 1,
        door: true,
        half: [0.5, 0.99],
    },
    Opening {
        name: "left sash window",
        wall: 0,
        along: -1.896,
        design: 1,
        door: false,
        half: [0.5, 0.7],
    },
    Opening {
        name: "right sash window",
        wall: 0,
        along: 1.896,
        design: 1,
        door: false,
        half: [0.5, 0.7],
    },
    Opening {
        name: "french doors",
        wall: 2,
        along: 0.0,
        design: 5,
        door: true,
        half: [0.74, 0.98],
    },
    Opening {
        name: "round window",
        wall: 1,
        along: 0.0,
        design: 5,
        door: false,
        half: [0.55, 0.55],
    },
    Opening {
        name: "cottage window",
        wall: 3,
        along: 0.0,
        design: 3,
        door: false,
        half: [0.42, 0.46],
    },
];

/// The walls' finishes, brick first and then the plaster's colours.
const WALLS: [&str; 7] = [
    "brick",
    "white plaster",
    "cream plaster",
    "ochre plaster",
    "terracotta plaster",
    "sage plaster",
    "blue plaster",
];
const STAGES: usize = 6;
const SHADER: &str = concat!(
    include_str!("../building_study/window.wgsl"),
    include_str!("../building_study/doors.wgsl"),
    include_str!("../building_study/moving_doors.wgsl"),
    include_str!("house.wgsl"),
    include_str!("../furniture_study/pieces.wgsl"),
    include_str!("rooms.wgsl"),
);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    light: [f32; 4],
    stage: [f32; 4],
    /// The study's own openness, not used here.
    unused: [[f32; 4]; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct House {
    openings: [[f32; 4]; 6],
    open: [[f32; 4]; 2],
}

struct Cottage {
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
    house: wgpu::Buffer,
    /// Shows one picture in another.
    stretch: wgpu::RenderPipeline,
    pictures: Pictures,
    /// Whether something changed, so that a quick picture is due.
    stale: bool,
    /// The next strip of the whole picture to draw; `STRIPS` when all are.
    strip: u32,
    /// Where one is walking, if not looking on from outside.
    walker: Option<Walker>,
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    stage: usize,
    finish: usize,
    /// How far open each opening is, and is to be.
    open: [f32; 6],
    wanted: [f32; 6],
    swung_at: Instant,
    pointer: [f64; 2],
    held: Option<MouseButton>,
    /// Where the button went down, to tell a click from a drag.
    pressed: [f64; 2],
    /// When it was last moved, while it is still drawn quickly for that.
    moved: Option<Instant>,
}

impl Cottage {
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
            label: Some("building"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("building"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("window_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("house_fragment"),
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
            label: Some("building_uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let house = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("building_openings"),
            size: size_of::<House>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("building_bindings"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: house.as_entire_binding(),
                },
            ],
        });
        let stretching = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("building_stretch"),
            source: wgpu::ShaderSource::Wgsl(STRETCH.into()),
        });
        let stretch = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("building_stretch"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &stretching,
                entry_point: Some("stretch_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &stretching,
                entry_point: Some("stretch_fragment"),
                targets: &[Some(format.into())],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let pictures = Pictures::new(
            &device,
            &stretch,
            format,
            [configuration.width, configuration.height],
        );
        println!(
            "Tab: walk (WASD, Shift runs) | Drag: look round | Right drag: sun | Scroll: nearer | Click: open or shut"
        );
        println!("O: all of them | P: wall | 1-6: detail | B: sun low | R: again | Esc: close");
        println!("Drawing on {}", adapter.get_info().name);
        let mut cottage = Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            pipeline,
            bindings,
            uniforms,
            house,
            stretch,
            pictures,
            stale: true,
            strip: 0,
            walker: None,
            view: VIEW,
            sun: SUN,
            distance: DISTANCE,
            stage: STAGES,
            finish: 1,
            open: [0.0; 6],
            wanted: [0.0; 6],
            swung_at: Instant::now(),
            pointer: [0.0; 2],
            held: None,
            pressed: [0.0; 2],
            moved: None,
        };
        cottage.title();
        Ok(cottage)
    }

    fn title(&mut self) {
        let walking = if self.walker.is_some() {
            "WASD walk; Tab to look on"
        } else {
            "Tab to walk"
        };
        self.window.set_title(&format!(
            "Building - {}  ({walking}; click to open; O, P, keys 1-6)",
            WALLS[self.finish]
        ));
    }

    fn reset(&mut self) {
        self.walker = None;
        self.view = VIEW;
        self.sun = SUN;
        self.distance = DISTANCE;
        self.stage = STAGES;
        self.finish = 1;
        self.wanted = [0.0; 6];
        self.title();
    }

    /// The eye, and the three ways of the screen, right and up scaled to reach
    /// its edges.
    fn camera(&self) -> [[f32; 3]; 4] {
        let (eye, forward, field) = match &self.walker {
            Some(walker) => (walker.eye(), walker.forward(), walk::FIELD),
            None => {
                let out = direction(self.view);
                let eye = std::array::from_fn(|i| TARGET[i] + out[i] * self.distance);
                (eye, out.map(|value| -value), FIELD)
            }
        };
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        let half = (field / 2.0).tan();
        let wide = half * self.configuration.width as f32 / self.configuration.height as f32;
        [eye, right.map(|v| v * wide), up.map(|v| v * half), forward]
    }

    /// Moves the windows and doors toward where they are wanted. Whether any
    /// is still on its way.
    fn swing(&mut self) -> bool {
        let step = self.swung_at.elapsed().as_secs_f32().min(0.1) / SWING;
        self.swung_at = Instant::now();
        let mut moving = false;
        for (open, wanted) in self.open.iter_mut().zip(self.wanted) {
            if *open != wanted {
                *open += (wanted - *open).clamp(-step, step);
                moving = true;
            }
        }
        moving
    }

    /// Walks on, if walking and a key that moves is held.
    fn walk(&mut self) -> bool {
        let open = self.open;
        self.walker
            .as_mut()
            .is_some_and(|walker| walker.step(&open))
    }

    fn click(&mut self) {
        let [eye, right, up, forward] = self.camera();
        let x = (self.pointer[0] as f32 / self.configuration.width as f32) * 2.0 - 1.0;
        let y = (self.pointer[1] as f32 / self.configuration.height as f32) * 2.0 - 1.0;
        let ray = std::array::from_fn(|i| forward[i] + right[i] * x - up[i] * y);
        if let Some(which) = picked(eye, ray) {
            self.wanted[which] = if self.wanted[which] > 0.5 { 0.0 } else { 1.0 };
            self.swung_at = Instant::now();
            println!("{}", OPENINGS[which].name);
        }
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.configuration.width = size.width;
        self.configuration.height = size.height;
        self.surface.configure(&self.device, &self.configuration);
        self.pictures = Pictures::new(
            &self.device,
            &self.stretch,
            self.format,
            [size.width, size.height],
        );
        self.stale = true;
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
        let quick = self.stale || self.moved.is_some();
        let sharpen = !quick && self.strip < STRIPS;
        let full = [self.configuration.width, self.configuration.height];
        let size = if quick { full.map(half) } else { full };
        let [eye, right, up, forward] = self.camera();
        let [sun_x, sun_y, sun_z] = direction(self.sun);
        let uniforms = Uniforms {
            eye: [eye[0], eye[1], eye[2], size[1] as f32],
            right: [right[0], right[1], right[2], 0.0],
            up: [up[0], up[1], up[2], 0.0],
            forward: [forward[0], forward[1], forward[2], 0.0],
            light: [sun_x, sun_y, sun_z, size[0] as f32],
            stage: [
                self.stage as f32,
                if quick { 1.0 } else { 0.0 },
                0.0,
                self.finish as f32,
            ],
            unused: [[0.0; 4]; 2],
        };
        let mut house = House {
            openings: OPENINGS.map(|o| {
                [
                    o.along,
                    o.wall as f32,
                    o.design as f32,
                    f32::from(u8::from(o.door)),
                ]
            }),
            open: [[0.0; 4]; 2],
        };
        for (i, open) in self.open.iter().enumerate() {
            // Eased, so that they start and stop gently.
            house.open[i / 4][i % 4] = open * open * (3.0 - 2.0 * open);
        }
        self.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        self.queue
            .write_buffer(&self.house, 0, bytemuck::bytes_of(&house));
        let shown = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.format),
                ..Default::default()
            });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if self.stale {
            // The quick picture, stretched to lie under the strips to come.
            let small = &self.pictures.small;
            draw_into(&mut encoder, small, &self.pipeline, &self.bindings, None);
            let whole = &self.pictures.full;
            draw_into(
                &mut encoder,
                whole,
                &self.stretch,
                &self.pictures.from_small,
                None,
            );
            self.stale = false;
            self.strip = 0;
        } else if sharpen {
            let [width, height] = full;
            let top = self.strip * height / STRIPS;
            let bottom = (self.strip + 1) * height / STRIPS;
            let strip = [0, top, width, bottom - top];
            let whole = &self.pictures.full;
            draw_into(
                &mut encoder,
                whole,
                &self.pipeline,
                &self.bindings,
                Some(strip),
            );
            self.strip += 1;
        }
        draw_into(
            &mut encoder,
            &shown,
            &self.stretch,
            &self.pictures.from_full,
            None,
        );
        self.queue.submit([encoder.finish()]);
        // One strip at a time on the card, so that a touch is answered soon.
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        self.window.pre_present_notify();
        self.queue.present(surface_texture);
    }

    /// Whether anything changed that needs drawing.
    fn handle(&mut self, event: WindowEvent) -> bool {
        if let WindowEvent::KeyboardInput { event: key, .. } = &event
            && let PhysicalKey::Code(code) = key.physical_key
        {
            let down = key.state == ElementState::Pressed;
            if code == KeyCode::Tab {
                if !down || key.repeat {
                    return false;
                }
                self.walker = match self.walker {
                    Some(_) => None,
                    None => Some(Walker::default()),
                };
                self.title();
                return true;
            }
            if let Some(walker) = self.walker.as_mut() {
                walker.key(code, down);
            }
        }
        match event {
            WindowEvent::Focused(false) => {
                if let Some(walker) = self.walker.as_mut() {
                    walker.let_go();
                }
                return false;
            }
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Pressed {
                    self.held = Some(button);
                    self.pressed = self.pointer;
                    return false;
                }
                self.held = None;
                let still = (self.pointer[0] - self.pressed[0])
                    .hypot(self.pointer[1] - self.pressed[1])
                    < 4.0;
                if button == MouseButton::Left && still {
                    self.click();
                }
                // Letting go brings the whole picture at once.
                return self.moved.take().is_some();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let by = [
                    (position.x - self.pointer[0]) as f32 * 0.006,
                    (position.y - self.pointer[1]) as f32 * 0.006,
                ];
                self.pointer = [position.x, position.y];
                match self.held {
                    Some(MouseButton::Left) if self.walker.is_some() => {
                        if let Some(walker) = self.walker.as_mut() {
                            walker.look(by[0], by[1]);
                        }
                    }
                    Some(MouseButton::Left) => {
                        self.view[0] -= by[0];
                        // Never under the floor.
                        self.view[1] = (self.view[1] + by[1]).clamp(0.05, 1.5);
                    }
                    Some(MouseButton::Right) => {
                        self.sun[0] += by[0];
                        self.sun[1] = (self.sun[1] - by[1]).clamp(0.05, 1.45);
                    }
                    _ => return false,
                }
                self.moved = Some(Instant::now());
            }
            WindowEvent::MouseWheel { delta, .. } if self.walker.is_none() => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 60.0,
                };
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(3.0, 30.0);
                self.moved = Some(Instant::now());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Character(key) if key.eq_ignore_ascii_case("r") => self.reset(),
                    Key::Character(key) if key.eq_ignore_ascii_case("o") => {
                        let shut = self.wanted.iter().all(|&w| w < 0.5);
                        self.wanted = [if shut { 1.0 } else { 0.0 }; 6];
                        self.swung_at = Instant::now();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("p") => {
                        self.finish = (self.finish + 1) % WALLS.len();
                        self.title();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("b") => {
                        self.sun = [-1.3, 0.3];
                    }
                    Key::Character(key) => match key.parse::<usize>() {
                        Ok(stage) if (1..=STAGES).contains(&stage) => self.stage = stage,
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

/// Half a side of the window, for the quick picture.
fn half(side: u32) -> u32 {
    (side / 2).max(1)
}

/// The quick picture and the whole one, and what each is read through.
struct Pictures {
    small: wgpu::TextureView,
    full: wgpu::TextureView,
    from_small: wgpu::BindGroup,
    from_full: wgpu::BindGroup,
}

impl Pictures {
    fn new(
        device: &wgpu::Device,
        stretch: &wgpu::RenderPipeline,
        format: wgpu::TextureFormat,
        size: [u32; 2],
    ) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let make = |[width, height]: [u32; 2]| {
            let view = device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("building_picture"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default());
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("building_picture"),
                layout: &stretch.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
            (view, bindings)
        };
        let (small, from_small) = make(size.map(half));
        let (full, from_full) = make(size);
        Self {
            small,
            full,
            from_small,
            from_full,
        }
    }
}

/// Draws over the whole of a picture, or only a part of it, leaving the rest.
fn draw_into(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bindings: &wgpu::BindGroup,
    part: Option<[u32; 4]>,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("furniture_study"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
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
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bindings, &[]);
    if let Some([x, y, width, height]) = part {
        pass.set_scissor_rect(x, y, width, height);
    }
    pass.draw(0..3, 0..1);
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

/// How far along a ray, and at what place on it, a wall's face is met.
fn on_face(wall: usize, eye: [f32; 3], ray: [f32; 3]) -> Option<(f32, [f32; 2])> {
    let (out, along, face, half): ([f32; 3], [f32; 3], f32, f32) = match wall {
        0 => ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], HALF_DEPTH, HALF_WIDTH),
        1 => ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], HALF_WIDTH, HALF_DEPTH),
        2 => ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], HALF_DEPTH, HALF_WIDTH),
        _ => ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], HALF_WIDTH, HALF_DEPTH),
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let toward = dot(ray, out);
    if toward.abs() < 1.0e-6 {
        return None;
    }
    let away = (face - dot(eye, out)) / toward;
    let at: [f32; 3] = std::array::from_fn(|i| eye[i] + ray[i] * away);
    let place = [dot(at, along), at[1]];
    (away > 0.0 && place[0].abs() <= half && (0.0..=HEIGHT).contains(&place[1]))
        .then_some((away, place))
}

/// The window or door a ray meets first, if wall does not get in the way.
fn picked(eye: [f32; 3], ray: [f32; 3]) -> Option<usize> {
    (0..4)
        .filter_map(|wall| on_face(wall, eye, ray).map(|(away, place)| (wall, away, place)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .and_then(|(wall, _, [along, height])| {
            OPENINGS.iter().position(|o| {
                let middle = if o.door { DOOR_AT } else { WINDOW_AT };
                o.wall == wall
                    && (along - o.along).abs() <= o.half[0]
                    && (height - middle).abs() <= o.half[1]
            })
        })
}

#[derive(Default)]
struct App {
    cottage: Option<Cottage>,
    failed: Option<anyhow::Error>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.cottage.is_some() {
            return;
        }
        match Cottage::new(event_loop) {
            Ok(cottage) => {
                cottage.window.request_redraw();
                self.cottage = Some(cottage);
            }
            Err(error) => {
                self.failed = Some(error);
                event_loop.exit();
            }
        }
    }

    // While windows and doors are on their way they are drawn quickly, and once
    // all has come to rest the whole picture is drawn.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(cottage) = self.cottage.as_mut() else {
            return;
        };
        let swinging = cottage.swing();
        if cottage.walk() || swinging {
            cottage.moved = Some(Instant::now());
            cottage.stale = true;
            cottage.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::wait_duration(Duration::from_millis(16)));
            return;
        }
        let resting = cottage.held.is_none();
        if resting && cottage.moved.is_some_and(|at| at.elapsed() >= REST) {
            cottage.moved = None;
            cottage.window.request_redraw();
        }
        if cottage.moved.is_none() && cottage.strip < STRIPS {
            // Strip after strip, looking for a touch between them.
            cottage.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::Wait);
        } else if resting && cottage.moved.is_some() {
            event_loop.set_control_flow(ControlFlow::wait_duration(REST));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(cottage) = self.cottage.as_mut() else {
            return;
        };
        let escape = matches!(
            &event,
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == Key::Named(NamedKey::Escape)
        );
        if escape || matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
        } else if cottage.handle(event) {
            cottage.stale = true;
            cottage.window.request_redraw();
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
    use super::{OPENINGS, SHADER, picked};

    #[test]
    fn a_click_finds_what_is_there() {
        // Straight at the front door, and at the wall beside it.
        let ahead = [0.0, 0.0, -1.0];
        let door = picked([0.0, 1.0, 8.0], ahead).map(|i| OPENINGS[i].name);
        assert_eq!(door, Some("panelled front door"));
        assert_eq!(picked([0.9, 1.0, 8.0], ahead), None);
        // From behind, the back doors and not the front one.
        let back = picked([0.0, 1.0, -8.0], [0.0, 0.0, 1.0]).map(|i| OPENINGS[i].name);
        assert_eq!(back, Some("french doors"));
    }

    // There is no GPU in the tests, so the shader is checked on its own.
    #[test]
    fn the_shader_is_valid() -> Result<(), String> {
        let module =
            naga::front::wgsl::parse_str(SHADER).map_err(|error| error.emit_to_string(SHADER))?;
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .map_err(|error| error.emit_to_string(SHADER))?;
        Ok(())
    }
}
