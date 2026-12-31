// SPDX-License-Identifier: GPL-3.0-or-later
//! A study of furniture for the garden, the house, the office and the lounge, taken as the
//! leaf study took a leaf before a tree. It has its own drawing program and
//! touches nothing else.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example furniture_study`
//!
//! Drag to look round, right-drag to move the sun, scroll to come nearer. D
//! goes from the outdoor pieces to the indoor ones, the office's, the lounge's
//! and back.
//! It starts with all six of a set; T goes through them one by one. Keys 1 to 6
//! add one thing at a time, B puts the sun low, R starts again. The room is
//! drawn when something changes; the lounge's fire is laid over it every frame,
//! so it can move without the room being drawn again. While it is
//! being moved it is drawn quickly, without shadows and with rough edges; the
//! whole picture follows when it comes to rest.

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
const FIELD: f32 = 0.6;
/// Where one piece is first seen from, and all six, as turn and height.
const VIEW: [f32; 2] = [0.6, 0.36];
const ALL_VIEW: [f32; 2] = [0.3, 0.6];
const SUN: [f32; 2] = [-0.6, 0.85];
const DISTANCE: f32 = 4.2;
const ALL_DISTANCE: f32 = 12.8;
/// How long after the last movement the whole picture is drawn.
const REST: Duration = Duration::from_millis(250);
/// How often the fire is drawn anew.
const FRAME: Duration = Duration::from_millis(33);
/// What the room is kept as, between drawings of the fire.
const KEPT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The lounge's place among the sets, and the fireplace's among its pieces.
const LOUNGE: usize = 3;
const FIREPLACE: usize = 0;
/// The sets and the pieces in each, in the order the drawing program numbers
/// them.
const SETS: [&str; 4] = ["outdoor", "indoor", "office", "lounge"];
const PIECES: [[&str; 7]; 4] = [
    [
        "park bench",
        "picnic table",
        "parasol table and chairs",
        "sun lounger",
        "planter",
        "barbecue",
        "all six",
    ],
    [
        "sofa",
        "bed",
        "dining table and chairs",
        "bookcase",
        "armchair",
        "sideboard and lamp",
        "all six",
    ],
    [
        "desk",
        "swivel chair",
        "filing cabinet",
        "meeting table",
        "whiteboard",
        "water cooler",
        "all six",
    ],
    [
        "fireplace",
        "television",
        "corner sofa",
        "coffee table and rug",
        "chaise longue",
        "rocking chair and lamp",
        "all six",
    ],
];
const ALL: usize = 6;
const STAGES: [&str; 6] = [
    "1: plain shapes",
    "2: with the colours of wood, cloth and metal",
    "3: with eased edges, grooves and leaves",
    "4: with shine and reflections",
    "5: with years of use",
    "6: with shadows and the dimness of corners",
];
const SHADER: &str = concat!(include_str!("furniture.wgsl"), include_str!("pieces.wgsl"));

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    light: [f32; 4],
    stage: [f32; 4],
    clock: [f32; 4],
}

struct Study {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    /// The format drawn in: the surface's, encoding sRGB as it is written.
    format: wgpu::TextureFormat,
    /// Draws the room.
    pipeline: wgpu::RenderPipeline,
    bindings: wgpu::BindGroup,
    /// Shows the room with the fire over it.
    fire: wgpu::RenderPipeline,
    /// The room as last drawn, and what the fire reads it through.
    picture: wgpu::TextureView,
    over: wgpu::BindGroup,
    /// Whether the room has to be drawn again.
    stale: bool,
    uniforms: wgpu::Buffer,
    /// When it began, and when a frame was last asked for.
    begun: Instant,
    ticked: Instant,
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    stage: usize,
    set: usize,
    piece: usize,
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
            label: Some("furniture_study"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = make_pipeline(&device, &shader, "furniture_fragment", KEPT);
        let fire = self::make_pipeline(&device, &shader, "fire_fragment", format);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("furniture_study_uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("furniture_study_bindings"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let (picture, over) = kept(
            &device,
            &fire,
            &uniforms,
            [configuration.width, configuration.height],
        );
        println!("Drag: look round | Right drag: sun | Scroll: nearer | Keys 1-6: add detail");
        println!(
            "D: outdoor, indoor, office, lounge | T: which piece | B: sun low | R: start again | Esc: close"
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
            fire,
            picture,
            over,
            stale: true,
            uniforms,
            begun: Instant::now(),
            ticked: Instant::now(),
            view: VIEW,
            sun: SUN,
            distance: DISTANCE,
            stage: STAGES.len(),
            set: 0,
            piece: ALL,
            pointer: [0.0; 2],
            held: None,
            moved: None,
        };
        study.reset();
        Ok(study)
    }

