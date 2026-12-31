// SPDX-License-Identifier: GPL-3.0-or-later
//! A study of plants for a house and its garden: pot plants, bushes, shrubs and
//! flowers, built of triangles the way the leaf study builds its leaves.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example plant_study`
//!
//! Drag to look round, right-drag to move the sun, scroll to come nearer. T
//! goes from all of them to each in turn, Shift and T back. Keys 1 to 5 add one thing at a time,
//! W stills or starts the wind, H hides the list of keys, R starts again.

#[allow(dead_code)]
#[path = "../building_triangles/legend.rs"]
mod legend;
mod planting;
mod plants;
#[allow(dead_code)]
#[path = "../building_triangles/shapes.rs"]
mod shapes;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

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

use planting::{Matrix, Planting, Stand, Uniforms};
use plants::Species;
use shapes::{V, add, cross, dot, scale, unit};

/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.55;
/// Where it is first seen from, as turn and height, and the sun.
const VIEW: [f32; 2] = [0.2, 0.55];
const SUN: [f32; 2] = [0.8, 0.75];
/// How far off all the plants are seen from.
const ALL: f32 = 15.0;
/// How many stand in a row, and how far apart.
const ROW: usize = 7;
const APART: f32 = 1.35;
/// How often the wind is drawn anew.
const BREATH: Duration = Duration::from_millis(33);
const SHADOW_SIDE: u32 = 4096;
const SHADOW_REACH: f32 = 6.5;
const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// What each key from 1 to 5 has added.
const STAGES: [&str; 5] = [
    "1: plain colours",
    "2: with veins and markings",
    "3: with the shine of their skin",
    "4: with light coming through",
    "5: with leaves shading each other",
];

