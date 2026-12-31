// SPDX-License-Identifier: GPL-3.0-or-later
// Underfoot: the streets, the raised blocks with their kerbs, the paving and
// paths on them, the grass of the parks and the leaves the wind carries. Read
// together with scenery.wgsl, which has the view and the noise.

@group(0) @binding(2) var tiling: sampler;
@group(0) @binding(3) var paving_color: texture_2d<f32>;
@group(0) @binding(4) var paving_relief: texture_2d<f32>;
@group(0) @binding(5) var asphalt_color: texture_2d<f32>;
@group(0) @binding(6) var asphalt_relief: texture_2d<f32>;
@group(0) @binding(7) var gravel_color: texture_2d<f32>;
@group(0) @binding(8) var gravel_relief: texture_2d<f32>;
// How far each place in the town is from a relation's line, up to a unit.
@group(0) @binding(9) var paint: texture_2d<f32>;

// Blocks as the town lays them out: how far apart, half the width of one, and
// how high they stand over the street.
const APART: f32 = 16.0;
const HALF: f32 = 5.5;
const TOP: f32 = 0.12;
const KERB: f32 = 0.3;
const STREET: f32 = 0.02;
// A paving stone's width.
const STONE: f32 = 0.8;

const BLADES: u32 = 72800u;
const DAISIES: u32 = 70u;

fn lit(albedo: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let sky = vec3<f32>(0.36, 0.45, 0.62) * (0.5 + 0.35 * normal.y);
    let sun = vec3<f32>(1.0, 0.93, 0.80) * 2.9 * max(dot(normal, SUN), 0.0) * 0.55;
    return film(albedo * (sky + sun));
}

// The colour underfoot with a relation's line painted over it where one runs,
// worn here and there.
fn marked(albedo: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    let uv = (at - view.town.xy) / (view.town.zw - view.town.xy);
    let away = textureSampleLevel(paint, tiling, uv, 0.0).r;
    // Softened by how much that distance changes from one pixel to the next,
    // which unlike the size of a pixel on the ground takes account of which way
    // the line runs; and nothing where no line is near.
    let edge = max(fwidth(away), 0.01);
    let cover = clamp((0.17 - away) / edge + 0.5, 0.0, 1.0) * (1.0 - smoothstep(0.6, 0.9, away));
    let worn = smoothstep(0.62, 0.8, grain(at * 2.3)) * 0.45 + smoothstep(0.55, 0.9, grain(at * 19.0)) * 0.3;
    let color = vec3<f32>(0.85, 0.52, 0.025) * (0.85 + 0.3 * grain(at * 47.0));
    return mix(albedo, color, cover * (1.0 - worn));
}

// Which way a picture of relief says its surface faces.
fn facing(relief: vec4<f32>) -> vec3<f32> {
    return normalize(vec3<f32>(relief.r * 2.0 - 1.0, relief.b * 2.0 - 1.0, relief.g * 2.0 - 1.0));
}

// The street and, beyond the town, the grass.
@vertex
fn street_vertex(@builtin(vertex_index) index: u32) -> Flat {
    let corner = square(index) * view.lens.w * 0.6;
    let world = vec3<f32>(view.eye.x + corner.x, STREET, view.eye.z + corner.y);
    return Flat(project(world), world);
}

