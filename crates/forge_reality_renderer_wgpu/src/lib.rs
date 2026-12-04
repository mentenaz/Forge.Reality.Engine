// SPDX-License-Identifier: GPL-3.0-or-later
mod connections;

use std::{collections::BTreeSet, sync::mpsc};

use anyhow::{Context as _, ensure};
use bytemuck::{Pod, Zeroable};
use font8x8::{BASIC_FONTS, UnicodeFonts as _};
use forge_reality_engine::{Camera, ConnectionBatch, Mesh, Transform};
use wgpu::util::DeviceExt as _;

use crate::connections::ConnectionLayer;

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const BYTES_PER_PIXEL: u32 = 4;
const TIMESTAMP_QUERY_COUNT: u32 = 2;
const CAMERA_DISTANCE: f32 = 4.5;
#[cfg(test)]
const CAMERA_NEAR: f32 = 0.1;
#[cfg(test)]
const CAMERA_FAR: f32 = 100.0;
const FONT_ATLAS_WIDTH: u32 = 128;
const FONT_ATLAS_HEIGHT: u32 = 64;
const INSPECTOR_GLYPH_SIZE: f32 = 2.0;
pub const INSPECTOR_PANEL_WIDTH: u32 = 320;
pub const INSPECTOR_PANEL_MARGIN: u32 = 12;

const SHADER: &str = r#"
struct Camera {
    rotation: vec4<f32>,
    zoom_distance: vec4<f32>,
    viewport: vec4<f32>,
};

// World to view space by a unit quaternion (xyz, w).
fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) object_id: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    // Flat: smooth interpolation can turn 7.0 into 6.9999995 at some
    // pixels, and the fragment shader compares it exactly.
    @location(1) @interpolate(flat) object_id: f32,
    @location(2) normal: vec3<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let zoom = camera.zoom_distance.x;
    let camera_distance = camera.zoom_distance.y;

    let view = rotate(camera.rotation, input.position);
    let view_x = view.x;
    let view_y = view.y;
    let view_distance = camera_distance - view.z;
    let far = 100.0;
    let near = 0.1;
    let depth_scale = far / (far - near);
    let depth_offset = far * near / (far - near);
    let clip_scale = camera.viewport.z * zoom * 2.0 / camera.viewport.x * camera_distance;
    output.position = vec4<f32>(
        view_x * clip_scale,
        view_y * clip_scale * camera.viewport.x / camera.viewport.y,
        depth_scale * view_distance - depth_offset,
        view_distance,
    );
    output.normal = normalize(input.normal);
    output.color = input.color;
    output.object_id = input.object_id;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let light_direction = normalize(vec3<f32>(-0.45, 0.8, 0.55));
    let diffuse = max(dot(normalize(input.normal), light_direction), 0.0);
    let lighting = 0.28 + 0.72 * diffuse;
    if input.object_id == camera.viewport.w {
        return mix(input.color * lighting, vec4<f32>(1.0, 0.78, 0.12, 1.0), 0.72);
    }
    return vec4<f32>(input.color.rgb * lighting, input.color.a);
}
"#;

const OUTLINE_SHADER: &str = r#"
struct Camera {
    rotation: vec4<f32>,
    zoom_distance: vec4<f32>,
    viewport: vec4<f32>,
};

// World to view space by a unit quaternion (xyz, w).
fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) object_id: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    // Flat: smooth interpolation can turn 7.0 into 6.9999995 at some
    // pixels, and the fragment shader compares it exactly.
    @location(1) @interpolate(flat) object_id: f32,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let view = rotate(camera.rotation, input.position);
    let view_x = view.x;
    let view_y = view.y;
    let distance = camera.zoom_distance.y - view.z;
    let far = 100.0;
    let near = 0.1;
    let clip_scale = camera.viewport.z * camera.zoom_distance.x * 2.0
        / camera.viewport.x * camera.zoom_distance.y;
    output.position = vec4<f32>(
        view_x * clip_scale,
        view_y * clip_scale * camera.viewport.x / camera.viewport.y,
        far / (far - near) * distance - far * near / (far - near),
        distance,
    );
    output.color = input.color;
    output.object_id = input.object_id;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    if input.object_id != camera.viewport.w {
        discard;
    }
    return input.color;
}
"#;

const INSPECTOR_SHADER: &str = r#"
@group(0) @binding(0)
var font_atlas: texture_2d<f32>;

@group(0) @binding(1)
var font_sampler: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4<f32>(input.position, 0.0, 1.0);
    output.uv = input.uv;
    output.color = input.color;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let coverage = textureSample(font_atlas, font_sampler, input.uv).r;
    return vec4<f32>(input.color.rgb, input.color.a * coverage);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 4],
    object_id: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct InspectorVertex {
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    /// World-to-view rotation quaternion (x, y, z, w).
    rotation: [f32; 4],
    /// Zoom, camera distance, unused, unused.
    zoom_distance: [f32; 4],
    viewport: [f32; 4],
}

struct DepthTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

struct InspectorResources {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    _font_texture: wgpu::Texture,
}

struct TimestampQueries {
    query_set: wgpu::QuerySet,
    resolve_buffer: wgpu::Buffer,
    readback_buffer: wgpu::Buffer,
}

pub struct RenderMeasurement {
    pub pixels: Vec<u8>,
    pub cpu_render_submit: std::time::Duration,
    pub gpu_render: Option<std::time::Duration>,
    pub end_to_end: std::time::Duration,
}

pub struct SurfaceFrameMeasurement {
    pub cpu_render_submit: std::time::Duration,
    pub gpu_render: Option<std::time::Duration>,
    pub end_to_end: std::time::Duration,
}

