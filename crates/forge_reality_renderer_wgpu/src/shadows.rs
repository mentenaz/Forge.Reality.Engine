// SPDX-License-Identifier: GPL-3.0-or-later
//! Soft shadows under objects, where they meet what they stand on.
//!
//! Each object gets one level quad at the bottom of its bounds, a little wider
//! than the object and shifted away from the light, fading out at its rim. It
//! is not a cast shadow: it takes no account of what it falls on, which keeps
//! it to one draw per distinct mesh.

use crate::DEPTH_FORMAT;
use crate::geometry::ShadowVertex;
use crate::mesh_pipeline::instance_layout;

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

// Objects narrower on screen than this cast no shadow.
const MIN_SHADOWED_PIXELS: f32 = 8.0;
// How dark the middle of a shadow is, and under a dimmed object.
const STRENGTH: f32 = 0.6;
const DIMMED_STRENGTH: f32 = 0.18;
// The same direction the faces are lit from.
const LIGHT: vec3<f32> = vec3<f32>(-0.45, 0.8, 0.55);

// World to view space by a unit quaternion (xyz, w).
fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VertexInput {
    // Which corner of the quad, each axis -1 or 1.
    @location(0) corner: vec2<f32>,
    // The mesh's bounds: centre and half extents.
    @location(1) center: vec3<f32>,
    @location(2) half: vec3<f32>,
    @location(3) translation_id: vec4<f32>,
    @location(4) rotation: vec4<f32>,
    @location(5) scale: vec4<f32>,
    @location(6) normal_scale: vec4<f32>,
    // The first number is the material's opacity.
    @location(7) material: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    // Where on the ground, from the middle of the shadow.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) half: vec2<f32>,
    @location(2) @interpolate(flat) softness: f32,
    @location(3) @interpolate(flat) strength: f32,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let center = rotate(input.rotation, input.center * input.scale.xyz) + input.translation_id.xyz;
    let own = input.half * abs(input.scale.xyz);
    // A box only turned round the upright axis has a shadow that turns with
    // it. A tilted one gets the shadow of its bounds in the world.
    let upright = input.rotation.x == 0.0 && input.rotation.z == 0.0;
    let bounds = abs(rotate(input.rotation, vec3<f32>(own.x, 0.0, 0.0)))
        + abs(rotate(input.rotation, vec3<f32>(0.0, own.y, 0.0)))
        + abs(rotate(input.rotation, vec3<f32>(0.0, 0.0, own.z)));
    let half = select(bounds, own, upright);
    let footprint = min(half.x, half.z);
    // Flat things, such as containers, get a narrow rim; tall ones a wide one.
    let softness = max(min(0.8 * footprint, 1.6 * half.y + 0.09 * footprint), 0.00001);
    let offset = -LIGHT.xz / LIGHT.y * min(2.0 * half.y, footprint) * 0.35;
    let local = input.corner * (half.xz + vec2<f32>(softness));
    var across = vec3<f32>(local.x, 0.0, local.y);
    if upright {
        across = rotate(input.rotation, across);
    }
    let world = vec3<f32>(center.x + offset.x, center.y - half.y, center.z + offset.y) + across;

    var output: VertexOutput;
    output.local = local;
    output.half = half.xz;
    output.softness = softness;
    // The clearer the object, the fainter its shadow.
    output.strength = select(STRENGTH, DIMMED_STRENGTH, (u32(input.normal_scale.w + 0.5) & 1u) != 0u)
        * input.material.x;

    let view = rotate(camera.rotation, world - camera.focus.xyz);
    let distance = camera.zoom_distance.y - view.z;
    let near = camera.zoom_distance.z;
    let far = camera.zoom_distance.w;
    let clip_scale = camera.viewport.z * camera.zoom_distance.x * 2.0
        / camera.viewport.x * camera.zoom_distance.y;
    output.position = vec4<f32>(
        view.x * clip_scale,
        view.y * clip_scale * camera.viewport.x / camera.viewport.y,
        // A hair nearer than it is, so it does not flicker on a face below.
        far / (far - near) * distance - far * near / (far - near) / 0.999,
        distance,
    );

    let seen = rotate(camera.rotation, center - camera.focus.xyz);
    let pixels = 2.0 * max(half.x, half.z) * camera.viewport.z * camera.zoom_distance.x
        * camera.zoom_distance.y / max(camera.zoom_distance.y - seen.z, near);
    if pixels < MIN_SHADOWED_PIXELS {
        // Beyond the far plane: not drawn.
        output.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // Distance outside the footprint, with its corners rounded.
    let outside = length(max(abs(input.local) - input.half + vec2<f32>(input.softness), vec2<f32>(0.0)))
        - input.softness;
    let alpha = input.strength * (1.0 - smoothstep(-0.4 * input.softness, input.softness, outside));
    return vec4<f32>(0.0, 0.0, 0.0, alpha);
}
"#;

pub(crate) fn create_shadow_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    layout: &wgpu::PipelineLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forge_reality_shadow_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forge_reality_shadow_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_main"),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ShadowVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
                        1 => Float32x3,
                        2 => Float32x3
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
                // Darkens what is there and leaves the frame opaque.
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::SrcAlpha,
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
            // Seen from above only.
            cull_mode: None,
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
