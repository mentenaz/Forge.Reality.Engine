// SPDX-License-Identifier: GPL-3.0-or-later
//! The window: looking on from above or walking about, opening doors and gates,
//! and drawing the house, its roof tiles and its garden.

use std::{
    f32::consts::PI,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Context as _;
use wgpu::util::DeviceExt as _;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::{Window, WindowId},
};

use crate::{
    flames::Flames,
    furniture, garden,
    house::{self, EAVES_OUT, PITCH},
    keys, legend, outdoors,
    plan::{self, DOOR_HIGH, DOORS, GARAGE, HEIGHT, HOUSE, WALLS},
    planting::{self, Planting},
    plants, shader,
    shapes::{Builder, V, Vertex, add, cross, dot, scale, sub, unit},
    street,
    tiles::{self, Kind, SORTS},
    tiling::{self, Tiling},
    walk::{self, Walker},
    water::{self, Water},
};

/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.6;
/// Where it is first seen from, as turn and height, from how far and at what.
const VIEW: [f32; 2] = [0.5, 0.72];
const DISTANCE: f32 = 46.0;
const TARGET: V = [0.0, 0.5, -1.0];
const SUN: [f32; 2] = [0.95, 0.8];
/// How long a door takes to open.
const SWING: f32 = 0.8;
/// How often the water and leaves are drawn anew.
const STIR: Duration = Duration::from_millis(40);
/// How many times further than about the cottage things are seen clearly.
const SIGHT: f32 = 2.7;
const SHADOW_SIDE: u32 = 4096;
const SHADOW_REACH: f32 = 22.0;
const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Where a walker starts: outside the garden gate, looking at the house.
const ARRIVE: [f32; 2] = [-1.5, 13.6];
/// How many walls' finishes the shader knows.
const FINISHES: usize = 7;
/// How many moving parts the shader knows.
const PARTS: usize = 16;

type Matrix = [[f32; 4]; 4];

const UNCHANGED: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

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
    parts: [Matrix; PARTS],
}

/// A turn by `angle` about the line through `pivot` along the unit `axis`.
fn turned(pivot: V, axis: V, angle: f32) -> Matrix {
    let (sin, cos) = angle.sin_cos();
    let turn = |v: V| {
        add(
            add(scale(v, cos), scale(cross(axis, v), sin)),
            scale(axis, dot(axis, v) * (1.0 - cos)),
        )
    };
    let mut out = UNCHANGED;
    for (i, column) in out.iter_mut().take(3).enumerate() {
        let [x, y, z] = turn(std::array::from_fn(|j| if i == j { 1.0 } else { 0.0 }));
        *column = [x, y, z, 0.0];
    }
    let [x, y, z] = sub(pivot, turn(pivot));
    out[3] = [x, y, z, 1.0];
    out
}

/// From the world to a screen seen from `eye`, nearer things smaller in depth.
fn perspective(eye: V, right: V, up: V, forward: V, half: [f32; 2]) -> Matrix {
    let (near, far) = (0.15, 400.0);
    let deep = far / (far - near);
    let row = |way: V, by: f32| {
        let way = scale(way, by);
        [way[0], way[1], way[2], -dot(way, eye)]
    };
    let x = row(right, 1.0 / half[0]);
    let y = row(up, 1.0 / half[1]);
    let w = row(forward, 1.0);
    let mut z = w.map(|v| v * deep);
    z[3] -= near * deep;
    std::array::from_fn(|i| [x[i], y[i], z[i], w[i]])
}

/// From the world to the sun's map, which looks along its light.
fn sunward(sun: V) -> Matrix {
    let forward = scale(sun, -1.0);
    let right = unit(cross(forward, [0.0, 1.0, 0.0]));
    let up = cross(right, forward);
    let (from, depth) = (add(scale(sun, 30.0), [0.0, 0.0, -1.5]), 60.0);
    let row = |way: V, by: f32| {
        let way = scale(way, by);
        [way[0], way[1], way[2], -dot(way, from)]
    };
    let x = row(right, 1.0 / SHADOW_REACH);
    let y = row(up, 1.0 / SHADOW_REACH);
    let z = row(forward, 1.0 / depth);
    let w = [0.0, 0.0, 0.0, 1.0];
    std::array::from_fn(|i| [x[i], y[i], z[i], w[i]])
}