@fragment
fn street_fragment(in: Flat) -> @location(0) vec4<f32> {
    let at = in.at.xz;
    let uv = at / 2.4;
    let turned_uv = mat2x2<f32>(0.8, 0.6, -0.6, 0.8) * at / 3.7 + 0.37;
    let first = textureSample(asphalt_color, tiling, uv).rgb;
    let second = textureSample(asphalt_color, tiling, turned_uv).rgb;
    let relief = textureSample(asphalt_relief, tiling, uv);
    if any(at < view.town.xy) || any(at > view.town.zw) {
        return vec4<f32>(film(meadow(in.at) * (vec3<f32>(0.36, 0.45, 0.60) + vec3<f32>(1.0, 0.93, 0.80) * 1.5)), 1.0);
    }
    // Two sizes of the same picture, taking turns, so that no pattern shows.
    var albedo = mix(first, second, smoothstep(0.35, 0.65, grain(at * 0.21)));
    albedo *= 0.8 + 0.45 * grain(at * 0.11 + 3.0);
    // Grime and grit lie along the kerbs.
    let local = at - round(at / APART) * APART;
    let out_from = max(abs(local.x), abs(local.y)) - HALF;
    let gutter = 1.0 - smoothstep(0.1, 0.6, out_from + (grain(at * 5.0) - 0.5) * 0.3);
    albedo = mix(albedo, vec3<f32>(0.10, 0.08, 0.052) * (0.5 + grain(at * 23.0)), gutter * 0.75);
    albedo *= mix(0.55, 1.0, smoothstep(0.0, 0.14, out_from));
    albedo = marked(albedo, at);
    return vec4<f32>(lit(albedo, facing(relief)), 1.0);
}

struct Raised {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    // Across and along from the block's middle.
    @location(1) local: vec2<f32>,
    @location(2) @interpolate(flat) kind: f32,
    @location(3) @interpolate(flat) normal: vec3<f32>,
};

// A block: its top, then its four sides.
@vertex
fn block_vertex(@builtin(vertex_index) index: u32, @location(0) block: vec4<f32>) -> Raised {
    let corner = square(index % 6u);
    let face = index / 6u;
    var local = corner * HALF;
    var height = TOP;
    var normal = vec3<f32>(0.0, 1.0, 0.0);
    if face > 0u {
        var outward = array<vec2<f32>, 4>(
            vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, -1.0), vec2<f32>(-1.0, 0.0),
        );
        let out = outward[face - 1u];
        local = out * HALF + vec2<f32>(out.y, -out.x) * corner.x * HALF;
        height = select(0.0, TOP, corner.y > 0.0);
        normal = vec3<f32>(out.x, 0.0, out.y);
    }
    let world = vec3<f32>(block.x + local.x, height, block.y + local.y);
    return Raised(project(world), world, local, block.z, normal);
}

