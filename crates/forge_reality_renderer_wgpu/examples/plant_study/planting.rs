// SPDX-License-Identifier: GPL-3.0-or-later
//! Draws plants: each kind kept once on the graphics card and drawn wherever a
//! copy of it stands, into a map of the sun's shadows and into the picture.

use std::ops::Range;

use wgpu::util::DeviceExt as _;

use crate::plants::Vertex;

pub type Matrix = [[f32; 4]; 4];

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADER: &str = include_str!("plant.wgsl");

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniforms {
    pub screen: Matrix,
    pub shadow: Matrix,
    pub eye: [f32; 4],
    pub sun: [f32; 4],
    pub settings: [f32; 4],
}

/// Where one copy of a plant stands.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Stand {
    pub place: [f32; 3],
    pub turn: f32,
    pub size: f32,
}

/// The corners of one kind, and where its copies stand.
pub type Batch = (Range<u32>, Vec<Stand>);

pub struct Planting {
    shadow_pipeline: wgpu::RenderPipeline,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    plain: wgpu::BindGroup,
    shaded: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    stands: wgpu::Buffer,
    batches: Vec<(Range<u32>, Range<u32>)>,
    /// The one batch drawn besides the first, or all of them.
    pub only: Option<usize>,
    /// A batch too fine to be worth casting shadows, though it takes them.
    pub shadowless: Option<usize>,
}

impl Planting {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        shadow_map: &wgpu::TextureView,
        vertices: &[Vertex],
        batches: &[Batch],
    ) -> Self {
        Self::sighted(device, format, samples, shadow_map, vertices, batches, 1.0)
    }

    #[allow(clippy::too_many_arguments)]
    /// The same, seeing clearly `sight` times as far.
    pub fn sighted(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        shadow_map: &wgpu::TextureView,
        vertices: &[Vertex],
        batches: &[Batch],
        sight: f32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("planting"),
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
            label: Some("planting_plain"),
            entries: &[uniform_entry],
        });
        let shaded_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("planting_shaded"),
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
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Uint32, 5 => Float32
        ];
        let standing = wgpu::vertex_attr_array![6 => Float32x3, 7 => Float32, 8 => Float32];
        // Leaves are seen from both sides, so nothing is culled.
        let seen = [("SIGHT", f64::from(sight))];
        let pipeline = |layout: &wgpu::BindGroupLayout,
                        vertex: &str,
                        fragment: &str,
                        target: Option<wgpu::TextureFormat>,
                        samples: u32| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("planting"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            let targets = [target.map(Into::into)];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("planting"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Vertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &attributes,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Stand>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &standing,
                        }),
                    ],
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &seen,
                        ..Default::default()
                    },
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    targets: if target.is_some() { &targets } else { &[] },
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &seen,
                        ..Default::default()
                    },
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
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
        let shadow_pipeline = pipeline(&plain_layout, "shadow_vertex", "shadow_fragment", None, 1);
        let pipeline = pipeline(
            &shaded_layout,
            "plant_vertex",
            "plant_fragment",
            Some(format),
            samples,
        );
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("planting_uniforms"),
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
            label: Some("planting_plain"),
            layout: &plain_layout,
            entries: std::slice::from_ref(&bound),
        });
        let shaded = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("planting_shaded"),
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
        let buffer = |contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("planting_vertices"),
                contents,
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        let mut stands: Vec<Stand> = Vec::new();
        let batches = batches
            .iter()
            .map(|(corners, copies)| {
                let first = stands.len() as u32;
                stands.extend(copies);
                (corners.clone(), first..stands.len() as u32)
            })
            .collect();
        Self {
            shadow_pipeline,
            pipeline,
            uniforms,
            plain,
            shaded,
            vertices: buffer(bytemuck::cast_slice(vertices)),
            stands: buffer(bytemuck::cast_slice(&stands)),
            batches,
            only: None,
            shadowless: None,
        }
    }

    pub fn set(&self, queue: &wgpu::Queue, uniforms: &Uniforms) {
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
    }

    fn draw_all(&self, pass: &mut wgpu::RenderPass<'_>, left_out: Option<usize>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_vertex_buffer(1, self.stands.slice(..));
        for (i, (corners, stands)) in self.batches.iter().enumerate() {
            if left_out == Some(i) || (i > 0 && self.only.is_some_and(|only| only != i)) {
                continue;
            }
            pass.draw(corners.clone(), stands.clone());
        }
    }

    pub fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.shadow_pipeline);
        pass.set_bind_group(0, &self.plain, &[]);
        self.draw_all(pass, self.shadowless);
    }

    /// All but what is too fine to show far off, as in a mirror.
    #[allow(dead_code)] // Only the big house has a mirror.
    pub fn draw_coarse(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.shaded, &[]);
        self.draw_all(pass, self.shadowless);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.shaded, &[]);
        self.draw_all(pass, None);
    }
}

#[cfg(test)]
mod tests {
    use super::SHADER;

    // There is no GPU in the tests, so the shader is checked on its own.
    #[test]
    fn the_plant_shader_is_valid() -> Result<(), String> {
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
