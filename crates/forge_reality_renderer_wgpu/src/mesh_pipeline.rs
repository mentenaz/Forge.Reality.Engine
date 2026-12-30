// SPDX-License-Identifier: GPL-3.0-or-later
//! The shaders and pipelines for faces and the selection outline.

use crate::DEPTH_FORMAT;
use crate::geometry::{EdgeVertex, Instance, Vertex};

/// Where the object records start among the shader inputs.
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    3 => Float32x4,
    4 => Float32x4,
    5 => Float32x4,
    6 => Float32x4,
    7 => Float32x4
];

pub(crate) fn instance_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Instance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &INSTANCE_ATTRIBUTES,
    }
}

pub(crate) const SHADER: &str = r#"
struct Camera {
    rotation: vec4<f32>,
    zoom_distance: vec4<f32>,
    viewport: vec4<f32>,
    // The point the camera looks at.
    focus: vec4<f32>,
    style: vec4<f32>,
    background: vec4<f32>,
    highlight: vec4<f32>,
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
    @location(3) translation_id: vec4<f32>,
    @location(4) rotation: vec4<f32>,
    @location(5) scale: vec4<f32>,
    @location(6) normal_scale: vec4<f32>,
    // Opacity, shine, sharpness, metallic.
    @location(7) material: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    // Flat: smooth interpolation can turn 7.0 into 6.9999995 at some
    // pixels, and the fragment shader compares it exactly.
    @location(1) @interpolate(flat) object_id: f32,
    @location(2) normal: vec3<f32>,
    // 1 dimmed, 2 under the pointer, 4 one of several selected.
    @location(3) @interpolate(flat) flags: f32,
    @location(4) @interpolate(flat) material: vec4<f32>,
    @location(5) @interpolate(flat) glow: f32,
};

// Solid objects. Those that anything shows through are drawn afterwards.
@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output = corner(input);
    if input.material.x < 1.0 {
        // Beyond the far plane: not drawn.
        output.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    return output;
}

@vertex
fn vertex_clear(input: VertexInput) -> VertexOutput {
    return corner(input);
}

fn corner(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let zoom = camera.zoom_distance.x;
    let camera_distance = camera.zoom_distance.y;

    let world = rotate(input.rotation, input.position * input.scale.xyz) + input.translation_id.xyz;
    let view = rotate(camera.rotation, world - camera.focus.xyz);
    let view_x = view.x;
    let view_y = view.y;
    let view_distance = camera_distance - view.z;
    let near = camera.zoom_distance.z;
    let far = camera.zoom_distance.w;
    let depth_scale = far / (far - near);
    let depth_offset = far * near / (far - near);
    let clip_scale = camera.viewport.z * zoom * 2.0 / camera.viewport.x * camera_distance;
    output.position = vec4<f32>(
        view_x * clip_scale,
        view_y * clip_scale * camera.viewport.x / camera.viewport.y,
        depth_scale * view_distance - depth_offset,
        view_distance,
    );
    output.normal = normalize(rotate(input.rotation, input.normal * input.normal_scale.xyz));
    output.color = input.color;
    output.object_id = input.translation_id.w;
    output.flags = input.normal_scale.w;
    output.material = input.material;
    output.glow = input.scale.w;
    return output;
}

// A face's color, and apart from it the reflection of the lamp, which stays
// bright however clear the object is.
struct Surface {
    body: vec3<f32>,
    sheen: vec3<f32>,
    // Selected, or one of several selected.
    tinted: bool,
};

fn surface(input: VertexOutput) -> Surface {
    let normal = normalize(input.normal);
    let light_direction = normalize(vec3<f32>(-0.45, 0.8, 0.55));
    let diffuse = max(dot(normal, light_direction), 0.0);
    // Light from all around: cool from the sky above, warm and weaker from
    // the ground below, so faces turned from the lamp still differ.
    let ambient = mix(
        vec3<f32>(0.23, 0.18, 0.16),
        vec3<f32>(0.38, 0.43, 0.52),
        normal.y * 0.5 + 0.5,
    );
    let lighting = ambient + vec3<f32>(0.86, 0.80, 0.70) * diffuse;
    // The reflection of the lamp on faces that mirror it toward the camera.
    let toward_camera = rotate(
        vec4<f32>(-camera.rotation.xyz, camera.rotation.w),
        vec3<f32>(0.0, 0.0, 1.0),
    );
    let shine = input.material.y;
    let sharpness = input.material.z;
    let metallic = input.material.w;
    let base = input.color.rgb;
    let mirrored = pow(max(dot(normal, normalize(light_direction + toward_camera)), 0.0), sharpness);
    // A metal mirrors a bright sky and a dark ground, in a paler form of its
    // own color, with a clear line between the two.
    let around = mix(
        vec3<f32>(0.10, 0.09, 0.09),
        vec3<f32>(1.20, 1.30, 1.45),
        smoothstep(-0.3, 0.7, reflect(-toward_camera, normal).y),
    );
    let pale = mix(base, vec3<f32>(1.0), 0.35);
    let lit = mix(base * lighting, pale * (lighting * 0.25 + around), metallic);
    var result: Surface;
    result.body = mix(lit, mix(base, vec3<f32>(1.0), 0.3) * 1.25, input.glow);
    result.sheen = shine * mirrored * mix(vec3<f32>(1.0), pale, metallic);
    let flags = u32(input.flags + 0.5);
    result.tinted = input.object_id == camera.viewport.w || (flags & 4u) != 0u;
    if result.tinted {
        // 0xRRGGBB, held exactly in an f32.
        let color = u32(camera.style.w);
        let tint = vec3<f32>(
            f32((color >> 16u) & 255u),
            f32((color >> 8u) & 255u),
            f32(color & 255u),
        ) / 255.0;
        result.body = mix(result.body, tint, 0.72);
        result.sheen = vec3<f32>(0.0);
    } else if (flags & 1u) != 0u {
        // Mostly background.
        result.body = mix(camera.background.rgb, result.body + result.sheen, 0.3);
        result.sheen = vec3<f32>(0.0);
    }
    if (flags & 2u) != 0u {
        result.body = mix(result.body + result.sheen, vec3<f32>(1.0), 0.28);
        result.sheen = vec3<f32>(0.0);
    }
    return result;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let face = surface(input);
    return vec4<f32>(face.body + face.sheen, input.color.a);
}

