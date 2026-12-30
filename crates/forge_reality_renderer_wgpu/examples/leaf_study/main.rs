// SPDX-License-Identifier: GPL-3.0-or-later
//! A study: how real can a leaf look, then a twig of them, then a whole
//! limb? Steps toward a lifelike tree. It has its own drawing program and touches nothing else.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example leaf_study`
//!
//! Drag to turn it, right-drag to move the lamp, scroll to come nearer. Keys
//! 1 to 6 add one thing at a time; T goes round the tree, the twig, one leaf
//! and the limb; L draws the limb's leaves in full detail or simply.
//! W stops and starts the wind, the up and down arrows change its strength.

mod branch;
mod leaf;
mod tree;
mod twig;

use std::{
    ops::Range,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Context as _;
use twig::Placing;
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
const SHADOW_SIZE: u32 = 4096;
/// The middle of the whole tree.
const TREE_MIDDLE: [f32; 3] = [0.0, 18.0, 0.0];
/// The lowest the lamp goes over the tree: lower, its shadow would run on
/// past anything the lamp's picture could hold.
const LOWEST_SUN: f32 = 0.2;
/// Squares across and down a leaf seen close, one of hundreds and one of
/// thousands; then its stalk's corners round and slices along.
const FINE: [[u32; 2]; 2] = [[72, 110], [12, 16]];
const SIMPLE: [[u32; 2]; 2] = [[20, 30], [8, 8]];
const FAR: [[u32; 2]; 2] = [[8, 12], [5, 4]];
const STAGES: [&str; 6] = [
    "1: one flat colour, as the town is drawn",
    "2: with a picture of the leaf",
    "3: with the relief of the veins",
    "4: with the shine of its skin",
    "5: with light coming through",
    "6: with leaves shading each other",
];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    light: [f32; 4],
    stage: [f32; 4],
    lamp_view: [[f32; 4]; 4],
    wind: [f32; 4],
    stalk_end: [f32; 4],
    sky_right: [f32; 4],
    sky_up: [f32; 4],
    sky_forward: [f32; 4],
}

/// Times the drawing on the graphics card: the wait for the screen's next
/// refresh is no part of it.
struct Clock {
    stamps: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Time spent drawing, and how many frames it is over.
    total: f64,
    frames: u32,
    milliseconds: f64,
}

impl Clock {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("leaf_study_clock"),
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            stamps: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("leaf_study_clock"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            read: buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
            total: 0.0,
            frames: 0,
            milliseconds: 0.0,
        }
    }

    /// Writes the time at the start (0) or end (1) of a pass.
    fn stamp(&self, which: u32) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites {
            query_set: &self.stamps,
            beginning_of_pass_write_index: (which == 0).then_some(0),
            end_of_pass_write_index: (which == 1).then_some(1),
        }
    }

    /// Waits for the two times of the frame just sent, `period` being the
    /// nanoseconds in a tick. True when there is a new average to show.
    fn read(&mut self, device: &wgpu::Device, period: f32) -> bool {
        let slice = self.read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        if device.poll(wgpu::PollType::wait_indefinitely()).is_err() {
            return false;
        }
        let Ok(bytes) = slice.get_mapped_range() else {
            return false;
        };
        let times: [u64; 2] = bytemuck::pod_read_unaligned(&bytes);
        drop(bytes);
        self.read.unmap();
        self.total += times[1].saturating_sub(times[0]) as f64 * f64::from(period) / 1.0e6;
        self.frames += 1;
        if self.frames < 30 {
            return false;
        }
        self.milliseconds = self.total / f64::from(self.frames);
        (self.total, self.frames) = (0.0, 0);
        true
    }
}

/// What is looked at.
#[derive(Clone, Copy, PartialEq)]
enum Subject {
    Tree,
    Twig,
    Leaf,
    Limb,
}

/// Where each thing is in the list of indices.
struct Parts {
    fine: Range<u32>,
    simple: Range<u32>,
    far: Range<u32>,
    /// The twig's wood close up, on the limb and in the tree.
    twig_wood: [Range<u32>; 3],
    limb_wood: [Range<u32>; 2],
    trunk: Range<u32>,
    ground: Range<u32>,
}

/// Where each thing is in the list of places.
struct Places {
    as_made: u32,
    twig_leaves: Range<u32>,
    limb_leaves: Range<u32>,
    limb_twigs: Range<u32>,
    limb: u32,
    tree_leaves: Range<u32>,
    tree_twigs: Range<u32>,
    tree_limbs: Range<u32>,
    fixed: u32,
}

