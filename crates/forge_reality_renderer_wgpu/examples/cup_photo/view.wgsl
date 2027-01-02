// SPDX-License-Identifier: GPL-3.0-or-later
// The cups as the photo painted them: no light is added, as it has its own.

@group(0) @binding(0) var<uniform> screen: mat4x4<f32>;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn corner_vertex(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>) -> Corner {
    return Corner(screen * vec4<f32>(position, 1.0), uv);
}

@fragment
fn corner_fragment(corner: Corner) -> @location(0) vec4<f32> {
    return textureSample(atlas, smooth_sampler, corner.uv);
}