/// The unit vector at a turn about `y` and a height above the flat.
fn direction([turn, height]: [f32; 2]) -> V {
    let (sin, cos) = turn.sin_cos();
    let (up, out) = height.sin_cos();
    [sin * out, up, cos * out]
}

/// How far along a ray meets an upright plane, and where.
fn meets(eye: V, ray: V, along_x: bool, at: f32) -> Option<(f32, V)> {
    let across = if along_x { 2 } else { 0 };
    let away = (at - eye[across]) / ray[across];
    (away.is_finite() && away > 0.0).then(|| (away, add(eye, scale(ray, away))))
}

/// The door or gate a ray meets first, if no wall is in the way. With the roof
/// on, nothing indoors is seen from above it.
fn picked(eye: V, ray: V, roofed: bool) -> Option<usize> {
    let walled = |within: f32| {
        WALLS.iter().any(|wall| {
            meets(eye, ray, wall.along_x, wall.at).is_some_and(|(away, at)| {
                let along = if wall.along_x { at[0] } else { at[2] };
                // How high up the wall, from its own foot.
                let high = at[1] - plan::rise_at(if wall.along_x { along } else { wall.at }, 0.0);
                away < within - 0.15
                    && (0.0..=HEIGHT).contains(&high)
                    && (wall.run[0]..=wall.run[1]).contains(&along)
                    && !wall
                        .holes
                        .iter()
                        .any(|h| (along - h.at).abs() < h.half && (h.low..h.high).contains(&high))
            })
        })
    };
    DOORS
        .iter()
        .enumerate()
        .filter_map(|(i, door)| {
            let [x, z] = door.at;
            let (away, at) = meets(eye, ray, door.along_x, if door.along_x { z } else { x })?;
            let off = if door.along_x { at[0] - x } else { at[2] - z };
            let inside = x > HOUSE[0] && x < HOUSE[1] && z > HOUSE[2] + 0.5 && z < HOUSE[3] - 0.5;
            let hidden = roofed && inside && eye[1] > HEIGHT + plan::RISE;
            let high = at[1] - plan::rise_at(x, z);
            (off.abs() <= door.half && (0.0..=DOOR_HIGH).contains(&high) && !hidden)
                .then_some((i, away))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|&(_, away)| !walled(away))
        .map(|(i, _)| i)
}

/// The tiles of the two roofs.
fn covering() -> Vec<tiles::Batch> {
    let mut batches = Vec::new();
    let Some(sort) = SORTS.iter().find(|s| s.kind == Kind::Pantile) else {
        return batches;
    };
    let rise = PITCH.to_radians().tan();
    let eaves = HEIGHT + 0.1 - EAVES_OUT * rise;
    for ([left, right, back, front], [west, east], rise_by) in [
        (HOUSE, [0.12, 0.12], plan::RISE),
        (GARAGE, [0.0, 0.12], 0.0),
    ] {
        let (from, to) = (left - west, right + east);
        let slopes = tiles::covering(
            sort,
            (to - from) / 2.0,
            (front - back) / 2.0 + EAVES_OUT,
            eaves + rise_by,
        );
        for (vertices, mut lies) in slopes.into_iter().flatten() {
            // Laid about the middle, then moved to its place.
            for lie in &mut lies {
                lie.origin[0] += (from + to) / 2.0;
                lie.origin[2] += (back + front) / 2.0;
            }
            batches.push((vertices, lies));
        }
    }
    batches
}

/// What is drawn into each time, sized to the window.
struct Targets {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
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
            label: Some("big_house"),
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

impl Targets {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, size: [u32; 2]) -> Self {
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
        Self {
            color: texture(device, size, format, SAMPLES, drawn),
            depth: texture(device, size, DEPTH, SAMPLES, drawn),
        }
    }
}

struct Pipelines {
    /// Solids and glass as the water mirrors them, their corners the other way
    /// round.
    mirrored: [wgpu::RenderPipeline; 2],
    shadow: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        [plain, shaded]: [&wgpu::PipelineLayout; 2],
        format: wgpu::TextureFormat,
    ) -> Self {
        let attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Uint32];
        let corners = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        let make = |vertex: &str,
                    fragment: Option<&str>,
                    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                    layout: &wgpu::PipelineLayout,
                    samples: u32,
                    write: bool,
                    compare: wgpu::CompareFunction,
                    blend: Option<wgpu::BlendState>,
                    front: wgpu::FrontFace| {
            let targets = [Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("big_house"),
                layout: Some(layout),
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
                    cull_mode: Some(wgpu::Face::Back),
                    front_face: front,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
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
        let less = wgpu::CompareFunction::Less;
        let clear = Some(wgpu::BlendState::ALPHA_BLENDING);
        let (ccw, cw) = (wgpu::FrontFace::Ccw, wgpu::FrontFace::Cw);
        let mirrored = [
            ("solid_fragment", true, None),
            ("glass_fragment", false, clear),
        ]
        .map(|(fragment, write, blend)| {
            make(
                "solid_vertex",
                Some(fragment),
                &corners,
                shaded,
                SAMPLES,
                write,
                less,
                blend,
                cw,
            )
        });
        Self {
            mirrored,
            shadow: make(
                "shadow_vertex",
                None,
                &corners,
                plain,
                1,
                true,
                less,
                None,
                ccw,
            ),
            sky: make(
                "sky_vertex",
                Some("sky_fragment"),
                &[],
                shaded,
                SAMPLES,
                false,
                wgpu::CompareFunction::LessEqual,
                None,
                ccw,
            ),
            solid: make(
                "solid_vertex",
                Some("solid_fragment"),
                &corners,
                shaded,
                SAMPLES,
                true,
                less,
                None,
                ccw,
            ),
            glass: make(
                "solid_vertex",
                Some("glass_fragment"),
                &corners,
                shaded,
                SAMPLES,
                false,
                less,
                clear,
                ccw,
            ),
        }
    }
}

/// The list of keys, drawn over the finished picture.
struct Keys {
    pipeline: wgpu::RenderPipeline,
    /// While looking on, and while walking.
    lists: [wgpu::BindGroup; 2],
}

impl Keys {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("big_house_keys"),
            source: wgpu::ShaderSource::Wgsl(legend::SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("big_house_keys"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("legend_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
        let lists = [keys::LOOKING, keys::WALKING].map(|list| {
            let ([width, height], pixels) = legend::picture(list);
            let texture = device.create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("big_house_keys"),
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
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("big_house_keys"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&wgpu::TextureViewDescriptor::default()),
                    ),
                }],
            })
        });
        Self { pipeline, lists }
    }
}