// Blended over what is behind, with the color already scaled by the opacity.
@fragment
fn fragment_clear(input: VertexOutput) -> @location(0) vec4<f32> {
    let face = surface(input);
    // A selected object stays easy to find.
    let opacity = select(input.material.x, max(input.material.x, 0.6), face.tinted);
    return vec4<f32>(face.body * opacity + face.sheen, opacity);
}
"#;

pub(crate) const OUTLINE_SHADER: &str = r#"
// Boxes narrower on screen than this have no edges drawn.
const MIN_EDGED_PIXELS: f32 = 24.0;

struct Camera {
    rotation: vec4<f32>,
    zoom_distance: vec4<f32>,
    viewport: vec4<f32>,
    // The point the camera looks at.
    focus: vec4<f32>,
    style: vec4<f32>,
    background: vec4<f32>,
    highlight: vec4<f32>,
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
    @location(3) translation_id: vec4<f32>,
    @location(4) rotation: vec4<f32>,
    @location(5) scale: vec4<f32>,
    @location(6) normal_scale: vec4<f32>,
};

fn place(input: VertexInput, toward_camera: f32) -> vec4<f32> {
    let world = rotate(input.rotation, input.position * input.scale.xyz) + input.translation_id.xyz;
    let view = rotate(camera.rotation, world - camera.focus.xyz);
    let distance = camera.zoom_distance.y - view.z;
    let near = camera.zoom_distance.z;
    let far = camera.zoom_distance.w;
    let clip_scale = camera.viewport.z * camera.zoom_distance.x * 2.0
        / camera.viewport.x * camera.zoom_distance.y;
    return vec4<f32>(
        view.x * clip_scale,
        view.y * clip_scale * camera.viewport.x / camera.viewport.y,
        // The depth of a point `toward_camera` times as far away.
        far / (far - near) * distance - far * near / (far - near) / toward_camera,
        distance,
    );
}

@vertex
fn vertex_main(input: VertexInput) -> @builtin(position) vec4<f32> {
    return place(input, 1.0);
}

// Edges lie exactly on faces: drawn a hair nearer, they do not flicker.
@vertex
fn vertex_edge(input: VertexInput) -> @builtin(position) vec4<f32> {
    // On a box only a few pixels wide, edges are all that would be seen.
    let center = rotate(camera.rotation, input.translation_id.xyz - camera.focus.xyz);
    let distance = max(camera.zoom_distance.y - center.z, camera.zoom_distance.z);
    let size = max(abs(input.scale.x), abs(input.scale.z)) * 2.0;
    let pixels = size * camera.viewport.z * camera.zoom_distance.x
        * camera.zoom_distance.y / distance;
    if pixels < MIN_EDGED_PIXELS || (u32(input.normal_scale.w + 0.5) & 1u) != 0u {
        // Beyond the far plane: not drawn.
        return vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    return place(input, 0.9995);
}

@fragment
fn fragment_edge() -> @location(0) vec4<f32> {
    return vec4<f32>(0.55, 0.72, 0.86, 1.0);
}

@fragment
fn fragment_main() -> @location(0) vec4<f32> {
    return camera.highlight;
}
"#;

pub(crate) fn create_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    layout: &wgpu::PipelineLayout,
    samples: u32,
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
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x4
                    ],
                }),
                Some(instance_layout()),
            ],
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
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

/// Draws one side of transparent objects, leaving out the faces `cull` names.
/// It leaves no depth, so that nothing behind them is hidden.
pub(crate) fn create_transparent_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    layout: &wgpu::PipelineLayout,
    samples: u32,
    cull: wgpu::Face,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forge_reality_clear_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forge_reality_transparent_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_clear"),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x4
                    ],
                }),
                Some(instance_layout()),
            ],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment_clear"),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                // Blends over what is there and leaves the frame opaque.
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(cull),
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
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
    })
}

pub(crate) fn create_outline_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    layout: &wgpu::PipelineLayout,
    samples: u32,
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
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<EdgeVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }),
                Some(instance_layout()),
            ],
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
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn create_edge_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    layout: &wgpu::PipelineLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forge_reality_outline_shader"),
        source: wgpu::ShaderSource::Wgsl(OUTLINE_SHADER.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forge_reality_edge_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_edge"),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<EdgeVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }),
                Some(instance_layout()),
            ],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment_edge"),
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
            depth_write_enabled: Some(true),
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
}
