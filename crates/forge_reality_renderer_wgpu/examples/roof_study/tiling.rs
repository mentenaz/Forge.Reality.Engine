// SPDX-License-Identifier: GPL-3.0-or-later
//! Draws laid tiles: each shape kept once on the graphics card and drawn
//! wherever a copy of it lies, into a map of the sun's shadows and into the
//! picture.

use wgpu::util::DeviceExt as _;

use crate::tiles::{Lie, Vertex};

pub type Matrix = [[f32; 4]; 4];

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADER: &str = include_str!("roof.wgsl");

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniforms {
    pub screen: Matrix,
    pub shadow: Matrix,
    pub eye: [f32; 4],
    pub sun: [f32; 4],
    pub settings: [f32; 4],
}

/// One shape on the graphics card, and its copies.
struct Batch {
    vertices: wgpu::Buffer,
    lies: wgpu::Buffer,
    corners: u32,
    copies: u32,
}

pub struct Tiling {
    shadow_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    tile_pipeline: wgpu::RenderPipeline,
    plain: wgpu::BindGroup,
    shaded: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    batches: Vec<Batch>,
}

impl Tiling {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        shadow_map: &wgpu::TextureView,
    ) -> Self {
        Self::sighted(device, format, samples, shadow_map, 1.0)
    }

    /// The same, seeing clearly `sight` times as far.
    pub fn sighted(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        shadow_map: &wgpu::TextureView,
        sight: f32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tiling"),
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
            label: Some("tiling_plain"),
            entries: &[uniform_entry],
        });
        let shaded_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tiling_shaded"),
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
        // Tiles are seen from either side, so nothing is culled.
        let seen = [("SIGHT", f64::from(sight))];
        let pipeline = |layout: &wgpu::BindGroupLayout,
                        vertex: &str,
                        fragment: Option<&str>,
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                        samples: u32,
                        write: bool| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("tiling"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            let targets = [Some(format.into())];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("tiling"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers,
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &seen,
                        ..Default::default()
                    },
                },
                fragment: fragment.map(|entry| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    targets: &targets,
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &seen,
                        ..Default::default()
                    },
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
            samples,
            false,
        );
        let tile_pipeline = pipeline(
            &shaded_layout,
            "tile_vertex",
            Some("tile_fragment"),
            &corners,
            samples,
            true,
        );
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tiling_uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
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
            label: Some("tiling_plain"),
            layout: &plain_layout,
            entries: std::slice::from_ref(&bound),
        });
        let shaded = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tiling_shaded"),
            layout: &shaded_layout,
            entries: &[
                bound,
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(shadow_map),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            shadow_pipeline,
            sky_pipeline,
            tile_pipeline,
            plain,
            shaded,
            uniforms,
            batches: Vec::new(),
        }
    }

    /// Takes what is now to be drawn: shapes, and where copies of each lie.
    pub fn load<'a>(
        &mut self,
        device: &wgpu::Device,
        batches: impl IntoIterator<Item = &'a (Vec<Vertex>, Vec<Lie>)>,
    ) {
        let buffer = |contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tiling_vertices"),
                contents,
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        self.batches = batches
            .into_iter()
            .map(|(shape, lies)| Batch {
                // An empty buffer cannot be bound, so one is never drawn from.
                vertices: buffer(bytemuck::cast_slice(shape)),
                lies: buffer(bytemuck::cast_slice(lies)),
                corners: shape.len() as u32,
                copies: lies.len() as u32,
            })
            .collect();
    }

    pub fn set(&self, queue: &wgpu::Queue, uniforms: &Uniforms) {
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
    }

    /// Draws the batches `shown` says yes to, by their number.
    fn draw_batches(&self, pass: &mut wgpu::RenderPass<'_>, shown: impl Fn(usize) -> bool) {
        for (i, batch) in self.batches.iter().enumerate() {
            if shown(i) && batch.corners > 0 && batch.copies > 0 {
                pass.set_vertex_buffer(0, batch.vertices.slice(..));
                pass.set_vertex_buffer(1, batch.lies.slice(..));
                pass.draw(0..batch.corners, 0..batch.copies);
            }
        }
    }

    pub fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>, shown: impl Fn(usize) -> bool) {
        pass.set_pipeline(&self.shadow_pipeline);
        pass.set_bind_group(0, &self.plain, &[]);
        self.draw_batches(pass, shown);
    }

    pub fn draw_sky(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.sky_pipeline);
        pass.set_bind_group(0, &self.shaded, &[]);
        pass.draw(0..3, 0..1);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, shown: impl Fn(usize) -> bool) {
        pass.set_pipeline(&self.tile_pipeline);
        pass.set_bind_group(0, &self.shaded, &[]);
        self.draw_batches(pass, shown);
    }
}

#[cfg(test)]
mod tests {
    use super::SHADER;

    // There is no GPU in the tests, so the shader is checked on its own.
    #[test]
    fn the_tile_shader_is_valid() -> Result<(), String> {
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