const KEYS: &[[&str; 2]] = &[
    ["Drag", "look round"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["T", "next plant"],
    ["Shift T", "the one before"],
    ["1 to 5", "add one thing"],
    ["W", "wind on or off"],
    ["R", "start again"],
    ["H", "hide this"],
];

/// Where the plant of a number stands, in rows about the middle.
fn spot(number: usize, count: usize) -> [f32; 2] {
    let rows = count.div_ceil(ROW);
    [
        ((number % ROW) as f32 - (ROW - 1) as f32 / 2.0) * APART,
        ((number / ROW) as f32 - (rows - 1) as f32 / 2.0) * APART,
    ]
}

/// The unit vector at a turn about `y` and a height above the flat.
fn direction([turn, height]: [f32; 2]) -> V {
    let (sin, cos) = turn.sin_cos();
    let (up, out) = height.sin_cos();
    [sin * out, up, cos * out]
}

/// From the world to a screen seen from `eye` toward `target`.
fn perspective(eye: V, target: V, aspect: f32) -> Matrix {
    let forward = unit(add(target, scale(eye, -1.0)));
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    let up = cross(right, forward);
    let half = (FIELD / 2.0).tan();
    let (near, far) = (0.1, 80.0);
    let deep = far / (far - near);
    let row = |way: V, by: f32| {
        let way = scale(way, by);
        [way[0], way[1], way[2], -dot(way, eye)]
    };
    let x = row(right, 1.0 / (half * aspect));
    let y = row(up, 1.0 / half);
    let w = row(forward, 1.0);
    let z = [
        w[0] * deep,
        w[1] * deep,
        w[2] * deep,
        w[3] * deep - near * deep,
    ];
    std::array::from_fn(|i| [x[i], y[i], z[i], w[i]])
}

/// From the world to the sun's map, which looks along its light.
fn sunward(sun: V) -> Matrix {
    let forward = scale(sun, -1.0);
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    let up = cross(right, forward);
    let from = scale(sun, 12.0);
    let row = |way: V, by: f32| {
        let way = scale(way, by);
        [way[0], way[1], way[2], -dot(way, from)]
    };
    let x = row(right, 1.0 / SHADOW_REACH);
    let y = row(up, 1.0 / SHADOW_REACH);
    let z = row(forward, 1.0 / 24.0);
    let w = [0.0, 0.0, 0.0, 1.0];
    std::array::from_fn(|i| [x[i], y[i], z[i], w[i]])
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
            label: Some("plant_study"),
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

struct Study {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
    planting: Planting,
    species: Vec<Species>,
    keys_pipeline: wgpu::RenderPipeline,
    keys: wgpu::BindGroup,
    targets: [wgpu::TextureView; 2],
    shadow_map: wgpu::TextureView,
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    /// 0 for all of them, or one of the plants from 1.
    looked_at: usize,
    stage: usize,
    windy: bool,
    listed: bool,
    /// The wind's own clock, which stands while it is stilled.
    breeze: f32,
    drawn_at: Instant,
    pointer: [f64; 2],
    held: Option<MouseButton>,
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

        let module = |source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("plant_study"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let shadow_map = texture(
            &device,
            [SHADOW_SIDE; 2],
            DEPTH,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let grown = plants::build();
        let count = grown.species.len();
        let stand = |[x, z]: [f32; 2]| Stand {
            place: [x, 0.0, z],
            turn: 0.0,
            size: 1.0,
        };
        let mut batches = vec![(grown.floor.clone(), vec![stand([0.0, 0.0])])];
        batches.extend(
            grown
                .species
                .iter()
                .enumerate()
                .map(|(i, s)| (s.corners.clone(), vec![stand(spot(i, count))])),
        );
        let planting = Planting::new(
            &device,
            format,
            SAMPLES,
            &shadow_map,
            &grown.vertices,
            &batches,
        );

        // The list of keys, drawn over the finished picture.
        let writing = module(legend::SHADER);
        let keys_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("plant_study_keys"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &writing,
                entry_point: Some("legend_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &writing,
                entry_point: Some("legend_fragment"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let ([width, height], pixels) = legend::picture(KEYS);
        let written = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("plant_study_keys"),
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
        let keys = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("plant_study_keys"),
            layout: &keys_pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &written.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            }],
        });

        let targets = targets(&device, format, [configuration.width, configuration.height]);
        println!(
            "{count} plants, {} triangles, on {}",
            grown.vertices.len() / 3,
            adapter.get_info().name
        );
        Ok(Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            planting,
            species: grown.species,
            keys_pipeline,
            keys,
            targets,
            shadow_map,
            view: VIEW,
            sun: SUN,
            distance: ALL,
            looked_at: 0,
            stage: STAGES.len(),
            windy: true,
            listed: true,
            breeze: 0.0,
            drawn_at: Instant::now(),
            pointer: [0.0; 2],
            held: None,
        })
    }

    /// The point looked at.
    fn target(&self) -> V {
        match self.looked_at.checked_sub(1) {
            Some(i) => {
                let [x, z] = spot(i, self.species.len());
                [x, self.species[i].height / 2.0, z]
            }
            None => [0.0, 0.3, 0.4],
        }
    }

    /// Turns to all of them or one of them, from far enough to take it in.
    fn look_at(&mut self, which: usize) {
        self.looked_at = which;
        // One plant is shown on its own; the floor is the first batch.
        self.planting.only = (which > 0).then_some(which);
        self.distance = which.checked_sub(1).map_or(ALL, |i| {
            let s = &self.species[i];
            (s.height.max(2.0 * s.radius) * 2.6).max(1.1)
        });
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
        let timed = Instant::now();
        if self.windy {
            self.breeze += (timed - self.drawn_at).as_secs_f32().min(0.1);
        }
        self.drawn_at = timed;
        let target = self.target();
        let eye = add(target, scale(direction(self.view), self.distance));
        let sun = direction(self.sun);
        let aspect = self.configuration.width as f32 / self.configuration.height as f32;
        let uniforms = Uniforms {
            screen: perspective(eye, target, aspect),
            shadow: sunward(sun),
            eye: [eye[0], eye[1], eye[2], 1.0],
            sun: [sun[0], sun[1], sun[2], 0.0],
            settings: [self.stage as f32, self.breeze, 1.0, 9.0],
        };
        self.planting.set(&self.queue, &uniforms);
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
                label: Some("plant_study_shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(&self.shadow_map)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.planting.draw_shadows(&mut pass);
        }
        let [color, deep] = &self.targets;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("plant_study"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: Some(&shown),
                    ops: wgpu::Operations {
                        // The far wall of the room, hazed.
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.412,
                            g: 0.471,
                            b: 0.523,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(depth(deep)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.planting.draw(&mut pass);
        }
        if self.listed {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("plant_study_keys"),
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
            pass.set_pipeline(&self.keys_pipeline);
            pass.set_bind_group(0, &self.keys, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        // Waited for, so that the time told is the whole time taken.
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let looking = self
            .looked_at
            .checked_sub(1)
            .map_or("all of them", |i| self.species[i].name);
        self.window.set_title(&format!(
            "Plants - {looking} - {}, drawn in {:.1} ms",
            STAGES[self.stage - 1],
            timed.elapsed().as_secs_f64() * 1000.0
        ));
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
                    Some(MouseButton::Left) => {
                        self.view[0] -= by[0];
                        self.view[1] = (self.view[1] + by[1]).clamp(-0.05, 1.5);
                    }
                    Some(MouseButton::Right) => {
                        self.sun[0] += by[0];
                        self.sun[1] = (self.sun[1] - by[1]).clamp(0.15, 1.45);
                    }
                    _ => return false,
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 60.0,
                };
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(0.5, 24.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let Key::Character(key) = event.logical_key else {
                    return false;
                };
                let back = key.as_str() == "T";
                let count = self.species.len() + 1;
                match key.to_ascii_lowercase().as_str() {
                    "t" => {
                        let step = if back { count - 1 } else { 1 };
                        self.look_at((self.looked_at + step) % count);
                    }
                    "w" => self.windy = !self.windy,
                    "h" => self.listed = !self.listed,
                    "r" => {
                        (self.view, self.sun) = (VIEW, SUN);
                        self.look_at(0);
                        self.stage = STAGES.len();
                        self.windy = true;
                    }
                    other => match other.parse::<usize>() {
                        Ok(stage) if (1..=STAGES.len()).contains(&stage) => self.stage = stage,
                        _ => return false,
                    },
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

    // With the wind stilled, frames are only drawn when something changes.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(study) = self.study.as_ref() else {
            return;
        };
        if study.windy {
            if study.drawn_at.elapsed() >= BREATH {
                study.window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::wait_duration(BREATH));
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
            study.window.request_redraw();
        }
    }
}

fn main() -> anyhow::Result<()> {
    let event_loop = EventLoop::new()?;
    let mut app = App::default();
    event_loop.run_app(&mut app)?;
    app.failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::{KEYS, legend};

    #[test]
    fn the_keys_fit_their_picture() {
        let ([width, height], pixels) = legend::picture(KEYS);
        assert_eq!(pixels.len(), (4 * width * height) as usize);
    }
}
