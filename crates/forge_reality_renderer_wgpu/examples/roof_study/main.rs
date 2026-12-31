// SPDX-License-Identifier: GPL-3.0-or-later
//! A study of roof tiles, built of triangles: eight sorts, each seen as one
//! tile, a few courses on their battens, and a whole roof.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example roof_study`
//!
//! 1 shows one tile, 2 a patch, 3 the whole roof and 4 every sort side by side.
//! T goes to the next sort, Shift and T back. M makes it new, weathered or old.
//! Drag to look round, right-drag to move the sun, scroll to come nearer. H
//! hides the list of keys, R starts again.

#[allow(dead_code)]
#[path = "../building_triangles/legend.rs"]
mod legend;
#[allow(dead_code)]
#[path = "../building_triangles/shapes.rs"]
mod shapes;
mod tiles;

use std::{sync::Arc, time::Instant};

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

use shapes::{V, add, cross, dot, scale, unit};
use tiles::{Lie, SORTS, Scene, Vertex};

/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.55;
/// Where it is first seen from, as turn and height, and the sun.
const VIEW: [f32; 2] = [0.45, 0.42];
const SUN: [f32; 2] = [0.85, 0.7];
const SHADOW_SIDE: u32 = 4096;
const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADER: &str = include_str!("roof.wgsl");

/// How weathered, as the key M goes round.
const AGES: [(&str, f32); 3] = [("new", 0.0), ("weathered", 0.45), ("old", 1.0)];
/// What the keys from 1 to 4 show.
const VIEWS: [&str; 4] = ["one tile", "a patch", "the whole roof", "every sort"];

const KEYS: &[[&str; 2]] = &[
    ["1", "one tile"],
    ["2", "a patch"],
    ["3", "the whole roof"],
    ["4", "every sort"],
    ["T", "next sort"],
    ["Shift T", "the one before"],
    ["M", "new or old"],
    ["Drag", "look round"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["R", "start again"],
    ["H", "hide this"],
];

type Matrix = [[f32; 4]; 4];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    screen: Matrix,
    shadow: Matrix,
    eye: [f32; 4],
    sun: [f32; 4],
    settings: [f32; 4],
}

/// One shape on the graphics card, and its copies.
struct Batch {
    vertices: wgpu::Buffer,
    lies: wgpu::Buffer,
    corners: u32,
    copies: u32,
}

fn uploaded(device: &wgpu::Device, scene: &Scene) -> Vec<Batch> {
    let buffer = |contents: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("roof_study_vertices"),
            contents,
            usage: wgpu::BufferUsages::VERTEX,
        })
    };
    scene
        .batches
        .iter()
        .filter(|(shape, lies)| !shape.is_empty() && !lies.is_empty())
        .map(|(shape, lies)| Batch {
            vertices: buffer(bytemuck::cast_slice(shape)),
            lies: buffer(bytemuck::cast_slice(lies)),
            corners: shape.len() as u32,
            copies: lies.len() as u32,
        })
        .collect()
}

fn draw_batches(pass: &mut wgpu::RenderPass<'_>, batches: &[Batch]) {
    for batch in batches {
        pass.set_vertex_buffer(0, batch.vertices.slice(..));
        pass.set_vertex_buffer(1, batch.lies.slice(..));
        pass.draw(0..batch.corners, 0..batch.copies);
    }
}