struct Viewer {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
    pipelines: Pipelines,
    keys: Keys,
    targets: Targets,
    shadow_map: wgpu::TextureView,
    plain: wgpu::BindGroup,
    shaded: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    solid: (wgpu::Buffer, u32),
    /// The ceiling, gables and porch roof, which go with the tiles.
    roof: (wgpu::Buffer, u32),
    /// The inside of the pool, under the water.
    basin: (wgpu::Buffer, u32),
    water: Water,
    flames: Flames,
    glass: (wgpu::Buffer, u32),
    tiling: Tiling,
    planting: Planting,
    plant_solids: Vec<[f32; 4]>,
    planted: bool,
    roofed: bool,
    walker: Option<Walker>,
    /// What is looked at from above, and the eye and sun as turn and height.
    target: V,
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    finish: usize,
    /// How far open each door is, and is to be.
    open: [f32; DOORS.len()],
    wanted: [f32; DOORS.len()],
    swung_at: Instant,
    lamp: bool,
    night: bool,
    listed: bool,
    opened: Instant,
    drawn_at: Instant,
    pointer: [f64; 2],
    held: Option<MouseButton>,
    pressed: [f64; 2],
}

impl Viewer {
    fn new(event_loop: &ActiveEventLoop) -> anyhow::Result<Self> {
        let window = Arc::new(event_loop.create_window(
            Window::default_attributes().with_inner_size(PhysicalSize::new(1200, 900)),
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

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("big_house"),
            source: wgpu::ShaderSource::Wgsl(shader::source().into()),
        });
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
            label: Some("big_house_plain"),
            entries: &[uniform_entry],
        });
        let shaded_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("big_house_shaded"),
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
        let [plain_pipeline, shaded_pipeline] = [&plain_layout, &shaded_layout].map(|layout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("big_house"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            })
        });
        let pipelines = Pipelines::new(
            &device,
            &module,
            [&plain_pipeline, &shaded_pipeline],
            format,
        );
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("big_house_uniforms"),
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
            label: Some("big_house_plain"),
            layout: &plain_layout,
            entries: std::slice::from_ref(&bound),
        });
        let shaded = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("big_house_shaded"),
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

        let (built, roof) = build();
        let corners = |vertices: &[Vertex]| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("big_house_vertices"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            (buffer, vertices.len() as u32)
        };
        let solid = corners(&built.solid);
        let glass = corners(&built.glass);
        let roof = corners(&roof.solid);
        let mut basin = Builder::default();
        outdoors::basin(&mut basin);
        let basin = corners(&basin.solid);
        let water = Water::new(
            &device,
            format,
            SAMPLES,
            [configuration.width, configuration.height],
        );
        let mut tiling = Tiling::sighted(&device, format, SAMPLES, &shadow_map, SIGHT);
        tiling.load(&device, &covering());
        let grown = plants::build();
        let mut planting = Planting::sighted(
            &device,
            format,
            SAMPLES,
            &shadow_map,
            &grown.vertices,
            &garden::batches(&grown),
            SIGHT,
        );
        planting.shadowless = garden::lawn_batch(&grown);
        let targets = Targets::new(&device, format, [configuration.width, configuration.height]);
        println!("Drag: look round | WASD: move | Scroll: nearer | Tab: walk | H: the keys");
        println!(
            "Drawing {} triangles on {}",
            (solid.1 + glass.1 + roof.1) / 3,
            adapter.get_info().name
        );
        let keys = Keys::new(&device, &queue, format);
        let flames = Flames::new(&device, format, SAMPLES);
        Ok(Self {
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            pipelines,
            keys,
            targets,
            shadow_map,
            plain,
            shaded,
            uniforms,
            solid,
            roof,
            basin,
            water,
            flames,
            glass,
            tiling,
            planting,
            plant_solids: garden::solids(&grown),
            planted: true,
            roofed: true,
            walker: None,
            target: TARGET,
            view: VIEW,
            sun: SUN,
            distance: DISTANCE,
            finish: 2,
            open: [0.0; DOORS.len()],
            wanted: [0.0; DOORS.len()],
            swung_at: Instant::now(),
            lamp: true,
            night: false,
            listed: true,
            opened: Instant::now(),
            drawn_at: Instant::now(),
            pointer: [0.0; 2],
            held: None,
            pressed: [0.0; 2],
        })
    }

    fn reset(&mut self) {
        self.walker = None;
        self.target = TARGET;
        self.view = VIEW;
        self.sun = SUN;
        self.distance = DISTANCE;
        self.finish = 2;
        self.wanted = [0.0; DOORS.len()];
        self.swung_at = Instant::now();
        self.lamp = true;
        self.night = false;
        self.planted = true;
        self.roofed = true;
    }

    /// The eye, the three ways of the screen, and how far its edges reach.
    fn camera(&self) -> (V, [V; 3], [f32; 2]) {
        let (eye, forward, field) = match &self.walker {
            Some(walker) => {
                // The eyes go up the steps with the feet.
                let [x, y, z] = walker.eye();
                let up = plan::floor_at(x, z);
                ([x, y + up, z], walker.forward(), walk::FIELD)
            }
            None => {
                let out = direction(self.view);
                (
                    add(self.target, scale(out, self.distance)),
                    scale(out, -1.0),
                    FIELD,
                )
            }
        };
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        let half = (field / 2.0).tan();
        let wide = half * self.configuration.width as f32 / self.configuration.height as f32;
        (eye, [right, up, forward], [wide, half])
    }

    /// Moves the doors toward where they are wanted. Whether any is still on
    /// its way.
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
        let Some(walker) = self.walker.as_mut() else {
            return false;
        };
        walker.blocked = DOORS
            .iter()
            .zip(self.open)
            .filter(|&(_, open)| open < 0.6)
            .map(|(door, _)| plan::shut(door))
            .collect();
        if self.planted {
            walker.blocked.extend_from_slice(&self.plant_solids);
        }
        walker.step(&[])
    }

    fn toggle(&mut self, which: usize) {
        // The two leaves of the drive's gate move together.
        let name = DOORS[which].name;
        let to = if self.wanted[which] > 0.5 { 0.0 } else { 1.0 };
        for (wanted, door) in self.wanted.iter_mut().zip(&DOORS) {
            if door.name == name || (door.name.contains("drive") && name.contains("drive")) {
                *wanted = to;
            }
        }
        self.swung_at = Instant::now();
        println!("{name}");
    }

    fn click(&mut self) {
        let (eye, [right, up, forward], half) = self.camera();
        let x = (self.pointer[0] as f32 / self.configuration.width as f32) * 2.0 - 1.0;
        let y = (self.pointer[1] as f32 / self.configuration.height as f32) * 2.0 - 1.0;
        let ray = add(
            forward,
            sub(scale(right, x * half[0]), scale(up, y * half[1])),
        );
        if let Some(which) = picked(eye, ray, self.roofed) {
            self.toggle(which);
        }
    }

    /// Opens or shuts the door nearest a walker, if one is within reach.
    fn reach(&mut self) {
        let Some(walker) = &self.walker else {
            return;
        };
        let [x, z] = walker.at;
        let nearest = DOORS
            .iter()
            .enumerate()
            .map(|(i, door)| (i, (door.at[0] - x).hypot(door.at[1] - z)))
            .filter(|&(_, far)| far < 2.5)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((which, _)) = nearest {
            self.toggle(which);
        }
    }

    /// Moves what is looked at over the ground, as the screen has it.
    fn pan(&mut self, forward: f32, sideways: f32) {
        let (sin, cos) = self.view[0].sin_cos();
        let by = self.distance * 0.04;
        self.target[0] =
            (self.target[0] + (-sin * forward + cos * sideways) * by).clamp(-16.0, 16.0);
        self.target[2] =
            (self.target[2] + (-cos * forward - sin * sideways) * by).clamp(-16.0, 24.0);
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.configuration.width = size.width;
        self.configuration.height = size.height;
        self.surface.configure(&self.device, &self.configuration);
        self.targets = Targets::new(&self.device, self.format, [size.width, size.height]);
        self.water.resize(
            &self.device,
            self.format,
            SAMPLES,
            [size.width, size.height],
        );
    }

    /// Gives every shader the view it draws from.
    fn give(&self, uniforms: &Uniforms) {
        self.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
        self.tiling.set(
            &self.queue,
            &tiling::Uniforms {
                screen: uniforms.screen,
                shadow: uniforms.shadow,
                eye: uniforms.eye,
                sun: uniforms.sun,
                settings: [0.35, 0.0, 0.0, 0.0],
            },
        );
        self.planting.set(
            &self.queue,
            &planting::Uniforms {
                screen: uniforms.screen,
                shadow: uniforms.shadow,
                eye: uniforms.eye,
                sun: uniforms.sun,
                settings: [5.0, uniforms.finish[1], 1.0, 0.0],
            },
        );
    }

    /// Draws the sky, the house, its roof and its garden; `mirrored` as the
    /// water shows them.
    fn scene(&self, pass: &mut wgpu::RenderPass<'_>, mirrored: bool) {
        let (solid, glass) = if mirrored {
            (&self.pipelines.mirrored[0], &self.pipelines.mirrored[1])
        } else {
            (&self.pipelines.solid, &self.pipelines.glass)
        };
        pass.set_bind_group(0, &self.shaded, &[]);
        pass.set_pipeline(&self.pipelines.sky);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(solid);
        pass.set_vertex_buffer(0, self.solid.0.slice(..));
        pass.draw(0..self.solid.1, 0..1);
        if !mirrored {
            pass.set_vertex_buffer(0, self.basin.0.slice(..));
            pass.draw(0..self.basin.1, 0..1);
        }
        if self.roofed {
            pass.set_vertex_buffer(0, self.roof.0.slice(..));
            pass.draw(0..self.roof.1, 0..1);
        }
        if self.planted {
            if mirrored {
                self.planting.draw_coarse(pass);
            } else {
                self.planting.draw(pass);
            }
        }
        let roofed = self.roofed;
        self.tiling.draw(pass, |_| roofed);
        if !mirrored {
            self.water.draw(pass);
        }
        pass.set_bind_group(0, &self.shaded, &[]);
        pass.set_pipeline(glass);
        pass.set_vertex_buffer(0, self.glass.0.slice(..));
        pass.draw(0..self.glass.1, 0..1);
        if !mirrored {
            self.flames.draw(pass);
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
        let timed = Instant::now();
        self.drawn_at = timed;
        let (eye, [right, up, forward], half) = self.camera();
        let sun = direction(self.sun);
        let wide = |v: V, w: f32| [v[0], v[1], v[2], w];
        let mut parts = [UNCHANGED; PARTS];
        for ((matrix, door), open) in parts.iter_mut().skip(1).zip(&DOORS).zip(self.open) {
            let (pivot, axis, angle) = house::hinge(door);
            // Eased, so that they start and stop gently.
            *matrix = turned(pivot, axis, angle * open * open * (3.0 - 2.0 * open));
        }
        let uniforms = Uniforms {
            screen: perspective(eye, right, up, forward, half),
            shadow: sunward(sun),
            // The shader reads the hour from w: 1 by day, -1 at night, and -2
            // at night with the lamps lit.
            eye: wide(
                eye,
                match (self.night, self.lamp) {
                    (false, _) => 1.0,
                    (true, false) => -1.0,
                    (true, true) => -2.0,
                },
            ),
            sun: wide(sun, f32::from(u8::from(self.roofed))),
            right: wide(scale(right, half[0]), f32::from(u8::from(self.lamp))),
            up: wide(scale(up, half[1]), 0.0),
            forward: wide(forward, 0.0),
            // No fire or chimney here.
            finish: [
                self.finish as f32,
                self.opened.elapsed().as_secs_f32() % 3600.0,
                0.0,
                0.0,
            ],
            parts,
        };
        // As each surface that mirrors sees it: turned over in its plane.
        let scaled = [scale(right, half[0]), scale(up, half[1])];
        let surfaces = water::surfaces();
        let seen = surfaces.map(|surface| surface.in_sight(uniforms.screen, eye));
        let views = surfaces.map(|surface| {
            let turned = |v: [f32; 4]| {
                let [x, y, z] = surface.turned([v[0], v[1], v[2]]);
                [x, y, z, v[3]]
            };
            Uniforms {
                screen: surface.view(uniforms.screen, [eye, forward, scaled[0], scaled[1]]),
                eye: wide(surface.mirrored(eye), uniforms.eye[3]),
                right: turned(uniforms.right),
                up: turned(uniforms.up),
                forward: turned(uniforms.forward),
                ..uniforms
            }
        });
        let shown = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.format),
                ..Default::default()
            });
        let depth = |view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };
        let colour = |view, into| wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: Some(into),
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Discard,
            },
        };

        // The shadows and the mirrored pictures go first, each on its own, as
        // the views are written over for what follows.
        self.give(&uniforms);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("big_house_shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(&self.shadow_map)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipelines.shadow);
            pass.set_bind_group(0, &self.plain, &[]);
            for (buffer, count, cast) in [
                (&self.solid.0, self.solid.1, true),
                (&self.basin.0, self.basin.1, true),
                (&self.roof.0, self.roof.1, self.roofed),
            ] {
                if cast {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..count, 0..1);
                }
            }
            if self.planted {
                self.planting.draw_shadows(&mut pass);
            }
            let roofed = self.roofed;
            self.tiling.draw_shadows(&mut pass, |_| roofed);
        }
        self.queue.submit([encoder.finish()]);
        for ((view, picture), _) in views
            .iter()
            .zip(&self.water.pictures)
            .zip(seen)
            .filter(|&(_, seen)| seen)
        {
            self.give(view);
            let mut encoder = self.device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("big_house_mirrored"),
                    color_attachments: &[Some(colour(&picture.color, &picture.shown))],
                    depth_stencil_attachment: Some(depth(&picture.depth)),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                self.scene(&mut pass, true);
            }
            self.queue.submit([encoder.finish()]);
        }

        self.give(&uniforms);
        self.water.set(
            &self.queue,
            uniforms.screen,
            [uniforms.eye, uniforms.sun],
            uniforms.finish[1],
            seen,
        );
        self.flames.set(
            &self.queue,
            uniforms.screen,
            [right, up],
            uniforms.finish[1],
        );
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("big_house"),
                color_attachments: &[Some(colour(&self.targets.color, &shown))],
                depth_stencil_attachment: Some(depth(&self.targets.depth)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.scene(&mut pass, false);
        }
        if self.listed {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("big_house_keys"),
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
            pass.set_pipeline(&self.keys.pipeline);
            pass.set_bind_group(0, &self.keys.lists[usize::from(self.walker.is_some())], &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        // Waited for, so that the time told is the whole time taken.
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        self.window.set_title(&format!(
            "The big house - drawn in {:.1} ms  (H: keys)",
            timed.elapsed().as_secs_f64() * 1000.0
        ));
        self.window.pre_present_notify();
        self.queue.present(surface_texture);
    }

    /// A key pressed. Whether anything changed.
    fn pressed_key(&mut self, key: &Key) -> bool {
        let Key::Character(key) = key else {
            return false;
        };
        let walking = self.walker.is_some();
        match key.to_ascii_lowercase().as_str() {
            "w" if !walking => self.pan(1.0, 0.0),
            "s" if !walking => self.pan(-1.0, 0.0),
            "a" if !walking => self.pan(0.0, -1.0),
            "d" if !walking => self.pan(0.0, 1.0),
            "e" => self.reach(),
            "r" => self.reset(),
            "l" => self.lamp = !self.lamp,
            "n" => self.night = !self.night,
            "g" => self.planted = !self.planted,
            "c" => self.roofed = !self.roofed,
            "h" => self.listed = !self.listed,
            "p" => self.finish = (self.finish + 1) % FINISHES,
            "b" => self.sun = [-1.3, 0.3],
            "o" => {
                let shut = self.wanted.iter().all(|&w| w < 0.5);
                self.wanted = [if shut { 1.0 } else { 0.0 }; DOORS.len()];
                self.swung_at = Instant::now();
            }
            _ => return false,
        }
        true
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
                    None => {
                        let mut all = plan::solids();
                        all.extend(furniture::solids());
                        all.extend(outdoors::solids());
                        all.extend(street::solids());
                        let mut walker = Walker::among(all);
                        walker.cottage_doors = false;
                        walker.at = ARRIVE;
                        Some(walker)
                    }
                };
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
                false
            }
            WindowEvent::Resized(size) => {
                self.resize(size);
                true
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Pressed {
                    self.held = Some(button);
                    self.pressed = self.pointer;
                } else {
                    self.held = None;
                    let still = (self.pointer[0] - self.pressed[0])
                        .hypot(self.pointer[1] - self.pressed[1])
                        < 4.0;
                    if button == MouseButton::Left && still {
                        self.click();
                        return true;
                    }
                }
                false
            }
            WindowEvent::CursorMoved { position, .. } => {
                let by = [
                    (position.x - self.pointer[0]) as f32 * 0.006,
                    (position.y - self.pointer[1]) as f32 * 0.006,
                ];
                self.pointer = [position.x, position.y];
                match self.held {
                    Some(MouseButton::Left) => match self.walker.as_mut() {
                        Some(walker) => walker.look(by[0], by[1]),
                        None => {
                            self.view[0] = (self.view[0] - by[0]) % (2.0 * PI);
                            self.view[1] = (self.view[1] + by[1]).clamp(0.08, 1.52);
                        }
                    },
                    Some(MouseButton::Right) => {
                        self.sun[0] += by[0];
                        self.sun[1] = (self.sun[1] - by[1]).clamp(0.15, 1.45);
                    }
                    _ => return false,
                }
                true
            }
            WindowEvent::MouseWheel { delta, .. } if self.walker.is_none() => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 60.0,
                };
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(4.0, 75.0);
                true
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.pressed_key(&event.logical_key)
            }
            WindowEvent::RedrawRequested => {
                self.draw();
                false
            }
            _ => false,
        }
    }
}

