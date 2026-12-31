// SPDX-License-Identifier: GPL-3.0-or-later
// One brick: its colour worked out where it is seen, lit by a sun that casts
// shadows.

struct Uniforms {
    view_projection: mat4x4<f32>,
    sun_view: mat4x4<f32>,
    eye: vec4<f32>,
    sun: vec4<f32>,
    // How much detail: 1 to 6.
    stage: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: Uniforms;
@group(1) @binding(0) var shadows: texture_depth_2d;
@group(1) @binding(1) var compare: sampler_comparison;

struct Corner {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) hollow: f32,
    @location(3) stuff: f32,
};

struct Seen {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) hollow: f32,
    @location(3) stuff: f32,
};

@vertex
fn shadow_vertex(corner: Corner) -> @builtin(position) vec4<f32> {
    return view.sun_view * vec4<f32>(corner.position, 1.0);
}

@vertex
fn brick_vertex(corner: Corner) -> Seen {
    var out: Seen;
    out.clip = view.view_projection * vec4<f32>(corner.position, 1.0);
    out.at = corner.position;
    out.normal = corner.normal;
    out.hollow = corner.hollow;
    out.stuff = corner.stuff;
    return out;
}

fn chance(at: vec3<f32>) -> f32 {
    var p = fract(at * 0.1031);
    p += dot(p, p.zyx + 31.32);
    return fract((p.x + p.y) * p.z);
}

fn noise(at: vec3<f32>) -> f32 {
    let cell = floor(at);
    let t = fract(at);
    let s = t * t * (3.0 - 2.0 * t);
    let low = mix(
        mix(chance(cell), chance(cell + vec3<f32>(1.0, 0.0, 0.0)), s.x),
        mix(chance(cell + vec3<f32>(0.0, 1.0, 0.0)), chance(cell + vec3<f32>(1.0, 1.0, 0.0)), s.x),
        s.y,
    );
    let high = mix(
        mix(chance(cell + vec3<f32>(0.0, 0.0, 1.0)), chance(cell + vec3<f32>(1.0, 0.0, 1.0)), s.x),
        mix(chance(cell + vec3<f32>(0.0, 1.0, 1.0)), chance(cell + vec3<f32>(1.0, 1.0, 1.0)), s.x),
        s.y,
    );
    return mix(low, high, s.z);
}

fn cloudy(at: vec3<f32>) -> f32 {
    return noise(at) * 0.55 + noise(at * 2.13 + 7.1) * 0.3 + noise(at * 4.71 + 3.7) * 0.15;
}

// Small round marks scattered through the clay: 1 in one, 0 between them.
fn grains(at: vec3<f32>, scale: f32, share: f32) -> f32 {
    let q = at * scale;
    let cell = floor(q);
    if chance(cell + 11.1) > share {
        return 0.0;
    }
    let middle = vec3<f32>(chance(cell), chance(cell + 19.7), chance(cell + 41.3)) * 0.4 + 0.3;
    let size = 0.14 + 0.2 * chance(cell + 5.3);
    return 1.0 - smoothstep(size * 0.6, size, length(q - cell - middle));
}

// The roughness too fine to shape.
fn tooth(at: vec3<f32>) -> f32 {
    return noise(at * 30.0) * 0.004 + noise(at * 75.0) * 0.0035 + noise(at * 170.0) * 0.0015 - grains(at, 34.0, 0.18) * 0.004;
}

fn roughened(at: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let e = 0.004;
    let here = tooth(at);
    let slope = vec3<f32>(
        tooth(at + vec3<f32>(e, 0.0, 0.0)) - here,
        tooth(at + vec3<f32>(0.0, e, 0.0)) - here,
        tooth(at + vec3<f32>(0.0, 0.0, e)) - here,
    ) / e;
    return normalize(normal - (slope - normal * dot(slope, normal)));
}

struct Skin {
    color: vec3<f32>,
    shine: f32,
};