pub struct GpuMeshRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    connections: ConnectionLayer,
    inspector: InspectorResources,
    adapter_name: String,
    surface_format: wgpu::TextureFormat,
    timestamp_queries: Option<TimestampQueries>,
    timestamp_period: f32,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    scene_vertex_buffer: Option<wgpu::Buffer>,
    scene_vertex_count: u32,
    outline_vertex_buffer: Option<wgpu::Buffer>,
    outline_vertex_count: u32,
    scene_object_count: usize,
    selected_object: Option<usize>,
    depth_target: Option<DepthTarget>,
}

impl GpuMeshRenderer {
    pub async fn new() -> anyhow::Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .context("No compatible GPU adapter was found")?;
        let adapter_name = adapter.get_info().name;
        let surface_format = COLOR_FORMAT;
        let timestamp_queries_supported =
            adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("forge_reality_device"),
                required_features: if timestamp_queries_supported {
                    wgpu::Features::TIMESTAMP_QUERY
                } else {
                    wgpu::Features::empty()
                },
                required_limits: wgpu::Limits::downlevel_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                trace: wgpu::Trace::Off,
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                default_queue: wgpu::QueueDescriptor::default(),
            })
            .await
            .context("Could not create the GPU device")?;

        let camera_bind_group_layout = create_camera_bind_group_layout(&device);
        let camera_pipeline_layout =
            create_camera_pipeline_layout(&device, &camera_bind_group_layout);
        let pipeline = create_pipeline(&device, surface_format, &camera_pipeline_layout);
        let outline_pipeline =
            create_outline_pipeline(&device, surface_format, &camera_pipeline_layout);
        let connections = ConnectionLayer::new(&device, surface_format, &camera_pipeline_layout);
        let inspector = create_inspector_resources(&device, &queue, surface_format)?;
        let (camera_buffer, camera_bind_group) =
            create_camera_resources(&device, &camera_bind_group_layout);
        let timestamp_queries = create_timestamp_queries(&device, timestamp_queries_supported);
        let timestamp_period = queue.get_timestamp_period();

        Ok(Self {
            device,
            queue,
            pipeline,
            outline_pipeline,
            connections,
            inspector,
            adapter_name,
            surface_format,
            timestamp_queries,
            timestamp_period,
            camera_buffer,
            camera_bind_group,
            scene_vertex_buffer: None,
            scene_vertex_count: 0,
            outline_vertex_buffer: None,
            outline_vertex_count: 0,
            scene_object_count: 0,
            selected_object: None,
            depth_target: None,
        })
    }

    pub async fn new_for_surface(
        instance: &wgpu::Instance,
        surface: &wgpu::Surface<'_>,
    ) -> anyhow::Result<Self> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .context("No GPU adapter can present to this window")?;
        let adapter_name = adapter.get_info().name;
        let capabilities = surface.get_capabilities(&adapter);
        let surface_format = capabilities
            .formats
            .first()
            .copied()
            .context("The window surface has no supported color formats")?;
        let timestamp_queries_supported =
            adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("forge_reality_window_device"),
                required_features: if timestamp_queries_supported {
                    wgpu::Features::TIMESTAMP_QUERY
                } else {
                    wgpu::Features::empty()
                },
                required_limits: wgpu::Limits::downlevel_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                trace: wgpu::Trace::Off,
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                default_queue: wgpu::QueueDescriptor::default(),
            })
            .await
            .context("Could not create the window GPU device")?;
        let camera_bind_group_layout = create_camera_bind_group_layout(&device);
        let camera_pipeline_layout =
            create_camera_pipeline_layout(&device, &camera_bind_group_layout);
        let pipeline = create_pipeline(&device, surface_format, &camera_pipeline_layout);
        let outline_pipeline =
            create_outline_pipeline(&device, surface_format, &camera_pipeline_layout);
        let connections = ConnectionLayer::new(&device, surface_format, &camera_pipeline_layout);
        let inspector = create_inspector_resources(&device, &queue, surface_format)?;
        let (camera_buffer, camera_bind_group) =
            create_camera_resources(&device, &camera_bind_group_layout);
        let timestamp_queries = create_timestamp_queries(&device, timestamp_queries_supported);
        let timestamp_period = queue.get_timestamp_period();

        Ok(Self {
            device,
            queue,
            pipeline,
            outline_pipeline,
            connections,
            inspector,
            adapter_name,
            surface_format,
            timestamp_queries,
            timestamp_period,
            camera_buffer,
            camera_bind_group,
            scene_vertex_buffer: None,
            scene_vertex_count: 0,
            outline_vertex_buffer: None,
            outline_vertex_count: 0,
            scene_object_count: 0,
            selected_object: None,
            depth_target: None,
        })
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.surface_format
    }

    pub fn supports_gpu_timestamps(&self) -> bool {
        self.timestamp_queries.is_some()
    }

    pub fn configure_surface(
        &self,
        surface: &wgpu::Surface<'_>,
        configuration: &wgpu::SurfaceConfiguration,
    ) {
        surface.configure(&self.device, configuration);
    }

    pub fn set_scene(&mut self, meshes: &[(&Mesh, &Transform)]) -> anyhow::Result<()> {
        let vertices = make_world_vertices(meshes)?;
        let outline_vertices = make_outline_vertices(meshes)?;
        ensure!(!vertices.is_empty(), "Scene must contain at least one face");
        let vertex_buffer_size = u64::try_from(vertices.len())
            .context("Vertex count exceeds address space")?
            .checked_mul(std::mem::size_of::<Vertex>() as u64)
            .context("Vertex buffer size overflowed")?;
        ensure!(
            vertex_buffer_size <= self.device.limits().max_buffer_size,
            "Scene vertex buffer exceeds the GPU's maximum buffer size"
        );
        self.scene_vertex_count =
            u32::try_from(vertices.len()).context("Vertex count exceeds GPU limits")?;
        self.scene_vertex_buffer = Some(self.device.create_buffer_init(
            &wgpu::util::BufferInitDescriptor {
                label: Some("forge_reality_cached_scene_vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            },
        ));
        let outline_buffer_size = u64::try_from(outline_vertices.len())
            .context("Outline vertex count exceeds address space")?
            .checked_mul(std::mem::size_of::<Vertex>() as u64)
            .context("Outline buffer size overflowed")?;
        ensure!(
            outline_buffer_size <= self.device.limits().max_buffer_size,
            "Scene outline buffer exceeds the GPU's maximum buffer size"
        );
        self.outline_vertex_count = u32::try_from(outline_vertices.len())
            .context("Outline vertex count exceeds GPU limits")?;
        self.outline_vertex_buffer = (!outline_vertices.is_empty()).then(|| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("forge_reality_cached_outline_vertices"),
                    contents: bytemuck::cast_slice(&outline_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        self.scene_object_count = meshes.len();
        if self
            .selected_object
            .is_some_and(|selected_object| selected_object >= self.scene_object_count)
        {
            self.selected_object = None;
        }
        Ok(())
    }

    pub fn set_selected_object(&mut self, selected_object: Option<usize>) -> anyhow::Result<()> {
        ensure!(
            selected_object.is_none_or(|index| index < self.scene_object_count),
            "Selected object index is outside the current scene"
        );
        self.selected_object = selected_object;
        Ok(())
    }

    /// Replaces the connections drawn with every following frame, window or
    /// offscreen; an empty batch removes them. They are one pixel wide, hidden
    /// by nearer objects, and drawn in a single call. A connection selection
    /// beyond the new batch is dropped.
    pub fn set_connections(&mut self, batch: &ConnectionBatch) -> anyhow::Result<()> {
        self.connections.set(&self.device, batch)
    }

    /// Highlights one connection of the current batch (its index from
    /// [`ConnectionBatch::push`]), visible even behind objects.
    pub fn set_selected_connection(&mut self, selected: Option<usize>) -> anyhow::Result<()> {
        self.connections.select(selected)
    }

    pub fn render_surface_texture(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> anyhow::Result<()> {
        self.render_surface_texture_internal(
            surface_texture,
            camera,
            width,
            height,
            false,
            None,
            1.0,
        )
        .map(|_| ())
    }

    pub fn render_surface_texture_with_inspector(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        camera: &Camera,
        width: u32,
        height: u32,
        inspector_lines: &[String],
        ui_scale: f32,
    ) -> anyhow::Result<()> {
        self.render_surface_texture_internal(
            surface_texture,
            camera,
            width,
            height,
            false,
            Some(inspector_lines),
            ui_scale,
        )
        .map(|_| ())
    }

    pub fn render_surface_texture_measured(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> anyhow::Result<SurfaceFrameMeasurement> {
        self.render_surface_texture_internal(
            surface_texture,
            camera,
            width,
            height,
            true,
            None,
            1.0,
        )
    }

    // Internal entry point shared by the public surface-rendering methods; the
    // arguments are their combined options.
    #[allow(clippy::too_many_arguments)]
    fn render_surface_texture_internal(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        camera: &Camera,
        width: u32,
        height: u32,
        measure_gpu: bool,
        inspector_lines: Option<&[String]>,
        ui_scale: f32,
    ) -> anyhow::Result<SurfaceFrameMeasurement> {
        let started = std::time::Instant::now();
        ensure!(
            width > 0 && height > 0,
            "Render target dimensions must be non-zero"
        );
        ensure!(
            width <= self.device.limits().max_texture_dimension_2d
                && height <= self.device.limits().max_texture_dimension_2d,
            "Render target exceeds the GPU's maximum 2D texture size"
        );
        ensure!(
            surface_texture.texture.format() == self.surface_format,
            "Surface texture format does not match the renderer pipeline"
        );
        let scene_vertex_buffer = self
            .scene_vertex_buffer
            .as_ref()
            .context("Set a scene before rendering to a window surface")?;
        if self
            .depth_target
            .as_ref()
            .is_none_or(|target| target.width != width || target.height != height)
        {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("forge_reality_window_depth"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            self.depth_target = Some(DepthTarget {
                _texture: texture,
                view,
                width,
                height,
            });
        }
        let depth_target = self
            .depth_target
            .as_ref()
            .context("Depth target was not initialized")?;
        let uniform = camera_uniform(camera, width, height, self.selected_object);
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        let color_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("forge_reality_window_encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forge_reality_window_depth_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.027,
                            g: 0.067,
                            b: 0.122,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_target.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: if measure_gpu {
                    self.timestamp_queries
                        .as_ref()
                        .map(|queries| wgpu::RenderPassTimestampWrites {
                            query_set: &queries.query_set,
                            beginning_of_pass_write_index: Some(0),
                            end_of_pass_write_index: Some(1),
                        })
                } else {
                    None
                },
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_vertex_buffer(0, scene_vertex_buffer.slice(..));
            pass.draw(0..self.scene_vertex_count, 0..1);
            self.connections.draw(&mut pass);
        }
        if self.selected_object.is_some()
            && self.outline_vertex_count > 0
            && let Some(outline_vertex_buffer) = &self.outline_vertex_buffer
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forge_reality_selected_outline_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_target.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.outline_pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_vertex_buffer(0, outline_vertex_buffer.slice(..));
            pass.draw(0..self.outline_vertex_count, 0..1);
        }
        if let Some(inspector_lines) = inspector_lines {
            let vertices = make_inspector_vertices(inspector_lines, width, height, ui_scale);
            if !vertices.is_empty() {
                let inspector_buffer =
                    self.device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("forge_reality_inspector_vertices"),
                            contents: bytemuck::cast_slice(&vertices),
                            usage: wgpu::BufferUsages::VERTEX,
                        });
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("forge_reality_inspector_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &color_view,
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
                    pass.set_pipeline(&self.inspector.pipeline);
                    pass.set_bind_group(0, &self.inspector.bind_group, &[]);
                    pass.set_vertex_buffer(0, inspector_buffer.slice(..));
                    pass.draw(0..vertices.len() as u32, 0..1);
                }
            }
        }

        let timestamp_queries = measure_gpu
            .then_some(self.timestamp_queries.as_ref())
            .flatten();
        if let Some(queries) = timestamp_queries {
            encoder.resolve_query_set(
                &queries.query_set,
                0..TIMESTAMP_QUERY_COUNT,
                &queries.resolve_buffer,
                0,
            );
            encoder.copy_buffer_to_buffer(
                &queries.resolve_buffer,
                0,
                &queries.readback_buffer,
                0,
                u64::from(TIMESTAMP_QUERY_COUNT) * std::mem::size_of::<u64>() as u64,
            );
        }
        let submission = self.queue.submit([encoder.finish()]);
        let cpu_render_submit = started.elapsed();
        let gpu_render = if let Some(queries) = timestamp_queries {
            let (sender, receiver) = mpsc::channel();
            queries
                .readback_buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    sender.send(result).ok();
                });
            self.device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(std::time::Duration::from_secs(30)),
                })
                .context("Timed out while waiting for the measured GPU frame")?;
            receiver
                .recv_timeout(std::time::Duration::from_secs(30))
                .context("Did not receive the GPU timestamp results")?
                .context("Could not map the GPU timestamp buffer")?;
            Some(read_gpu_duration(queries, self.timestamp_period)?)
        } else {
            None
        };
        self.queue.present(surface_texture);
        Ok(SurfaceFrameMeasurement {
            cpu_render_submit,
            gpu_render,
            end_to_end: started.elapsed(),
        })
    }

    pub fn render_rgba(
        &self,
        meshes: &[(&Mesh, &Transform)],
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> anyhow::Result<Vec<u8>> {
        Ok(self
            .render_rgba_internal(meshes, camera, width, height, false)?
            .pixels)
    }

    pub fn render_rgba_measured(
        &self,
        meshes: &[(&Mesh, &Transform)],
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> anyhow::Result<RenderMeasurement> {
        self.render_rgba_internal(meshes, camera, width, height, true)
    }

    fn render_rgba_internal(
        &self,
        meshes: &[(&Mesh, &Transform)],
        camera: &Camera,
        width: u32,
        height: u32,
        measure_gpu: bool,
    ) -> anyhow::Result<RenderMeasurement> {
        let started = std::time::Instant::now();
        ensure!(
            self.surface_format == COLOR_FORMAT,
            "This renderer was initialized for a window surface"
        );
        ensure!(
            width > 0 && height > 0,
            "Render target dimensions must be non-zero"
        );
        ensure!(
            width <= self.device.limits().max_texture_dimension_2d
                && height <= self.device.limits().max_texture_dimension_2d,
            "Render target exceeds the GPU's maximum 2D texture size"
        );

        let vertices = make_world_vertices(meshes)?;
        let vertex_buffer_size = u64::try_from(vertices.len())
            .context("Vertex count exceeds address space")?
            .checked_mul(std::mem::size_of::<Vertex>() as u64)
            .context("Vertex buffer size overflowed")?;
        ensure!(
            vertex_buffer_size <= self.device.limits().max_buffer_size,
            "Vertex buffer exceeds the GPU's maximum buffer size"
        );
        let color_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("forge_reality_color_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("forge_reality_depth_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let vertex_buffer = (!vertices.is_empty()).then(|| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("forge_reality_vertices"),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });

        let bytes_per_row = width
            .checked_mul(BYTES_PER_PIXEL)
            .context("Render target row size overflowed")?;
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = bytes_per_row
            .checked_add(alignment - 1)
            .context("Padded readback row size overflowed")?
            / alignment
            * alignment;
        let readback_size = u64::from(padded_bytes_per_row)
            .checked_mul(u64::from(height))
            .context("Readback buffer size overflowed")?;
        ensure!(
            readback_size <= self.device.limits().max_buffer_size,
            "Readback buffer exceeds the GPU's maximum buffer size"
        );
        let readback_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forge_reality_readback"),
            size: readback_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("forge_reality_encoder"),
            });
        let uniform = camera_uniform(camera, width, height, self.selected_object);
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        let timestamp_queries = measure_gpu
            .then_some(self.timestamp_queries.as_ref())
            .flatten();
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forge_reality_depth_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.027,
                            g: 0.067,
                            b: 0.122,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: timestamp_queries.map(|queries| {
                    wgpu::RenderPassTimestampWrites {
                        query_set: &queries.query_set,
                        beginning_of_pass_write_index: Some(0),
                        end_of_pass_write_index: Some(1),
                    }
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            if let Some(vertex_buffer) = &vertex_buffer {
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                let vertex_count =
                    u32::try_from(vertices.len()).context("Vertex count exceeds GPU limits")?;
                pass.draw(0..vertex_count, 0..1);
            }
            self.connections.draw(&mut pass);
        }

        if self.selected_object.is_some()
            && self.outline_vertex_count > 0
            && let Some(outline_vertex_buffer) = &self.outline_vertex_buffer
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forge_reality_selected_outline_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.outline_pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_vertex_buffer(0, outline_vertex_buffer.slice(..));
            pass.draw(0..self.outline_vertex_count, 0..1);
        }

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        if let Some(queries) = timestamp_queries {
            encoder.resolve_query_set(
                &queries.query_set,
                0..TIMESTAMP_QUERY_COUNT,
                &queries.resolve_buffer,
                0,
            );
            encoder.copy_buffer_to_buffer(
                &queries.resolve_buffer,
                0,
                &queries.readback_buffer,
                0,
                u64::from(TIMESTAMP_QUERY_COUNT) * std::mem::size_of::<u64>() as u64,
            );
        }

        let submission = self.queue.submit([encoder.finish()]);
        let cpu_render_submit = started.elapsed();
        let (sender, receiver) = mpsc::channel();
        let pixel_sender = sender.clone();
        readback_buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                pixel_sender.send(result).ok();
            });
        if let Some(queries) = timestamp_queries {
            let sender = sender.clone();
            queries
                .readback_buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    sender.send(result).ok();
                });
        }
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .context("Timed out while waiting for GPU rendering")?;
        let mapping_count = if timestamp_queries.is_some() { 2 } else { 1 };
        for _ in 0..mapping_count {
            receiver
                .recv_timeout(std::time::Duration::from_secs(30))
                .context("Did not receive the GPU readback result")?
                .context("Could not map the GPU readback buffer")?;
        }

        let mapped = readback_buffer
            .slice(..)
            .get_mapped_range()
            .context("Could not access mapped GPU readback buffer")?;
        let row_size = usize::try_from(bytes_per_row).context("Row size exceeds address space")?;
        let padded_row_size =
            usize::try_from(padded_bytes_per_row).context("Padded row exceeds address space")?;
        let height = usize::try_from(height).context("Image height exceeds address space")?;
        let mut pixels = Vec::with_capacity(
            row_size
                .checked_mul(height)
                .context("Output pixel size overflowed")?,
        );
        for row in mapped.chunks_exact(padded_row_size).take(height) {
            pixels.extend_from_slice(&row[..row_size]);
        }
        drop(mapped);
        readback_buffer.unmap();

        let gpu_render = timestamp_queries
            .map(|queries| read_gpu_duration(queries, self.timestamp_period))
            .transpose()?;

        Ok(RenderMeasurement {
            pixels,
            cpu_render_submit,
            gpu_render,
            end_to_end: started.elapsed(),
        })
    }
}