fn scene_of(view: usize, sort: usize) -> Scene {
    match view {
        0 => tiles::single(&SORTS[sort]),
        1 => tiles::patch(&SORTS[sort]),
        2 => tiles::roof(&SORTS[sort]),
        _ => tiles::all(),
    }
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
    let (near, far) = (0.02, 80.0);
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

/// From the world to the sun's map, which looks along its light at `middle`
/// and sees `reach` round it.
fn sunward(sun: V, middle: V, reach: f32) -> Matrix {
    let forward = scale(sun, -1.0);
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    let up = cross(right, forward);
    let from = add(middle, scale(sun, 12.0));
    let row = |way: V, by: f32| {
        let way = scale(way, by);
        [way[0], way[1], way[2], -dot(way, from)]
    };
    let x = row(right, 1.0 / reach);
    let y = row(up, 1.0 / reach);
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
            label: Some("roof_study"),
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
    shadow_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    tile_pipeline: wgpu::RenderPipeline,
    plain: wgpu::BindGroup,
    shaded: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    batches: Vec<Batch>,
    middle: V,
    reach: f32,
    triangles: usize,
    keys_pipeline: wgpu::RenderPipeline,
    keys: wgpu::BindGroup,
    targets: [wgpu::TextureView; 2],
    shadow_map: wgpu::TextureView,
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    /// Which of the four views, which sort, and how weathered.
    shown: usize,
    sort: usize,
    age: usize,
    listed: bool,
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
                label: Some("roof_study"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let shader = module(SHADER);
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let plain_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("roof_study_plain"),
            entries: &[uniform_entry],
        });
        let shaded_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("roof_study_shaded"),
            entries: &[
                uniform_entry,
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let shape = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x3, 4 => Uint32
        ];
        let lying = wgpu::vertex_attr_array![
            5 => Float32x3, 6 => Float32x3, 7 => Float32x3, 8 => Float32x3, 9 => Float32
        ];
        let corners = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &shape,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Lie>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &lying,
            }),
        ];
        let pipeline = |layout: &wgpu::BindGroupLayout,
                        vertex: &str,
                        fragment: Option<&str>,
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                        samples: u32,
                        write: bool| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("roof_study"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            let targets = [Some(format.into())];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("roof_study"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: fragment.map(|entry| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    targets: &targets,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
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
        let shadow_pipeline = pipeline(&plain_layout, "shadow_vertex", None, &corners, 1, true);
        let sky_pipeline = pipeline(
            &shaded_layout,
            "sky_vertex",
            Some("sky_fragment"),
            &[],
            SAMPLES,
            false,
        );
        let tile_pipeline = pipeline(
            &shaded_layout,
            "tile_vertex",
            Some("tile_fragment"),
            &corners,
            SAMPLES,
            true,
        );
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("roof_study_uniforms"),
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
        let bound = wgpu::BindGroupEntry {
            binding: 0,
            resource: uniforms.as_entire_binding(),
        };
        let plain = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("roof_study_plain"),
            layout: &plain_layout,
            entries: std::slice::from_ref(&bound),
        });
        let shaded = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("roof_study_shaded"),
            layout: &shaded_layout,
            entries: &[
                bound,
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_map),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let first = scene_of(0, 0);

        // The list of keys, drawn over the finished picture.
        let writing = module(legend::SHADER);
        let keys_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("roof_study_keys"),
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
                label: Some("roof_study_keys"),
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
            label: Some("roof_study_keys"),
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
            "{} sorts of tile, on {}",
            SORTS.len(),
            adapter.get_info().name
        );
        let batches = uploaded(&device, &first);
        Ok(Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            shadow_pipeline,
            sky_pipeline,
            tile_pipeline,
            plain,
            shaded,
            uniforms,
            batches,
            middle: first.middle,
            reach: first.reach,
            triangles: first.triangles(),
            keys_pipeline,
            keys,
            targets,
            shadow_map,
            view: VIEW,
            sun: SUN,
            distance: first.distance,
            shown: 0,
            sort: 0,
            age: 1,
            listed: true,
            pointer: [0.0; 2],
            held: None,
        })
    }

    /// Builds what is now to be shown, and stands where it is well seen.
    fn show(&mut self, shown: usize, sort: usize) {
        (self.shown, self.sort) = (shown, sort);
        let scene = scene_of(shown, sort);
        self.batches = uploaded(&self.device, &scene);
        (self.middle, self.reach, self.distance) = (scene.middle, scene.reach, scene.distance);
        self.triangles = scene.triangles();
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
        let eye = add(self.middle, scale(direction(self.view), self.distance));
        let sun = direction(self.sun);
        let aspect = self.configuration.width as f32 / self.configuration.height as f32;
        let uniforms = Uniforms {
            screen: perspective(eye, self.middle, aspect),
            shadow: sunward(sun, self.middle, self.reach),
            eye: [eye[0], eye[1], eye[2], 1.0],
            sun: [sun[0], sun[1], sun[2], 0.0],
            settings: [AGES[self.age].1, 0.0, 0.0, 0.0],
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
                label: Some("roof_study_shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(&self.shadow_map)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &self.plain, &[]);
            draw_batches(&mut pass, &self.batches);
        }
        let [color, deep] = &self.targets;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("roof_study"),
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
            pass.set_bind_group(0, &self.shaded, &[]);
            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.tile_pipeline);
            draw_batches(&mut pass, &self.batches);
        }
        if self.listed {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("roof_study_keys"),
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
        let what = if self.shown == 3 {
            VIEWS[3].to_owned()
        } else {
            format!("{}, {}", SORTS[self.sort].name, VIEWS[self.shown])
        };
        self.window.set_title(&format!(
            "Roof tiles - {what}, {}, {} triangles, drawn in {:.1} ms",
            AGES[self.age].0,
            self.triangles,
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
                        self.view[1] = (self.view[1] + by[1]).clamp(0.02, 1.5);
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
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(0.2, 30.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let Key::Character(key) = event.logical_key else {
                    return false;
                };
                let back = key.as_str() == "T";
                match key.to_ascii_lowercase().as_str() {
                    "t" => {
                        let step = if back { SORTS.len() - 1 } else { 1 };
                        // From every sort, T comes back to a single one.
                        let shown = if self.shown == 3 { 1 } else { self.shown };
                        self.show(shown, (self.sort + step) % SORTS.len());
                    }
                    "m" => self.age = (self.age + 1) % AGES.len(),
                    "h" => self.listed = !self.listed,
                    "r" => {
                        (self.view, self.sun, self.age) = (VIEW, SUN, 1);
                        self.show(0, 0);
                    }
                    other => match other.parse::<usize>() {
                        Ok(n) if (1..=VIEWS.len()).contains(&n) => self.show(n - 1, self.sort),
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
    use super::{KEYS, SHADER, legend};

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

    #[test]
    fn the_keys_fit_their_picture() {
        let ([width, height], pixels) = legend::picture(KEYS);
        assert_eq!(pixels.len(), (4 * width * height) as usize);
    }
}
