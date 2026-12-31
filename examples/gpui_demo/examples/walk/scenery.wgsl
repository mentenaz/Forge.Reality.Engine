// SPDX-License-Identifier: GPL-3.0-or-later
// Ground, trees and their shade, drawn against the town's depth, then the sky
// and the haze of distance over everything.

struct View {
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // The eye, then the time in seconds.
    eye: vec4<f32>,
    // Across and up scale, near and far.
    lens: vec4<f32>,
    // The picture's width and height, how strong the haze is, and the wind.
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var foliage: texture_2d<f32>;
@group(0) @binding(2) var smoother: sampler;
@group(1) @binding(0) var depth: texture_depth_multisampled_2d;

const SUN: vec3<f32> = vec3<f32>(0.46, 0.76, 0.46);
const HAZE: vec3<f32> = vec3<f32>(0.66, 0.75, 0.82);

fn project(world: vec3<f32>) -> vec4<f32> {
    let offset = world - view.eye.xyz;
    let away = dot(offset, view.forward.xyz);
    let near = view.lens.z;
    let far = view.lens.w;
    return vec4<f32>(
        dot(offset, view.right.xyz) * view.lens.x,
        dot(offset, view.up.xyz) * view.lens.y,
        far / (far - near) * away - far * near / (far - near),
        away,
    );
}

fn chance(square: vec2<i32>) -> f32 {
    var n = u32(square.x) * 0x8da6b343u + u32(square.y) * 0xd8163841u;
    n = (n ^ (n >> 13u)) * 0x5bd1e995u;
    return f32((n ^ (n >> 15u)) & 0xffffu) / 65535.0;
}

fn grain(at: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(at));
    let f = fract(at);
    let s = f * f * (3.0 - 2.0 * f);
    let low = mix(chance(cell), chance(cell + vec2<i32>(1, 0)), s.x);
    let high = mix(chance(cell + vec2<i32>(0, 1)), chance(cell + vec2<i32>(1, 1)), s.x);
    return mix(low, high, s.y);
}

// From light in a scene to what a screen shows, holding on to the highlights.
fn film(color: vec3<f32>) -> vec3<f32> {
    let c = color * 1.05;
    let mapped = clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(mapped, vec3<f32>(1.0 / 2.2));
}

struct Corner {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // 1 for leaves and 0 for wood, then how much light gets in this far.
    @location(3) kind: vec2<f32>,
    // Where the tree stands and how large it is.
    @location(4) place: vec4<f32>,
    // Its turn, tint and how much it is stretched upward.
    @location(5) own: vec4<f32>,
};

struct Drawn {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) kind: vec2<f32>,
    @location(4) tint: f32,
};

fn turned(v: vec3<f32>, angle: f32) -> vec3<f32> {
    let s = sin(angle);
    let c = cos(angle);
    return vec3<f32>(v.x * c + v.z * s, v.y, v.z * c - v.x * s);
}

@vertex
fn tree_vertex(corner: Corner) -> Drawn {
    let size = corner.place.w;
    let shaped = corner.position * vec3<f32>(1.0, corner.own.z, 1.0);
    var world = corner.place.xyz + turned(shaped, corner.own.x) * size;
    // The higher, the further the wind carries it; leaves flutter besides.
    let lift = corner.position.y / 6.0;
    let time = view.eye.w;
    let gust = sin(time * 1.3 + corner.place.x * 0.21 + corner.place.z * 0.13)
        + 0.4 * sin(time * 2.9 + corner.place.x * 0.5);
    let flutter = sin(time * 7.0 + dot(world, vec3<f32>(3.1, 4.7, 2.3))) * 0.025 * corner.kind.x;
    world += vec3<f32>(gust * lift * lift * 0.11 + flutter, flutter, gust * lift * lift * 0.05) * view.screen.w * size;
    var out: Drawn;
    out.position = project(world);
    out.world = world;
    out.normal = turned(corner.normal, corner.own.x);
    out.uv = corner.uv;
    out.kind = corner.kind;
    out.tint = corner.own.y;
    return out;
}

@fragment
fn tree_fragment(in: Drawn) -> @location(0) vec4<f32> {
    let picture = textureSample(foliage, smoother, in.uv);
    // Kept as sharp as the screen allows, and no thinner far off.
    let spread = max(length(dpdx(in.uv)), length(dpdy(in.uv))) * 512.0;
    let thick = picture.a * (1.0 + 0.22 * max(log2(spread), 0.0));
    let cover = clamp((thick - 0.45) / max(fwidth(thick), 0.001) + 0.5, 0.0, 1.0);
    let normal = normalize(in.normal);
    let toward = normalize(in.world - view.eye.xyz);
    let sun = vec3<f32>(1.0, 0.93, 0.80) * 2.7;
    let sky = vec3<f32>(0.36, 0.45, 0.60);
    if in.kind.x < 0.5 {
        // Rough: broken ridges, deep furrows, cracks across and fine grit.
        let around = abs(fract(in.uv.x) * 2.0 - 1.0) * 9.0;
        let along = in.uv.y;
        let wander = grain(vec2<f32>(around * 0.6, along * 2.2)) * 1.6;
        let ridge = grain(vec2<f32>(around * 1.4, along * 7.0));
        let furrow = 1.0 - smoothstep(0.03, 0.18, abs(grain(vec2<f32>(around * 1.5 + wander, along * 2.0)) - 0.5));
        let crack = 1.0 - smoothstep(0.01, 0.1, abs(grain(vec2<f32>(around * 0.8, along * 9.0 + wander)) - 0.5));
        let grit = grain(vec2<f32>(around * 5.0, along * 30.0));
        let height = clamp(ridge * 0.6 + grit * 0.55 - furrow * 0.6 - crack * 0.35, 0.0, 1.0);
        let albedo = mix(vec3<f32>(0.022, 0.015, 0.01), vec3<f32>(0.24, 0.18, 0.12), height);
        let color = albedo * (sky + sun * max(dot(normal, SUN), 0.0) * in.kind.y * 0.8);
        return vec4<f32>(film(color), 1.0);
    }
    if cover < 0.02 {
        discard;
    }
    let albedo = pow(picture.rgb, vec3<f32>(2.2)) * vec3<f32>(in.tint, 1.0, 2.0 - in.tint);
    let lit = max(dot(normal, SUN) * 0.6 + 0.4, 0.0);
    let through = pow(max(dot(toward, SUN), 0.0), 3.0) * 0.7;
    let color = albedo * (sky * (0.55 + 0.45 * in.kind.y) + sun * (lit * in.kind.y + through));
    return vec4<f32>(film(color), cover);
}

