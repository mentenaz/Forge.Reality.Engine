// SPDX-License-Identifier: GPL-3.0-or-later
//! The text panel drawn over a window frame.

use crate::RenderError;
use bytemuck::{Pod, Zeroable};
use font8x8::{BASIC_FONTS, UnicodeFonts as _};

pub(crate) const FONT_ATLAS_WIDTH: u32 = 128;

pub(crate) const FONT_ATLAS_HEIGHT: u32 = 64;

pub(crate) const INSPECTOR_GLYPH_SIZE: f32 = 2.0;

/// Width of the inspector panel in pixels, at a UI scale of 1.
pub const INSPECTOR_PANEL_WIDTH: u32 = 320;

/// Space between the inspector panel and the frame's edges in pixels, at a UI scale of 1.
pub const INSPECTOR_PANEL_MARGIN: u32 = 12;

pub(crate) const INSPECTOR_SHADER: &str = r#"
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
pub(crate) struct InspectorVertex {
    pub(crate) position: [f32; 2],
    pub(crate) uv: [f32; 2],
    pub(crate) color: [f32; 4],
}

pub(crate) struct InspectorResources {
    pub(crate) pipeline: wgpu::RenderPipeline,
    pub(crate) bind_group: wgpu::BindGroup,
    pub(crate) _font_texture: wgpu::Texture,
}

pub(crate) fn create_inspector_resources(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    color_format: wgpu::TextureFormat,
) -> Result<InspectorResources, RenderError> {
    let mut font_atlas = vec![0_u8; (FONT_ATLAS_WIDTH * FONT_ATLAS_HEIGHT) as usize];
    for character_code in 0..128_u32 {
        let character = char::from_u32(character_code)
            .ok_or(RenderError::Internal("Invalid ASCII font character"))?;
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

pub(crate) fn make_inspector_vertices(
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

pub(crate) fn push_inspector_quad(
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