fn create_timestamp_queries(device: &wgpu::Device, supported: bool) -> Option<TimestampQueries> {
    supported.then(|| TimestampQueries {
        query_set: device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("forge_reality_timestamp_queries"),
            count: TIMESTAMP_QUERY_COUNT,
            ty: wgpu::QueryType::Timestamp,
        }),
        resolve_buffer: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forge_reality_timestamp_resolve"),
            size: u64::from(TIMESTAMP_QUERY_COUNT) * std::mem::size_of::<u64>() as u64,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }),
        readback_buffer: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forge_reality_timestamp_readback"),
            size: u64::from(TIMESTAMP_QUERY_COUNT) * std::mem::size_of::<u64>() as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        }),
    })
}

fn read_gpu_duration(
    queries: &TimestampQueries,
    timestamp_period: f32,
) -> anyhow::Result<std::time::Duration> {
    ensure!(
        timestamp_period.is_finite() && timestamp_period > 0.0,
        "GPU timestamp period is invalid"
    );
    let mapped = queries
        .readback_buffer
        .slice(..)
        .get_mapped_range()
        .context("Could not access mapped GPU timestamp buffer")?;
    let timestamps = bytemuck::try_cast_slice::<u8, u64>(&mapped).map_err(|error| {
        anyhow::anyhow!("GPU timestamp results have an invalid layout: {error:?}")
    })?;
    let start = *timestamps
        .first()
        .context("GPU start timestamp was not returned")?;
    let end = *timestamps
        .get(1)
        .context("GPU end timestamp was not returned")?;
    drop(mapped);
    queries.readback_buffer.unmap();

    let elapsed_nanoseconds = end.wrapping_sub(start) as f64 * f64::from(timestamp_period);
    ensure!(
        elapsed_nanoseconds.is_finite() && elapsed_nanoseconds >= 0.0,
        "GPU timestamp duration is invalid"
    );
    Ok(std::time::Duration::from_secs_f64(
        elapsed_nanoseconds / 1_000_000_000.0,
    ))
}

