// SPDX-License-Identifier: GPL-3.0-or-later
mod camera;
mod connections;
mod geometry;
mod inspector;
mod mesh_pipeline;
mod overlay;
mod scene_buffers;
mod timing;

use std::sync::mpsc;

use anyhow::{Context as _, ensure};
use forge_reality_engine::{Camera, ConnectionBatch, Mesh, Transform};
use wgpu::util::DeviceExt as _;

use crate::camera::{
    CameraUniform, camera_uniform, create_camera_bind_group_layout, create_camera_pipeline_layout,
    create_camera_resources,
};
use crate::connections::ConnectionLayer;
pub use crate::inspector::{INSPECTOR_PANEL_MARGIN, INSPECTOR_PANEL_WIDTH};
use crate::inspector::{
    InspectorResources, InspectorVertex, create_inspector_resources, make_inspector_vertices,
};
use crate::mesh_pipeline::{create_edge_pipeline, create_outline_pipeline, create_pipeline};
use crate::overlay::overlay_vertices;
pub use crate::overlay::{
    CHARACTER_SIZE, Overlay, PANEL_MARGIN, PANEL_WIDTH, Popup, ScreenShape, TextLabel,
};
use crate::scene_buffers::SceneBuffers;
use crate::timing::{
    TIMESTAMP_QUERY_COUNT, TimestampQueries, create_timestamp_queries, read_gpu_duration,
};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const BYTES_PER_PIXEL: u32 = 4;
const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.027,
    g: 0.067,
    b: 0.122,
    a: 1.0,
};

struct DepthTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// Where the scene is drawn before being averaged down, when smoothing.
    smooth: Option<wgpu::TextureView>,
    width: u32,
    height: u32,
}

/// The textures and readback buffer of offscreen frames of one size. Keeping
/// one and rendering into it again avoids creating them for every frame,
/// which costs far more than drawing.
pub struct FrameTarget {
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    targets: DepthTarget,
    readback: wgpu::Buffer,
    bytes_per_row: u32,
    padded_bytes_per_row: u32,
    samples: u32,
}

impl FrameTarget {
    pub fn width(&self) -> u32 {
        self.targets.width
    }

    pub fn height(&self) -> u32 {
        self.targets.height
    }
}

/// Samples per pixel when edges are smoothed; every adapter supports four.
const SMOOTH_SAMPLES: u32 = 4;

/// The window format to draw in. Colors are written as they are meant to
/// appear, so a format that converts them to sRGB again (which washes them
/// out) is only used when there is nothing else.
fn window_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    formats
        .iter()
        .find(|&&format| format.remove_srgb_suffix() == format)
        .or_else(|| formats.first())
        .copied()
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
    edge_pipeline: wgpu::RenderPipeline,
    /// Whether every object's edges are drawn, not just the selected one's.
    edges_visible: bool,
    /// Connection width in pixels.
    line_width: f32,
    /// See `set_connection_fade`.
    fade: (f32, Option<u32>),
    /// Text to draw over the frame being rendered.
    pending_overlay: Vec<InspectorVertex>,
    connections: ConnectionLayer,
    inspector: InspectorResources,
    adapter_name: String,
    surface_format: wgpu::TextureFormat,
    timestamp_queries: Option<TimestampQueries>,
    timestamp_period: f32,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    scene: Option<SceneBuffers>,
    selected_object: Option<usize>,
    depth_target: Option<DepthTarget>,
    /// Samples per pixel of the scene passes: 1, or `SMOOTH_SAMPLES`.
    samples: u32,
    camera_layout: wgpu::BindGroupLayout,
}

impl GpuMeshRenderer {
    pub async fn new() -> anyhow::Result<Self> {
        Self::new_offscreen(COLOR_FORMAT).await
    }

    /// An offscreen renderer that writes pixels in blue, green, red, alpha
    /// order, for hosts that want them that way. Use it with a
    /// [`FrameTarget`]; the `render_rgba` family refuses.
    pub async fn new_bgra() -> anyhow::Result<Self> {
        Self::new_offscreen(wgpu::TextureFormat::Bgra8Unorm).await
    }

    async fn new_offscreen(surface_format: wgpu::TextureFormat) -> anyhow::Result<Self> {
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

        Self::from_device(
            device,
            queue,
            adapter_name,
            surface_format,
            timestamp_queries_supported,
        )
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
        let surface_format = window_format(&capabilities.formats)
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
        Self::from_device(
            device,
            queue,
            adapter_name,
            surface_format,
            timestamp_queries_supported,
        )
    }

    fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_name: String,
        surface_format: wgpu::TextureFormat,
        timestamp_queries_supported: bool,
    ) -> anyhow::Result<Self> {
        let camera_bind_group_layout = create_camera_bind_group_layout(&device);
        let camera_pipeline_layout =
            create_camera_pipeline_layout(&device, &camera_bind_group_layout);
        let pipeline = create_pipeline(&device, surface_format, &camera_pipeline_layout, 1);
        let outline_pipeline =
            create_outline_pipeline(&device, surface_format, &camera_pipeline_layout, 1);
        let edge_pipeline =
            create_edge_pipeline(&device, surface_format, &camera_pipeline_layout, 1);
        let connections = ConnectionLayer::new(&device, surface_format, &camera_pipeline_layout, 1);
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
            edge_pipeline,
            edges_visible: false,
            line_width: 1.0,
            fade: (1.0, None),
            pending_overlay: Vec::new(),
            connections,
            inspector,
            adapter_name,
            surface_format,
            timestamp_queries,
            timestamp_period,
            camera_buffer,
            camera_bind_group,
            scene: None,
            selected_object: None,
            depth_target: None,
            samples: 1,
            camera_layout: camera_bind_group_layout,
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

    /// Uploads a scene for window frames and
    /// [`GpuMeshRenderer::render_scene_rgba`]. Each distinct mesh is stored
    /// once and drawn with one call however many objects use it. Object
    /// numbers are positions in `meshes`.
    pub fn set_scene(&mut self, meshes: &[(&Mesh, &Transform)]) -> anyhow::Result<()> {
        let scene = SceneBuffers::new(&self.device, meshes)?;
        ensure!(scene.has_faces(), "Scene must contain at least one face");
        self.selected_object = self
            .selected_object
            .filter(|&selected| selected < scene.object_count());
        self.scene = Some(scene);
        Ok(())
    }

    /// Moves, turns or resizes one object of the uploaded scene without
    /// rebuilding it: only that object's record is sent to the GPU. On error
    /// nothing changes.
    pub fn set_object_transform(
        &mut self,
        object: usize,
        transform: &Transform,
    ) -> anyhow::Result<()> {
        self.scene
            .as_mut()
            .context("No scene has been uploaded")?
            .set_transform(&self.queue, object, transform)
    }

    /// Draws the objects marked `true` faded into the background and without
    /// edges, and all others as usual. Objects past the end of `dimmed` are
    /// not dimmed. A new scene starts with none dimmed.
    pub fn set_dimmed_objects(&mut self, dimmed: &[bool]) -> anyhow::Result<()> {
        self.scene
            .as_mut()
            .context("No scene has been uploaded")?
            .set_dimmed(&self.queue, |object| {
                dimmed.get(object).copied().unwrap_or(false)
            });
        Ok(())
    }

    /// Distinct meshes in the uploaded scene.
    pub fn scene_mesh_count(&self) -> usize {
        self.scene.as_ref().map_or(0, SceneBuffers::mesh_count)
    }

    pub fn set_selected_object(&mut self, selected_object: Option<usize>) -> anyhow::Result<()> {
        let count = self.scene.as_ref().map_or(0, SceneBuffers::object_count);
        ensure!(
            selected_object.is_none_or(|index| index < count),
            "Selected object index is outside the current scene"
        );
        self.selected_object = selected_object;
        Ok(())
    }

    /// Smooths the jagged edges of following frames, window or offscreen, by
    /// drawing the scene with four samples per pixel. Off by default; it
    /// costs GPU time and memory.
    pub fn set_smoothing(&mut self, smooth: bool) {
        let samples = if smooth { SMOOTH_SAMPLES } else { 1 };
        if samples == self.samples {
            return;
        }
        let (device, format) = (&self.device, self.surface_format);
        let layout = create_camera_pipeline_layout(device, &self.camera_layout);
        self.pipeline = create_pipeline(device, format, &layout, samples);
        self.outline_pipeline = create_outline_pipeline(device, format, &layout, samples);
        self.edge_pipeline = create_edge_pipeline(device, format, &layout, samples);
        self.connections
            .set_samples(device, format, &layout, samples);
        self.samples = samples;
        self.depth_target = None;
    }

    /// The depth buffer, and the multisampled color buffer when smoothing,
    /// for a frame of this size.
    fn create_targets(&self, width: u32, height: u32) -> DepthTarget {
        let texture = |label, format| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: self.samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
        };
        let depth = texture("forge_reality_depth_target", DEPTH_FORMAT);
        let view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let smooth = (self.samples > 1).then(|| {
            texture("forge_reality_smooth_target", self.surface_format)
                .create_view(&wgpu::TextureViewDescriptor::default())
        });
        DepthTarget {
            _texture: depth,
            view,
            smooth,
            width,
            height,
        }
    }

    /// Outlines the objects of following frames, which keeps neighbouring
    /// faces of one color apart. Objects only a few pixels wide on screen are
    /// left plain. Off by default.
    pub fn set_edges_visible(&mut self, visible: bool) {
        self.edges_visible = visible;
    }

    /// How many pixels wide connections are drawn, from 1 (the default) to
    /// 16. Other values are brought into that range.
    pub fn set_connection_width(&mut self, pixels: f32) {
        self.line_width = if pixels.is_finite() {
            pixels.clamp(1.0, 16.0)
        } else {
            1.0
        };
    }

    /// Draws connections at `strength` (1, the default, is full; 0 vanishes
    /// into the background), except those of the color `kept` (0xRRGGBB),
    /// which stay full and are drawn over everything else. This lets a few stand out of a dense graph without
    /// uploading anything.
    pub fn set_connection_fade(&mut self, strength: f32, kept: Option<u32>) {
        let strength = if strength.is_finite() {
            strength.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.fade = (strength, kept);
    }

    /// The camera uniform with this renderer's drawing settings.
    fn uniform(&self, camera: &Camera, width: u32, height: u32) -> CameraUniform {
        let mut uniform = camera_uniform(camera, width, height, self.selected_object);
        uniform.focus[3] = self.line_width;
        let (strength, kept) = self.fade;
        uniform.style = [
            strength,
            kept.map_or(-1.0, |color| (color & 0x00ff_ffff) as f32),
            0.0,
            0.0,
        ];
        uniform
    }

    /// Replaces the connections drawn with every following frame, window or
    /// offscreen; an empty batch removes them. They are hidden by nearer
    /// objects and drawn in a single call. A connection selection
    /// beyond the new batch is dropped.
    pub fn set_connections(&mut self, batch: &ConnectionBatch) -> anyhow::Result<()> {
        self.connections.set(&self.device, batch)
    }

    /// Sends only the `changed` connections of `batch` to the GPU, for
    /// moves and recoloring. `batch` must be the one last uploaded, with just
    /// those connections replaced; if any changed size, all of it is uploaded
    /// again. Returns whether the update was done in place.
    pub fn update_connections(
        &mut self,
        batch: &ConnectionBatch,
        changed: &[usize],
    ) -> anyhow::Result<bool> {
        self.connections
            .update(&self.device, &self.queue, batch, changed)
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

    /// Draws the uploaded scene to a window with names and a panel over it.
    pub fn render_surface_texture_with_overlay(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        camera: &Camera,
        width: u32,
        height: u32,
        overlay: &Overlay<'_>,
    ) -> anyhow::Result<()> {
        self.pending_overlay = overlay_vertices(overlay, width, height);
        let result = self.render_surface_texture(surface_texture, camera, width, height);
        self.pending_overlay.clear();
        result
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
        let scene = self
            .scene
            .as_ref()
            .context("Set a scene before rendering to a window surface")?;
        if self
            .depth_target
            .as_ref()
            .is_none_or(|target| target.width != width || target.height != height)
        {
            self.depth_target = Some(self.create_targets(width, height));
        }
        let depth_target = self
            .depth_target
            .as_ref()
            .context("Depth target was not initialized")?;
        let uniform = self.uniform(camera, width, height);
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
        self.encode_scene(
            &mut encoder,
            Some(scene),
            &color_view,
            depth_target,
            self.timestamp_queries.as_ref().filter(|_| measure_gpu),
        );
        self.encode_overlay(&mut encoder, &color_view);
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
            .render_meshes(meshes, camera, width, height, false)?
            .pixels)
    }

    pub fn render_rgba_measured(
        &self,
        meshes: &[(&Mesh, &Transform)],
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> anyhow::Result<RenderMeasurement> {
        self.render_meshes(meshes, camera, width, height, true)
    }

    /// Renders the scene uploaded with [`GpuMeshRenderer::set_scene`]
    /// offscreen, without building or uploading any geometry.
    pub fn render_scene_rgba(
        &self,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> anyhow::Result<Vec<u8>> {
        let scene = self.uploaded_scene()?;
        Ok(self
            .render_offscreen(
                scene,
                camera,
                width,
                height,
                false,
                std::time::Instant::now(),
            )?
            .pixels)
    }

    /// [`GpuMeshRenderer::render_scene_rgba`] with names and a panel drawn
    /// over it.
    pub fn render_scene_rgba_with_overlay(
        &mut self,
        camera: &Camera,
        width: u32,
        height: u32,
        overlay: &Overlay<'_>,
    ) -> anyhow::Result<Vec<u8>> {
        self.pending_overlay = overlay_vertices(overlay, width, height);
        let result = self.render_scene_rgba(camera, width, height);
        self.pending_overlay.clear();
        result
    }

    /// [`GpuMeshRenderer::render_scene_rgba`] with timings.
    pub fn render_scene_rgba_measured(
        &self,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> anyhow::Result<RenderMeasurement> {
        let scene = self.uploaded_scene()?;
        self.render_offscreen(
            scene,
            camera,
            width,
            height,
            true,
            std::time::Instant::now(),
        )
    }

    /// The face pass (with the connections), then the selected object's
    /// outline. `timestamps` measures the first of the two.
    fn encode_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: Option<&SceneBuffers>,
        output: &wgpu::TextureView,
        targets: &DepthTarget,
        timestamps: Option<&TimestampQueries>,
    ) {
        let (color, resolve) = match &targets.smooth {
            Some(smooth) => (smooth, Some(output)),
            None => (output, None),
        };
        let attachments = |load_color, load_depth| {
            (
                [Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: load_color,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.view,
                    depth_ops: Some(wgpu::Operations {
                        load: load_depth,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                },
            )
        };
        {
            let (colors, depth_attachment) =
                attachments(wgpu::LoadOp::Clear(CLEAR_COLOR), wgpu::LoadOp::Clear(1.0));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forge_reality_depth_pass"),
                color_attachments: &colors,
                depth_stencil_attachment: Some(depth_attachment),
                timestamp_writes: timestamps.map(|queries| wgpu::RenderPassTimestampWrites {
                    query_set: &queries.query_set,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            if let Some(scene) = scene {
                scene.draw_faces(&mut pass);
                if self.edges_visible {
                    pass.set_pipeline(&self.edge_pipeline);
                    scene.draw_edges(&mut pass);
                }
            }
            self.connections.draw(&mut pass);
        }
        if let (Some(scene), Some(selected)) = (scene, self.selected_object)
            && scene.has_outline(selected)
        {
            let (colors, depth_attachment) = attachments(wgpu::LoadOp::Load, wgpu::LoadOp::Load);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forge_reality_selected_outline_pass"),
                color_attachments: &colors,
                depth_stencil_attachment: Some(depth_attachment),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.outline_pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            scene.draw_outline(&mut pass, selected);
        }
    }

    /// The pending overlay text, over everything else.
    fn encode_overlay(&self, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView) {
        if self.pending_overlay.is_empty() {
            return;
        }
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("forge_reality_overlay_vertices"),
                contents: bytemuck::cast_slice(&self.pending_overlay),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forge_reality_overlay_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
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
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..self.pending_overlay.len() as u32, 0..1);
    }

    fn uploaded_scene(&self) -> anyhow::Result<&SceneBuffers> {
        self.scene.as_ref().context("No scene has been uploaded")
    }

    fn render_meshes(
        &self,
        meshes: &[(&Mesh, &Transform)],
        camera: &Camera,
        width: u32,
        height: u32,
        measure_gpu: bool,
    ) -> anyhow::Result<RenderMeasurement> {
        let started = std::time::Instant::now();
        let scene = SceneBuffers::new(&self.device, meshes)?;
        self.render_offscreen(&scene, camera, width, height, measure_gpu, started)
    }

    /// Buffers for offscreen frames of this size.
    pub fn create_frame_target(&self, width: u32, height: u32) -> anyhow::Result<FrameTarget> {
        ensure!(
            width > 0 && height > 0,
            "Render target dimensions must be non-zero"
        );
        ensure!(
            width <= self.device.limits().max_texture_dimension_2d
                && height <= self.device.limits().max_texture_dimension_2d,
            "Render target exceeds the GPU's maximum 2D texture size"
        );
        let color = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("forge_reality_color_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.surface_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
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
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forge_reality_readback"),
            size: readback_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Ok(FrameTarget {
            color,
            color_view,
            targets: self.create_targets(width, height),
            readback,
            bytes_per_row,
            padded_bytes_per_row,
            samples: self.samples,
        })
    }

    /// Renders the uploaded scene into `target` and reads the pixels back, in
    /// this renderer's channel order.
    pub fn render_scene_into(
        &self,
        camera: &Camera,
        target: &mut FrameTarget,
    ) -> anyhow::Result<RenderMeasurement> {
        let started = std::time::Instant::now();
        let scene = self.uploaded_scene()?;
        // Smoothing may have been switched since the target was made.
        if target.samples != self.samples {
            target.targets = self.create_targets(target.width(), target.height());
            target.samples = self.samples;
        }
        self.render_to_target(scene, camera, target, true, started)
    }

    fn render_offscreen(
        &self,
        scene: &SceneBuffers,
        camera: &Camera,
        width: u32,
        height: u32,
        measure_gpu: bool,
        started: std::time::Instant,
    ) -> anyhow::Result<RenderMeasurement> {
        ensure!(
            self.surface_format == COLOR_FORMAT,
            "This renderer does not produce RGBA offscreen frames"
        );
        let target = self.create_frame_target(width, height)?;
        self.render_to_target(scene, camera, &target, measure_gpu, started)
    }

    fn render_to_target(
        &self,
        scene: &SceneBuffers,
        camera: &Camera,
        target: &FrameTarget,
        measure_gpu: bool,
        started: std::time::Instant,
    ) -> anyhow::Result<RenderMeasurement> {
        let (width, height) = (target.width(), target.height());
        let (bytes_per_row, padded_bytes_per_row) =
            (target.bytes_per_row, target.padded_bytes_per_row);
        let readback_buffer = &target.readback;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("forge_reality_encoder"),
            });
        let uniform = self.uniform(camera, width, height);
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        let timestamp_queries = measure_gpu
            .then_some(self.timestamp_queries.as_ref())
            .flatten();
        self.encode_scene(
            &mut encoder,
            Some(scene),
            &target.color_view,
            &target.targets,
            timestamp_queries,
        );
        self.encode_overlay(&mut encoder, &target.color_view);

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target.color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: readback_buffer,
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
    use crate::camera::{camera_uniform, shader_project_point};
    use crate::inspector::make_inspector_vertices;
    use forge_reality_engine::{Camera, Projection};

    /// CI has no GPU, so the shaders are parsed and validated here: a mistake
    /// would otherwise only show when a window opens.
    #[test]
    fn every_shader_is_valid_wgsl() {
        for (name, source) in [
            ("faces", crate::mesh_pipeline::SHADER),
            ("outline", crate::mesh_pipeline::OUTLINE_SHADER),
            ("connections", crate::connections::SHADER),
            ("text", crate::inspector::INSPECTOR_SHADER),
        ] {
            let module = naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        }
    }

    #[test]
    fn windows_prefer_a_format_that_leaves_colors_alone() {
        use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb};
        let choose = crate::window_format;
        assert_eq!(choose(&[Bgra8UnormSrgb, Bgra8Unorm]), Some(Bgra8Unorm));
        assert_eq!(choose(&[Bgra8UnormSrgb]), Some(Bgra8UnormSrgb));
        assert_eq!(choose(&[]), None);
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
            Camera {
                target: [3.0, -1.5, 2.0],
                zoom: 0.8,
                ..Camera::isometric()
            },
            Camera {
                target: [-0.4, 0.2, 0.9],
                zoom: 0.05,
                projection: Projection::for_scene(200.0),
                ..Camera::isometric()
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
        let lens = Camera::front().lens();
        let uniform = camera_uniform(&Camera::front(), 640, 480, None);
        let before_near =
            shader_project_point([0.0, 0.0, lens.distance - lens.near * 0.5], uniform);
        let beyond_far = shader_project_point([0.0, 0.0, lens.distance - lens.far * 1.1], uniform);

        assert!(before_near[2] < 0.0);
        assert!(beyond_far[2] > 1.0);
    }
}
