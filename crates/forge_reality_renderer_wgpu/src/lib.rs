// SPDX-License-Identifier: GPL-3.0-or-later
mod camera;
mod connections;
mod geometry;
mod inspector;
mod mesh_pipeline;
mod timing;

use std::sync::mpsc;

use anyhow::{Context as _, ensure};
use forge_reality_engine::{Camera, ConnectionBatch, Mesh, Transform};
use wgpu::util::DeviceExt as _;

use crate::camera::{
    camera_uniform, create_camera_bind_group_layout, create_camera_pipeline_layout,
    create_camera_resources,
};
use crate::connections::ConnectionLayer;
use crate::geometry::{Vertex, make_outline_vertices, make_world_vertices};
pub use crate::inspector::{INSPECTOR_PANEL_MARGIN, INSPECTOR_PANEL_WIDTH};
use crate::inspector::{InspectorResources, create_inspector_resources, make_inspector_vertices};
use crate::mesh_pipeline::{create_outline_pipeline, create_pipeline};
use crate::timing::{
    TIMESTAMP_QUERY_COUNT, TimestampQueries, create_timestamp_queries, read_gpu_duration,
};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const BYTES_PER_PIXEL: u32 = 4;

struct DepthTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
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

#[cfg(test)]
mod tests {
    use crate::camera::{
        CAMERA_DISTANCE, CAMERA_FAR, CAMERA_NEAR, camera_uniform, shader_project_point,
    };
    use crate::geometry::{make_outline_vertices, make_world_vertices};
    use crate::inspector::make_inspector_vertices;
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
