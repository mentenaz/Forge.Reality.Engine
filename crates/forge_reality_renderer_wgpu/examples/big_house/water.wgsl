// SPDX-License-Identifier: GPL-3.0-or-later
// The flat things that mirror: the pool, the water in the bath and the glass
// over the basin. Each reads a picture of the scene as it sees it.

struct Mirroring {
    screen: mat4x4<f32>,
    // The eye, with w below 0 at night; then the way to the sun or moon.
    eye: vec4<f32>,
    sun: vec4<f32>,
    // The middle, with its kind in w, and half its two ways across.
    middle: vec4<f32>,
    across: vec4<f32>,
    along: vec4<f32>,
    // The seconds gone by, 1 if the picture is up to date, and the screen's size.
    settings: vec4<f32>,
};

const POOL: f32 = 0.0;
const BATH: f32 = 1.0;
const GLASS: f32 = 2.0;

@group(0) @binding(0) var<uniform> it: Mirroring;
@group(0) @binding(1) var mirrored: texture_2d<f32>;
@group(0) @binding(2) var smoothed: sampler;

struct Face {
    @builtin(position) screen: vec4<f32>,
    @location(0) world: vec3<f32>,
    // From -1 to 1 each way across.
    @location(1) at: vec2<f32>,
};

@vertex
fn water_vertex(@builtin(vertex_index) vertex: u32) -> Face {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let at = corners[vertex];
    let world = it.middle.xyz + it.across.xyz * at.x + it.along.xyz * at.y;
    return Face(it.screen * vec4<f32>(world, 1.0), world, at);
}

// How steeply water tips at a place, in x and z: a few trains of waves crossing
// at odd angles.
fn tip(at: vec2<f32>, time: f32) -> vec2<f32> {
    var ways = array<vec2<f32>, 5>(
        vec2<f32>(0.94, 0.34),
        vec2<f32>(-0.42, 0.91),
        vec2<f32>(0.17, -0.98),
        vec2<f32>(-0.87, -0.5),
        vec2<f32>(0.64, 0.77),
    );
    var lengths = array<f32, 5>(1.7, 1.1, 0.71, 0.43, 0.29);
    var heights = array<f32, 5>(0.009, 0.006, 0.0035, 0.002, 0.0012);
    var slope = vec2<f32>(0.0);
    for (var i = 0; i < 5; i++) {
        let k = 6.2832 / lengths[i];
        let phase = dot(ways[i], at) * k - time * sqrt(9.81 * k) * 0.45 + f32(i) * 1.9;
        slope += ways[i] * cos(phase) * heights[i] * k;
    }
    return slope;
}

@fragment
fn water_fragment(face: Face) -> @location(0) vec4<f32> {
    let kind = it.middle.w;
    // A bath is a rounded oval, the glass round.
    if kind == BATH && pow(abs(face.at.x), 2.7) + pow(abs(face.at.y), 2.7) > 1.0 {
        discard;
    }
    if kind == GLASS && length(face.at) > 1.0 {
        discard;
    }
    let night = it.eye.w < 0.0;
    let ray = normalize(face.world - it.eye.xyz);
    let here = face.screen.xy / it.settings.zw;
    if kind == GLASS {
        var seen = textureSampleLevel(mirrored, smoothed, here, 0.0).rgb;
        if it.settings.y < 0.5 {
            seen = vec3<f32>(0.3, 0.32, 0.32) * select(1.0, 0.25, night);
        }
        // Silvered glass gives back nearly all of it, a shade cool, with a
        // bevel catching the light round the edge.
        let bevel = smoothstep(0.93, 0.955, length(face.at));
        let color = seen * vec3<f32>(0.9, 0.94, 0.93) + bevel * vec3<f32>(0.1) * select(1.0, 0.3, night);
        return vec4<f32>(color, 1.0);
    }
    // A bath's ripples are small and slow.
    var slope = tip(face.world.xz, it.settings.x);
    if kind == BATH {
        slope = tip(face.world.xz * 5.0, it.settings.x * 0.6) * 0.45;
    }
    let normal = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    let facing = clamp(-dot(ray, normal), 0.0, 1.0);
    // More of a mirror the more it is looked along.
    var mirror = 0.2 + 0.75 * pow(1.0 - facing, 3.0);
    // White walls all round would wash a bath out.
    if kind == BATH {
        mirror *= 0.55;
    }
    let at = here + slope * vec2<f32>(0.22, 0.3) / (1.0 + 0.12 * distance(face.world, it.eye.xyz));
    var seen = textureSampleLevel(mirrored, smoothed, clamp(at, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb;
    if it.settings.y < 0.5 {
        seen = vec3<f32>(0.4, 0.45, 0.5) * select(1.0, 0.1, night);
    }
    var deep = select(vec3<f32>(0.002, 0.2, 0.36), vec3<f32>(0.004, 0.035, 0.065), night);
    var body = 0.55;
    if kind == BATH {
        deep = select(vec3<f32>(0.0, 0.17, 0.34), vec3<f32>(0.004, 0.04, 0.08), night);
        body = 0.8;
    }
    // The sun, or the moon, glancing off the ripples; indoors there is none.
    let back = reflect(ray, normal);
    var glint = 0.0;
    if kind == POOL {
        glint = pow(max(dot(back, normalize(it.sun.xyz)), 0.0), 500.0) * select(4.0, 0.8, night);
    }
    let color = seen * mirror + deep * body * (1.0 - mirror) + vec3<f32>(1.0, 0.94, 0.82) * glint;
    return vec4<f32>(color, mirror + body * (1.0 - mirror));
}
