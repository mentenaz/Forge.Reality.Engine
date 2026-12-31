// SPDX-License-Identifier: GPL-3.0-or-later
// Furniture for the garden, the house, the office and the lounge, traced through shapes
// described by how far off they are. A unit is a metre; the floor is at y = 0.

struct Uniforms {
    // The eye, and in w the height of the picture in pixels.
    eye: vec4<f32>,
    // Where the screen points, scaled so that its edges are at -1 and 1.
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // Toward the sun; w is the width of the picture in pixels.
    light: vec4<f32>,
    // How much detail, 1 to 6, whether to draw quickly, which set, and which
    // piece of it, 6 for all.
    stage: vec4<f32>,
    // In x, the seconds the fire has been burning.
    clock: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: Uniforms;
// The room as last drawn, with in alpha how far off each thing in it is. The
// fire is laid over it every frame.
@group(0) @binding(1) var picture: texture_2d<f32>;

const OUTDOOR: u32 = 0u;
const INDOOR: u32 = 1u;
const OFFICE: u32 = 2u;
const LOUNGE: u32 = 3u;
const ALL: u32 = 6u;

struct Hit {
    away: f32,
    stuff: u32,
};

fn chance(at: vec2<f32>) -> f32 {
    var p = fract(vec3<f32>(at.xyx) * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

fn grain(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let t = fract(at);
    let s = t * t * (3.0 - 2.0 * t);
    return mix(
        mix(chance(cell), chance(cell + vec2<f32>(1.0, 0.0)), s.x),
        mix(chance(cell + vec2<f32>(0.0, 1.0)), chance(cell + vec2<f32>(1.0, 1.0)), s.x),
        s.y,
    );
}

fn cloudy(at: vec2<f32>) -> f32 {
    return grain(at) * 0.55 + grain(at * 2.13 + 7.1) * 0.3 + grain(at * 4.71 + 3.7) * 0.15;
}

// ---- The scene ----

// Where a piece stands among all six, two rows of three.
fn place(which: u32) -> vec3<f32> {
    let column = f32(which % 3u) - 1.0;
    let row = f32(which / 3u);
    return vec3<f32>(column * 2.45, 0.0, -1.35 + row * 2.7);
}

// Half the size of the space a piece takes, and the height of its middle.
fn reach(which: u32) -> vec4<f32> {
    let shown = u32(view.stage.z);
    var size = vec4<f32>(1.0, 0.65, 0.95, 0.6);
    if shown == OUTDOOR {
        if which == 3u {
            size = vec4<f32>(1.2, 0.65, 0.95, 0.6);
        }
        if which == 2u {
            size = vec4<f32>(1.15, 1.2, 1.1, 1.2);
        }
    } else if shown == INDOOR {
        if which == 1u {
            size = vec4<f32>(0.9, 0.55, 1.12, 0.5);
        } else if which == 3u {
            size = vec4<f32>(0.6, 0.98, 0.3, 0.95);
        } else if which == 5u {
            size = vec4<f32>(0.8, 0.68, 0.3, 0.65);
        }
    } else if shown == LOUNGE {
        if which == 0u {
            size = vec4<f32>(0.95, 1.1, 0.5, 1.08);
        } else if which == 2u {
            size = vec4<f32>(1.08, 0.5, 0.78, 0.45);
        } else if which == 5u {
            size = vec4<f32>(0.85, 0.9, 0.62, 0.86);
        }
    } else {
        size = vec4<f32>(0.95, 0.95, 0.95, 0.93);
        // The meeting table's chairs stand well out.
        if which == 3u {
            size = vec4<f32>(1.3, 0.6, 1.3, 0.56);
        }
    }
    return size;
}

fn piece(start: Hit, which: u32, p: vec3<f32>) -> Hit {
    let shown = u32(view.stage.z);
    let id = shown * 6u + which;
    switch id {
        case 0u: {
            return park_bench(start, p);
        }
        case 1u: {
            return picnic_table(start, p);
        }
        case 2u: {
            return parasol_table(start, p);
        }
        case 3u: {
            return lounger(start, p);
        }
        case 4u: {
            return planter(start, p);
        }
        case 5u: {
            return barbecue(start, p);
        }
        case 6u: {
            return sofa(start, p);
        }
        case 7u: {
            return bed(start, p);
        }
        case 8u: {
            return dining_table(start, p);
        }
        case 9u: {
            return bookcase(start, p);
        }
        case 10u: {
            return armchair(start, p);
        }
        case 11u: {
            return sideboard(start, p);
        }
        case 12u: {
            return desk(start, p);
        }
        case 13u: {
            return swivel_chair(start, spun(p, -0.6));
        }
        case 14u: {
            return filing_cabinet(start, p);
        }
        case 15u: {
            return meeting_table(start, p);
        }
        case 16u: {
            return whiteboard(start, p);
        }
        case 17u: {
            return water_cooler(start, p);
        }
        case 18u: {
            return fireplace(start, p);
        }
        case 19u: {
            return television(start, p);
        }
        case 20u: {
            return corner_sofa(start, p);
        }
        case 21u: {
            return coffee_table(start, p);
        }
        case 22u: {
            return chaise(start, p);
        }
        default: {
            return rocking_chair(start, p);
        }
    }
}

// How near the nearest thing is, leaving out the floor.
fn things(at: vec3<f32>) -> Hit {
    var hit = Hit(1.0e3, F_FLOOR);
    let asked = u32(view.stage.w);
    for (var i = 0u; i < 6u; i++) {
        if asked != ALL && asked != i {
            continue;
        }
        var p = at;
        if asked == ALL {
            p -= place(i);
        }
        let size = reach(i);
        let bound = block(p, vec3<f32>(0.0, size.w, 0.0), size.xyz, 0.0);
        if bound > 0.3 {
            hit = add(hit, bound, F_FLOOR);
        } else {
            hit = piece(hit, i, p);
        }
    }
    return hit;
}

fn scene(at: vec3<f32>) -> Hit {
    return add(things(at), at.y, F_FLOOR);
}

fn normal_at(p: vec3<f32>) -> vec3<f32> {
    let e = 0.0015;
    let a = vec3<f32>(1.0, -1.0, -1.0);
    let b = vec3<f32>(-1.0, -1.0, 1.0);
    let c = vec3<f32>(-1.0, 1.0, -1.0);
    let d = vec3<f32>(1.0, 1.0, 1.0);
    return normalize(a * scene(p + a * e).away + b * scene(p + b * e).away + c * scene(p + c * e).away + d * scene(p + d * e).away);
}

fn sunlit(origin: vec3<f32>, sun: vec3<f32>) -> f32 {
    var lit = 1.0;
    var along = 0.01;
    for (var i = 0; i < 64; i++) {
        let p = origin + sun * along;
        let near = scene(p).away;
        lit = min(lit, 14.0 * near / along);
        along += clamp(near, 0.008, 0.2);
        if lit < 0.01 || along > 4.0 || p.y > 2.5 {
            break;
        }
    }
    return clamp(lit, 0.0, 1.0);
}

fn openness(p: vec3<f32>, normal: vec3<f32>) -> f32 {
    var hidden = 0.0;
    var weight = 1.0;
    for (var i = 1; i <= 5; i++) {
        let out = 0.035 * f32(i);
        hidden += max(out - scene(p + normal * out).away, 0.0) * weight / out;
        weight *= 0.65;
    }
    return clamp(1.0 - 0.5 * hidden, 0.15, 1.0);
}

// The floor of each setting: paving, boards or carpet squares.
fn floor_colour(p: vec3<f32>) -> vec3<f32> {
    let shown = u32(view.stage.z);
    if shown == OUTDOOR {
        let size = 0.6;
        let cell = floor(p.xz / size);
        let edge = min(fract(p.xz / size), 1.0 - fract(p.xz / size)) * size;
        var stone = vec3<f32>(0.34, 0.31, 0.27) * (0.75 + 0.4 * chance(cell) + 0.3 * cloudy(p.xz * 11.0));
        stone = mix(vec3<f32>(0.08, 0.1, 0.035), stone, smoothstep(0.004, 0.012, min(edge.x, edge.y)));
        return stone;
    }
    if shown == INDOOR || shown == LOUNGE {
        let row = floor(p.z / 0.16);
        let along = p.x + chance(vec2<f32>(row, 1.0)) * 1.4;
        let board = vec2<f32>(floor(along / 1.4), row);
        let lines = grain(vec2<f32>(p.x * 3.0 + grain(p.xz * 2.0) * 3.0, p.z * 90.0));
        var wood = mix(vec3<f32>(0.2, 0.1, 0.04), vec3<f32>(0.38, 0.22, 0.1), lines) * (0.75 + 0.5 * chance(board));
        let gap = min(min(fract(p.z / 0.16), 1.0 - fract(p.z / 0.16)) * 0.16, min(fract(along / 1.4), 1.0 - fract(along / 1.4)) * 1.4);
        return wood * (0.35 + 0.65 * smoothstep(0.0, 0.004, gap));
    }
    let cell = floor(p.xz / 0.5);
    let turn = cell.x + cell.y - 2.0 * floor((cell.x + cell.y) / 2.0);
    let weave = select(grain(p.xz * vec2<f32>(220.0, 30.0)), grain(p.xz * vec2<f32>(30.0, 220.0)), turn > 0.5);
    return vec3<f32>(0.12, 0.14, 0.17) * (0.75 + 0.5 * weave);
}

// The sky outdoors, a plain wall's colour within.
fn backdrop(ray: vec3<f32>) -> vec3<f32> {
    let shown = u32(view.stage.z);
    let height = clamp(ray.y, 0.0, 1.0);
    if shown == OUTDOOR {
        return mix(vec3<f32>(0.6, 0.7, 0.82), vec3<f32>(0.16, 0.3, 0.62), pow(height, 0.6));
    }
    if shown == INDOOR || shown == LOUNGE {
        return mix(vec3<f32>(0.55, 0.45, 0.33), vec3<f32>(0.3, 0.26, 0.2), height);
    }
    return mix(vec3<f32>(0.5, 0.54, 0.58), vec3<f32>(0.26, 0.29, 0.33), height);
}

fn shade(p: vec3<f32>, ray: vec3<f32>, stuff: u32) -> vec3<f32> {
    let sun = view.light.xyz;
    let normal = normal_at(p);
    // Wear and the grain of a piece stay with it, wherever it stands.
    var on = p;
    let asked = u32(view.stage.w);
    if asked == ALL && stuff != F_FLOOR {
        let column = clamp(round(p.x / 2.45), -1.0, 1.0);
        on -= vec3<f32>(column * 2.45, 0.0, select(-1.35, 1.35, p.z > 0.0));
    }
    let what = piece_surface(on, normal, stuff);
    var color = what.color;
    if view.stage.x >= 5.0 {
        // Years: dirt low down and in patches, and pale rubbed edges.
        let dirt = smoothstep(0.55, 0.8, cloudy((on.xz + on.y) * 5.0));
        color *= 1.0 - 0.18 * dirt;
        if u32(view.stage.z) == OUTDOOR && stuff >= F_WOOD_X && stuff <= F_WOOD_Z {
            color = mix(color, vec3<f32>(0.27, 0.25, 0.21), 0.55 * smoothstep(0.45, 0.75, cloudy((on.xz + on.y) * 3.0 + 9.0)));
        }
        if stuff == F_FLOOR {
            color *= 1.0 - 0.12 * smoothstep(0.5, 0.8, cloudy(p.xz * 1.3));
        }
    }
    var direct = max(dot(normal, sun), 0.0);
    var open = 1.0;
    if view.stage.x >= 6.0 && view.stage.y < 0.5 {
        let lifted = p + normal * 0.006;
        if direct > 0.0 {
            direct *= sunlit(lifted, sun);
        }
        open = openness(p, normal);
    }
    let sky = mix(vec3<f32>(0.2, 0.17, 0.13), vec3<f32>(0.36, 0.45, 0.6), normal.y * 0.5 + 0.5);
    var lit = color * (vec3<f32>(1.45, 1.32, 1.12) * direct + sky * open * 1.2);
    if view.stage.x >= 4.0 {
        // Shine, and for metal and glass what they mirror.
        let half = normalize(sun - ray);
        let sharp = mix(30.0, 140.0, what.shine);
        lit += vec3<f32>(1.0, 0.93, 0.82) * what.shine * direct * pow(max(dot(normal, half), 0.0), sharp);
        let back = reflect(ray, normal);
        let mirrored = select(vec3<f32>(0.12, 0.1, 0.08), backdrop(back) * 1.2, back.y > -0.05);
        let glance = pow(1.0 - clamp(-dot(ray, normal), 0.0, 1.0), 4.0);
        lit = mix(lit, mirrored * mix(vec3<f32>(1.0), what.color * 1.6, what.metal), clamp(what.metal * 0.6 + what.shine * glance * 0.5, 0.0, 0.85) * open);
    }
    if stuff == F_LAMPSHADE {
        lit += vec3<f32>(0.7, 0.45, 0.2);
    }
    if stuff == F_SCREEN && u32(view.stage.z) == LOUNGE && view.stage.x >= 4.0 && normal.z > 0.7 {
        // Hills under an evening sky on the television.
        let q = on.xy - vec2<f32>(0.0, 0.93);
        var shown = mix(vec3<f32>(0.75, 0.4, 0.16), vec3<f32>(0.08, 0.17, 0.38), clamp(q.y * 3.0 + 0.2, 0.0, 1.0));
        if length(q - vec2<f32>(0.22, 0.06)) < 0.055 {
            shown = vec3<f32>(1.0, 0.75, 0.3);
        }
        if q.y < 0.02 + 0.07 * sin(q.x * 7.0 + 1.0) {
            shown = vec3<f32>(0.06, 0.12, 0.09);
        }
        if q.y < -0.11 + 0.05 * sin(q.x * 11.0 - 0.5) {
            shown = vec3<f32>(0.015, 0.045, 0.025);
        }
        return lit + shown * 0.85;
    }
    if stuff == F_SCREEN && view.stage.x >= 4.0 && normal.z > 0.7 {
        // A window of work on it.
        let q = on.xy - vec2<f32>(0.0, 1.075);
        var shown = vec3<f32>(0.03, 0.09, 0.2);
        if abs(q.x) < 0.25 && abs(q.y) < 0.14 {
            shown = vec3<f32>(0.55, 0.57, 0.6);
            if q.y > 0.11 {
                shown = vec3<f32>(0.08, 0.16, 0.35);
            } else if abs(fract(q.y / 0.028) - 0.5) < 0.18 && q.x < 0.2 * chance(vec2<f32>(floor(q.y / 0.028), 4.0)) {
                shown = vec3<f32>(0.12, 0.13, 0.15);
            }
        }
        lit += shown * 0.9;
    }
    return lit;
}

// What is seen along a ray, and in w how far off it is.
fn trace(ray: vec3<f32>) -> vec4<f32> {
    let eye = view.eye.xyz;
    var along = 0.0;
    for (var i = 0; i < 180; i++) {
        let p = eye + ray * along;
        let hit = scene(p);
        if hit.away < 0.0006 * along {
            var color = shade(p, ray, hit.stuff);
            // The floor runs off into the distance.
            color = mix(color, backdrop(vec3<f32>(ray.x, 0.0, ray.z)), smoothstep(9.0, 26.0, along));
            return vec4<f32>(color, along);
        }
        along += hit.away * 0.85;
        if along > 30.0 {
            break;
        }
    }
    return vec4<f32>(backdrop(ray), 100.0);
}

@vertex
fn furniture_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn furniture_fragment(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(view.light.w, view.eye.w);
    var color = vec3<f32>(0.0);
    var away = 100.0;
    // Four looks through each pixel, so edges are smooth; one while moving.
    let looks = select(4, 1, view.stage.y > 0.5);
    for (var i = 0; i < looks; i++) {
        var within = vec2<f32>(f32(i % 2), f32(i / 2)) * 0.5 - 0.25;
        if looks == 1 {
            within = vec2<f32>(0.0);
        }
        let at = (pixel.xy + within) / size * 2.0 - 1.0;
        let ray = normalize(view.forward.xyz + view.right.xyz * at.x - view.up.xyz * at.y);
        let traced = trace(ray);
        let seen = traced.rgb;
        color += seen / (1.0 + seen * 0.22) * 1.12;
        away = min(away, traced.w);
    }
    return vec4<f32>(color / f32(looks), away);
}

// ---- The fire ----

// Smooth chance in three directions.
fn drift(p: vec3<f32>) -> f32 {
    let level = floor(p.y);
    let t = fract(p.y);
    let below = grain(p.xz + vec2<f32>(level * 17.3, level * 9.1));
    let above = grain(p.xz + vec2<f32>((level + 1.0) * 17.3, (level + 1.0) * 9.1));
    return mix(below, above, t * t * (3.0 - 2.0 * t));
}

// How hot the flame is at a place above the hearth, 0 where there is none.
fn flame(q: vec3<f32>, time: f32) -> f32 {
    let height = (q.y - 0.15) / 0.5;
    let lift = max(height, 0.0);
    // Bent by slow swirls, more the higher it reaches.
    let low = vec3<f32>(q.x * 7.0, q.y * 6.0 - time * 2.2, q.z * 4.0);
    let swirl = vec2<f32>(drift(low), drift(low + vec3<f32>(5.2, 0.0, 3.1))) - 0.5;
    let bent = q + vec3<f32>(swirl.x * 0.17 * (lift + 0.15), swirl.y * 0.05, 0.0);
    let x = bent.x / (0.29 - 0.1 * clamp(height, 0.0, 1.0));
    let z = bent.z / 0.072;
    let body = 0.6 * (1.0 - x * x - z * z) - 0.75 * height;
    // Too far outside for anything below to make it burn.
    if body < -1.6 {
        return 0.0;
    }
    // Coarse, middling and fine, the finer rising the faster. It changes
    // little from front to back, so that looking through does not blur it.
    let coarse = drift(vec3<f32>(bent.x * 13.0, bent.y * 6.0 - time * 3.2, bent.z * 6.0));
    let middle = drift(vec3<f32>(bent.x * 30.0 + 3.1, bent.y * 13.0 - time * 6.6, bent.z * 11.0));
    let fine = drift(vec3<f32>(bent.x * 66.0 + 7.7, bent.y * 27.0 - time * 12.5, bent.z * 20.0));
    let torn = coarse * 0.54 + middle * 0.31 + fine * 0.15;
    // Upright streaks that part it into tongues.
    let tongue = drift(vec3<f32>(bent.x * 24.0, bent.y * 3.0 - time * 2.6, 0.5));
    let heat = body + (torn - 0.5) * 2.7 + (tongue - 0.5) * 1.3 * (0.3 + lift);
    return clamp(heat, 0.0, 1.0) * smoothstep(-0.04, 0.1, height);
}

@fragment
fn fire_fragment(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let seen = textureLoad(picture, vec2<i32>(pixel.xy), 0);
    var color = seen.rgb;
    let asked = u32(view.stage.w);
    if u32(view.stage.z) != LOUNGE || (asked != ALL && asked != 0u) || view.stage.x < 2.0 {
        return vec4<f32>(color, 1.0);
    }
    var hearth = vec3<f32>(0.0);
    if asked == ALL {
        hearth = place(0u);
    }
    let time = view.clock.x;
    let size = vec2<f32>(view.light.w, view.eye.w);
    let at = pixel.xy / size * 2.0 - 1.0;
    let ray = normalize(view.forward.xyz + view.right.xyz * at.x - view.up.xyz * at.y);
    let origin = view.eye.xyz - hearth;
    let flicker = 0.7 + 0.45 * drift(vec3<f32>(0.3, time * 6.0, 0.7)) + 0.12 * sin(time * 13.0);

    if seen.a < 50.0 {
        let p = origin + ray * seen.a;
        // Firelight on the hearth, inside the opening and out over the floor.
        let off = (p - vec3<f32>(0.0, 0.3, 0.03)) * vec3<f32>(1.0, 1.3, 1.0);
        var reach = 1.0 / (1.0 + 9.0 * dot(off, off));
        reach *= smoothstep(-0.24, -0.1, p.z);
        // The face of the surround looks away from the fire.
        let front = p.z > 0.075 && p.z < 0.16 && p.y > 0.06 && (abs(p.x) > 0.408 || p.y > 0.728);
        if front {
            reach *= 0.15;
        }
        color += (color * 2.6 + 0.02) * vec3<f32>(1.0, 0.42, 0.11) * reach * flicker;
        // Cracks of ember in the logs.
        if abs(p.x) < 0.33 && p.y > 0.118 && p.y < 0.23 && abs(p.z) < 0.125 {
            let cracked = drift(vec3<f32>(p.x * 42.0, p.y * 42.0, p.z * 42.0));
            let breathing = 0.65 + 0.35 * sin(time * 2.6 + cracked * 31.0 + p.x * 20.0);
            color += vec3<f32>(1.5, 0.3, 0.02) * smoothstep(0.5, 0.72, cracked) * breathing;
        }
    }

    // Through the box the flames stay within, adding their light.
    let low = vec3<f32>(-0.36, 0.13, -0.14);
    let high = vec3<f32>(0.36, 0.74, 0.11);
    let one = (low - origin) / ray;
    let other = (high - origin) / ray;
    let near = min(one, other);
    let far = max(one, other);
    let start = max(max(near.x, max(near.y, near.z)), 0.0);
    let end = min(min(far.x, min(far.y, far.z)), seen.a);
    if end > start {
        let step = (end - start) / 72.0;
        // Starting each pixel a little differently hides the steps.
        var along = start + step * chance(pixel.xy);
        var glow = vec3<f32>(0.0);
        var through = 1.0;
        for (var i = 0; i < 72; i++) {
            let q = origin + ray * along;
            let heat = flame(q, time);
            if heat > 0.0 {
                var hue = mix(vec3<f32>(0.34, 0.008, 0.0), vec3<f32>(1.25, 0.2, 0.0), smoothstep(0.03, 0.26, heat));
                hue = mix(hue, vec3<f32>(1.8, 0.72, 0.03), smoothstep(0.28, 0.5, heat));
                hue = mix(hue, vec3<f32>(1.95, 1.3, 0.22), smoothstep(0.54, 0.76, heat));
                hue = mix(hue, vec3<f32>(2.0, 1.85, 1.05), smoothstep(0.84, 1.0, heat));
                // Blue at the root, where the gas first burns.
                hue = mix(hue, vec3<f32>(0.05, 0.3, 0.9), 0.5 * (1.0 - smoothstep(0.165, 0.198, q.y)));
                let thick = smoothstep(0.0, 0.07, heat) * step * 34.0;
                glow += through * hue * thick;
                through *= exp(-thick * 0.85);
                if through < 0.03 {
                    break;
                }
            }
            along += step;
        }
        color = color * through + (vec3<f32>(1.0) - exp(-glow * 1.15)) * 1.04;
    }

    // Sparks going up.
    for (var i = 0; i < 16; i++) {
        let n = f32(i);
        let age = fract(time * (0.35 + 0.4 * chance(vec2<f32>(n, 1.0))) + chance(vec2<f32>(n, 2.0)));
        let spark = vec3<f32>(
            (chance(vec2<f32>(n, 3.0)) - 0.5) * 0.4 + 0.035 * sin(age * 11.0 + n),
            0.24 + age * 0.48,
            (chance(vec2<f32>(n, 4.0)) - 0.5) * 0.12,
        );
        let toward = dot(spark - origin, ray);
        if toward < seen.a {
            let miss = length(origin + ray * toward - spark);
            color += vec3<f32>(1.6, 0.65, 0.1) * exp(-miss * miss / 0.000012) * (1.0 - age);
        }
    }
    return vec4<f32>(color, 1.0);
}