fn create_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    layout: &wgpu::PipelineLayout,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forge_reality_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forge_reality_depth_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_main"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32x3,
                    2 => Float32x4,
                    3 => Float32
                ],
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn create_outline_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    layout: &wgpu::PipelineLayout,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forge_reality_outline_shader"),
        source: wgpu::ShaderSource::Wgsl(OUTLINE_SHADER.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forge_reality_outline_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_main"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32x3,
                    2 => Float32x4,
                    3 => Float32
                ],
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::LineList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn create_inspector_resources(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    color_format: wgpu::TextureFormat,
) -> anyhow::Result<InspectorResources> {
    let mut font_atlas = vec![0_u8; (FONT_ATLAS_WIDTH * FONT_ATLAS_HEIGHT) as usize];
    for character_code in 0..128_u32 {
        let character = char::from_u32(character_code).context("Invalid ASCII font character")?;
        let cell_x = character_code % 16 * 8;
        let cell_y = character_code / 16 * 8;
        if character_code == 0 {
            for row in 0..8 {
                for column in 0..8 {
                    let index = ((cell_y + row) * FONT_ATLAS_WIDTH + cell_x + column) as usize;
                    font_atlas[index] = u8::MAX;
                }
            }
        } else if let Some(bitmap) = BASIC_FONTS.get(character) {
            for (row, bitmap_row) in bitmap.iter().enumerate() {
                for column in 0..8_u32 {
                    if bitmap_row & (1 << column) != 0 {
                        let index =
                            ((cell_y + row as u32) * FONT_ATLAS_WIDTH + cell_x + column) as usize;
                        font_atlas[index] = u8::MAX;
                    }
                }
            }
        }
    }

    let font_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forge_reality_inspector_font_atlas"),
        size: wgpu::Extent3d {
            width: FONT_ATLAS_WIDTH,
            height: FONT_ATLAS_HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &font_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &font_atlas,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(FONT_ATLAS_WIDTH),
            rows_per_image: Some(FONT_ATLAS_HEIGHT),
        },
        wgpu::Extent3d {
            width: FONT_ATLAS_WIDTH,
            height: FONT_ATLAS_HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    let font_view = font_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let font_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("forge_reality_inspector_font_sampler"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forge_reality_inspector_shader"),
        source: wgpu::ShaderSource::Wgsl(INSPECTOR_SHADER.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forge_reality_inspector_pipeline"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_main"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<InspectorVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4],
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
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
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("forge_reality_inspector_bind_group"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&font_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&font_sampler),
            },
        ],
    });

    Ok(InspectorResources {
        pipeline,
        bind_group,
        _font_texture: font_texture,
    })
}