// The six corners of a square from -1 to 1.
fn square(index: u32) -> vec2<f32> {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    return corners[index];
}

struct Flat {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec3<f32>,
};

@vertex
fn ground_vertex(@builtin(vertex_index) index: u32) -> Flat {
    let corner = square(index) * view.lens.w * 0.6;
    // Just under the streets.
    let world = vec3<f32>(view.eye.x + corner.x, -0.02, view.eye.z + corner.y);
    return Flat(project(world), world);
}

@fragment
fn ground_fragment(in: Flat) -> @location(0) vec4<f32> {
    let at = in.at.xz;
    let turned_at = mat2x2<f32>(0.8, 0.6, -0.6, 0.8) * at;
    let patches = grain(at * 0.07) * 0.45 + grain(turned_at * 0.19) * 0.35 + grain(at * 0.63) * 0.2;
    var albedo = mix(vec3<f32>(0.04, 0.10, 0.018), vec3<f32>(0.10, 0.17, 0.035), patches);
    albedo = mix(albedo, vec3<f32>(0.17, 0.14, 0.055), smoothstep(0.68, 0.95, grain(turned_at * 0.3 + 9.0)) * 0.6);
    // Tufts, faded out before they could sparkle.
    let close = 1.0 - smoothstep(20.0, 70.0, length(view.eye.xyz - in.at));
    let blades = grain(at * 3.2) * 0.6 + grain(turned_at * 11.0) * 0.4;
    albedo *= 1.0 + (blades - 0.5) * 1.3 * close;
    let color = albedo * (vec3<f32>(0.36, 0.45, 0.60) + vec3<f32>(1.0, 0.93, 0.80) * 2.7 * 0.55);
    return vec4<f32>(film(color), 1.0);
}

// The shade under a tree: a soft, broken patch away from the sun.
@vertex
fn shade_vertex(@builtin(vertex_index) index: u32, @location(4) place: vec4<f32>) -> Flat {
    let corner = square(index);
    let world = vec3<f32>(
        place.x + (corner.x * 2.8 - 1.2) * place.w,
        0.15,
        place.z + (corner.y * 2.8 - 1.2) * place.w,
    );
    return Flat(project(world), vec3<f32>(corner.x, place.x * 7.0 + place.z, corner.y));
}

@fragment
fn shade_fragment(in: Flat) -> @location(0) vec4<f32> {
    let away = length(in.at.xz);
    let broken = grain(in.at.xz * 7.0 + in.at.y);
    let shade = (1.0 - smoothstep(0.45, 1.0, away + (broken - 0.5) * 0.5)) * (0.3 + 0.25 * broken);
    return vec4<f32>(0.01, 0.03, 0.02, shade);
}

@vertex
fn sky_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(square(index), 0.0, 1.0);
}

fn sky_color(toward: vec3<f32>) -> vec3<f32> {
    let up = max(toward.y, 0.0);
    var color = mix(HAZE, vec3<f32>(0.30, 0.49, 0.77), pow(up, 0.55));
    // Soft, broad clouds, drifting.
    let at = toward.xz / (up + 0.18) + vec2<f32>(view.eye.w * 0.006, 0.0);
    let turned_at = mat2x2<f32>(0.8, 0.6, -0.6, 0.8) * at;
    let cloud = grain(at * 1.3) * 0.55 + grain(turned_at * 3.1) * 0.3 + grain(at * 7.0) * 0.15;
    color = mix(color, vec3<f32>(0.93, 0.94, 0.96), smoothstep(0.52, 0.8, cloud) * smoothstep(0.0, 0.15, up) * 0.8);
    return color;
}

// Sample by sample, so that edges against the sky stay smooth.
@fragment
fn sky_fragment(@builtin(position) pixel: vec4<f32>, @builtin(sample_index) sample: u32) -> @location(0) vec4<f32> {
    let stored = textureLoad(depth, vec2<i32>(pixel.xy), sample);
    if stored >= 1.0 {
        let ndc = vec2<f32>(pixel.x / view.screen.x * 2.0 - 1.0, 1.0 - pixel.y / view.screen.y * 2.0);
        let toward = normalize(
            view.forward.xyz + view.right.xyz * ndc.x / view.lens.x + view.up.xyz * ndc.y / view.lens.y,
        );
        return vec4<f32>(sky_color(toward), 1.0);
    }
    let near = view.lens.z;
    let far = view.lens.w;
    let away = far * near / (far - stored * (far - near));
    let amount = smoothstep(30.0, 230.0, away) * 0.92 * view.screen.z;
    return vec4<f32>(HAZE, amount);
}
