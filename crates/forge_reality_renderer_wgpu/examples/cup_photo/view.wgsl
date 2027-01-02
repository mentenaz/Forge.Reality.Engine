// SPDX-License-Identifier: GPL-3.0-or-later
// The cups as the photo painted them: no light is added, as it has its own.
// Where the camera saw a surface the photo itself is taken, so that the first
// view is the photo; elsewhere what was painted on beforehand.

struct Look {
    // From the world to the screen.
    screen: mat4x4<f32>,
    // The photo's focal length, as a share of its width and of its height.
    lens: vec4<f32>,
}

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;
@group(0) @binding(3) var photo: texture_2d<f32>;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Where this is in the photo camera's world, before any turning.
    @location(1) place: vec3<f32>,
    @location(2) seen: f32,
}

@vertex
fn corner_vertex(
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) seen: f32,
) -> Corner {
    return Corner(look.screen * vec4<f32>(position, 1.0), uv, position, seen);
}

@fragment
fn corner_fragment(corner: Corner) -> @location(0) vec4<f32> {
    let painted = textureSample(atlas, smooth_sampler, corner.uv);
    let across = vec2<f32>(-corner.place.x, corner.place.y) / corner.place.z;
    let direct = textureSample(photo, smooth_sampler, vec2<f32>(0.5) + across * look.lens.xy);
    // The photo's alpha is full on a cup, middling on what is in front of a
    // cup, and nothing on what is behind.
    var share = corner.seen * smoothstep(0.8, 0.97, direct.a) * smoothstep(0.5, 1.0, painted.a);
    if corner.seen < 0.0 {
        share = -corner.seen * smoothstep(0.3, 0.55, direct.a);
    } else if corner.seen > 1.5 {
        share = smoothstep(0.8, 0.97, direct.a);
    }
    return vec4<f32>(mix(painted.rgb, direct.rgb, share), 1.0);
}