@fragment
fn block_fragment(in: Raised) -> @location(0) vec4<f32> {
    let at = in.world.xz;
    // Paving, in squares of five stones by five, each square turned its own
    // way so that they do not repeat alike.
    let stones = in.local / STONE;
    let group = floor((stones + 2.5) / 5.0);
    let turn = i32(chance(vec2<i32>(group + round(at / APART) * 7.0)) * 3.999);
    let angle = f32(turn) * 1.5707963;
    let rotate = mat2x2<f32>(cos(angle), sin(angle), -sin(angle), cos(angle));
    let within = stones - group * 5.0;
    let paving_uv = (rotate * within) / 5.0 + 0.5;
    let paving_dx = rotate * dpdx(stones) / 5.0;
    let paving_dy = rotate * dpdy(stones) / 5.0;
    let paving = textureSampleGrad(paving_color, tiling, paving_uv, paving_dx, paving_dy).rgb;
    let paving_normal = facing(textureSampleGrad(paving_relief, tiling, paving_uv, paving_dx, paving_dy));
    let gravel = textureSample(gravel_color, tiling, at / 2.4).rgb;
    let gravel_normal = facing(textureSample(gravel_relief, tiling, at / 2.4));

    let edge = max(abs(in.local.x), abs(in.local.y));
    var albedo: vec3<f32>;
    var normal = in.normal;
    if edge > HALF - KERB || in.normal.y < 0.5 {
        // Long kerbstones round the edge.
        let along = select(in.local.x, in.local.y, abs(in.local.x) > abs(in.local.y));
        let number = floor(along / 1.6);
        let gap = abs(fract(along / 1.6) - 0.5) * 1.6;
        let tone = 0.85 + 0.3 * chance(vec2<i32>(i32(number), i32(in.kind) + i32(at.x / APART) * 3));
        albedo = vec3<f32>(0.36, 0.35, 0.33) * tone * (0.7 + 0.35 * grain(at * 17.0) + 0.3 * grain(at * 71.0));
        albedo *= 1.0 - 0.6 * smoothstep(0.775, 0.79, gap);
        // Dark where paving meets it, and splashed low on its face.
        albedo *= 1.0 - 0.35 * (1.0 - smoothstep(0.0, 0.03, abs(edge - HALF + KERB)));
        if in.normal.y < 0.5 {
            albedo *= mix(0.4, 0.9, smoothstep(0.0, TOP, in.world.y));
        }
    } else if in.kind < 1.5 {
        albedo = paving;
        normal = vec3<f32>(rotate_back(paving_normal.xz, angle).x, paving_normal.y, rotate_back(paving_normal.xz, angle).y);
        // Little light gets in at the foot of a building.
        albedo *= mix(0.45, 1.0, smoothstep(0.0, 1.2, edge - 3.0));
    } else {
        albedo = meadow(in.world) * 0.75;
        let from_path = abs(in.local.x);
        if in.kind < 2.5 && from_path < 0.7 {
            albedo = gravel * (1.0 - 0.15 * (1.0 - smoothstep(0.1, 0.5, from_path)));
            normal = gravel_normal;
        } else if in.kind < 2.5 && from_path < 0.9 {
            // Bricks set along the path.
            let shifted = in.local.y / 0.45 + select(0.0, 0.5, in.local.x > 0.0);
            let tone = chance(vec2<i32>(i32(floor(shifted)), i32(sign(in.local.x)) + 5));
            albedo = mix(vec3<f32>(0.24, 0.07, 0.033), vec3<f32>(0.42, 0.17, 0.08), tone)
                * (0.65 + 0.5 * grain(at * 23.0) + 0.25 * grain(at * 91.0));
            let joint = min(abs(fract(shifted) - 0.5) * 0.45, min(from_path - 0.7, 0.9 - from_path));
            albedo *= 1.0 - 0.65 * max(1.0 - smoothstep(0.0, 0.025, from_path - 0.7), smoothstep(0.2, 0.215, abs(fract(shifted) - 0.5) * 0.45));
            albedo *= 0.85 + 0.15 * smoothstep(0.0, 0.04, joint);
        } else if in.kind > 2.5 {
            let shore = max(abs(in.local.x) - 3.2, abs(in.local.y) - 2.4);
            if shore < 0.0 {
                return vec4<f32>(water(in.world, -shore), 1.0);
            }
            // A rim of stone round the pond.
            if shore < 0.4 {
                albedo = paving * 0.9;
                normal = in.normal;
            }
        }
    }
    // The lines run on over the top, not down the kerb.
    albedo = select(albedo, marked(albedo, at), in.normal.y > 0.5);
    return vec4<f32>(lit(albedo, normalize(normal)), 1.0);
}

// Still water showing the sky, ruffled by the wind, dark where one looks down
// into it and green in the shallows.
fn water(at: vec3<f32>, in_from_edge: f32) -> vec3<f32> {
    let t = view.eye.w;
    let toward_eye = normalize(view.eye.xyz - at);
    let ripple = vec2<f32>(
        sin(at.x * 7.0 - t * 3.1 + sin(at.z * 3.3)) + sin(at.z * 5.1 + t * 2.2),
        sin(at.z * 6.3 - t * 2.6 + sin(at.x * 4.1)),
    ) * (0.006 + 0.012 * view.screen.w * gust(at.xz));
    let mirrored = reflect(-toward_eye, normalize(vec3<f32>(ripple.x, 1.0, ripple.y)));
    let above = sky_color(normalize(vec3<f32>(mirrored.x, max(mirrored.y, 0.02), mirrored.z)));
    let shine = 0.12 + 0.88 * pow(1.0 - clamp(toward_eye.y, 0.0, 1.0), 4.0);
    let deep = mix(vec3<f32>(0.05, 0.062, 0.028), vec3<f32>(0.006, 0.016, 0.018), smoothstep(0.0, 0.9, in_from_edge));
    return film(mix(deep, above * 0.7, shine));
}