/// The house and its grounds, and apart from them what goes with the roof.
fn build() -> (Builder, Builder) {
    let (mut built, mut roof) = (Builder::default(), Builder::default());
    house::build(&mut built, &mut roof);
    furniture::build(&mut built);
    outdoors::build(&mut built);
    street::build(&mut built);
    (built, roof)
}

#[derive(Default)]
pub struct App {
    viewer: Option<Viewer>,
    pub failed: Option<anyhow::Error>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.viewer.is_some() {
            return;
        }
        match Viewer::new(event_loop) {
            Ok(viewer) => {
                viewer.window.request_redraw();
                self.viewer = Some(viewer);
            }
            Err(error) => {
                self.failed = Some(error);
                event_loop.exit();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(viewer) = self.viewer.as_mut() else {
            return;
        };
        let swinging = viewer.swing();
        if viewer.walk() || swinging {
            viewer.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::wait_duration(Duration::from_millis(16)));
        } else {
            // The water and leaves keep moving, a little less often.
            if viewer.drawn_at.elapsed() >= STIR {
                viewer.window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::wait_duration(STIR));
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(viewer) = self.viewer.as_mut() else {
            return;
        };
        let escape = matches!(
            &event,
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == Key::Named(NamedKey::Escape)
        );
        if escape || matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
        } else if viewer.handle(event) {
            viewer.window.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PARTS, build, picked, turned};
    use crate::house;
    use crate::plan::DOORS;
    use crate::shapes::{V, add};

    #[test]
    fn every_door_has_a_part_of_its_own() {
        assert!(DOORS.len() < PARTS);
        let (built, _) = build();
        for part in 1..=DOORS.len() as u32 {
            assert!(
                built.solid.iter().any(|v| v.look >> 8 == part),
                "door {part} has nothing to move"
            );
        }
    }

    fn moved(m: super::Matrix, p: V) -> V {
        std::array::from_fn(|j| m[0][j] * p[0] + m[1][j] * p[1] + m[2][j] * p[2] + m[3][j])
    }

    #[test]
    fn doors_open_inward() {
        for door in &DOORS {
            let (pivot, axis, angle) = house::hinge(door);
            // The middle of its free edge, or of its foot if it tips up.
            let edge = if door.name == "garage" {
                [door.at[0], 0.0, door.at[1]]
            } else {
                add(pivot, [-2.0 * door.hung * (door.half - 0.035), 0.0, 0.0])
            };
            let to = moved(turned(pivot, axis, angle), edge);
            // Into the house or the property: back doors toward +z, the lounge's
            // too, and all the rest toward -z.
            let inward = if matches!(door.name, "back door" | "lounge") {
                1.0
            } else {
                -1.0
            };
            assert!((to[2] - door.at[1]) * inward > 0.5, "{}: {to:?}", door.name);
        }
    }

    #[test]
    fn the_front_door_can_be_clicked_but_not_through_a_wall() {
        let front = picked([-1.5, 1.2, 8.0], [0.0, 0.0, -1.0], true);
        assert_eq!(front.map(|i| DOORS[i].name), Some("front door"));
        // Past the gate, and from beside the door through the front wall.
        assert_eq!(picked([-3.5, 1.2, 8.0], [0.0, 0.0, -1.0], true), None);
        assert_eq!(picked([-4.2, 0.5, 8.0], [0.0, 0.0, -1.0], true), None);
    }
}
