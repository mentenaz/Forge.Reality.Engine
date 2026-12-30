// SPDX-License-Identifier: GPL-3.0-or-later
//! Draws Forge Reality meshes and connections with WGPU, to a window or offscreen.

mod camera;
mod connections;
mod error;
mod floor;
mod geometry;
mod inspector;
mod layers;
mod mesh_pipeline;
mod scene_buffers;
mod shadows;
mod timing;

use std::sync::mpsc;

use forge_reality_engine::{Camera, ConnectionBatch, Material, Mesh, Transform, glam::Quat};
use wgpu::util::DeviceExt as _;

use crate::camera::{
    CameraUniform, camera_uniform, create_camera_bind_group_layout, create_camera_pipeline_layout,
    create_camera_resources,
};
use crate::connections::ConnectionLayer;
pub use crate::error::RenderError;
use crate::floor::create_floor_pipeline;
pub use crate::inspector::{INSPECTOR_PANEL_MARGIN, INSPECTOR_PANEL_WIDTH};
use crate::inspector::{InspectorResources, create_inspector_resources, make_inspector_vertices};
pub use crate::layers::{LayerView, SceneLayers};
use crate::mesh_pipeline::{
    create_edge_pipeline, create_outline_pipeline, create_pipeline, create_transparent_pipeline,
};
use crate::scene_buffers::SceneBuffers;
use crate::shadows::create_shadow_pipeline;
use crate::timing::{
    TIMESTAMP_QUERY_COUNT, TimestampQueries, create_timestamp_queries, read_gpu_duration,
};
/// The `wgpu` this renderer is built on, for drawing alongside it.
pub use wgpu;

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const BYTES_PER_PIXEL: u32 = 4;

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
    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.targets.width
    }

    /// Height in pixels.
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

/// An offscreen frame with its timings.
pub struct RenderMeasurement {
    /// The pixels, four bytes each, row by row from the top.
    pub pixels: Vec<u8>,
    /// Time on the CPU until the work was handed to the GPU.
    pub cpu_render_submit: std::time::Duration,
    /// Time the GPU spent drawing, where the adapter can measure it.
    pub gpu_render: Option<std::time::Duration>,
    /// Time for the whole call, including getting the result back.
    pub end_to_end: std::time::Duration,
}

/// Timings of a frame drawn to a window.
pub struct SurfaceFrameMeasurement {
    /// Time on the CPU until the work was handed to the GPU.
    pub cpu_render_submit: std::time::Duration,
    /// Time the GPU spent drawing, when measured and the adapter can.
    pub gpu_render: Option<std::time::Duration>,
    /// Time for the whole call.
    pub end_to_end: std::time::Duration,
}

