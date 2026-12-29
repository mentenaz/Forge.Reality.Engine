// SPDX-License-Identifier: GPL-3.0-or-later
//! A level floor under the whole scene, a little paler than the background and
//! fading into it around the edges, so that shadows have something to fall on.
//! Faint grid lines on it give a sense of distance.
//!
//! It is drawn before everything else and leaves no depth, so it can never
//! hide anything.

use crate::DEPTH_FORMAT;

const SHADER: &str = r#"
struct Camera {
    rotation: vec4<f32>,
    zoom_distance: vec4<f32>,
    viewport: vec4<f32>,
    // The point the camera looks at.
    focus: vec4<f32>,
    // The third number is the height of the floor.
    style: vec4<f32>,
    background: vec4<f32>,
    highlight: vec4<f32>,
    // Where the floor is: middle (x, z) and half extents of what stands on it.
    floor: vec4<f32>,
};

// How much of the floor shows past what stands on it, as a share of the
// larger half extent. The fade happens across it.
const MARGIN: f32 = 0.45;
// How far from the background the floor is, toward a pale blue.
const PALENESS: f32 = 0.12;
const PALE: vec3<f32> = vec3<f32>(0.55, 0.75, 1.0);
// How much further toward that color the grid lines are.
const GRID: f32 = 0.14;
// Closest grid lines, in pixels, before every other one has faded out.
const SPACING: f32 = 32.0;

// World to view space by a unit quaternion (xyz, w).
fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    // Where on the floor, from its middle.
    @location(0) local: vec2<f32>,
    // The same in the scene (x, z), which the grid is measured in.
    @location(1) ground: vec2<f32>,
};

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let margin = MARGIN * max(camera.floor.z, camera.floor.w);
    let local = corners[index] * (camera.floor.zw + vec2<f32>(margin));
    let world = vec3<f32>(camera.floor.x + local.x, camera.style.z, camera.floor.y + local.y);

    let view = rotate(camera.rotation, world - camera.focus.xyz);
    let distance = camera.zoom_distance.y - view.z;
    let near = camera.zoom_distance.z;
    let far = camera.zoom_distance.w;
    let clip_scale = camera.viewport.z * camera.zoom_distance.x * 2.0
        / camera.viewport.x * camera.zoom_distance.y;
    var output: VertexOutput;
    output.local = local;
    output.ground = world.xz;
    output.position = vec4<f32>(
        view.x * clip_scale,
        view.y * clip_scale * camera.viewport.x / camera.viewport.y,
        far / (far - near) * distance - far * near / (far - near),
        distance,
    );
    return output;
}

// How much of a pixel is covered by the grid lines across one direction, where
// `pixel` is how far the floor goes in one pixel. The spacing is a power of two
// that follows the zoom, and every other line fades out before it doubles.
fn grid_lines(position: f32, pixel: f32) -> f32 {
    let size = max(pixel, 0.000001);
    let level = log2(size * SPACING);
    let spacing = exp2(floor(level));
    let fine = line_cover(position, spacing, size) * (1.0 - fract(level));
    return max(line_cover(position, spacing * 2.0, size), fine);
}

// Lines one pixel wide, `spacing` apart, with smooth edges.
fn line_cover(position: f32, spacing: f32, pixel: f32) -> f32 {
    let away = abs(fract(position / spacing - 0.5) - 0.5) * spacing;
    return 1.0 - min(away / pixel, 1.0);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let margin = max(MARGIN * max(camera.floor.z, camera.floor.w), 0.00001);
    // Distance outside what stands on the floor, with the corners rounded.
    let outside = length(max(abs(input.local) - camera.floor.zw, vec2<f32>(0.0)));
    let pixel = fwidth(input.ground);
    let grid = max(grid_lines(input.ground.x, pixel.x), grid_lines(input.ground.y, pixel.y));
    let strength = (PALENESS + GRID * grid) * (1.0 - smoothstep(0.0, margin, outside));
    return vec4<f32>(mix(camera.background.rgb, PALE, strength), 1.0);
}
"#;

pub(crate) fn create_floor_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    layout: &wgpu::PipelineLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forge_reality_floor_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forge_reality_floor_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_main"),
            buffers: &[],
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
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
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
