// SPDX-License-Identifier: GPL-3.0-or-later
//! The candle flames on the dining table.

use crate::plan::WICKS;
use crate::shapes::V;

pub type Matrix = [[f32; 4]; 4];

const SHADER: &str = include_str!("flames.wgsl");

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    screen: Matrix,
    right: [f32; 4],
    up: [f32; 4],
    wicks: [[f32; 4]; 2],
}

pub struct Flames {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bound: wgpu::BindGroup,
}

impl Flames {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("big_house_flames"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("big_house_flames"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("flame_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("flame_fragment"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            // Hidden by what is before them, and hiding nothing.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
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
            label: Some("big_house_flames"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("big_house_flames"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            uniforms,
            bound,
        }
    }

    pub fn set(&self, queue: &wgpu::Queue, screen: Matrix, [right, up]: [V; 2], seconds: f32) {
        let uniforms = Uniforms {
            screen,
            right: [right[0], right[1], right[2], seconds],
            up: [up[0], up[1], up[2], 0.0],
            wicks: WICKS.map(|[x, y, z]| [x, y, z, 1.0]),
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bound, &[]);
        pass.draw(0..6, 0..2);
    }
}

#[cfg(test)]
mod tests {
    use super::SHADER;

    #[test]
    fn the_flame_shader_is_valid() -> Result<(), String> {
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