// Turns a picture's normal back by as much as the picture was turned.
fn rotate_back(normal: vec2<f32>, angle: f32) -> vec2<f32> {
    return vec2<f32>(
        normal.x * cos(angle) + normal.y * sin(angle),
        normal.y * cos(angle) - normal.x * sin(angle),
    );
}

const DOWNWIND: vec2<f32> = vec2<f32>(0.95, 0.31);

// How hard it is blowing at a place just now: gusts that travel downwind.
fn gust(at: vec2<f32>) -> f32 {
    let along = dot(at, DOWNWIND);
    let across = dot(at, vec2<f32>(-DOWNWIND.y, DOWNWIND.x));
    let t = view.eye.w;
    return max(0.55 + 0.5 * sin(t * 1.9 - along * 0.55 + sin(across * 0.45))
        + 0.3 * sin(t * 3.7 - along * 1.1 + across * 0.6), 0.0);
}

fn pick(number: u32, salt: i32) -> f32 {
    return chance(vec2<i32>(i32(number), salt));
}

struct Sprig {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Its own dryness, and 0 for grass, 1 for a daisy's head, 2 for its stem.
    @location(1) @interpolate(flat) own: vec2<f32>,
    @location(2) normal: vec3<f32>,
};

// Grass and daisies of one park, or of one square of the open ground round the
// town (kind 0), nine corners to a blade: a square and a tip.
@vertex
fn grass_vertex(@builtin(vertex_index) index: u32, @location(0) block: vec4<f32>) -> Sprig {
    let number = index / 9u;
    let part = index % 9u;
    // A park's own numbers.
    let park = u32(i32(block.x * 3.0 + block.y * 7919.0) & 0xffff) * 65536u;
    let daisy = number >= BLADES;
    var flower = 0u;
    var stem = false;
    if daisy {
        flower = (number - BLADES) / 2u;
        stem = (number - BLADES) % 2u == 1u;
    }
    let tuft = select(number / 8u, flower / 5u + 7000u, daisy) + park;
    let own = select(number, flower, daisy) + park;

    let open = block.z < 0.5;
    let half = select(HALF - KERB - 0.05, 4.0, open);
    let base = select(TOP, STREET, open);
    // Tufts are dealt out evenly, each a fixed stride on from the last, so that
    // any number of them from the first covers the ground without bare spots;
    // a little chance hides the pattern.
    var spot = fract(vec2<f32>(pick(park, 1), pick(park, 2)) + f32(tuft - park) * vec2<f32>(0.7548777, 0.5698403));
    spot = fract(spot + (vec2<f32>(pick(tuft, 1), pick(tuft, 2)) - 0.5) * 0.02);
    var local = (spot * 2.0 - 1.0) * half;
    if daisy {
        // Daisies keep to their own little groups.
        local = (vec2<f32>(pick(tuft, 1), pick(tuft, 2)) * 2.0 - 1.0) * half;
    }
    let turn = pick(own, 3) * 6.2832;
    local += vec2<f32>(cos(turn), sin(turn)) * sqrt(pick(own, 4)) * select(0.17, 0.6, daisy);
    var gone = false;
    if open {
        // Not on the streets.
        let at = block.xy + local;
        gone = all(at > view.town.xy) && all(at < view.town.zw);
    } else {
        gone = max(abs(local.x), abs(local.y)) > HALF - KERB - 0.02;
        if block.z < 2.5 {
            gone = gone || abs(local.x) < 0.92 + pick(own, 5) * 0.05;
        } else {
            gone = gone || (abs(local.x) < 3.65 && abs(local.y) < 2.85);
        }
    }
    let root = block.xy + local;
    let away = length(vec3<f32>(root.x, base, root.y) - view.eye.xyz);
    let near = 1.0 - smoothstep(24.0, 34.0, away);
    let blowing = view.screen.w;
    let flutter = sin(view.eye.w * 9.0 + f32(number) * 1.7);

    var out: Sprig;
    var world: vec3<f32>;
    out.normal = vec3<f32>(0.0, 1.0, 0.0);
    if daisy {
        let height = (0.17 + 0.09 * pick(own, 6)) * near;
        let push = blowing * (0.28 * gust(root) + 0.04 * flutter);
        let head = vec3<f32>(root.x + DOWNWIND.x * push * height, base + height * (1.0 - 0.3 * push * push), root.y + DOWNWIND.y * push * height);
        if stem {
            let corner = square(part % 6u);
            let toward = view.eye.xyz - head;
            let side = normalize(vec3<f32>(-toward.z, 0.0, toward.x));
            world = mix(vec3<f32>(root.x, base, root.y), head, corner.y * 0.5 + 0.5) + side * corner.x * 0.006;
            out.uv = corner;
            out.own = vec2<f32>(0.0, 2.0);
            gone = gone || part > 5u;
        } else {
            let corner = square(part % 6u);
            let size = (0.045 + 0.02 * pick(own, 7)) * near;
            let tilt = vec2<f32>(pick(own, 8) - 0.5, pick(own, 9) - 0.5) * 0.5;
            world = head + vec3<f32>(corner.x, dot(corner, tilt), corner.y) * size;
            out.uv = corner;
            out.own = vec2<f32>(pick(own, 10), 1.0);
            gone = gone || part > 5u;
        }
    } else {
        // Each leans out from its tuft, more the higher up it is.
        let lean_turn = turn + (pick(own, 11) - 0.5) * 1.6;
        let lean = vec2<f32>(cos(lean_turn), sin(lean_turn));
        let tall = (0.08 + 0.17 * pick(own, 8) * pick(tuft, 9) + 0.05 * pick(tuft, 10)) * near;
        let bend = 0.25 + 0.75 * pick(own, 12);
        var t: f32;
        var side: f32;
        if part < 6u {
            let corner = square(part) * 0.5 + 0.5;
            t = corner.y * 0.65;
            side = corner.x - 0.5;
        } else {
            var tip = array<vec2<f32>, 3>(vec2<f32>(-0.5, 0.65), vec2<f32>(0.5, 0.65), vec2<f32>(0.0, 1.0));
            side = tip[part - 6u].x;
            t = tip[part - 6u].y;
        }
        let wide = 0.022 * (1.0 - t * 0.55) * block.w;
        let across = vec2<f32>(-lean.y, lean.x) * side * wide;
        let out_by = tall * bend * t * t * 0.8;
        let push = blowing * (0.5 * gust(root) + 0.06 * flutter);
        let blown = DOWNWIND * tall * push * t * t;
        world = vec3<f32>(
            root.x + lean.x * out_by + across.x + blown.x,
            base + tall * t * (1.0 - 0.35 * bend * t) * (1.0 - 0.28 * push * push * t),
            root.y + lean.y * out_by + across.y + blown.y,
        );
        out.uv = vec2<f32>(side + 0.5, t);
        out.own = vec2<f32>(pick(tuft, 13) * 0.7 + pick(own, 14) * 0.3, 0.0);
        out.normal = normalize(vec3<f32>(-lean.x * 0.5, bend * t + 0.4, -lean.y * 0.5));
    }
    out.position = project(world);
    if gone || near <= 0.0 {
        out.position = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    return out;
}

@fragment
fn grass_fragment(in: Sprig) -> @location(0) vec4<f32> {
    let sun = vec3<f32>(1.0, 0.93, 0.80) * 2.9;
    let sky = vec3<f32>(0.36, 0.45, 0.62) * 0.8;
    if in.own.y > 1.5 {
        return vec4<f32>(film(vec3<f32>(0.035, 0.09, 0.012) * (sky + sun * 0.3)), 1.0);
    }
    if in.own.y > 0.5 {
        let out_from = length(in.uv);
        let petals = 0.45 + 0.55 * pow(abs(cos(atan2(in.uv.y, in.uv.x) * 6.0)), 0.6);
        if out_from > petals {
            discard;
        }
        var albedo = vec3<f32>(0.72, 0.72, 0.68) * (0.7 + 0.3 * out_from);
        if out_from < 0.3 {
            albedo = vec3<f32>(0.75, 0.47, 0.012);
        }
        return vec4<f32>(film(albedo * (sky + sun * 0.3)), 1.0);
    }
    let t = in.uv.y;
    var albedo = mix(vec3<f32>(0.022, 0.06, 0.009), vec3<f32>(0.14, 0.27, 0.035), t);
    albedo = mix(albedo, vec3<f32>(0.30, 0.25, 0.07) * (0.35 + 0.65 * t), smoothstep(0.62, 0.9, in.own.x));
    let open = 0.35 + 0.65 * t;
    let toward_sun = max(dot(normalize(in.normal), SUN), 0.0);
    return vec4<f32>(film(albedo * (sky * open + sun * (toward_sun * 0.4 + 0.2) * open)), 1.0);
}

// Dry leaves tumbling along with the wind, in a square that goes with the
// walker.
@vertex
fn leaf_vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) number: u32) -> Sprig {
    const ROUND: f32 = 36.0;
    let time = view.eye.w;
    let speed = 0.6 + 1.3 * pick(number, 40);
    var at = vec2<f32>(pick(number, 41), pick(number, 42)) * ROUND + DOWNWIND * speed * time;
    at += vec2<f32>(-DOWNWIND.y, DOWNWIND.x) * sin(time * 1.7 + pick(number, 43) * 6.0) * 0.5;
    at = view.eye.xz + (fract((at - view.eye.xz) / ROUND + 0.5) - 0.5) * ROUND;
    let local = at - round(at / APART) * APART;
    let inside = all(at > view.town.xy) && all(at < view.town.zw);
    let ground = select(STREET, TOP, inside && max(abs(local.x), abs(local.y)) < HALF) + 0.02;

    // Lifted in hops by the gusts, and turning over as it goes.
    let phase = time * (3.0 + 3.0 * pick(number, 44)) + pick(number, 45) * 6.2832;
    let hop = max(sin(phase * 0.5), 0.0) * max(gust(at) - 0.45, 0.0) * 0.55;
    let spin = phase * (0.6 + pick(number, 46));
    let roll = sin(phase) * 1.3 * min(hop * 6.0, 1.0);
    let along = vec3<f32>(cos(spin), 0.0, sin(spin));
    let side = vec3<f32>(-along.z * cos(roll), sin(roll), along.x * cos(roll));
    let half = 0.07 + 0.06 * pick(number, 47);
    let corner = square(index);
    let world = vec3<f32>(at.x, ground + hop + abs(sin(roll)) * half * 0.6, at.y)
        + along * corner.y * half + side * corner.x * half * 0.62;

    var out: Sprig;
    out.position = project(world);
    out.uv = corner;
    out.own = vec2<f32>(pick(number, 48), 0.0);
    out.normal = vec3<f32>(0.0, 1.0, 0.0);
    return out;
}

@fragment
fn leaf_fragment(in: Sprig) -> @location(0) vec4<f32> {
    if abs(in.uv.x) > (1.0 - in.uv.y * in.uv.y) * (0.9 - 0.15 * in.uv.y) {
        discard;
    }
    var albedo = mix(vec3<f32>(0.36, 0.25, 0.05), vec3<f32>(0.20, 0.09, 0.025), in.own.x);
    albedo *= 1.0 + 0.6 * (1.0 - smoothstep(0.02, 0.1, abs(in.uv.x)));
    return vec4<f32>(lit(albedo, vec3<f32>(0.0, 1.0, 0.0)), 1.0);
}
