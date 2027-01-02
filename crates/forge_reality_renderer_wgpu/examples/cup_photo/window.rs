// SPDX-License-Identifier: GPL-3.0-or-later
//! Reads a photo, and shows it painted on cups in a window to turn them in.

use std::sync::Arc;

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

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

use crate::projection::{self, Cup, Material, Photo, SHADES, SIDE, Vertex, focal};

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Reads a PNG or a JPEG as four bytes a pixel.
pub fn photo(path: &str) -> anyhow::Result<Photo> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot open {path}"))?;
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
        let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        let rgba = decoder.decode().context("not a readable JPEG")?;
        let info = decoder.info().context("a JPEG without a size")?;
        let size = [u32::from(info.width), u32::from(info.height)];
        return Ok(Photo { size, rgba });
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().context("not a PNG or a JPEG")?;
    let size = [reader.info().width, reader.info().height];
    let mut rgba = vec![0; reader.output_buffer_size().context("too large")?];
    let frame = reader.next_frame(&mut rgba)?;
    anyhow::ensure!(
        frame.color_type == png::ColorType::Rgba,
        "a colour picture is wanted"
    );
    Ok(Photo { size, rgba })
}

/// What turning goes round: a place in the middle of the cups, and the upright
/// of the first.
#[derive(Clone, Copy)]
pub struct Stand {
    pub pivot: [f32; 3],
    pub upright: [f32; 3],
    pub size: [u32; 2],
}

/// A turn by `angle` about a unit `axis` through nothing, as three rows.
fn turn([x, y, z]: [f32; 3], angle: f32) -> [[f32; 3]; 3] {
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

/// The shader's numbers: the matrix, the lens, the turning and the shades.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Look {
    screen: [[f32; 4]; 4],
    lens: [f32; 4],
    turned: [[f32; 4]; 3],
    shades: [[[f32; 4]; SHADES]; 2],
    steam: [f32; 4],
    rise: [f32; 4],
}

/// From the world to the screen, with the cups turned `yaw` and tipped `pitch`
/// and the view made `zoom` times larger, as the columns a shader takes.
/// With it, the turning alone.
fn screen(
    stand: Stand,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    window: [f32; 2],
) -> ([[f32; 4]; 4], [[f32; 3]; 3]) {
    let (round, tip) = (turn(stand.upright, yaw), turn([1.0, 0.0, 0.0], pitch));
    let turned: [[f32; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| (0..3).map(|k| tip[i][k] * round[k][j]).sum())
    });
    // Turned about the pivot: r(p - c) + c.
    let moved: [f32; 3] = std::array::from_fn(|i| {
        stand.pivot[i] - (0..3).map(|k| turned[i][k] * stand.pivot[k]).sum::<f32>()
    });
    let model: [[f32; 4]; 3] =
        std::array::from_fn(|i| [turned[i][0], turned[i][1], turned[i][2], moved[i]]);
    // The photo's camera, with the photo kept whole in the window.
    let [wide, high] = stand.size.map(|side| side as f32);
    let fit = (window[0] / wide).min(window[1] / high) * zoom;
    let focal = focal(stand.size);
    let (sx, sy) = (2.0 * focal * fit / window[0], 2.0 * focal * fit / window[1]);
    let (near, far) = (0.1, 30.0);
    let rows = [
        model[0].map(|v| v * sx),
        model[1].map(|v| v * sy),
        {
            let mut row = model[2].map(|v| v * far / (near - far));
            row[3] += near * far / (near - far);
            row
        },
        model[2].map(|v| -v),
    ];
    let columns = std::array::from_fn(|column| std::array::from_fn(|row| rows[row][column]));
    (columns, turned)
}

struct Study {
    stand: Stand,
    steam: Option<([f32; 4], wgpu::RenderPipeline, wgpu::BindGroup)>,
    started: std::time::Instant,
    material: Option<Material>,
    painted: bool,
    has_photo: bool,
    shine: f32,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bound: wgpu::BindGroup,
    corners: (wgpu::Buffer, u32),
    targets: [wgpu::TextureView; 2],
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pointer: [f64; 2],
    held: bool,
}

/// The colour and depth drawn into, sized to the window.
fn targets(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    size: [u32; 2],
) -> [wgpu::TextureView; 2] {
    [format, DEPTH].map(|format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("cup_photo"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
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
    })
}