fn clay(at: vec3<f32>, normal: vec3<f32>, hollow: f32) -> Skin {
    var out = Skin(vec3<f32>(0.3, 0.09, 0.045), 0.012);
    if view.stage.x < 2.0 {
        return out;
    }
    // Fired unevenly: redder here, darker and bluer where the kiln was hot.
    var color = mix(vec3<f32>(0.27, 0.06, 0.028), vec3<f32>(0.46, 0.17, 0.065), smoothstep(0.3, 0.72, cloudy(at * 1.7)));
    color = mix(color, vec3<f32>(0.11, 0.04, 0.038), 0.85 * smoothstep(0.58, 0.78, cloudy(at * 1.3 + 17.0) + 0.14 * abs(at.x)));
    color *= 0.75 + 0.5 * cloudy(at * 8.0 + 2.0);
    // Streaks of paler clay folded in.
    color = mix(color, vec3<f32>(0.55, 0.29, 0.13), 0.45 * smoothstep(0.62, 0.8, cloudy(vec3<f32>(at.x * 2.0, at.y * 14.0, at.z * 5.0) + 1.7 * vec3<f32>(noise(at * 3.1), noise(at * 3.7 + 9.0), noise(at * 2.9 + 4.0)))));
    // Sand, grit and black iron spots.
    color *= (0.72 + 0.56 * noise(at * 55.0)) * (0.85 + 0.3 * noise(at * 130.0));
    color = mix(color, vec3<f32>(0.6, 0.45, 0.3), 0.55 * grains(at, 60.0, 0.22));
    color = mix(color, vec3<f32>(0.035, 0.02, 0.016), 0.8 * grains(at + 9.4, 30.0, 0.14));
    color *= 1.0 - 0.35 * grains(at, 34.0, 0.18);
    // Freshly broken clay is paler.
    color = mix(color, color * 1.35 + vec3<f32>(0.04, 0.015, 0.0), smoothstep(0.02, 0.06, hollow));
    out.color = color;
    if view.stage.x < 5.0 {
        return out;
    }
    // Years: soot, pale salts, old mortar clinging to the bed, moss.
    out.color *= 1.0 - 0.4 * smoothstep(0.5, 0.82, cloudy(at * 2.4 + 31.0));
    out.color = mix(out.color, vec3<f32>(0.55, 0.52, 0.47), 0.25 * smoothstep(0.62, 0.88, cloudy(at * 3.3 + 53.0)) * (0.5 + noise(at * 45.0)));
    let bed = smoothstep(0.5, 0.95, abs(normal.y));
    let patchy = cloudy(at * 2.9 + 71.0) + 0.12 * noise(at * 19.0) + 0.1 * bed + 0.14 * smoothstep(0.75, 1.05, abs(at.x));
    let mortar = smoothstep(0.78, 0.84, patchy + 0.07 * (noise(at * 48.0) - 0.5));
    let lime = vec3<f32>(0.33, 0.29, 0.22) * (0.6 + 0.8 * noise(at * 75.0)) * (1.0 - 0.45 * grains(at, 30.0, 0.4));
    out.color = mix(out.color, lime, mortar);
    let damp = smoothstep(0.1, -0.3, at.y) * smoothstep(0.55, 0.72, cloudy(at * 4.1 + 87.0)) + smoothstep(0.02, 0.05, hollow) * smoothstep(0.6, 0.75, cloudy(at * 2.0 + 5.0));
    out.color = mix(out.color, vec3<f32>(0.055, 0.11, 0.02) * (0.4 + 1.3 * noise(at * 95.0)), clamp(damp, 0.0, 1.0));
    return out;
}

fn floor_color(at: vec3<f32>) -> vec3<f32> {
    if view.stage.x < 2.0 {
        return vec3<f32>(0.3);
    }
    var color = vec3<f32>(0.3, 0.28, 0.25) * (0.75 + 0.45 * cloudy(at * 1.4));
    color *= 0.85 + 0.3 * noise(at * 40.0);
    color = mix(color, vec3<f32>(0.5, 0.46, 0.38), 0.6 * grains(at, 14.0, 0.3));
    return color * (1.0 - 0.4 * grains(at + 2.2, 19.0, 0.25));
}

// How much of the sun reaches a place, from the picture of what it sees.
fn sunlit(at: vec3<f32>) -> f32 {
    let seen = view.sun_view * vec4<f32>(at, 1.0);
    let uv = seen.xy * vec2<f32>(0.5, -0.5) + 0.5;
    var lit = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            lit += textureSampleCompareLevel(shadows, compare, uv + vec2<f32>(f32(x), f32(y)) / 2048.0, seen.z - 0.002);
        }
    }
    return lit / 25.0;
}

@fragment
fn brick_fragment(in: Seen) -> @location(0) vec4<f32> {
    let stage = view.stage.x;
    var normal = normalize(in.normal);
    var skin = Skin(vec3<f32>(0.0), 0.0);
    if in.stuff > 0.5 {
        skin.color = floor_color(in.at);
    } else {
        skin = clay(in.at, normal, in.hollow);
        if stage >= 4.0 {
            normal = roughened(in.at, normal);
        }
    }
    let sun = view.sun.xyz;
    var direct = max(dot(normal, sun), 0.0);
    var open = 1.0;
    // Asked everywhere, so that every pixel samples alike.
    let lit = sunlit(in.at + normalize(in.normal) * 0.006);
    if stage >= 6.0 {
        direct *= lit;
        open = 1.0 - clamp(in.hollow * 8.0, 0.0, 0.6);
        if in.stuff > 0.5 {
            // The floor beside the brick sees less of the sky.
            let beside = max(abs(in.at.x) - 1.08, abs(in.at.z) - 0.52);
            open = 0.35 + 0.65 * smoothstep(-0.05, 0.6, beside);
        } else {
            open *= 0.55 + 0.45 * smoothstep(-0.34, 0.05, in.at.y);
        }
    }
    let sky = mix(vec3<f32>(0.2, 0.15, 0.11), vec3<f32>(0.34, 0.45, 0.65), normal.y * 0.5 + 0.5);
    var color = skin.color * (vec3<f32>(2.1, 1.85, 1.5) * direct + sky * open);
    let toward_eye = normalize(view.eye.xyz - in.at);
    color += vec3<f32>(1.0, 0.92, 0.8) * skin.shine * direct * pow(max(dot(normal, normalize(sun + toward_eye)), 0.0), 24.0);
    // Bright light rolls off instead of clipping, and the floor fades away.
    color = color / (1.0 + color * 0.25) * 1.15;
    if in.stuff > 0.5 {
        color = mix(color, vec3<f32>(0.035, 0.038, 0.045), smoothstep(2.0, 7.0, length(in.at.xz)));
    }
    return vec4<f32>(color, 1.0);
}
