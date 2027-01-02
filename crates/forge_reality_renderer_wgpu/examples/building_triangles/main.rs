// SPDX-License-Identifier: GPL-3.0-or-later
//! The cottage of the `building` example again, drawn as ordinary triangles,
//! to compare the two ways: how each looks and how long each takes.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example building_triangles`
//!
//! Tab walks about: W A S D, Shift to run; drag or the side arrows to look.
//! Open a door to go through it.
//!
//! Drag to look round, right-drag to move the sun, scroll to come nearer. Click
//! a window or a door to open or shut it; O does all of them. P changes the
//! wall from brick to plaster of several colours. F puts the fire out or
//! lights it, G takes the garden away or brings it back, and H hides the list
//! of keys. C takes the front of the roof off, then all of it, then puts it
//! back. B puts the sun low, R starts again. The title says how long the last picture took.

#[allow(dead_code)]
#[path = "../bathroom_study/bathroom.rs"]
mod bathroom;
mod cottage;
mod engine_mug;
mod garden;
mod kitchen;
mod larder;
mod legend;
#[path = "../mug/mug.rs"]
mod mug;
#[path = "../mug/mug_draft.rs"]
mod mug_draft;
#[allow(dead_code)]
#[path = "../kitchen_study/pieces.rs"]
mod pieces;
#[allow(dead_code)]
#[path = "../plant_study/planting.rs"]
mod planting;
#[allow(dead_code)]
#[path = "../plant_study/plants.rs"]
mod plants;
#[allow(dead_code)]
#[path = "../cup_photo/projection.rs"]
mod projection;
mod roofing;
#[allow(dead_code)]
#[path = "../mug/shape.rs"]
mod shape;
mod shapes;
#[allow(dead_code)]
#[path = "../roof_study/tiles.rs"]
mod tiles;
#[allow(dead_code)]
#[path = "../roof_study/tiling.rs"]
mod tiling;
mod walk;
mod washroom;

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
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::{Window, WindowId},
};

use cottage::{
    DOOR_AT, HEIGHT, Motion, OPENINGS, PARTS, Part, WALLS as WALL_COUNT, WINDOW_AT, wall_frame,
    wall_half,
};
use planting::Planting;
use roofing::{Cover, Covering};
use shapes::{V, Vertex, add, cross, dot, scale, sub, unit};
use tiling::Tiling;
use walk::Walker;

/// How wide an angle is seen, top to bottom.
const FIELD: f32 = 0.55;
/// Where it is first seen from, as turn and height, and from how far.
const VIEW: [f32; 2] = [0.5, 0.62];
const DISTANCE: f32 = 21.0;
const SUN: [f32; 2] = [0.95, 0.8];
/// The point looked at.
const TARGET: V = [0.0, 1.5, 0.0];
/// How long a window or door takes to open.
const SWING: f32 = 0.7;
/// How many puffs of smoke there are; the shader counts the same.
const PUFFS: u32 = 90;
/// And how many wisps of steam over the drinks, drawn the same way.
const STEAM: u32 = 60;
/// How often the fire is drawn anew.
const FLICKER: Duration = Duration::from_millis(33);
/// The side of the sun's map of shadows, and how far from the middle it sees.
const SHADOW_SIDE: u32 = 4096;
const SHADOW_REACH: f32 = 9.0;
/// How many looks are taken across each pixel's edges.
const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADER: &str = concat!(
    include_str!("cottage.wgsl"),
    include_str!("cottage_rooms.wgsl")
);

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

/// A turn about an upright or level line, or a slide, as far as it is open.
fn moved_by(motion: Motion, open: f32) -> Matrix {
    let mut out = UNCHANGED;
    match motion {
        Motion::Still => {}
        Motion::Slide(by) => {
            let by = scale(by, open);
            out[3] = [by[0], by[1], by[2], 1.0];
        }
        Motion::Turn { pivot, axis, angle } => {
            let axis = unit(axis);
            let (sin, cos) = (angle * open).sin_cos();
            // Each column is where one direction ends up.
            let turn = |v: V| {
                add(
                    add(scale(v, cos), scale(cross(axis, v), sin)),
                    scale(axis, dot(axis, v) * (1.0 - cos)),
                )
            };
            for (i, column) in out.iter_mut().take(3).enumerate() {
                let way: V = std::array::from_fn(|j| if i == j { 1.0 } else { 0.0 });
                let [x, y, z] = turn(way);
                *column = [x, y, z, 0.0];
            }
            let [x, y, z] = sub(pivot, turn(pivot));
            out[3] = [x, y, z, 1.0];
        }
    }
    out
}