    fn reset(&mut self) {
        let all = self.piece == ALL;
        self.view = if all { ALL_VIEW } else { VIEW };
        self.distance = if all { ALL_DISTANCE } else { DISTANCE };
        self.sun = SUN;
        self.set_stage(self.stage);
    }

    fn set_stage(&mut self, stage: usize) {
        self.stage = stage;
        self.window.set_title(&format!(
            "Furniture study - {}, {}: {}  (keys 1-6, D, T)",
            SETS[self.set],
            PIECES[self.set][self.piece],
            STAGES[stage - 1]
        ));
    }

    /// Whether the fire is in view and lit.
    fn burning(&self) -> bool {
        self.set == LOUNGE && (self.piece == FIREPLACE || self.piece == ALL) && self.stage >= 2
    }

    /// The point looked at: a little above the floor, higher for one piece.
    fn target(&self) -> [f32; 3] {
        [0.0, if self.piece == ALL { 0.35 } else { 0.7 }, 0.0]
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.configuration.width = size.width;
        self.configuration.height = size.height;
        self.surface.configure(&self.device, &self.configuration);
        (self.picture, self.over) = kept(
            &self.device,
            &self.fire,
            &self.uniforms,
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
        let size = [self.configuration.width, self.configuration.height].map(|side| side as f32);
        let out = direction(self.view);
        let target = self.target();
        let eye: [f32; 3] = std::array::from_fn(|i| target[i] + out[i] * self.distance);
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
                self.set as f32,
                self.piece as f32,
            ],
            // Wrapped, so that it stays exact however long it burns.
            clock: [
                (self.begun.elapsed().as_secs_f64() % 600.0) as f32,
                0.0,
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
        if self.stale {
            draw_into(&mut encoder, &self.picture, &self.pipeline, &self.bindings);
            self.stale = false;
        }
        draw_into(&mut encoder, &shown, &self.fire, &self.over);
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
                    Some(MouseButton::Left) => {
                        self.view[0] -= by[0];
                        // Never under the floor.
                        self.view[1] = (self.view[1] + by[1]).clamp(0.02, 1.45);
                    }
                    Some(MouseButton::Right) => {
                        self.sun[0] += by[0];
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
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(0.8, 20.0);
                self.moved = Some(Instant::now());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Character(key) if key.eq_ignore_ascii_case("r") => {
                        self.stage = STAGES.len();
                        self.reset();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("d") => {
                        self.set = (self.set + 1) % SETS.len();
                        self.reset();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("t") => {
                        self.piece = (self.piece + 1) % PIECES[self.set].len();
                        self.reset();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("b") => {
                        self.sun = [-1.3, 0.3];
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

/// A program filling the whole of a picture of this format.
fn make_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    fragment: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("furniture_study"),
        layout: None,
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("furniture_vertex"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            targets: &[Some(format.into())],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Somewhere to keep the room at this size, and what the fire reads it through.
fn kept(
    device: &wgpu::Device,
    fire: &wgpu::RenderPipeline,
    uniforms: &wgpu::Buffer,
    [width, height]: [u32; 2],
) -> (wgpu::TextureView, wgpu::BindGroup) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("furniture_study_room"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: KEPT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let picture = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let over = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("furniture_study_over"),
        layout: &fire.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&picture),
            },
        ],
    });
    (picture, over)
}

fn draw_into(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bindings: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("furniture_study"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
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
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bindings, &[]);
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

    // Once it has come to rest, the whole picture is drawn; and while the fire
    // burns, a new frame of it every so often.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(study) = self.study.as_mut() else {
            return;
        };
        let resting = study.held.is_none();
        if resting && study.moved.is_some_and(|at| at.elapsed() >= REST) {
            study.moved = None;
            study.stale = true;
            study.window.request_redraw();
        }
        if study.burning() {
            if study.ticked.elapsed() >= FRAME {
                study.ticked = Instant::now();
                study.window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(study.ticked + FRAME));
        } else if resting && study.moved.is_some() {
            event_loop.set_control_flow(ControlFlow::wait_duration(REST));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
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
            study.stale = true;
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
    use super::{ALL, PIECES, SHADER};

    #[test]
    fn every_set_has_six_pieces() {
        for set in PIECES {
            assert_eq!(set.len(), ALL + 1);
        }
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
