// SPDX-License-Identifier: GPL-3.0-or-later
//! A study: how real can a window or a door in a wall of brick or plaster look?
//! The first of the building elements, taken as the leaf study took a leaf before a tree. It has
//! its own drawing program and touches nothing else.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example building_study`
//!
//! Drag to look round it, right-drag to move the sun, scroll to come nearer.
//! Click a window to open or shut it, or press O for all of them.
//! D goes from windows to doors, to doors that slide, turn, roll, part and
//! fold, and back. The sliding glass doors open of themselves when the pointer
//! comes near.
//! It starts with six kinds in one wall; T goes through them one by one. Keys 1
//! to 6 add one thing at a time, P changes the wall's colour and V how its
//! plaster is worked, B puts the sun low, R starts again.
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
/// How long a window takes to open, in seconds.
const SWING: f32 = 1.2;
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
/// The kinds of door, likewise.
const DOORS: [&str; 7] = [
    "plank door",
    "panelled door with a fanlight",
    "arched double door",
    "stable door",
    "modern door",
    "french doors",
    "all six",
];
/// The doors that move in other ways.
const MOVING: [&str; 7] = [
    "automatic sliding doors",
    "revolving door",
    "sliding barn door",
    "roller shutter",
    "lift doors",
    "folding doors",
    "all six",
];
/// The sets of openings, in the order the drawing program numbers them.
const SETS: [[&str; 7]; 3] = [KINDS, DOORS, MOVING];
/// Among all the openings, the doors that open of themselves and the one that
/// turns round and round.
const AUTOMATIC: usize = 2 * ALL;
const REVOLVING: usize = 2 * ALL + 1;
/// How long the automatic doors wait after the pointer has gone, and how fast
/// the revolving door turns, in radians a second.
const LINGER: Duration = Duration::from_millis(1500);
const TURN_RATE: f32 = 1.1;
/// The drawing program: the windows and the wall, then the doors.
const SHADER: &str = concat!(
    include_str!("window.wgsl"),
    include_str!("doors.wgsl"),
    include_str!("moving_doors.wgsl")
);
/// The finishes of the wall, in the order the drawing program numbers them.
const FINISHES: [&str; 7] = [
    "brick",
    "white plaster",
    "cream plaster",
    "ochre plaster",
    "terracotta plaster",
    "sage plaster",
    "blue plaster",
];
/// The ways of working plaster, in the order the drawing program numbers them.
const STYLES: [&str; 7] = [
    "trowelled",
    "smooth",
    "roughcast",
    "swirled",
    "marked in blocks",
    "timber framed",
    "thin wash on brick",
];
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
    /// How far open each kind of window is.
    open: [[f32; 4]; 2],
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
    /// Which set is shown: windows, doors or moving doors.
    set: usize,
    /// How far the revolving door has turned.
    turned: f32,
    /// Whether the pointer is by the automatic doors, and when they are to
    /// shut after it has gone.
    near: bool,
    shut_at: Option<Instant>,
    finish: usize,
    style: usize,
    pointer: [f64; 2],
    held: Option<MouseButton>,
    /// When it was last moved, while it is still drawn quickly for that.
    moved: Option<Instant>,
    /// How far open each window, door and moving door is, 0 to 1, and whether
    /// it should be. For the revolving door, how fast it goes.
    open: [f32; 3 * ALL],
    wanted: [bool; 3 * ALL],
    /// When the windows were last moved on, while any is moving.
    swinging: Option<Instant>,
    /// Where the pointer was when the button went down.
    pressed_at: [f64; 2],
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
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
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
        println!(
            "D: windows, doors, moving doors | T: which kind | P: wall colour | V: plaster | Click or O: open | B: sun low | R: start again | Esc: close"
        );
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
            set: 0,
            turned: 0.0,
            near: false,
            shut_at: None,
            finish: 2,
            style: 0,
            pointer: [0.0; 2],
            held: None,
            moved: None,
            open: [0.0; 3 * ALL],
            wanted: [false; 3 * ALL],
            swinging: None,
            pressed_at: [0.0; 2],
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
        if self.set == 1 {
            // Doors hang on the right: from the left they are seen to open.
            self.view[0] = -self.view[0];
        }
        self.set_stage(STAGES.len());
    }

    fn set_stage(&mut self, stage: usize) {
        self.stage = stage;
        self.window.set_title(&format!(
            "Building study - {} in {}, {}: {}  (keys 1-6, D, T, P, V)",
            SETS[self.set][self.kind],
            FINISHES[self.finish],
            STYLES[self.style],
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
            right: [
                right[0] * wide,
                right[1] * wide,
                right[2] * wide,
                self.style as f32,
            ],
            up: [up[0] * half, up[1] * half, up[2] * half, self.set as f32],
            forward: [forward[0], forward[1], forward[2], self.turned],
            light: [sun_x, sun_y, sun_z, size[0]],
            stage: [
                self.stage as f32,
                if self.moved.is_some() || self.swinging.is_some() {
                    1.0
                } else {
                    0.0
                },
                self.kind as f32,
                self.finish as f32,
            ],
            open: {
                // Eased, so that a window starts and stops gently.
                let ease = |i: usize| {
                    let t: f32 = self.open[self.first() + i];
                    t * t * (3.0 - 2.0 * t)
                };
                [
                    [ease(0), ease(1), ease(2), ease(3)],
                    [ease(4), ease(5), 0.0, 0.0],
                ]
            },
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

    /// Where the shown set's openings begin among `open` and `wanted`.
    fn first(&self) -> usize {
        self.set * ALL
    }

    /// Which kind of window or door the pointer is over, if any.
    fn window_under_pointer(&self) -> Option<usize> {
        let size = [self.configuration.width, self.configuration.height].map(|side| side as f32);
        let at = [
            self.pointer[0] as f32 / size[0] * 2.0 - 1.0,
            self.pointer[1] as f32 / size[1] * 2.0 - 1.0,
        ];
        let half = (FIELD / 2.0).tan();
        let on_wall = on_wall(
            self.view,
            self.distance,
            [at[0] * half * size[0] / size[1], at[1] * half],
        )?;
        opening_at(on_wall, self.kind, self.set > 0)
    }

    /// Moves opening and shutting windows on. True while any is still moving.
    fn swing(&mut self) -> bool {
        let Some(last) = self.swinging else {
            return false;
        };
        let now = Instant::now();
        let seconds = now.duration_since(last).as_secs_f32();
        let by = seconds / SWING;
        let mut still = false;
        for (open, wanted) in self.open.iter_mut().zip(self.wanted) {
            let target = if wanted { 1.0 } else { 0.0 };
            *open += (target - *open).clamp(-by, by);
            still |= *open != target;
        }
        let speed = self.open[REVOLVING];
        self.turned = turn(self.turned, speed, seconds, self.wanted[REVOLVING]);
        still |= self.wanted[REVOLVING] || self.turned != 0.0 && !at_rest(self.turned);
        self.swinging = still.then_some(now);
        still
    }

    /// Opens the automatic doors as the pointer comes to them, and sets the
    /// time to shut them as it goes.
    fn watch(&mut self) {
        let near =
            self.set == 2 && self.first() + self.window_under_pointer().unwrap_or(ALL) == AUTOMATIC;
        if near == self.near {
            return;
        }
        self.near = near;
        if near {
            self.shut_at = None;
            self.wanted[AUTOMATIC] = true;
            self.swinging.get_or_insert_with(Instant::now);
        } else {
            self.shut_at = Some(Instant::now() + LINGER);
        }
    }

    /// Whether anything changed that needs drawing.
    fn handle(&mut self, event: WindowEvent) -> bool {
        match event {
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                if down {
                    self.pressed_at = self.pointer;
                } else if button == MouseButton::Left
                    && (self.pointer[0] - self.pressed_at[0]).abs()
                        + (self.pointer[1] - self.pressed_at[1]).abs()
                        < 5.0
                    && let Some(window) = self.window_under_pointer()
                {
                    let which = self.first() + window;
                    // The automatic doors answer to nearness, not to clicks.
                    if which != AUTOMATIC {
                        self.wanted[which] = !self.wanted[which];
                        self.swinging = Some(Instant::now());
                    }
                }
                self.held = down.then_some(button);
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
                    _ => {
                        self.watch();
                        return false;
                    }
                }
                self.moved = Some(Instant::now());
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = [-1.0e6; 2];
                self.watch();
                return false;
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
                    Key::Character(key) if key.eq_ignore_ascii_case("d") => {
                        self.set = (self.set + 1) % SETS.len();
                        let stage = self.stage;
                        self.reset();
                        self.set_stage(stage);
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("p") => {
                        self.finish = (self.finish + 1) % FINISHES.len();
                        self.set_stage(self.stage);
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("v") => {
                        self.style = (self.style + 1) % STYLES.len();
                        // Bare brick has no plaster to work.
                        self.finish = self.finish.max(1);
                        self.set_stage(self.stage);
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("o") => {
                        let first = self.first();
                        let shown = if self.kind == ALL {
                            first..first + ALL
                        } else {
                            first + self.kind..first + self.kind + 1
                        };
                        let open = shown.clone().any(|i| !self.wanted[i]);
                        for i in shown {
                            self.wanted[i] = open;
                        }
                        self.swinging = Some(Instant::now());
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

/// Whether the revolving door stands where it may stop: its wings across the
/// corners, which is every quarter turn.
fn at_rest(angle: f32) -> bool {
    (angle / std::f32::consts::FRAC_PI_2).fract() == 0.0
}

/// How far the revolving door has turned after `seconds` at a share `speed` of
/// its full rate. Once no longer wanted it slows, then creeps on to the next
/// place of rest.
fn turn(angle: f32, speed: f32, seconds: f32, wanted: bool) -> f32 {
    let quarter = std::f32::consts::FRAC_PI_2;
    let whole = std::f32::consts::TAU;
    if wanted {
        return (angle + seconds * TURN_RATE * speed) % whole;
    }
    if at_rest(angle) {
        return angle;
    }
    let next = (angle / quarter).ceil() * quarter;
    let on = angle + seconds * TURN_RATE * speed.max(0.25);
    if on >= next { next % whole } else { on }
}

/// Where on the wall's face someone looking from `view` at `distance` sees a
/// point of the screen, given in units of the screen's distance from the eye,
/// right and down.
fn on_wall(view: [f32; 2], distance: f32, [right_by, down_by]: [f32; 2]) -> Option<[f32; 2]> {
    let out = direction(view);
    let forward = out.map(|value| -value);
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    let up = cross(right, forward);
    let ray: [f32; 3] = std::array::from_fn(|i| forward[i] + right[i] * right_by - up[i] * down_by);
    // The frames stand a little back from the face.
    let along = (-0.16 - out[2] * distance) / ray[2];
    (ray[2] < 0.0).then(|| [0, 1].map(|i| out[i] * distance + ray[i] * along))
}

/// The kind of window or door at a place on the wall, when `kind` is what is
/// shown.
fn opening_at([x, y]: [f32; 2], kind: usize, doors: bool) -> Option<usize> {
    // As the drawing program lays them out.
    let [wide, tall] = [2.37, 2.436];
    let (found, x, y) = if kind == ALL {
        let column = (x / wide + 1.5).floor().clamp(0.0, 2.0);
        let lower = y < 0.0;
        let found = column as usize + if lower { 3 } else { 0 };
        let middle = if lower { -tall / 2.0 } else { tall / 2.0 };
        (found, x - (column - 1.0) * wide, y - middle)
    } else {
        (kind, x, y)
    };
    let tall = if doors { 1.05 } else { 0.85 };
    (x.abs() < 0.9 && y.abs() < tall).then_some(found)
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
        if let Some(at) = study.shut_at
            && Instant::now() >= at
        {
            study.shut_at = None;
            study.wanted[AUTOMATIC] = false;
            study.swinging.get_or_insert_with(Instant::now);
        }
        if study.swinging.is_some() {
            study.swing();
            // Drawn once more when they stop, then with everything.
            study.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::wait_duration(Duration::from_millis(16)));
            return;
        }
        // Waiting to shut: look again then.
        if let Some(at) = study.shut_at
            && study.moved.is_none()
        {
            event_loop.set_control_flow(ControlFlow::WaitUntil(at));
            return;
        }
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
    use super::{ALL, SHADER, at_rest, on_wall, opening_at, turn};

    #[test]
    fn a_click_finds_what_is_under_it() {
        // A door reaches nearer the ground than a window.
        assert_eq!(opening_at([0.0, -0.95], 0, true), Some(0));
        assert_eq!(opening_at([0.0, -0.95], 0, false), None);
        // Straight on, the middle of the screen is the middle of the wall.
        let [x, y] = on_wall([0.0, 0.0], 4.0, [0.0, 0.0]).unwrap_or([9.0; 2]);
        assert!(x.abs() < 1.0e-4 && y.abs() < 1.0e-4);
        assert_eq!(opening_at([0.1, 0.2], 3, false), Some(3));
        assert_eq!(opening_at([3.0, 0.0], 3, false), None);
        assert_eq!(opening_at([-2.4, 1.2], ALL, false), Some(0));
        assert_eq!(opening_at([2.4, -1.2], ALL, false), Some(5));
    }

    #[test]
    fn the_revolving_door_comes_to_rest_square() {
        let mut angle = turn(0.0, 1.0, 0.5, true);
        assert!(angle > 0.0 && !at_rest(angle));
        for _ in 0..200 {
            angle = turn(angle, 0.0, 0.1, false);
        }
        assert!(at_rest(angle));
        assert!((angle - std::f32::consts::FRAC_PI_2).abs() < 1.0e-6);
    }

    // There is no GPU in the tests, so the shader is checked on its own.
    #[test]
    fn the_shader_is_valid() -> Result<(), String> {
        let source = SHADER;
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