impl Study {
    fn new(event_loop: &ActiveEventLoop, app: &App) -> anyhow::Result<Self> {
        let [wide, high] = app.scene.stand.size.map(|side| side as f32);
        let fit = (1200.0 / wide).min(880.0 / high).min(1.0);
        let window = Arc::new(
            event_loop.create_window(
                Window::default_attributes()
                    .with_title(app.scene.title)
                    .with_inner_size(PhysicalSize::new((wide * fit) as u32, (high * fit) as u32)),
            )?,
        );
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
            label: Some("cup_photo"),
            source: wgpu::ShaderSource::Wgsl(include_str!("view.wgsl").into()),
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x2, 2 => Float32, 3 => Float32x4
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cup_photo"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("corner_vertex"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("corner_fragment"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            // Both faces are drawn; the inside is its own surface.
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cup_photo"),
            size: size_of::<Look>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (across, down) = ((SIDE * app.scene.columns) as u32, 2 * SIDE as u32);
        let painted = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("cup_photo_atlas"),
                size: wgpu::Extent3d {
                    width: across,
                    height: down,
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
            &app.scene.atlas,
        );
        let taken = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("cup_photo"),
                size: wgpu::Extent3d {
                    width: app.scene.stand.size[0],
                    height: app.scene.stand.size[1],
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
            &app.scene.photo,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cup_photo"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &painted.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(
                        &taken.create_view(&Default::default()),
                    ),
                },
            ],
        });
        let steam = app.scene.steam.map(|from| {
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("steam"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("steam_vertex"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("steam_fragment"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                // Hidden by the cup, but hiding nothing itself.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            });
            let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("steam"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                }],
            });
            (from, pipeline, bound)
        });
        let mesh = &app.scene.mesh;
        let corners = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cup_photo"),
            contents: bytemuck::cast_slice(mesh),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let targets = targets(&device, format, [configuration.width, configuration.height]);
        Ok(Self {
            stand: app.scene.stand,
            steam,
            started: std::time::Instant::now(),
            material: app.scene.material,
            painted: app.scene.painted,
            has_photo: app.scene.has_photo,
            shine: app.scene.shine,
            window,
            surface,
            device,
            queue,
            configuration,
            format,
            pipeline,
            uniforms,
            bound,
            corners: (corners, mesh.len() as u32),
            targets,
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
            pointer: [0.0; 2],
            held: false,
        })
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
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.resize(self.window.inner_size());
                self.window.request_redraw();
                return;
            }
            _ => return,
        };
        let window = [
            self.configuration.width as f32,
            self.configuration.height as f32,
        ];
        let (matrix, turned) = screen(self.stand, self.yaw, self.pitch, self.zoom, window);
        let [wide, high] = self.stand.size.map(|side| side as f32);
        let focal = focal(self.stand.size);
        // How far round from the photo's view the cups are, from 0 to 1 as
        // the photo gives way to the material.
        let trace = turned[0][0] + turned[1][1] + turned[2][2];
        let angle = ((trace - 1.0) / 2.0).clamp(-1.0, 1.0).acos();
        let away = ((angle - 0.04) / 0.45).clamp(0.0, 1.0);
        let away = away * away * (3.0 - 2.0 * away);
        let away = match (self.material, self.painted) {
            (None, _) => 0.0,
            (Some(_), true) => 1.0,
            (Some(_), false) => away,
        };
        let look = Look {
            screen: matrix,
            lens: [focal / wide, focal / high, away, self.shine],
            turned: std::array::from_fn(|column| {
                [turned[0][column], turned[1][column], turned[2][column], 0.0]
            }),
            shades: self.material.unwrap_or([[[0.0; 4]; SHADES]; 2]),
            steam: self.steam.as_ref().map_or([0.0; 4], |(from, ..)| *from),
            rise: {
                let [x, y, z] = self.stand.upright;
                [x, y, z, self.started.elapsed().as_secs_f32()]
            },
        };
        self.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&look));
        let shown = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.format),
            ..Default::default()
        });
        let [color, deep] = &self.targets;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cup_photo"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: Some(&shown),
                    ops: wgpu::Operations {
                        // White, as behind the cups in the photo.
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: deep,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bound, &[]);
            pass.set_vertex_buffer(0, self.corners.0.slice(..));
            pass.draw(0..self.corners.1, 0..1);
            if let Some((_, pipeline, bound)) = &self.steam {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bound, &[]);
                pass.draw(0..6, 0..1);
            }
        }
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
        // Steam keeps moving, so another frame is wanted.
        if self.steam.is_some() {
            self.window.request_redraw();
        }
    }

    /// Whether the picture must be drawn again.
    fn handle(&mut self, event: WindowEvent) -> bool {
        match event {
            WindowEvent::RedrawRequested => {
                self.draw();
                return false;
            }
            WindowEvent::Resized(size) => self.resize(size),
            // Seen again after being covered: the steam goes on.
            WindowEvent::Occluded(false) => {}
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.held = state == ElementState::Pressed,
            WindowEvent::CursorMoved { position, .. } => {
                let now = [position.x, position.y];
                let moved = [0, 1].map(|i| (now[i] - self.pointer[i]) as f32 * 0.006);
                self.pointer = now;
                if !self.held {
                    return false;
                }
                self.yaw += moved[0];
                self.pitch = (self.pitch + moved[1]).clamp(-0.8, 1.2);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(at) => at.y as f32 / 40.0,
                };
                self.zoom = (self.zoom * 1.1_f32.powf(notches)).clamp(0.4, 6.0);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key.as_ref() {
                    Key::Character("r" | "R") => {
                        (self.yaw, self.pitch, self.zoom) = (0.0, 0.0, 1.0);
                    }
                    Key::Character("p" | "P") if self.has_photo && self.material.is_some() => {
                        self.painted = !self.painted;
                    }
                    _ => return false,
                }
            }
            _ => return false,
        }
        true
    }
}

