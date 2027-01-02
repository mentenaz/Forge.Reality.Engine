// SPDX-License-Identifier: GPL-3.0-or-later
//! The pool's water, and the picture of its surroundings it mirrors: the scene
//! drawn once more, upside down about the water's level, at half the size.

use crate::plan::{LEVEL, POOL};
use crate::shapes::V;

pub type Matrix = [[f32; 4]; 4];

const SHADER: &str = include_str!("water.wgsl");
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    screen: Matrix,
    eye: [f32; 4],
    sun: [f32; 4],
    pool: [f32; 4],
    settings: [f32; 4],
}

/// From the world as the water mirrors it: `screen` after turning upside down
/// about the water's level.
pub fn upside_down(screen: Matrix) -> Matrix {
    let mut out = screen;
    for i in 0..4 {
        out[1][i] = -screen[1][i];
        out[3][i] = screen[3][i] + 2.0 * LEVEL * screen[1][i];
    }
    out
}

/// A place seen in the water.
pub fn mirrored([x, y, z]: V) -> V {
    [x, 2.0 * LEVEL - y, z]
}

/// Whether any of the pool can be on the screen, seen from `eye`.
pub fn in_sight(screen: Matrix, eye: V) -> bool {
    let [left, right, back, front] = POOL;
    let corners = [[left, back], [right, back], [left, front], [right, front]].map(|[x, z]| {
        std::array::from_fn::<f32, 4, _>(|i| {
            screen[0][i] * x + screen[1][i] * LEVEL + screen[2][i] * z + screen[3][i]
        })
    });
    // Out of sight only if every corner is past the same edge.
    let past = |side: fn(&[f32; 4]) -> bool| corners.iter().all(side);
    eye[1] > LEVEL
        && !(past(|c| c[0] > c[3])
            || past(|c| c[0] < -c[3])
            || past(|c| c[1] > c[3])
            || past(|c| c[1] < -c[3])
            || past(|c| c[3] < 0.0))
}

/// What the mirrored scene is drawn into.
pub struct Mirror {
    pub color: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    /// The finished picture, which the water reads.
    pub picture: wgpu::TextureView,
    size: [u32; 2],
    bound: wgpu::BindGroup,
}

pub struct Water {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    sampler: wgpu::Sampler,
    pub mirror: Mirror,
}

fn mirror(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    uniforms: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    format: wgpu::TextureFormat,
    samples: u32,
    screen: [u32; 2],
) -> Mirror {
    let size = screen.map(|side| (side / 2).max(1));
    let texture = |format, samples, usage| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("big_house_mirror"),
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
    };
    let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
    let picture = texture(format, 1, drawn | wgpu::TextureUsages::TEXTURE_BINDING);
    let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("big_house_water"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&picture),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    Mirror {
        color: texture(format, samples, drawn),
        depth: texture(DEPTH, samples, drawn),
        picture,
        size,
        bound,
    }
}

impl Water {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        screen: [u32; 2],
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("big_house_water"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("big_house_water"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("water_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("water_fragment"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // The colour comes already weighed by how much it covers.
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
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
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("big_house_water"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mirror = mirror(
            device, &pipeline, &uniforms, &sampler, format, samples, screen,
        );
        Self {
            pipeline,
            uniforms,
            sampler,
            mirror,
        }
    }

    /// Makes the mirrored picture fit a screen of a new size.
    pub fn resize(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        screen: [u32; 2],
    ) {
        self.mirror = mirror(
            device,
            &self.pipeline,
            &self.uniforms,
            &self.sampler,
            format,
            samples,
            screen,
        );
    }

    pub fn set(
        &self,
        queue: &wgpu::Queue,
        screen: Matrix,
        eye: [f32; 4],
        sun: [f32; 4],
        seconds: f32,
    ) {
        // The water reads the mirrored picture by where it is on the screen,
        // which is twice the picture's size.
        let [width, height] = self.mirror.size.map(|side| (side * 2) as f32);
        let uniforms = Uniforms {
            screen,
            eye,
            sun,
            pool: POOL,
            settings: [seconds, LEVEL, width, height],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.mirror.bound, &[]);
        pass.draw(0..6, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::{LEVEL, SHADER, in_sight, mirrored, upside_down};

    #[test]
    fn the_water_shader_is_valid() -> Result<(), String> {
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

    #[test]
    fn the_mirror_shows_a_place_where_its_image_would_be() {
        let screen = [
            [1.0, 0.2, 0.0, 0.0],
            [0.0, 1.5, 0.1, 0.3],
            [0.4, 0.0, 1.0, 1.0],
            [2.0, 3.0, 4.0, 5.0],
        ];
        let place = [1.0, 2.0, 3.0];
        let seen = |m: super::Matrix, p: [f32; 3]| {
            std::array::from_fn::<f32, 4, _>(|i| {
                m[0][i] * p[0] + m[1][i] * p[1] + m[2][i] * p[2] + m[3][i]
            })
        };
        let (a, b) = (
            seen(upside_down(screen), place),
            seen(screen, mirrored(place)),
        );
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0e-5));
        assert_eq!(mirrored([0.0, LEVEL, 0.0])[1], LEVEL);
    }

    #[test]
    fn a_pool_behind_or_below_is_not_mirrored() {
        // Looking along +z from the origin: w is z.
        let ahead = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 0.0, 0.0, 0.0],
        ];
        // The pool lies at -z, behind.
        assert!(!in_sight(ahead, [0.0, 2.0, 0.0]));
        assert!(!in_sight(ahead, [0.0, -1.0, 0.0]));
    }
}