struct Study {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    /// The format drawn in: the surface's, encoding sRGB as it is written.
    format: wgpu::TextureFormat,
    leaf: wgpu::RenderPipeline,
    back: wgpu::RenderPipeline,
    back_bindings: wgpu::BindGroup,
    bindings: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    parts: Parts,
    /// Where each leaf and each piece of wood is drawn.
    placings: wgpu::Buffer,
    places: Places,
    shadow: wgpu::RenderPipeline,
    shadow_bindings: wgpu::BindGroup,
    shadow_map: wgpu::TextureView,
    subject: Subject,
    /// How far the tree's furthest leaf is from its middle.
    tree_size: f32,
    /// The limb's leaves in full detail, to see what that costs.
    full_detail: bool,
    /// The graphics card's own clock, if it can be read.
    clock: Option<Clock>,
    windy: bool,
    /// How hard it blows when it does; 1 is a breeze.
    strength: f32,
    started: Instant,
    /// Multisampled colour and depth, the size of the window.
    targets: (wgpu::TextureView, wgpu::TextureView),
    /// The eye and the lamp, each as turn and height in radians.
    view: [f32; 2],
    lamp: [f32; 2],
    distance: f32,
    stage: usize,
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
        let timed = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_features: timed,
                ..Default::default()
            }))?;
        let size = window.inner_size();
        let mut configuration = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("The window cannot be drawn to")?;
        let format = configuration.format.add_srgb_suffix();
        configuration.view_formats = vec![format];
        surface.configure(&device, &configuration);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("leaf_study"),
            source: wgpu::ShaderSource::Wgsl(include_str!("leaf.wgsl").into()),
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2
        ];
        let layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<leaf::Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        };
        let placed = wgpu::vertex_attr_array![
            4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4,
            9 => Float32x4, 10 => Float32x4
        ];
        let placing = wgpu::VertexBufferLayout {
            array_stride: size_of::<Placing>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &placed,
        };
        let pipeline = |vertex: &str, fragment: &str, buffers: &[_], cover: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers,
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
                    mask: !0,
                    // The leaf's ragged edge is smoothed by its coverage.
                    alpha_to_coverage_enabled: cover,
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let both = [Some(layout), Some(placing)];
        let leaf_pipeline = pipeline("leaf_vertex", "leaf_fragment", &both, true);
        let back = pipeline("back_vertex", "back_fragment", &[], false);

        let shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("leaf_study_shadow"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("shadow_vertex"),
                buffers: &both,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("shadow_fragment"),
                targets: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        println!("Painting the leaves...");
        let (pictures, clean) = std::thread::scope(|scope| {
            let clean = scope.spawn(|| leaf::pictures(false));
            let spotted = leaf::pictures(true);
            clean.join().map(|clean| (spotted, clean))
        })
        .map_err(|_| anyhow::anyhow!("Painting the leaf failed"))?;
        let upload = |format, pixels| picture(&device, &queue, format, pixels);
        let color = upload(wgpu::TextureFormat::Rgba8UnormSrgb, pictures.color);
        let detail = upload(wgpu::TextureFormat::Rgba8Unorm, pictures.detail);
        let clean_color = upload(wgpu::TextureFormat::Rgba8UnormSrgb, clean.color);
        let clean_detail = upload(wgpu::TextureFormat::Rgba8Unorm, clean.detail);
        let shadow_map = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("leaf_study_shadow_map"),
                size: wgpu::Extent3d {
                    width: SHADOW_SIZE,
                    height: SHADOW_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("leaf_study_uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("leaf_study_bindings"),
            layout: &leaf_pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&color),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&detail),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&clean_color),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&clean_detail),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&shadow_map),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });
        let shadow_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("leaf_study_shadow_bindings"),
            layout: &shadow.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&color),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let mut model = leaf::Model::default();
        // Each part's indices run from where the last one's ended.
        let mut add = |part: &dyn Fn(&mut leaf::Model)| {
            let from = model.indices.len() as u32;
            part(&mut model);
            from..model.indices.len() as u32
        };
        let parts = Parts {
            fine: add(&|model| leaf::add(model, FINE[0], FINE[1])),
            simple: add(&|model| leaf::add(model, SIMPLE[0], SIMPLE[1])),
            far: add(&|model| leaf::add(model, FAR[0], FAR[1])),
            twig_wood: [[40, 200], [14, 60], [8, 20]].map(|detail| {
                add(&|model| twig::wood(&mut model.vertices, &mut model.indices, detail))
            }),
            limb_wood: [[40, 200], [14, 48]].map(|detail| {
                add(&|model| branch::wood(&mut model.vertices, &mut model.indices, detail))
            }),
            trunk: add(&|model| tree::trunk(&mut model.vertices, &mut model.indices)),
            ground: add(&|model| tree::ground(&mut model.vertices, &mut model.indices)),
        };
        let mut all = vec![Placing::AS_MADE];
        let mut hold = |more: Vec<Placing>| {
            let from = all.len() as u32;
            all.extend(more);
            from..all.len() as u32
        };
        let foliage = branch::foliage(false, 1.0);
        let grown = tree::grow();
        let furthest = grown
            .leaves
            .iter()
            .map(|leaf| {
                let at = leaf.position();
                (0..3)
                    .map(|i| (at[i] - TREE_MIDDLE[i]).powi(2))
                    .sum::<f32>()
                    .sqrt()
            })
            .fold(0.0, f32::max);
        // A leaf's length and the wind's swing further.
        let tree_size = furthest + 3.0;
        let places = Places {
            as_made: 0,
            twig_leaves: hold(twig::placings()),
            limb_leaves: hold(foliage.leaves),
            limb_twigs: hold(foliage.twigs),
            limb: hold(vec![Placing::LIMB]).start,
            tree_leaves: hold(grown.leaves),
            tree_twigs: hold(grown.twigs),
            tree_limbs: hold(grown.limbs),
            fixed: hold(vec![Placing::FIXED]).start,
        };
        let placings = filled(
            &device,
            &queue,
            wgpu::BufferUsages::VERTEX,
            bytemuck::cast_slice(&all),
        );
        let vertices = filled(
            &device,
            &queue,
            wgpu::BufferUsages::VERTEX,
            bytemuck::cast_slice(&model.vertices),
        );
        let indices = filled(
            &device,
            &queue,
            wgpu::BufferUsages::INDEX,
            bytemuck::cast_slice(&model.indices),
        );
        let back_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("leaf_study_sky_bindings"),
            layout: &back.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let targets = targets(&device, &configuration, format);
        println!("Drag: turn | Right drag: lamp | Scroll: nearer | Keys 1-6: add detail");
        println!("T: tree, twig, leaf or limb | B: lamp behind | R: start again | Esc: close");
        println!("L: the limb's leaves simple or in full detail");
        println!("W: wind on or off | Up/Down: stronger or gentler");

        let clock = (!timed.is_empty()).then(|| Clock::new(&device));
        println!("Drawing on {}", adapter.get_info().name);
        let mut study = Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            leaf: leaf_pipeline,
            back,
            back_bindings,
            bindings,
            uniforms,
            vertices,
            indices,
            parts,
            placings,
            places,
            shadow,
            shadow_bindings,
            shadow_map,
            subject: Subject::Tree,
            tree_size,
            full_detail: false,
            clock,
            windy: true,
            strength: 1.0,
            started: Instant::now(),
            targets,
            view: [0.0; 2],
            lamp: [0.0; 2],
            distance: 0.0,
            stage: 0,
            pointer: [0.0; 2],
            held: None,
        };
        study.reset();
        Ok(study)
    }

    fn reset(&mut self) {
        // The tree is looked at from the ground, a little upward.
        let height = if self.subject == Subject::Tree {
            -0.06
        } else {
            0.08
        };
        self.view = [0.25, height];
        self.lamp = [-0.65, 0.6];
        self.distance = match self.subject {
            Subject::Twig => 15.0,
            Subject::Leaf => 4.4,
            Subject::Limb => 58.0,
            Subject::Tree => 108.0,
        };
        self.windy = true;
        self.strength = 1.0;
        self.set_stage(STAGES.len());
    }

    fn set_stage(&mut self, stage: usize) {
        self.stage = stage;
        self.title();
    }

    fn title(&self) {
        let leaves = match self.subject {
            Subject::Leaf => 1,
            Subject::Twig => self.places.twig_leaves.len(),
            Subject::Limb => self.places.limb_leaves.len(),
            Subject::Tree => self.places.tree_leaves.len(),
        };
        let many = matches!(self.subject, Subject::Limb | Subject::Tree);
        let detail = if many && !self.full_detail {
            "simple leaves"
        } else {
            "full detail"
        };
        let time = match &self.clock {
            Some(clock) => format!("{:.1} ms to draw", clock.milliseconds),
            None => "not timed".to_owned(),
        };
        self.window.set_title(&format!(
            "Leaf study - {}  (keys 1-6, T) - {leaves} leaves, {detail}, {time}",
            STAGES[self.stage - 1],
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
        // What is looked at, and how far round it the shadows reach.
        let (target, reach) = match self.subject {
            Subject::Twig => ([-0.1, 0.1, 0.0], 5.0),
            // The leaf and its stalk are centred a little below 0.
            Subject::Leaf => ([0.0, -0.15, 0.0], 1.8),
            Subject::Limb => ([-0.5, 1.0, 0.0], 17.0),
            Subject::Tree => (TREE_MIDDLE, self.tree_size),
        };
        let mut eye = [0, 1, 2].map(|i| eye[i] + target[i]);
        if self.subject == Subject::Tree {
            // Never under the ground.
            eye[1] = eye[1].max(1.0);
        }
        // A tree's shadow lies on the ground, which goes on: the lamp stays
        // well above it, and sees far beyond the tree.
        let (lamp, beyond) = if self.subject == Subject::Tree {
            ([self.lamp[0], self.lamp[1].max(LOWEST_SUN)], 6.0)
        } else {
            (self.lamp, 1.0)
        };
        let light = direction(lamp);
        // From just short of what is looked at to `beyond` times as far past.
        let depth = reach * (1.0 + beyond);
        let [right, up, forward] = basis(eye, target);
        let tall = (FIELD / 2.0).tan();
        let wide = tall * aspect;
        let uniforms = Uniforms {
            view_projection: view_projection(eye, target, aspect),
            eye: [eye[0], eye[1], eye[2], 1.0],
            light: [light[0], light[1], light[2], 0.0],
            stage: [self.stage as f32, 0.0, 0.0, 0.0],
            lamp_view: lamp_view(light, target, reach, depth),
            wind: [
                self.started.elapsed().as_secs_f32(),
                if self.windy { self.strength } else { 0.0 },
                match self.subject {
                    Subject::Leaf => 0.0,
                    Subject::Twig => 1.0,
                    Subject::Limb => 2.0,
                    Subject::Tree => 3.0,
                },
                // A little more than the surface itself, in the lamp's depth.
                if self.subject == Subject::Tree {
                    reach * 0.0025
                } else {
                    (reach * 0.006).max(0.012)
                } / depth,
            ],
            sky_right: [right[0] * wide, right[1] * wide, right[2] * wide, 0.0],
            sky_up: [up[0] * tall, up[1] * tall, up[2] * tall, 0.0],
            sky_forward: [forward[0], forward[1], forward[2], 0.0],
            stalk_end: {
                let [x, y, z] = leaf::stalk_end();
                [x, y, z, 0.0]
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
                label: Some("leaf_study_shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_map,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: self.clock.as_ref().map(|clock| clock.stamp(0)),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow);
            pass.set_bind_group(0, &self.shadow_bindings, &[]);
            self.plants(&mut pass);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("leaf_study"),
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
                timestamp_writes: self.clock.as_ref().map(|clock| clock.stamp(1)),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.back);
            pass.set_bind_group(0, &self.back_bindings, &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.leaf);
            pass.set_bind_group(0, &self.bindings, &[]);
            self.plants(&mut pass);
            // The ground takes shadows but casts none.
            if self.subject == Subject::Tree {
                let fixed = self.places.fixed;
                pass.draw_indexed(self.parts.ground.clone(), 0, fixed..fixed + 1);
            }
        }
        if let Some(clock) = &self.clock {
            encoder.resolve_query_set(&clock.stamps, 0..2, &clock.resolved, 0);
            encoder.copy_buffer_to_buffer(&clock.resolved, 0, &clock.read, 0, 16);
        }
        self.queue.submit([encoder.finish()]);
        let period = self.queue.get_timestamp_period();
        if let Some(clock) = &mut self.clock
            && clock.read(&self.device, period)
        {
            self.title();
        }
        self.window.pre_present_notify();
        self.queue.present(surface_texture);
    }

    /// Draws whichever is looked at.
    fn plants(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_vertex_buffer(1, self.placings.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let parts = &self.parts;
        let places = &self.places;
        let mut draw = |part: &Range<u32>, at: Range<u32>| {
            pass.draw_indexed(part.clone(), 0, at);
        };
        let one = |at: u32| at..at + 1;
        let full = self.full_detail;
        match self.subject {
            Subject::Leaf => draw(&parts.fine, one(places.as_made)),
            Subject::Twig => {
                draw(&parts.fine, places.twig_leaves.clone());
                draw(&parts.twig_wood[0], one(places.as_made));
            }
            Subject::Limb => {
                let leaf = if full { &parts.fine } else { &parts.simple };
                draw(leaf, places.limb_leaves.clone());
                draw(&parts.twig_wood[1], places.limb_twigs.clone());
                draw(&parts.limb_wood[0], one(places.limb));
            }
            Subject::Tree => {
                let leaf = if full { &parts.simple } else { &parts.far };
                draw(leaf, places.tree_leaves.clone());
                draw(&parts.twig_wood[2], places.tree_twigs.clone());
                draw(&parts.limb_wood[1], places.tree_limbs.clone());
                draw(&parts.trunk, one(places.fixed));
            }
        }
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
                let turned = match self.held {
                    Some(MouseButton::Left) => &mut self.view,
                    Some(MouseButton::Right) => &mut self.lamp,
                    _ => return false,
                };
                // Dragging turns the leaf with the hand, and takes the lamp
                // the same way.
                let sign = if self.held == Some(MouseButton::Left) {
                    -1.0
                } else {
                    1.0
                };
                turned[0] += sign * by[0];
                turned[1] = (turned[1] - sign * by[1]).clamp(-1.4, 1.4);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 60.0,
                };
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(0.6, 260.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Character(key) if key.eq_ignore_ascii_case("r") => self.reset(),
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
                    Key::Character(key) if key.eq_ignore_ascii_case("t") => {
                        self.subject = match self.subject {
                            Subject::Tree => Subject::Twig,
                            Subject::Twig => Subject::Leaf,
                            Subject::Leaf => Subject::Limb,
                            Subject::Limb => Subject::Tree,
                        };
                        self.reset();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("l") => {
                        self.full_detail = !self.full_detail;
                        self.title();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("b") => {
                        self.lamp = [self.view[0] + std::f32::consts::PI - 0.35, 0.25];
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

/// Right, up and forward for someone at `eye` looking at `target`.
fn basis(eye: [f32; 3], target: [f32; 3]) -> [[f32; 3]; 3] {
    let forward = leaf::unit([0, 1, 2].map(|i| target[i] - eye[i]));
    let right = leaf::unit(twig::cross(forward, [0.0, 1.0, 0.0]));
    [right, twig::cross(right, forward), forward]
}

/// A perspective view from `eye` toward `target`, for wgpu's depth of 0 to 1.
fn view_projection(eye: [f32; 3], target: [f32; 3], aspect: f32) -> [[f32; 4]; 4] {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let [right, up, forward] = basis(eye, target);
    let focal = 1.0 / (FIELD / 2.0).tan();
    let (near, far) = (0.1_f32, 900.0_f32);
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

/// The lamp's view of everything within `reach` of `centre`, straight on.
fn lamp_view(toward_lamp: [f32; 3], centre: [f32; 3], reach: f32, depth: f32) -> [[f32; 4]; 4] {
    let forward = toward_lamp.map(|value| -value);
    let right = leaf::unit([-forward[2], 0.0, forward[0]]);
    let up = [
        right[1] * forward[2] - right[2] * forward[1],
        right[2] * forward[0] - right[0] * forward[2],
        right[0] * forward[1] - right[1] * forward[0],
    ];
    let dot = |a: [f32; 3]| a[0] * centre[0] + a[1] * centre[1] + a[2] * centre[2];
    let column = |i: usize| [right[i] / reach, up[i] / reach, forward[i] / depth, 0.0];
    [
        column(0),
        column(1),
        column(2),
        [
            -dot(right) / reach,
            -dot(up) / reach,
            (reach - dot(forward)) / depth,
            1.0,
        ],
    ]
}

/// A texture of the leaf's size, with every smaller copy of it.
fn picture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    mut pixels: Vec<u8>,
) -> wgpu::TextureView {
    let mut size = leaf::PICTURE;
    let levels = size[0].max(size[1]).ilog2() + 1;
    let extent = |[width, height]: [u32; 2]| wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("leaf_study_picture"),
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
                bytes_per_row: Some(size[0] * 4),
                rows_per_image: Some(size[1]),
            },
            extent(size),
        );
        (pixels, size) = leaf::halve(&pixels, size);
    }
    texture.create_view(&Default::default())
}

fn filled(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    usage: wgpu::BufferUsages,
    bytes: &[u8],
) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("leaf_study_mesh"),
        size: bytes.len() as u64,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, bytes);
    buffer
}

fn targets(
    device: &wgpu::Device,
    configuration: &wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
) -> (wgpu::TextureView, wgpu::TextureView) {
    let target = |format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("leaf_study_target"),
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
        let source = include_str!("leaf.wgsl");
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
