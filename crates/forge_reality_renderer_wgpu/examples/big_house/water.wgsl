// SPDX-License-Identifier: GPL-3.0-or-later
// The pool's face: a mirror of what stands round it, broken by small ripples,
// over water tinted enough to show the tiles beneath.

struct Water {
    screen: mat4x4<f32>,
    // The eye, with w below 0 at night; then the way to the sun or moon.
    eye: vec4<f32>,
    sun: vec4<f32>,
    // The pool from left to right and back to front.
    pool: vec4<f32>,
    // The seconds gone by, the level of the water, and the screen's size.
    settings: vec4<f32>,
};

@group(0) @binding(0) var<uniform> water: Water;
@group(0) @binding(1) var mirrored: texture_2d<f32>;
@group(0) @binding(2) var smoothed: sampler;

struct Face {
    @builtin(position) screen: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn water_vertex(@builtin(vertex_index) vertex: u32) -> Face {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0), vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 0.0),
    );
    let at = corners[vertex];
    let world = vec3<f32>(
        mix(water.pool.x, water.pool.y, at.x),
        water.settings.y,
        mix(water.pool.z, water.pool.w, at.y),
    );
    return Face(water.screen * vec4<f32>(world, 1.0), world);
}

// How steeply the face tips at a place, in x and z: a few trains of waves
// crossing at odd angles.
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
    let night = water.eye.w < 0.0;
    let slope = tip(face.world.xz, water.settings.x);
    let normal = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    let ray = normalize(face.world - water.eye.xyz);
    let facing = clamp(-dot(ray, normal), 0.0, 1.0);
    // More of a mirror the more it is looked along.
    let mirror = 0.2 + 0.75 * pow(1.0 - facing, 3.0);
    let at = face.screen.xy / water.settings.zw + slope * vec2<f32>(0.22, 0.3) / (1.0 + 0.12 * distance(face.world, water.eye.xyz));
    let seen = textureSampleLevel(mirrored, smoothed, clamp(at, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb;
    let deep = select(vec3<f32>(0.002, 0.2, 0.36), vec3<f32>(0.004, 0.035, 0.065), night);
    // The sun, or the moon, glancing off the ripples.
    let back = reflect(ray, normal);
    let glint = pow(max(dot(back, normalize(water.sun.xyz)), 0.0), 500.0) * select(4.0, 0.8, night);
    let body = 0.55;
    let color = seen * mirror + deep * body * (1.0 - mirror) + vec3<f32>(1.0, 0.94, 0.82) * glint;
    return vec4<f32>(color, mirror + body * (1.0 - mirror));
}
