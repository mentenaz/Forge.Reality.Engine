// SPDX-License-Identifier: GPL-3.0-or-later
// The cups as the photo painted them: no light is added, as it has its own.
// Where the camera saw a surface the photo itself is taken, so that the first
// view is the photo; elsewhere what was painted on beforehand.

struct Look {
    // From the world to the screen.
    screen: mat4x4<f32>,
    // The photo's focal length, as a share of its width and of its height.
    lens: vec4<f32>,
    // The turning from the photo's view.
    turned: mat3x3<f32>,
    // A plain thing's colour by how far right it faces, outside then inside.
    shades: array<vec4<f32>, 64>,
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
    @location(3) normal: vec4<f32>,
}

@vertex
fn corner_vertex(
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) seen: f32,
    @location(3) normal: vec4<f32>,
) -> Corner {
    return Corner(look.screen * vec4<f32>(position, 1.0), uv, position, seen, normal);
}

// The colour of a plain surface facing the way it now does.
fn shade(normal: vec4<f32>) -> vec3<f32> {
    let facing = normalize(look.turned * normal.xyz).x;
    let step = clamp((facing + 1.0) * 16.0 - 0.5, 0.0, 31.0);
    let low = u32(step);
    let first = min(u32(normal.w + 0.5), 1u) * 32u;
    let here = look.shades[first + low].rgb;
    let next = look.shades[first + min(low + 1u, 31u)].rgb;
    return mix(here, next, step - f32(low));
}

// How much of a glaze's reflection is seen: a lamp up and to the left, and two
// upright windows, as round things show them.
fn gloss(normal: vec4<f32>) -> f32 {
    let facing = normalize(look.turned * normal.xyz);
    let lamp = pow(max(dot(facing, normalize(vec3<f32>(-0.45, 0.4, 0.8))), 0.0), 90.0);
    let left = 1.0 - smoothstep(0.03, 0.09, abs(facing.x + 0.62));
    let right = 1.0 - smoothstep(0.01, 0.05, abs(facing.x - 0.48));
    // A wall facing up or down shows no window.
    let upright = 1.0 - smoothstep(0.5, 0.85, abs(facing.y));
    return clamp(lamp + (left * 0.7 + right * 0.5) * upright, 0.0, 1.0);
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
    let photographed = mix(painted.rgb, direct.rgb, share);
    // Turned from the photo's view, a plain thing is painted from its
    // material, the seen and unseen alike, so that no seam shows between them.
    let shaded = mix(shade(corner.normal), vec3<f32>(1.0), gloss(corner.normal) * look.lens.w);
    // A drink keeps the colours it was painted with, not a material's shades.
    if corner.normal.w > 1.5 {
        let taken = mix(painted.rgb, direct.rgb, smoothstep(0.5, 0.6, direct.a));
        return vec4<f32>(mix(taken, painted.rgb, look.lens.z), 1.0);
    }
    return vec4<f32>(mix(photographed, shaded, look.lens.z), 1.0);
}