/// What a window shows.
pub struct Scene {
    pub title: &'static str,
    pub stand: Stand,
    pub material: Option<Material>,
    /// How many `SIDE` wide columns the atlas has.
    pub columns: usize,
    pub mesh: Vec<Vertex>,
    pub atlas: Vec<u8>,
    /// The photo's pixels, `stand.size` of them.
    pub photo: Vec<u8>,
    /// Whether there is a photo to show at all.
    pub has_photo: bool,
    /// Painted from the material even from the front, if there is one.
    pub painted: bool,
    /// How strong the gloss added to the material is.
    pub shine: f32,
    /// Where steam rises from, and how wide.
    pub steam: Option<[f32; 4]>,
}

struct App {
    scene: Scene,
    study: Option<Study>,
    failed: Option<anyhow::Error>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.study.is_some() {
            return;
        }
        match Study::new(event_loop, self) {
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

/// Something besides the cups: its colours, `SIDE` wide and twice as tall, and
/// its triangles, placed within those colours.
pub struct Extra {
    pub colours: Vec<[u8; 4]>,
    pub corners: Vec<Vertex>,
}

/// Paints the photo on the cups and shows them until the window is closed.
pub fn run(
    photo: &Photo,
    cups: Vec<Cup>,
    extras: Vec<Extra>,
    steam: Option<[f32; 4]>,
) -> anyhow::Result<()> {
    anyhow::ensure!(!cups.is_empty(), "there are no cups to show");
    let middle = |i: usize| {
        cups.iter()
            .map(|c| c.mouth[i] + c.axis[i] * c.long / 2.0)
            .sum::<f32>()
            / cups.len() as f32
    };
    let stand = Stand {
        pivot: std::array::from_fn(middle),
        upright: cups[0].axis.map(|v| -v),
        size: photo.size,
    };
    let (mut atlas, material) = projection::atlas(photo, &cups);
    let mut mesh = projection::mesh(&cups);
    // The extra things' colours stand beside the cups'.
    let columns = cups.len() + extras.len();
    let share = |column: f32| column / columns as f32;
    for corner in &mut mesh {
        corner.uv[0] *= share(cups.len() as f32);
    }
    for (number, extra) in extras.into_iter().enumerate() {
        let before = cups.len() + number;
        atlas = atlas
            .chunks(SIDE * before * 4)
            .zip(extra.colours.chunks(SIDE))
            .flat_map(|(row, more)| row.iter().chain(more.as_flattened()).copied())
            .collect();
        mesh.extend(extra.corners.into_iter().map(|mut corner| {
            corner.uv[0] = share(before as f32 + corner.uv[0]);
            corner
        }));
    }
    show(Scene {
        title: "Cups from a photo - drag to turn, R to go back, P for the photo",
        stand,
        material,
        columns,
        mesh,
        atlas,
        photo: photo.rgba.clone(),
        has_photo: true,
        // A plain thing looks the same from every side when all of it is
        // painted; P shows the photo on it instead.
        painted: true,
        shine: 0.0,
        steam,
    })
}

/// Shows a scene until the window is closed.
pub fn show(scene: Scene) -> anyhow::Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        scene,
        study: None,
        failed: None,
    };
    event_loop.run_app(&mut app)?;
    app.failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_is_accepted() {
        let read = wgpu::naga::front::wgsl::parse_str(include_str!("view.wgsl"));
        assert!(read.is_ok(), "{:?}", read.err());
    }
}
