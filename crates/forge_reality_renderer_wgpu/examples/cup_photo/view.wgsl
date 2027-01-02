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
    // Where steam rises from, and how wide.
    steam: vec4<f32>,
    // The way up, and the seconds gone by.
    rise: vec4<f32>,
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

// Steam: a sheet standing on the drink and turned to face the eye, with three
// wandering strands drawn on it.
struct Puff {
    @builtin(position) position: vec4<f32>,
    // Across from -1 to 1, and up from 0 to 1.
    @location(0) at: vec2<f32>,
}

@vertex
fn steam_vertex(@builtin(vertex_index) index: u32) -> Puff {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let at = corners[index];
    // Across the screen, as a way in the world before any turning.
    let across = transpose(look.turned) * vec3<f32>(1.0, 0.0, 0.0);
    let place = look.steam.xyz
        + across * at.x * look.steam.w
        + look.rise.xyz * at.y * look.steam.w * 1.25;
    return Puff(look.screen * vec4<f32>(place, 1.0), at);
}

@fragment
fn steam_fragment(puff: Puff) -> @location(0) vec4<f32> {
    let time = look.rise.w;
    let up = puff.at.y;
    var thick = 0.0;
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let middle = (n - 1.0) * 0.28
            + sin(up * 6.0 - time * 1.6 + n * 2.1) * (0.06 + 0.22 * up)
            + sin(up * 13.0 - time * 2.7 + n * 4.3) * 0.07 * up;
        let width = 0.05 + 0.11 * up;
        let off = (puff.at.x - middle) / width;
        let swell = 0.65 + 0.35 * sin(up * 10.0 - time * 3.1 + n * 1.7);
        thick += exp(-off * off) * swell;
    }
    let fade = smoothstep(0.0, 0.18, up) * (1.0 - smoothstep(0.45, 1.0, up));
    // A little grey, to show against white.
    return vec4<f32>(vec3<f32>(0.62, 0.6, 0.58), clamp(thick * fade * 0.85, 0.0, 0.75));
}