fn make_inspector_vertices(
    lines: &[String],
    width: u32,
    height: u32,
    ui_scale: f32,
) -> Vec<InspectorVertex> {
    if width < 160 || height < 80 || lines.is_empty() || !ui_scale.is_finite() || ui_scale <= 0.0 {
        return Vec::new();
    }
    let panel_width = (INSPECTOR_PANEL_WIDTH as f32 * ui_scale)
        .min(width.saturating_sub((INSPECTOR_PANEL_MARGIN as f32 * 2.0 * ui_scale) as u32) as f32);
    let panel_x = width as f32 - panel_width - INSPECTOR_PANEL_MARGIN as f32 * ui_scale;
    let panel_y = INSPECTOR_PANEL_MARGIN as f32 * ui_scale;
    let glyph_size = INSPECTOR_GLYPH_SIZE * ui_scale;
    let line_height = 22.0 * ui_scale;
    let max_lines = ((height as f32 - 40.0 * ui_scale) / line_height).max(1.0) as usize;
    let visible_lines = lines.len().min(max_lines);
    let panel_height = (28.0 * ui_scale + visible_lines as f32 * line_height)
        .min(height as f32 - INSPECTOR_PANEL_MARGIN as f32 * 2.0 * ui_scale);
    let white_texel = [
        0.5 / FONT_ATLAS_WIDTH as f32,
        0.5 / FONT_ATLAS_HEIGHT as f32,
    ];
    let mut vertices = Vec::new();
    push_inspector_quad(
        &mut vertices,
        [
            panel_x,
            panel_y,
            panel_x + panel_width,
            panel_y + panel_height,
        ],
        [white_texel; 4],
        [0.035, 0.055, 0.09, 0.94],
        width,
        height,
    );
    push_inspector_quad(
        &mut vertices,
        [
            panel_x,
            panel_y,
            panel_x + 3.0 * ui_scale,
            panel_y + panel_height,
        ],
        [white_texel; 4],
        [0.18, 0.72, 0.9, 1.0],
        width,
        height,
    );

    let max_characters = ((panel_width - 28.0 * ui_scale) / (8.0 * glyph_size)) as usize;
    for (line_index, line) in lines.iter().take(visible_lines).enumerate() {
        let color = if line_index == 0 {
            [0.3, 0.82, 0.98, 1.0]
        } else {
            [0.88, 0.91, 0.96, 1.0]
        };
        let mut x = panel_x + 14.0 * ui_scale;
        let y = panel_y + 8.0 * ui_scale + line_index as f32 * line_height;
        for character in line.chars().take(max_characters) {
            let character = if character.is_ascii() {
                character.to_ascii_uppercase()
            } else {
                '?'
            };
            let character_code = character as u32;
            let cell_x = character_code % 16 * 8;
            let cell_y = character_code / 16 * 8;
            let uv_min = [
                cell_x as f32 / FONT_ATLAS_WIDTH as f32,
                cell_y as f32 / FONT_ATLAS_HEIGHT as f32,
            ];
            let uv_max = [
                (cell_x + 8) as f32 / FONT_ATLAS_WIDTH as f32,
                (cell_y + 8) as f32 / FONT_ATLAS_HEIGHT as f32,
            ];
            push_inspector_quad(
                &mut vertices,
                [x, y, x + 8.0 * glyph_size, y + 8.0 * glyph_size],
                [
                    uv_min,
                    [uv_max[0], uv_min[1]],
                    uv_max,
                    [uv_min[0], uv_max[1]],
                ],
                color,
                width,
                height,
            );
            x += 8.0 * glyph_size;
        }
    }
    vertices
}

