// SPDX-License-Identifier: GPL-3.0-or-later
// The flames of the candles on the dining table, each a sheet turned to the
// eye: blue at the wick, white in its heart, orange at its edge, swaying, with
// a soft glow about it.

struct Flames {
    screen: mat4x4<f32>,
    // The ways of the screen, right and up, and in the first's w the seconds.
    right: vec4<f32>,
    up: vec4<f32>,
    // The tops of the two wicks.
    wicks: array<vec4<f32>, 2>,
};

@group(0) @binding(0) var<uniform> flames: Flames;

struct Sheet {
    @builtin(position) screen: vec4<f32>,
    // From the wick: across, and up in flame heights.
    @location(0) at: vec2<f32>,
    @location(1) own: f32,
};

@vertex
fn flame_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) which: u32) -> Sheet {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vertex];
    // Wide enough for the glow: in flames 9 cm high.
    let at = vec2<f32>(corner.x * 1.2, corner.y * 1.5 + 0.4);
    let wick = flames.wicks[which].xyz;
    let world = wick + normalize(flames.right.xyz) * at.x * 0.09 + vec3<f32>(0.0, at.y * 0.09, 0.0);
    return Sheet(flames.screen * vec4<f32>(world, 1.0), at, f32(which) * 2.7);
}

@fragment
fn flame_fragment(sheet: Sheet) -> @location(0) vec4<f32> {
    let time = flames.right.w + sheet.own;
    let flick = 0.9 + 0.07 * sin(time * 11.0) + 0.05 * sin(time * 23.0 + 1.7);
    let high = sheet.at.y / flick;
    // The higher, the more it sways.
    let sway = 0.07 * high * high * (sin(time * 6.0) + 0.5 * sin(time * 13.0 + high * 5.0));
    let x = sheet.at.x - sway;
    // A drop: round below, drawn to a point above.
    let wide = 0.19 * sqrt(clamp(high * 3.2, 0.0, 1.0)) * clamp(1.0 - high * high, 0.0, 1.0);
    let inside = 1.0 - smoothstep(wide * 0.6, wide + 0.02, abs(x));
    let body = inside * step(0.0, high) * (1.0 - smoothstep(0.85, 1.0, high));
    let heart = 1.0 - smoothstep(0.0, 0.11, length(vec2<f32>(x * 1.6, (high - 0.3) * 0.45)));
    var color = mix(vec3<f32>(1.0, 0.33, 0.03), vec3<f32>(1.0, 0.72, 0.2), 1.0 - smoothstep(0.2, 0.9, high));
    color = mix(color, vec3<f32>(1.0, 0.97, 0.82), heart);
    color = mix(color, vec3<f32>(0.1, 0.25, 0.9), (1.0 - smoothstep(0.05, 0.22, high)) * 0.85);
    let glow = exp(-3.5 * length(vec2<f32>(x, sheet.at.y - 0.4))) * 0.2 * flick;
    // Its light is added to what is behind, which it hides where it is solid.
    let cover = body * 0.85;
    return vec4<f32>(color * cover * 1.25 + vec3<f32>(1.0, 0.5, 0.12) * glow, cover);
}