/// From the world to a screen seen from `eye`, with nearer things smaller in
/// depth.
fn perspective(eye: V, right: V, up: V, forward: V, half: [f32; 2]) -> Matrix {
    let (near, far) = (0.1, 200.0);
    let deep = far / (far - near);
    let row = |way: V, by: f32| {
        let way = scale(way, by);
        [way[0], way[1], way[2], -dot(way, eye)]
    };
    let x = row(right, 1.0 / half[0]);
    let y = row(up, 1.0 / half[1]);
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
    let (from, depth) = (scale(sun, 20.0), 40.0);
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

/// The window or door a ray meets first, if wall does not get in the way.
fn picked(eye: V, ray: V) -> Option<(usize, V)> {
    let met = |wall: usize| {
        let frame = wall_frame(wall);
        let half = wall_half(wall);
        let toward = dot(ray, frame.out);
        if toward.abs() < 1.0e-6 {
            return None;
        }
        let away = dot(sub(frame.origin, eye), frame.out) / toward;
        let at = add(eye, scale(ray, away));
        let place = [dot(sub(at, frame.origin), frame.across), at[1]];
        (away > 0.0 && place[0].abs() <= half && (0.0..=HEIGHT).contains(&place[1]))
            .then_some((wall, away, place))
    };
    let (wall, away, [along, height]) = (0..WALL_COUNT)
        .filter_map(met)
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let which = OPENINGS.iter().position(|o| {
        let middle = if o.door { DOOR_AT } else { WINDOW_AT };
        o.wall == wall
            && (along - o.along).abs() <= o.half[0]
            && (height - middle).abs() <= o.half[1]
    })?;
    Some((which, add(eye, scale(ray, away))))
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
            label: Some("building_triangles"),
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
    shadow: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    fire: wgpu::RenderPipeline,
    smoke: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layouts: [&wgpu::PipelineLayout; 2],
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
                    blend: Option<wgpu::BlendState>| {
            let targets = [Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("building_triangles"),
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
        let [plain, shaded] = layouts;
        Self {
            shadow: make("shadow_vertex", None, &corners, plain, 1, true, less, None),
            sky: make(
                "sky_vertex",
                Some("sky_fragment"),
                &[],
                shaded,
                SAMPLES,
                false,
                wgpu::CompareFunction::LessEqual,
                None,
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
            ),
            glass: make(
                "solid_vertex",
                Some("glass_fragment"),
                &corners,
                shaded,
                SAMPLES,
                false,
                less,
                Some(wgpu::BlendState::ALPHA_BLENDING),
            ),
            // Smoke is thin, and hides nothing behind it from the depth.
            smoke: make(
                "smoke_vertex",
                Some("smoke_fragment"),
                &[],
                shaded,
                SAMPLES,
                false,
                less,
                Some(wgpu::BlendState::ALPHA_BLENDING),
            ),
            // The flames add their light to what still comes through.
            fire: make(
                "fire_vertex",
                Some("fire_fragment"),
                &[],
                shaded,
                SAMPLES,
                false,
                less,
                Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::SrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent::REPLACE,
                }),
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
            label: Some("building_triangles_keys"),
            source: wgpu::ShaderSource::Wgsl(legend::SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("building_triangles_keys"),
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
        let lists = [legend::LOOKING, legend::WALKING].map(|list| {
            let ([width, height], pixels) = legend::picture(list);
            let texture = device.create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("building_triangles_keys"),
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
                label: Some("building_triangles_keys"),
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
    /// The format drawn in: the surface's, encoding sRGB as it is written.
    format: wgpu::TextureFormat,
    pipelines: Pipelines,
    keys: Keys,
    targets: Targets,
    shadow_map: wgpu::TextureView,
    /// The bindings for the shadow pass, and for drawing with its map.
    plain: wgpu::BindGroup,
    shaded: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    solid: (wgpu::Buffer, u32),
    glass: (wgpu::Buffer, u32),
    parts: Vec<Part>,
    /// The roof: its tiles, the timbers and gables of its front slope and of
    /// the rest, the stones the walls have without it, and how much is on.
    tiling: Tiling,
    covering: Covering,
    shell: [(wgpu::Buffer, u32); 2],
    coping: (wgpu::Buffer, u32),
    cover: Cover,
    /// The plants, what of them is in a walker's way, and whether they are
    /// there.
    planting: Planting,
    blocked: Vec<[f32; 4]>,
    planted: bool,
    /// Where one is walking, if not looking on from outside.
    walker: Option<Walker>,
    /// The eye and the sun, each as turn and height in radians.
    view: [f32; 2],
    sun: [f32; 2],
    distance: f32,
    finish: usize,
    /// How far open each opening is, and is to be.
    open: [f32; OPENINGS.len()],
    wanted: [f32; OPENINGS.len()],
    swung_at: Instant,
    /// Whether the fire burns and the keys are listed.
    lit: bool,
    /// Whether the lamp over the table is on.
    lamp: bool,
    /// Whether it is night.
    night: bool,
    listed: bool,
    opened: Instant,
    drawn_at: Instant,
    pointer: [f64; 2],
    held: Option<MouseButton>,
    /// Where the button went down, to tell a click from a drag.
    pressed: [f64; 2],
}

impl Viewer {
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
            label: Some("building_triangles"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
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
            label: Some("building_triangles_plain"),
            entries: &[uniform_entry],
        });
        let shaded_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("building_triangles_shaded"),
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
                label: Some("building_triangles"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            })
        });
        let pipelines = Pipelines::new(
            &device,
            &shader,
            [&plain_pipeline, &shaded_pipeline],
            format,
        );

        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("building_triangles_uniforms"),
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
            label: Some("building_triangles_plain"),
            layout: &plain_layout,
            entries: std::slice::from_ref(&bound),
        });
        let shaded = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("building_triangles_shaded"),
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

        let built = cottage::build();
        let corners = |vertices: &[Vertex]| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("building_triangles_vertices"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            (buffer, vertices.len() as u32)
        };
        let solid = corners(&built.solid);
        let glass = corners(&built.glass);
        let coping = corners(&built.coping);
        let shell = roofing::shell();
        let shell = [corners(&shell.front), corners(&shell.rest)];
        let covering = roofing::covering();
        let mut tiling = Tiling::new(&device, format, SAMPLES, &shadow_map);
        tiling.load(&device, &covering.batches);
        let targets = Targets::new(&device, format, [configuration.width, configuration.height]);
        println!(
            "Tab: walk (WASD, Shift runs) | Drag: look round | Right drag: sun | Scroll: nearer | Click: open or shut"
        );
        println!(
            "O: all of them | P: wall | F: fire | H: key list | B: sun low | G: garden | C: roof | R: again | Esc: close"
        );
        println!(
            "Drawing {} triangles on {}",
            (solid.1 + glass.1) / 3,
            adapter.get_info().name
        );
        let keys = Keys::new(&device, &queue, format);
        let grown = plants::build();
        let mut planting = Planting::new(
            &device,
            format,
            SAMPLES,
            &shadow_map,
            &grown.vertices,
            &garden::batches(&grown),
        );
        planting.shadowless = garden::lawn_batch(&grown);
        let blocked = garden::solids(&grown);
        Ok(Self {
            keys,
            lit: true,
            lamp: true,
            night: false,
            listed: true,
            opened: Instant::now(),
            drawn_at: Instant::now(),
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            pipelines,
            targets,
            shadow_map,
            plain,
            shaded,
            uniforms,
            solid,
            glass,
            parts: built.parts,
            tiling,
            covering,
            shell,
            coping,
            cover: Cover::On,
            planting,
            blocked,
            planted: true,
            walker: None,
            view: VIEW,
            sun: SUN,
            distance: DISTANCE,
            finish: 1,
            open: [0.0; OPENINGS.len()],
            wanted: [0.0; OPENINGS.len()],
            swung_at: Instant::now(),
            pointer: [0.0; 2],
            held: None,
            pressed: [0.0; 2],
        })
    }

    fn reset(&mut self) {
        self.walker = None;
        self.lit = true;
        self.lamp = true;
        self.night = false;
        self.planted = true;
        self.cover = Cover::On;
        self.view = VIEW;
        self.sun = SUN;
        self.distance = DISTANCE;
        self.finish = 1;
        self.wanted = [0.0; OPENINGS.len()];
        self.swung_at = Instant::now();
    }

    /// The eye, the three ways of the screen, and how far its edges reach.
    fn camera(&self) -> (V, [V; 3], [f32; 2]) {
        let (eye, forward, field) = match &self.walker {
            Some(walker) => (walker.eye(), walker.forward(), walk::FIELD),
            None => {
                let out = direction(self.view);
                (
                    add(TARGET, scale(out, self.distance)),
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
        if let Some(walker) = self.walker.as_mut() {
            walker.blocked = if self.planted {
                self.blocked.clone()
            } else {
                Vec::new()
            };
        }
        self.walker
            .as_mut()
            .is_some_and(|walker| walker.step(&open))
    }

    fn click(&mut self) {
        let (eye, [right, up, forward], half) = self.camera();
        let x = (self.pointer[0] as f32 / self.configuration.width as f32) * 2.0 - 1.0;
        let y = (self.pointer[1] as f32 / self.configuration.height as f32) * 2.0 - 1.0;
        let ray = add(
            forward,
            sub(scale(right, x * half[0]), scale(up, y * half[1])),
        );
        let cover = self.cover;
        let seen = picked(eye, ray).filter(|&(_, at)| !roofing::hides(cover, eye, at));
        if let Some((which, _)) = seen {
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
        self.targets = Targets::new(&self.device, self.format, [size.width, size.height]);
    }

    /// The wall tops as they are now: capped with stone, or carrying as much of
    /// the roof as is on. Drawn with whichever cottage pipeline is set.
    fn draw_shell(&self, pass: &mut wgpu::RenderPass<'_>) {
        let [front, rest] = &self.shell;
        let worn = match self.cover {
            Cover::On => [Some(front), Some(rest)],
            Cover::Open => [None, Some(rest)],
            Cover::Off => [Some(&self.coping), None],
        };
        for (buffer, corners) in worn.into_iter().flatten() {
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..*corners, 0..1);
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
        for (matrix, part) in parts.iter_mut().zip(&self.parts) {
            let open = self.open[part.opening];
            // Eased, so that they start and stop gently.
            *matrix = moved_by(part.motion, open * open * (3.0 - 2.0 * open));
        }
        let uniforms = Uniforms {
            screen: perspective(eye, right, up, forward, half),
            shadow: sunward(sun),
            // The shaders read the hour from w: 1 by day, -1 at night, and -2
            // at night with the lamp lit.
            eye: wide(
                eye,
                match (self.night, self.lamp) {
                    (false, _) => 1.0,
                    (true, false) => -1.0,
                    (true, true) => -2.0,
                },
            ),
            sun: wide(sun, f32::from(u8::from(self.cover == Cover::On))),
            right: wide(scale(right, half[0]), f32::from(u8::from(self.lamp))),
            up: wide(scale(up, half[1]), 0.0),
            forward: wide(forward, 0.0),
            finish: [
                self.finish as f32,
                // Kept small, so that the fire's swirls stay smooth.
                self.opened.elapsed().as_secs_f32() % 3600.0,
                f32::from(u8::from(self.lit)),
                roofing::pot_top(),
            ],
            parts,
        };
        self.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        self.tiling.set(
            &self.queue,
            &tiling::Uniforms {
                screen: uniforms.screen,
                shadow: uniforms.shadow,
                eye: uniforms.eye,
                sun: uniforms.sun,
                // Weathered a little.
                settings: [0.45, 0.0, 0.0, 0.0],
            },
        );
        self.planting.set(
            &self.queue,
            &planting::Uniforms {
                screen: uniforms.screen,
                shadow: uniforms.shadow,
                eye: uniforms.eye,
                sun: uniforms.sun,
                // Everything added, the seconds, the wind, and out of doors.
                settings: [5.0, uniforms.finish[1], 1.0, 0.0],
            },
        );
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
                label: Some("building_triangles_shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(&self.shadow_map)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipelines.shadow);
            pass.set_bind_group(0, &self.plain, &[]);
            pass.set_vertex_buffer(0, self.solid.0.slice(..));
            pass.draw(0..self.solid.1, 0..1);
            self.draw_shell(&mut pass);
            if self.planted {
                self.planting.draw_shadows(&mut pass);
            }
            self.tiling
                .draw_shadows(&mut pass, |i| self.covering.shown(self.cover, i));
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("building_triangles"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.color,
                    depth_slice: None,
                    resolve_target: Some(&shown),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(depth(&self.targets.depth)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.shaded, &[]);
            pass.set_pipeline(&self.pipelines.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.pipelines.solid);
            pass.set_vertex_buffer(0, self.solid.0.slice(..));
            pass.draw(0..self.solid.1, 0..1);
            self.draw_shell(&mut pass);
            if self.planted {
                self.planting.draw(&mut pass);
            }
            self.tiling
                .draw(&mut pass, |i| self.covering.shown(self.cover, i));
            pass.set_bind_group(0, &self.shaded, &[]);
            if self.lit {
                pass.set_pipeline(&self.pipelines.fire);
                pass.draw(0..6, 0..1);
            }
            pass.set_pipeline(&self.pipelines.glass);
            pass.set_vertex_buffer(0, self.glass.0.slice(..));
            pass.draw(0..self.glass.1, 0..1);
            // The chimney is part of the roof, and goes when it does.
            if self.lit && self.cover != Cover::Off {
                pass.set_pipeline(&self.pipelines.smoke);
                pass.draw(0..6, 0..PUFFS);
            }
            pass.set_pipeline(&self.pipelines.smoke);
            pass.draw(0..6, PUFFS..PUFFS + STEAM);
        }
        if self.listed {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("building_triangles_keys"),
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
        let keys = if self.walker.is_some() {
            "WASD walk; Tab to look on; click to open"
        } else {
            "Tab to walk; click to open; O, P"
        };
        self.window.set_title(&format!(
            "Building in triangles - {}, roof {}, drawn in {:.1} ms  ({keys})",
            WALLS[self.finish],
            match self.cover {
                Cover::On => "on",
                Cover::Open => "open",
                Cover::Off => "off",
            },
            timed.elapsed().as_secs_f64() * 1000.0
        ));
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
                    None => {
                        let mut walker = Walker::among(kitchen::solids());
                        walker.inner = Some(washroom::DOOR);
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
                return false;
            }
            WindowEvent::Resized(size) => self.resize(size),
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
                    }
                }
                return false;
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
                        self.view[1] = (self.view[1] + by[1]).clamp(0.05, 1.5);
                    }
                    Some(MouseButton::Right) => {
                        self.sun[0] += by[0];
                        self.sun[1] = (self.sun[1] - by[1]).clamp(0.05, 1.45);
                    }
                    _ => return false,
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.walker.is_none() => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 60.0,
                };
                self.distance = (self.distance * 0.88_f32.powf(notches)).clamp(3.0, 30.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Character(key) if key.eq_ignore_ascii_case("r") => self.reset(),
                    Key::Character(key) if key.eq_ignore_ascii_case("f") => self.lit = !self.lit,
                    Key::Character(key) if key.eq_ignore_ascii_case("l") => self.lamp = !self.lamp,
                    Key::Character(key) if key.eq_ignore_ascii_case("n") => {
                        self.night = !self.night
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("g") => {
                        self.planted = !self.planted;
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("c") => {
                        self.cover = self.cover.next();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("h") => {
                        self.listed = !self.listed;
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("o") => {
                        let shut = self.wanted.iter().all(|&w| w < 0.5);
                        self.wanted = [if shut { 1.0 } else { 0.0 }; OPENINGS.len()];
                        self.swung_at = Instant::now();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("p") => {
                        self.finish = (self.finish + 1) % WALLS.len();
                    }
                    Key::Character(key) if key.eq_ignore_ascii_case("b") => {
                        self.sun = [-1.3, 0.3];
                    }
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

#[derive(Default)]
struct App {
    viewer: Option<Viewer>,
    failed: Option<anyhow::Error>,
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

    // Frames are only drawn while something changes, the fire included.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(viewer) = self.viewer.as_mut() else {
            return;
        };
        let swinging = viewer.swing();
        if viewer.walk() || swinging {
            viewer.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::wait_duration(Duration::from_millis(16)));
        } else if viewer.lit || viewer.planted {
            // The fire and the leaves keep moving, a little less often.
            if viewer.drawn_at.elapsed() >= FLICKER {
                viewer.window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::wait_duration(FLICKER));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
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

fn main() -> anyhow::Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::default();
    event_loop.run_app(&mut app)?;
    app.failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::{Motion, OPENINGS, SHADER, moved_by, picked};

    #[test]
    fn a_click_finds_what_is_there() {
        let ahead = [0.0, 0.0, -1.0];
        let door = picked([0.0, 1.0, 8.0], ahead).map(|(i, _)| OPENINGS[i].name);
        assert_eq!(door, Some("panelled front door"));
        assert!(picked([0.9, 1.0, 8.0], ahead).is_none());
        let back = picked([0.0, 1.0, -8.0], [0.0, 0.0, 1.0]).map(|(i, _)| OPENINGS[i].name);
        assert_eq!(back, Some("french doors"));
    }

    #[test]
    fn a_hinge_stays_put() {
        let turn = Motion::Turn {
            pivot: [1.0, 0.0, 2.0],
            axis: [0.0, 1.0, 0.0],
            angle: 1.1,
        };
        let m = moved_by(turn, 1.0);
        for (row, want) in [1.0, 0.0, 2.0].into_iter().enumerate() {
            let got = m[0][row] * 1.0 + m[2][row] * 2.0 + m[3][row];
            assert!((got - want).abs() < 1.0e-5);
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