fn push_inspector_quad(
    vertices: &mut Vec<InspectorVertex>,
    bounds: [f32; 4],
    uvs: [[f32; 2]; 4],
    color: [f32; 4],
    width: u32,
    height: u32,
) {
    let [left, top, right, bottom] = bounds;
    let positions = [
        [
            left / width as f32 * 2.0 - 1.0,
            1.0 - top / height as f32 * 2.0,
        ],
        [
            right / width as f32 * 2.0 - 1.0,
            1.0 - top / height as f32 * 2.0,
        ],
        [
            right / width as f32 * 2.0 - 1.0,
            1.0 - bottom / height as f32 * 2.0,
        ],
        [
            left / width as f32 * 2.0 - 1.0,
            1.0 - bottom / height as f32 * 2.0,
        ],
    ];
    for index in [0, 1, 2, 0, 2, 3] {
        vertices.push(InspectorVertex {
            position: positions[index],
            uv: uvs[index],
            color,
        });
    }
}

fn create_camera_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("forge_reality_camera_bind_group_layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

fn create_camera_pipeline_layout(
    device: &wgpu::Device,
    camera_bind_group_layout: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("forge_reality_camera_pipeline_layout"),
        bind_group_layouts: &[Some(camera_bind_group_layout)],
        immediate_size: 0,
    })
}