/// Draws meshes with the GPU, to a window or offscreen into memory.
pub struct GpuMeshRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    /// For the far and then the near side of transparent objects.
    far_side_pipeline: wgpu::RenderPipeline,
    near_side_pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    edge_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    /// See `set_shadows_visible`.
    shadows_visible: bool,
    floor_pipeline: wgpu::RenderPipeline,
    /// See `set_floor_visible`.
    floor_visible: bool,
    /// Whether every object's edges are drawn, not just the selected one's.
    edges_visible: bool,
    /// Connection width in pixels.
    line_width: f32,
    /// See `set_connection_fade`.
    fade: (f32, Option<u32>),
    /// See `set_theme_colors`.
    background: [f32; 3],
    highlight: [f32; 3],
    /// See `set_selected_face_color`.
    selected_face: u32,
    /// Text to draw over the frame being rendered.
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
    /// An offscreen renderer on the high-performance adapter, writing RGBA pixels.
    pub async fn new() -> Result<Self, RenderError> {
        Self::new_offscreen(COLOR_FORMAT, false).await
    }

    /// An offscreen renderer on the system's software adapter (WARP on
    /// Windows), which needs no graphics card and draws the same on every
    /// machine. Far slower; for tests and machines without a GPU. Fails where
    /// there is no such adapter.
    pub async fn new_software() -> Result<Self, RenderError> {
        Self::new_offscreen(COLOR_FORMAT, true).await
    }

    /// An offscreen renderer that writes pixels in blue, green, red, alpha
    /// order, for hosts that want them that way. Use it with a
    /// [`FrameTarget`]; the `render_rgba` family refuses.
    pub async fn new_bgra() -> Result<Self, RenderError> {
        Self::new_offscreen(wgpu::TextureFormat::Bgra8Unorm, false).await
    }

    async fn new_offscreen(
        surface_format: wgpu::TextureFormat,
        software: bool,
    ) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: software,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|source| RenderError::NoAdapter {
                what: "No compatible GPU adapter was found",
                source,
            })?;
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
            .map_err(|source| RenderError::NoDevice {
                what: "Could not create the GPU device",
                source,
            })?;

        Self::from_device(
            device,
            queue,
            adapter_name,
            surface_format,
            timestamp_queries_supported,
        )
    }

    /// A renderer that can present to `surface`.
    pub async fn new_for_surface(
        instance: &wgpu::Instance,
        surface: &wgpu::Surface<'_>,
    ) -> Result<Self, RenderError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|source| RenderError::NoAdapter {
                what: "No GPU adapter can present to this window",
                source,
            })?;
        let adapter_name = adapter.get_info().name;
        let capabilities = surface.get_capabilities(&adapter);
        let surface_format =
            window_format(&capabilities.formats).ok_or(RenderError::NoSurfaceFormat)?;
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
            .map_err(|source| RenderError::NoDevice {
                what: "Could not create the window GPU device",
                source,
            })?;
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
    ) -> Result<Self, RenderError> {
        let camera_bind_group_layout = create_camera_bind_group_layout(&device);
        let camera_pipeline_layout =
            create_camera_pipeline_layout(&device, &camera_bind_group_layout);
        let pipeline = create_pipeline(&device, surface_format, &camera_pipeline_layout, 1);
        let [far_side_pipeline, near_side_pipeline] =
            [wgpu::Face::Front, wgpu::Face::Back].map(|cull| {
                create_transparent_pipeline(
                    &device,
                    surface_format,
                    &camera_pipeline_layout,
                    1,
                    cull,
                )
            });
        let outline_pipeline =
            create_outline_pipeline(&device, surface_format, &camera_pipeline_layout, 1);
        let edge_pipeline =
            create_edge_pipeline(&device, surface_format, &camera_pipeline_layout, 1);
        let shadow_pipeline =
            create_shadow_pipeline(&device, surface_format, &camera_pipeline_layout, 1);
        let floor_pipeline =
            create_floor_pipeline(&device, surface_format, &camera_pipeline_layout, 1);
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
            far_side_pipeline,
            near_side_pipeline,
            outline_pipeline,
            edge_pipeline,
            edges_visible: false,
            shadow_pipeline,
            shadows_visible: false,
            floor_pipeline,
            floor_visible: false,
            line_width: 1.0,
            fade: (1.0, None),
            background: camera::BACKGROUND,
            highlight: camera::HIGHLIGHT,
            selected_face: 0x00ff_c71f,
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

    /// The name of the graphics adapter in use.
    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// The color format window surfaces must be configured with.
    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.surface_format
    }

    /// `true` when the adapter can time its own work.
    pub fn supports_gpu_timestamps(&self) -> bool {
        self.timestamp_queries.is_some()
    }

    /// Configures a window surface to be drawn by this renderer's device.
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
    pub fn set_scene(&mut self, meshes: &[(&Mesh, &Transform)]) -> Result<(), RenderError> {
        let scene = SceneBuffers::new(&self.device, meshes)?;
        if !scene.has_faces() {
            return Err(RenderError::EmptyScene);
        }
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
    ) -> Result<(), RenderError> {
        self.scene
            .as_mut()
            .ok_or(RenderError::NoScene)?
            .set_transform(&self.queue, object, transform)
    }

    /// Changes what one object's surface is like, without rebuilding the
    /// scene. A new scene starts with every object at
    /// [`Material::DEFAULT`]. On error nothing changes.
    ///
    /// Transparent objects are drawn after the solid ones, farthest first, by
    /// their centres: two that pass through each other, or one inside another,
    /// can come out in the wrong order. Each takes two draw calls of its own.
    pub fn set_object_material(
        &mut self,
        object: usize,
        material: &Material,
    ) -> Result<(), RenderError> {
        if !material.is_valid() {
            return Err(RenderError::InvalidMaterial);
        }
        self.scene
            .as_mut()
            .ok_or(RenderError::NoScene)?
            .set_material(&self.queue, object, material)
    }

    /// Draws the objects marked `true` faded into the background and without
    /// edges, and all others as usual. Objects past the end of `dimmed` are
    /// not dimmed. A new scene starts with none dimmed.
    pub fn set_dimmed_objects(&mut self, dimmed: &[bool]) -> Result<(), RenderError> {
        self.scene.as_mut().ok_or(RenderError::NoScene)?.set_flag(
            &self.queue,
            geometry::DIMMED,
            |object| dimmed.get(object).copied().unwrap_or(false),
        );
        Ok(())
    }

    /// Draws one object a little brighter, as under the pointer, or none. A
    /// new scene starts with none.
    pub fn set_hovered_object(&mut self, hovered: Option<usize>) -> Result<(), RenderError> {
        let scene = self.scene.as_mut().ok_or(RenderError::NoScene)?;
        if let Some(index) = hovered.filter(|&index| index >= scene.object_count()) {
            return Err(RenderError::UnknownObject(index));
        }
        scene.set_flag(&self.queue, geometry::HOVERED, |object| {
            hovered == Some(object)
        });
        Ok(())
    }

    /// Tints these objects like the selected one, for selections of several;
    /// an empty list removes that. A new scene starts with none.
    pub fn set_marked_objects(&mut self, marked: &[usize]) -> Result<(), RenderError> {
        let scene = self.scene.as_mut().ok_or(RenderError::NoScene)?;
        let mut wanted = vec![false; scene.object_count()];
        for &index in marked {
            *wanted
                .get_mut(index)
                .ok_or(RenderError::UnknownObject(index))? = true;
        }
        scene.set_flag(&self.queue, geometry::MARKED, |object| wanted[object]);
        Ok(())
    }

    /// Distinct meshes in the uploaded scene.
    pub fn scene_mesh_count(&self) -> usize {
        self.scene.as_ref().map_or(0, SceneBuffers::mesh_count)
    }

    /// Outlines an object of the uploaded scene, or none.
    pub fn set_selected_object(
        &mut self,
        selected_object: Option<usize>,
    ) -> Result<(), RenderError> {
        let count = self.scene.as_ref().map_or(0, SceneBuffers::object_count);
        if let Some(index) = selected_object.filter(|&index| index >= count) {
            return Err(RenderError::UnknownObject(index));
        }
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
        [self.far_side_pipeline, self.near_side_pipeline] = [wgpu::Face::Front, wgpu::Face::Back]
            .map(|cull| create_transparent_pipeline(device, format, &layout, samples, cull));
        self.outline_pipeline = create_outline_pipeline(device, format, &layout, samples);
        self.edge_pipeline = create_edge_pipeline(device, format, &layout, samples);
        self.shadow_pipeline = create_shadow_pipeline(device, format, &layout, samples);
        self.floor_pipeline = create_floor_pipeline(device, format, &layout, samples);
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
                usage: if format == DEPTH_FORMAT {
                    // Read by layers that fade the distance.
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
                } else {
                    wgpu::TextureUsages::RENDER_ATTACHMENT
                },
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

    /// Draws a soft shadow under every object of following frames, which
    /// shows what each one stands on. Objects only a few pixels wide on screen
    /// cast none. Off by default.
    pub fn set_shadows_visible(&mut self, visible: bool) {
        self.shadows_visible = visible;
    }

    /// Draws a floor under following frames, level with the bottom of the
    /// lowest object, a little paler than the background and fading into it, with
    /// faint grid lines.
    /// Off by default.
    pub fn set_floor_visible(&mut self, visible: bool) {
        self.floor_visible = visible;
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

    /// Sets, as 0xRRGGBB, what following frames are cleared to and dimmed
    /// things fade into, and the color of the selected object and connection.
    /// The defaults suit a dark window.
    pub fn set_theme_colors(&mut self, background: u32, highlight: u32) {
        self.background = channels(background);
        self.highlight = channels(highlight);
        self.selected_face = highlight & 0x00ff_ffff;
    }

    /// Sets, as 0xRRGGBB, the color mixed into the faces of selected and marked
    /// objects, leaving their outlines and connections in the highlight color.
    /// [`GpuMeshRenderer::set_theme_colors`] puts it back to the highlight.
    pub fn set_selected_face_color(&mut self, color: u32) {
        self.selected_face = color & 0x00ff_ffff;
    }

    fn clear_color(&self) -> wgpu::Color {
        let [r, g, b] = self.background.map(f64::from);
        wgpu::Color { r, g, b, a: 1.0 }
    }

    /// The camera uniform with this renderer's drawing settings.
    fn uniform(&self, camera: &Camera, width: u32, height: u32) -> CameraUniform {
        let mut uniform = camera_uniform(camera, width, height, self.selected_object);
        uniform.focus[3] = self.line_width;
        uniform.background = camera::opaque(self.background);
        uniform.highlight = camera::opaque(self.highlight);
        let (strength, kept) = self.fade;
        uniform.style = [
            strength,
            kept.map_or(-1.0, |color| (color & 0x00ff_ffff) as f32),
            0.0,
            self.selected_face as f32,
        ];
        if let Some(floor) = self.scene.as_ref().and_then(SceneBuffers::floor) {
            uniform.style[2] = floor.height;
            uniform.floor = floor.area;
        }
        uniform
    }

    /// Replaces the connections drawn with every following frame, window or
    /// offscreen; an empty batch removes them. They are hidden by nearer
    /// objects and drawn in a single call. A connection selection
    /// beyond the new batch is dropped.
    pub fn set_connections(&mut self, batch: &ConnectionBatch) -> Result<(), RenderError> {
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
    ) -> Result<bool, RenderError> {
        self.connections
            .update(&self.device, &self.queue, batch, changed)
    }

    /// Highlights one connection of the current batch (its index from
    /// [`ConnectionBatch::push`]), visible even behind objects.
    pub fn set_selected_connection(&mut self, selected: Option<usize>) -> Result<(), RenderError> {
        self.connections.select(selected)
    }

    /// Draws one connection of the current batch wider and in the highlight
    /// color, visible even behind objects, as the one under the pointer.
    pub fn set_hovered_connection(&mut self, hovered: Option<usize>) -> Result<(), RenderError> {
        self.connections.hover(hovered)
    }

    /// Draws the uploaded scene to a window surface texture and presents it.
    pub fn render_surface_texture(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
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

    /// Like [`GpuMeshRenderer::render_surface_texture`], with a text panel of `inspector_lines`
    /// over the picture.
    pub fn render_surface_texture_with_inspector(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        camera: &Camera,
        width: u32,
        height: u32,
        inspector_lines: &[String],
        ui_scale: f32,
    ) -> Result<(), RenderError> {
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

    /// Like [`GpuMeshRenderer::render_surface_texture`], also returning timings. Waits for the GPU
    /// when it can time itself.
    pub fn render_surface_texture_measured(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> Result<SurfaceFrameMeasurement, RenderError> {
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
    ) -> Result<SurfaceFrameMeasurement, RenderError> {
        let started = std::time::Instant::now();
        self.check_frame_size(width, height)?;
        if surface_texture.texture.format() != self.surface_format {
            return Err(RenderError::InvalidTarget(
                "Surface texture format does not match the renderer pipeline",
            ));
        }
        let scene = self.scene.as_ref().ok_or(RenderError::NoScene)?;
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
            .ok_or(RenderError::Internal("Depth target was not initialized"))?;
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
            Quat::from_array(uniform.rotation),
        );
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
                .map_err(RenderError::gpu(
                    "Timed out while waiting for the measured GPU frame",
                ))?;
            receiver
                .recv_timeout(std::time::Duration::from_secs(30))
                .map_err(RenderError::gpu(
                    "Did not receive the GPU timestamp results",
                ))?
                .map_err(RenderError::gpu("Could not map the GPU timestamp buffer"))?;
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

    /// Draws the given meshes offscreen and returns RGBA pixels, `width * height * 4` bytes. The
    /// geometry is built and uploaded on every call.
    pub fn render_rgba(
        &self,
        meshes: &[(&Mesh, &Transform)],
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, RenderError> {
        Ok(self
            .render_meshes(meshes, camera, width, height, false)?
            .pixels)
    }

    /// Like [`GpuMeshRenderer::render_rgba`], also returning timings.
    pub fn render_rgba_measured(
        &self,
        meshes: &[(&Mesh, &Transform)],
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> Result<RenderMeasurement, RenderError> {
        self.render_meshes(meshes, camera, width, height, true)
    }

    /// Renders the scene uploaded with [`GpuMeshRenderer::set_scene`]
    /// offscreen, without building or uploading any geometry.
    pub fn render_scene_rgba(
        &self,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, RenderError> {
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

    /// [`GpuMeshRenderer::render_scene_rgba`] with timings.
    pub fn render_scene_rgba_measured(
        &self,
        camera: &Camera,
        width: u32,
        height: u32,
    ) -> Result<RenderMeasurement, RenderError> {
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
        view: Quat,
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
            let (colors, depth_attachment) = attachments(
                wgpu::LoadOp::Clear(self.clear_color()),
                wgpu::LoadOp::Clear(1.0),
            );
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
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            // The floor is that of the uploaded scene, which is what the
            // camera uniform describes.
            if self.floor_visible && scene.is_some_and(|scene| scene.floor().is_some()) {
                pass.set_pipeline(&self.floor_pipeline);
                pass.draw(0..6, 0..1);
            }
            pass.set_pipeline(&self.pipeline);
            if let Some(scene) = scene {
                scene.draw_faces(&mut pass);
                if self.shadows_visible {
                    pass.set_pipeline(&self.shadow_pipeline);
                    scene.draw_shadows(&mut pass);
                }
                if self.edges_visible {
                    pass.set_pipeline(&self.edge_pipeline);
                    scene.draw_edges(&mut pass);
                }
            }
            self.connections.draw(&mut pass);
            // Last, so that everything behind them is there to show through.
            if let Some(scene) = scene {
                pass.set_bind_group(0, &self.camera_bind_group, &[]);
                scene.draw_transparent(
                    &mut pass,
                    view,
                    &self.far_side_pipeline,
                    &self.near_side_pipeline,
                );
            }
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

    fn uploaded_scene(&self) -> Result<&SceneBuffers, RenderError> {
        self.scene.as_ref().ok_or(RenderError::NoScene)
    }

    fn render_meshes(
        &self,
        meshes: &[(&Mesh, &Transform)],
        camera: &Camera,
        width: u32,
        height: u32,
        measure_gpu: bool,
    ) -> Result<RenderMeasurement, RenderError> {
        let started = std::time::Instant::now();
        let scene = SceneBuffers::new(&self.device, meshes)?;
        self.render_offscreen(&scene, camera, width, height, measure_gpu, started)
    }

    /// Whether the GPU can draw a frame of this size.
    fn check_frame_size(&self, width: u32, height: u32) -> Result<(), RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::InvalidTarget(
                "Render target dimensions must be non-zero",
            ));
        }
        let largest = self.device.limits().max_texture_dimension_2d;
        if width > largest || height > largest {
            return Err(RenderError::TooLarge(
                "Render target exceeds the GPU's maximum 2D texture size",
            ));
        }
        Ok(())
    }

    /// Buffers for offscreen frames of this size.
    pub fn create_frame_target(&self, width: u32, height: u32) -> Result<FrameTarget, RenderError> {
        self.check_frame_size(width, height)?;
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
            .ok_or(RenderError::TooLarge("Render target row size overflowed"))?;
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = bytes_per_row
            .checked_add(alignment - 1)
            .ok_or(RenderError::TooLarge("Padded readback row size overflowed"))?
            / alignment
            * alignment;
        let readback_size = u64::from(padded_bytes_per_row)
            .checked_mul(u64::from(height))
            .ok_or(RenderError::TooLarge("Readback buffer size overflowed"))?;
        if readback_size > self.device.limits().max_buffer_size {
            return Err(RenderError::TooLarge(
                "Readback buffer exceeds the GPU's maximum buffer size",
            ));
        }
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
    ) -> Result<RenderMeasurement, RenderError> {
        self.render_scene_into_with(camera, target, |_| {})
    }

    /// The device that draws, for making what a layer draws with.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The queue of [`Self::device`].
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// The format of the frames.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.surface_format
    }

    /// Like [`Self::render_scene_into`], with `layers` drawing more into the
    /// frame after the scene, before it is read back.
    pub fn render_scene_into_with(
        &self,
        camera: &Camera,
        target: &mut FrameTarget,
        layers: impl FnOnce(SceneLayers<'_>),
    ) -> Result<RenderMeasurement, RenderError> {
        let started = std::time::Instant::now();
        let scene = self.uploaded_scene()?;
        // Smoothing may have been switched since the target was made.
        if target.samples != self.samples {
            target.targets = self.create_targets(target.width(), target.height());
            target.samples = self.samples;
        }
        self.render_to_target(scene, camera, target, true, started, layers)
    }

    fn render_offscreen(
        &self,
        scene: &SceneBuffers,
        camera: &Camera,
        width: u32,
        height: u32,
        measure_gpu: bool,
        started: std::time::Instant,
    ) -> Result<RenderMeasurement, RenderError> {
        if self.surface_format != COLOR_FORMAT {
            return Err(RenderError::InvalidTarget(
                "This renderer does not produce RGBA offscreen frames",
            ));
        }
        let target = self.create_frame_target(width, height)?;
        self.render_to_target(scene, camera, &target, measure_gpu, started, |_| {})
    }

    fn render_to_target(
        &self,
        scene: &SceneBuffers,
        camera: &Camera,
        target: &FrameTarget,
        measure_gpu: bool,
        started: std::time::Instant,
        layers: impl FnOnce(SceneLayers<'_>),
    ) -> Result<RenderMeasurement, RenderError> {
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
            Quat::from_array(uniform.rotation),
        );
        let (color, resolve) = match &target.targets.smooth {
            Some(smooth) => (smooth, Some(&target.color_view)),
            None => (&target.color_view, None),
        };
        layers(SceneLayers {
            encoder: &mut encoder,
            color,
            resolve,
            depth: &target.targets.view,
            samples: target.samples,
            view: LayerView::of(&uniform),
        });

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
            .map_err(RenderError::gpu(
                "Timed out while waiting for GPU rendering",
            ))?;
        let mapping_count = if timestamp_queries.is_some() { 2 } else { 1 };
        for _ in 0..mapping_count {
            receiver
                .recv_timeout(std::time::Duration::from_secs(30))
                .map_err(RenderError::gpu("Did not receive the GPU readback result"))?
                .map_err(RenderError::gpu("Could not map the GPU readback buffer"))?;
        }

        let mapped = readback_buffer
            .slice(..)
            .get_mapped_range()
            .map_err(RenderError::gpu(
                "Could not access mapped GPU readback buffer",
            ))?;
        let row_size = usize::try_from(bytes_per_row)
            .map_err(|_| RenderError::TooLarge("Row size exceeds address space"))?;
        let padded_row_size = usize::try_from(padded_bytes_per_row)
            .map_err(|_| RenderError::TooLarge("Padded row exceeds address space"))?;
        let height = usize::try_from(height)
            .map_err(|_| RenderError::TooLarge("Image height exceeds address space"))?;
        let mut pixels = Vec::with_capacity(
            row_size
                .checked_mul(height)
                .ok_or(RenderError::TooLarge("Output pixel size overflowed"))?,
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

/// The red, green and blue of 0xRRGGBB, each from 0 to 1.
fn channels(color: u32) -> [f32; 3] {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b].map(|value| f32::from(value) / 255.0)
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
            ("shadows", crate::shadows::SHADER),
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
    fn theme_colors_are_read_as_red_green_blue() {
        assert_eq!(crate::channels(0x00ff_0000), [1.0, 0.0, 0.0]);
        assert_eq!(crate::channels(0x0000_00ff), [0.0, 0.0, 1.0]);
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