fn create_camera_resources(
    device: &wgpu::Device,
    camera_bind_group_layout: &wgpu::BindGroupLayout,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forge_reality_camera_uniform"),
        size: std::mem::size_of::<CameraUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("forge_reality_camera_bind_group"),
        layout: camera_bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (buffer, bind_group)
}

fn camera_uniform(
    camera: &Camera,
    width: u32,
    height: u32,
    selected_object: Option<usize>,
) -> CameraUniform {
    CameraUniform {
        rotation: camera.rotation().to_array(),
        zoom_distance: [camera.zoom, CAMERA_DISTANCE, 0.0, 0.0],
        viewport: [
            width as f32,
            height as f32,
            width.min(height) as f32 * 0.34,
            selected_object.map_or(-1.0, |index| index as f32),
        ],
    }
}

#[cfg(test)]
fn shader_project_point(point: [f32; 3], uniform: CameraUniform) -> [f32; 3] {
    let [zoom, camera_distance, ..] = uniform.zoom_distance;
    let [width, height, base_scale, _] = uniform.viewport;
    // The shader's `rotate`, written out the same way.
    let [qx, qy, qz, qw] = uniform.rotation;
    let q = forge_reality_engine::glam::Vec3::new(qx, qy, qz);
    let v = forge_reality_engine::glam::Vec3::from(point);
    let t = 2.0 * q.cross(v);
    let view = v + qw * t + q.cross(t);
    let (view_x, view_y) = (view.x, view.y);
    let view_distance = camera_distance - view.z;
    let clip_scale = base_scale * zoom * 2.0 / width * camera_distance;
    [
        view_x * clip_scale / view_distance,
        view_y * clip_scale * width / height / view_distance,
        (CAMERA_FAR / (CAMERA_FAR - CAMERA_NEAR) * view_distance
            - CAMERA_FAR * CAMERA_NEAR / (CAMERA_FAR - CAMERA_NEAR))
            / view_distance,
    ]
}

fn make_world_vertices(meshes: &[(&Mesh, &Transform)]) -> anyhow::Result<Vec<Vertex>> {
    let mut vertices = Vec::new();
    for (object_index, (mesh, transform)) in meshes.iter().enumerate() {
        ensure!(
            object_index <= 16_777_216,
            "Scene has too many objects for exact shader selection IDs"
        );
        for face in mesh.faces() {
            ensure!(
                face.vertices.len() >= 3,
                "Mesh face must contain at least three vertices"
            );
            let first_index = *face.vertices.first().context("Mesh face has no vertices")?;
            for index in 1..face.vertices.len() - 1 {
                let triangle_indices =
                    [first_index, face.vertices[index], face.vertices[index + 1]];
                let positions = triangle_indices
                    .map(|vertex_index| {
                        mesh.vertices()
                            .get(vertex_index)
                            .copied()
                            .map(|vertex| transform.transform_point(vertex))
                            .context("Mesh face references a missing vertex")
                    })
                    .into_iter()
                    .collect::<anyhow::Result<Vec<_>>>()?;
                let first = *positions.first().context("Triangle has no vertices")?;
                let second = *positions.get(1).context("Triangle is missing a vertex")?;
                let third = *positions.get(2).context("Triangle is missing a vertex")?;
                let normal = normalize(cross(subtract(second, first), subtract(third, first)));
                ensure!(
                    normal.iter().all(|coordinate| coordinate.is_finite()),
                    "Mesh face produced a non-finite normal"
                );
                for (vertex_index, position) in triangle_indices.into_iter().zip(positions) {
                    let vertex = *mesh
                        .vertices()
                        .get(vertex_index)
                        .context("Mesh face references a missing vertex")?;
                    ensure!(
                        vertex.iter().all(|coordinate| coordinate.is_finite())
                            && position.iter().all(|coordinate| coordinate.is_finite()),
                        "Mesh transform produced a non-finite vertex"
                    );
                    vertices.push(Vertex {
                        position,
                        normal,
                        color: [
                            ((face.color >> 16) & 0xff) as f32 / 255.0,
                            ((face.color >> 8) & 0xff) as f32 / 255.0,
                            (face.color & 0xff) as f32 / 255.0,
                            1.0,
                        ],
                        object_id: object_index as f32,
                    });
                }
            }
        }
    }
    Ok(vertices)
}

fn make_outline_vertices(meshes: &[(&Mesh, &Transform)]) -> anyhow::Result<Vec<Vertex>> {
    let mut vertices = Vec::new();
    for (object_index, (mesh, transform)) in meshes.iter().enumerate() {
        ensure!(
            object_index <= 16_777_216,
            "Scene has too many objects for exact shader selection IDs"
        );
        let mut edges = BTreeSet::new();
        for face in mesh.faces() {
            ensure!(
                face.vertices.len() >= 3,
                "Mesh face must contain at least three vertices"
            );
            for index in 0..face.vertices.len() {
                let start = *face
                    .vertices
                    .get(index)
                    .context("Mesh face references a missing edge vertex")?;
                let end = *face
                    .vertices
                    .get((index + 1) % face.vertices.len())
                    .context("Mesh face references a missing edge vertex")?;
                ensure!(
                    start < mesh.vertices().len() && end < mesh.vertices().len(),
                    "Mesh face references a missing edge vertex"
                );
                edges.insert((start.min(end), start.max(end)));
            }
        }
        for (start, end) in edges {
            for vertex_index in [start, end] {
                let position = transform.transform_point(
                    *mesh
                        .vertices()
                        .get(vertex_index)
                        .context("Mesh edge references a missing vertex")?,
                );
                ensure!(
                    position.iter().all(|coordinate| coordinate.is_finite()),
                    "Mesh transform produced a non-finite outline vertex"
                );
                vertices.push(Vertex {
                    position,
                    normal: [0.0, 0.0, 1.0],
                    color: [1.0, 0.78, 0.12, 1.0],
                    object_id: object_index as f32,
                });
            }
        }
    }
    Ok(vertices)
}

fn subtract(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn cross(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

fn normalize(vector: [f32; 3]) -> [f32; 3] {
    let length = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
    if length.is_finite() && length > f32::EPSILON {
        [vector[0] / length, vector[1] / length, vector[2] / length]
    } else {
        [0.0, 0.0, 1.0]
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CAMERA_DISTANCE, CAMERA_FAR, CAMERA_NEAR, camera_uniform, make_inspector_vertices,
        make_outline_vertices, make_world_vertices, shader_project_point,
    };
    use forge_reality_engine::{Camera, Mesh, Transform};

    #[test]
    fn caches_world_space_triangles_for_builtin_meshes() {
        let cube = Mesh::cube();
        let pyramid = Mesh::pyramid();
        let meshes = [
            (&cube, &Transform::default()),
            (
                &pyramid,
                &Transform::new([2.0, 0.0, 0.0], [0.0; 3], [0.5; 3]),
            ),
        ];
        let vertices = make_world_vertices(&meshes).expect("built-in geometry should cache");

        assert_eq!(vertices.len(), (6 * 2 + 2 + 4) * 3);
        assert_eq!(vertices[0].position, [-1.0, -1.0, -1.0]);
        assert_eq!(vertices[0].object_id, 0.0);
        assert_eq!(vertices[36].object_id, 1.0);
        assert!(vertices.iter().all(|vertex| {
            vertex
                .position
                .iter()
                .chain(vertex.color.iter())
                .all(|coordinate| coordinate.is_finite())
        }));
    }

    #[test]
    fn camera_uniform_matches_projected_viewport_scale() {
        let uniform = camera_uniform(&Camera::default(), 640, 480, None);

        assert_eq!(uniform.viewport, [640.0, 480.0, 163.2, -1.0]);
        assert!((uniform.zoom_distance[0] - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn inspector_overlay_builds_bounded_vertices_and_handles_small_viewports() {
        let lines = vec!["INSPECTOR".to_owned(), "OBJECT #0".to_owned()];
        let vertices = make_inspector_vertices(&lines, 160, 120, 1.0);

        assert_eq!(vertices.len(), 12 + 2 * 6 * 6);
        assert!(vertices.iter().all(|vertex| {
            vertex
                .position
                .iter()
                .chain(vertex.uv.iter())
                .chain(vertex.color.iter())
                .all(|coordinate| coordinate.is_finite())
        }));
        assert!(
            make_inspector_vertices(&lines, 159, 120, 1.0).is_empty(),
            "overlay should be omitted when the viewport is too narrow"
        );
        assert!(
            make_inspector_vertices(&lines, 800, 600, f32::NAN).is_empty(),
            "overlay should be omitted for an invalid UI scale"
        );
    }

    #[test]
    fn gpu_camera_projection_matches_engine_across_views_and_viewports() {
        let cameras = [
            Camera::front(),
            Camera::top(),
            Camera::isometric(),
            Camera {
                yaw: 1.2,
                pitch: -0.8,
                roll: 0.37,
                zoom: 2.4,
                ..Camera::front()
            },
        ];
        let viewports = [(640, 480), (1200, 800), (800, 1200)];
        let points = [[0.0, 0.0, 0.0], [0.7, -0.4, 0.9], [-1.25, 0.6, -0.75]];

        for camera in cameras {
            for (width, height) in viewports {
                let uniform = camera_uniform(&camera, width, height, None);
                for point in points {
                    let gpu_projection = shader_project_point(point, uniform);
                    let cpu_projection =
                        camera.project_point_with_depth(point, width as f32, height as f32);
                    for (gpu_coordinate, cpu_coordinate) in gpu_projection
                        .into_iter()
                        .take(2)
                        .zip(cpu_projection.into_iter().take(2))
                    {
                        assert!(
                            (gpu_coordinate - cpu_coordinate).abs() < 0.00001,
                            "projection mismatch for {point:?}, {width}x{height}: GPU {gpu_projection:?}, CPU {cpu_projection:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn perspective_depth_clips_points_before_the_near_and_after_the_far_plane() {
        let uniform = camera_uniform(&Camera::front(), 640, 480, None);
        let before_near =
            shader_project_point([0.0, 0.0, CAMERA_DISTANCE - CAMERA_NEAR * 0.5], uniform);
        let beyond_far =
            shader_project_point([0.0, 0.0, CAMERA_DISTANCE - CAMERA_FAR * 1.1], uniform);

        assert!(before_near[2] < 0.0);
        assert!(beyond_far[2] > 1.0);
    }

    #[test]
    fn outline_geometry_deduplicates_shared_edges() {
        let cube = Mesh::cube();
        let vertices = make_outline_vertices(&[(&cube, &Transform::default())])
            .expect("cube outline should build");

        assert_eq!(vertices.len(), 12 * 2);
        assert!(
            vertices
                .iter()
                .all(|vertex| vertex.color == [1.0, 0.78, 0.12, 1.0])
        );
    }
}
