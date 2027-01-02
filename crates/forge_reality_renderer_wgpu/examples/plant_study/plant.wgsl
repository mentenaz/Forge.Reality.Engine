// SPDX-License-Identifier: GPL-3.0-or-later
// Potted plants: veins and markings painted on each leaf from where it is
// drawn, a sun with a map of its shadows, light through the thin ones, and a
// gentle wind.

// How many times further than about the cottage things are seen clearly.
override SIGHT: f32 = 1.0;

struct Uniforms {
    // From the world to the screen, and to the sun's map of shadows.
    screen: mat4x4<f32>,
    shadow: mat4x4<f32>,
    eye: vec4<f32>,
    sun: vec4<f32>,
    // In x how many things have been added, in y the seconds gone by, in z how
    // hard the wind blows; in w how far off the room fades, or 0 out of doors.
    settings: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: Uniforms;
@group(0) @binding(1) var shadows: texture_depth_2d;
@group(0) @binding(2) var compare: sampler_comparison;

const FLOOR: u32 = 0u;
const POT: u32 = 1u;
const SOIL: u32 = 2u;
const STEM: u32 = 3u;
const MONSTERA: u32 = 4u;
const BLADE: u32 = 5u;
const LEAFLET: u32 = 6u;
const GLOSSY: u32 = 7u;
const SUCCULENT: u32 = 8u;
const ROUND: u32 = 9u;
const PETAL: u32 = 10u;
const CACTUS: u32 = 13u;
const LAWN: u32 = 14u;

struct Corner {
    @builtin(position) screen: vec4<f32>,
    @location(0) world: vec3<f32>,
    // Where it is with no wind, which what is painted stays with.
    @location(1) built: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) color: vec3<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) @interpolate(flat) kind: u32,
};

fn blown(p: vec3<f32>, sway: f32) -> vec3<f32> {
    let time = view.settings.y;
    let way = vec3<f32>(
        sin(time * 1.7 + p.x * 3.0 + p.z * 2.0),
        0.35 * sin(time * 2.9 + p.y * 7.0 + p.x * 5.0),
        cos(time * 1.3 + p.z * 3.0 + p.y * 2.0),
    );
    return p + way * sway * 0.018 * view.settings.z;
}

// Turns a way about the upright.
fn turned(v: vec3<f32>, turn: f32) -> vec3<f32> {
    let c = cos(turn);
    let s = sin(turn);
    return vec3<f32>(c * v.x + s * v.z, v.y, c * v.z - s * v.x);
}

// Where a corner of a plant is, stood where this copy of it is.
fn stood(position: vec3<f32>, place: vec3<f32>, turn: f32, size: f32, sway: f32) -> vec3<f32> {
    return blown(place + turned(position, turn) * size, sway * size);
}

@vertex
fn plant_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) kind: u32,
    @location(5) sway: f32,
    @location(6) place: vec3<f32>,
    @location(7) turn: f32,
    @location(8) size: f32,
) -> Corner {
    let world = stood(position, place, turn, size, sway);
    return Corner(view.screen * vec4<f32>(world, 1.0), world, position, turned(normal, turn), color, uv, kind);
}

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

// Whether a place on a leaf is cut away: the Swiss cheese plant's splits and
// holes, and the scalloped edge of a geranium leaf.
fn cut(kind: u32, uv: vec2<f32>, p: vec3<f32>) -> bool {
    let u = abs(uv.x);
    let t = uv.y;
    if kind == MONSTERA {
        // Slits run in from the edge, slanting toward the tip.
        let slot = fract((t - u * 0.22) * 5.5);
        if u > 0.5 + 0.12 * grain(vec2<f32>(t * 9.0, p.x * 20.0)) && slot < 0.2 * smoothstep(0.45, 1.0, u) && t > 0.18 && t < 0.86 {
            return true;
        }
        // And a few holes beside the middle vein.
        let cell = vec2<f32>(floor(t * 7.0), sign(uv.x));
        let at = vec2<f32>((u - 0.24) / 0.07, (fract(t * 7.0) - 0.5) / 0.3);
        return t > 0.25 && t < 0.75 && chance(cell + floor(p.xz * 40.0) * 0.0 + 3.0) > 0.55 && dot(at, at) < 1.0;
    }
    if kind == ROUND {
        return u > 0.93 + 0.07 * abs(sin(t * 34.0));
    }
    return false;
}

// How near a place is to a vein: the middle one, and side ones slanting off it.
fn veins(u: f32, t: f32, spacing: f32, slant: f32) -> f32 {
    let side = abs(u);
    let middle = 1.0 - smoothstep(0.012, 0.05, side * (1.0 - 0.5 * t));
    let along = fract((t - side * slant) * spacing);
    let off = min(along, 1.0 - along);
    let branch = (1.0 - smoothstep(0.02, 0.09, off)) * (1.0 - smoothstep(0.5, 0.95, side));
    return max(middle, branch * 0.8);
}

struct Surface {
    color: vec3<f32>,
    shine: f32,
    // How much light comes through from behind.
    through: f32,
};

fn surface(corner: Corner) -> Surface {
    let p = corner.built;
    let u = corner.uv.x;
    let t = corner.uv.y;
    let color = corner.color;
    let leafy = cloudy(vec2<f32>(u * 5.0, t * 9.0) + p.xz * 8.0);
    var green = color * (0.82 + 0.36 * leafy) * (0.95 + 0.1 * grain(vec2<f32>(u * 40.0, t * 70.0)));
    switch corner.kind {
        case 0u: {
            let row = floor(p.z / 0.16);
            let run = p.x + chance(vec2<f32>(row, 1.0)) * 1.3;
            let lines = grain(vec2<f32>(p.x * 3.0 + grain(p.xz * 2.0) * 3.0, p.z * 80.0));
            let wood = mix(vec3<f32>(0.19, 0.095, 0.038), vec3<f32>(0.37, 0.21, 0.095), lines)
                * (0.75 + 0.5 * chance(vec2<f32>(floor(run / 1.4), row)));
            let gap = min(min(fract(p.z / 0.16), 1.0 - fract(p.z / 0.16)) * 0.16, min(fract(run / 1.4), 1.0 - fract(run / 1.4)) * 1.4);
            return Surface(wood * (0.4 + 0.6 * smoothstep(0.0, 0.004, gap)), 0.06, 0.0);
        }
        case 1u: {
            let around = vec2<f32>(atan2(p.z, p.x) * 3.0, p.y * 40.0);
            let fired = color * (0.8 + 0.4 * cloudy(around * 2.0 + p.xz * 30.0));
            return Surface(fired, 0.2, 0.0);
        }
        case 2u: {
            return Surface(color * (0.4 + 1.5 * cloudy(p.xz * 90.0)), 0.02, 0.0);
        }
        case 3u: {
            return Surface(color * (0.8 + 0.4 * grain(vec2<f32>(p.y * 90.0, (p.x + p.z) * 300.0))), 0.12, 0.0);
        }
        case 4u: {
            let vein = veins(u, t, 5.5, 0.22);
            return Surface(mix(green, vec3<f32>(0.2, 0.38, 0.07), vein * 0.7), 0.3, 0.35);
        }
        case 5u: {
            // Wavering bands across, and a yellow edge.
            let wave = t * 17.0 + 2.6 * cloudy(vec2<f32>(u * 2.5, t * 12.0) + p.xz * 40.0);
            var banded = mix(green, vec3<f32>(0.2, 0.34, 0.2), smoothstep(0.1, 0.7, sin(wave * 3.1)) * 0.75);
            banded = mix(banded, vec3<f32>(0.62, 0.5, 0.07), smoothstep(0.74, 0.82, abs(u)));
            return Surface(banded, 0.22, 0.12);
        }
        case 6u: {
            let vein = veins(u, t, 6.0, 0.3);
            return Surface(mix(green, green * 1.7, vein * 0.5), 0.1, 0.55);
        }
        case 7u: {
            let vein = veins(u, t, 11.0, 0.08);
            let under = mix(green, vec3<f32>(0.16, 0.22, 0.04), vein * 0.55);
            // The middle vein is flushed red underneath and pale above.
            return Surface(under, 0.75, 0.18);
        }
        case 8u: {
            // A pale bloom, and tips that colour pink.
            var waxy = mix(color, vec3<f32>(0.34, 0.44, 0.45), 0.5 * cloudy(vec2<f32>(u * 3.0, t * 4.0) + p.xz * 60.0));
            waxy = mix(waxy, vec3<f32>(0.55, 0.11, 0.14), smoothstep(0.72, 0.97, t + 0.15 * abs(u) * t));
            return Surface(waxy, 0.12, 0.1);
        }
        case 9u: {
            // Veins fanning from the stalk, and a dark ring.
            let q = vec2<f32>(u, t * 2.0 - 0.15);
            let spoke = abs(fract(atan2(q.x, q.y) * 2.6) - 0.5);
            var round_leaf = mix(green, green * 1.6, (1.0 - smoothstep(0.02, 0.09, spoke)) * 0.45);
            let ring = length(vec2<f32>(u, (t - 0.5) * 2.0));
            round_leaf = mix(round_leaf, vec3<f32>(0.07, 0.055, 0.025), (1.0 - smoothstep(0.05, 0.17, abs(ring - 0.55))) * 0.6);
            return Surface(round_leaf, 0.08, 0.45);
        }
        case 10u: {
            let streak = grain(vec2<f32>(u * 9.0, t * 2.0) + p.xz * 90.0);
            let petal = color * (0.8 + 0.4 * streak) * (0.65 + 0.45 * smoothstep(0.0, 0.5, t));
            return Surface(petal, 0.08, 0.5);
        }
        case 11u: {
            let vein = veins(u, t, 6.0, 0.35);
            return Surface(mix(green, green * 1.6, vein * 0.45), 0.16, 0.45);
        }
        case 12u: {
            // Lines running along the blade.
            let lines = grain(vec2<f32>(u * 7.0, t * 3.0) + p.xz * 30.0);
            return Surface(color * (0.75 + 0.5 * lines) * (0.7 + 0.4 * t), 0.08, 0.35);
        }
        case 13u: {
            // Ribs up the sides, each with its tufts of spines.
            let turn = atan2(p.z, p.x);
            let rib = abs(fract(turn * 1.9) - 0.5);
            let ribbed = green * (0.65 + 0.8 * rib);
            let dots = vec2<f32>((rib - 0.45) / 0.07, (fract(p.y * 34.0) - 0.5) / 0.14);
            let spine = 1.0 - smoothstep(0.6, 1.0, length(dots));
            return Surface(mix(ribbed, vec3<f32>(0.7, 0.66, 0.5), spine), 0.12, 0.0);
        }
        case 14u: {
            // Patches of lighter and darker grass, as on the ground beneath.
            let patchy = 0.6 + 0.8 * cloudy(corner.world.xz * 2.3);
            return Surface(color * patchy * (0.55 + 0.75 * t), 0.0, 0.3);
        }
        default: {
            return Surface(color, 0.1, 0.0);
        }
    }
}

// How much of the sun reaches a place, from the map of what it sees.
fn sunlit(world: vec3<f32>) -> f32 {
    let seen = view.shadow * vec4<f32>(world, 1.0);
    let at = seen.xy * vec2<f32>(0.5, -0.5) + 0.5;
    // Beyond the map everything is in the sun; the samples are still taken, as
    // sampling must not depend on the place.
    let beyond = any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0));
    let size = 1.0 / f32(textureDimensions(shadows).x);
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let off = vec2<f32>(f32(x), f32(y)) * size;
            lit += textureSampleCompareLevel(shadows, compare, at + off, seen.z - 0.0004);
        }
    }
    return select(lit / 9.0, 1.0, beyond);
}

@fragment
fn plant_fragment(corner: Corner) -> @location(0) vec4<f32> {
    let added = view.settings.x;
    if cut(corner.kind, corner.uv, corner.built) {
        discard;
    }
    var what = surface(corner);
    if added < 2.0 && corner.kind != FLOOR {
        what.color = corner.color;
    }
    let ray = normalize(corner.world - view.eye.xyz);
    var normal = normalize(corner.normal);
    // A thin leaf is seen from either side; the underside is paler.
    var under = dot(normal, ray) > 0.0;
    // A lawn is lit as the ground is, whichever way its blades lean.
    if corner.kind == LAWN {
        normal = vec3<f32>(0.0, 1.0, 0.0);
        under = false;
    }
    if under {
        normal = -normal;
        if corner.kind >= MONSTERA && corner.kind != PETAL && corner.kind != CACTUS && added >= 2.0 {
            what.color = mix(what.color, vec3<f32>(0.24, 0.31, 0.13), 0.35);
            what.shine *= 0.3;
        }
    }
    let sun = view.sun.xyz;
    let facing = dot(normal, sun);
    var lit = 1.0;
    let toward = normal * select(-1.0, 1.0, facing > 0.0);
    let seen_lit = sunlit(corner.world + toward * 0.008);
    if added >= 5.0 {
        lit = seen_lit;
    }
    let direct = max(facing, 0.0) * lit;
    let sky_light = mix(vec3<f32>(0.18, 0.15, 0.11), vec3<f32>(0.3, 0.42, 0.62), normal.y * 0.5 + 0.5);
    // In w of the sun, 1 while a house has its ceiling on: pots standing in it
    // see less of the sky.
    var open = 1.0;
    let at = corner.world;
    let kitchen = at.x > 2.844 && at.x < 5.19 && abs(at.z) < 1.5;
    let within = (abs(at.x) < 2.6 && abs(at.z) < 1.89) || kitchen;
    if view.sun.w > 0.5 && within && at.y < 2.6 {
        open = 0.55;
    }
    // A house drawing its garden at night gives w of the eye below 0, and
    // below -1.5 with its lamp lit.
    let night = view.eye.w < 0.0;
    var sunshine = vec3<f32>(1.5, 1.35, 1.12);
    var skyshine = sky_light * open * 1.15;
    if night {
        sunshine = vec3<f32>(0.16, 0.23, 0.4);
        skyshine = mix(vec3<f32>(0.012, 0.012, 0.016), vec3<f32>(0.05, 0.075, 0.14), normal.y * 0.5 + 0.5) * open;
    }
    var color = what.color * (sunshine * direct + skyshine);
    if night {
        if (abs(at.x) > 2.82 || abs(at.z) > 2.11) && !kitchen {
            color += what.color * spill(at);
        } else if view.eye.w < -1.5 && view.sun.w > 0.5 && at.y < 2.6 {
            let to = select(vec3<f32>(1.15, 2.02, 0.2), vec3<f32>(4.144, 2.02, 0.0), kitchen) - at;
            color += what.color * vec3<f32>(1.0, 0.72, 0.4) * 3.0 / (1.0 + 0.8 * dot(to, to));
        }
    }
    if added >= 3.0 {
        let half = normalize(sun - ray);
        color += vec3<f32>(1.0, 0.95, 0.85) * what.shine * direct * select(1.0, 0.2, night) * pow(max(dot(normal, half), 0.0), 45.0);
    }
    if added >= 4.0 {
        // The sun behind a thin leaf comes through it, warmed.
        let behind = max(-facing, 0.0) * lit;
        color += what.color * vec3<f32>(2.4, 2.6, 0.9) * what.through * behind * select(1.0, 0.08, night);
    }
    // Indoors the floor fades toward the walls of the room; out of doors, far
    // things fade into the sky.
    let haze = view.settings.w;
    if haze > 0.0 {
        let away = length(corner.world.xz);
        color = mix(color, vec3<f32>(0.42, 0.47, 0.52), smoothstep(haze, haze + 6.0, away));
    } else {
        let away = length(corner.world - view.eye.xyz);
        let far_off = select(vec3<f32>(0.55, 0.68, 0.85), vec3<f32>(0.02, 0.03, 0.065), night);
        color = mix(color, far_off, smoothstep(22.0 * SIGHT, 55.0 * SIGHT, away));
    }
    return vec4<f32>(color / (1.0 + color * 0.22) * 1.12, 1.0);
}

struct Cast {
    @builtin(position) screen: vec4<f32>,
    @location(0) built: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) kind: u32,
};

@vertex
fn shadow_vertex(
    @location(0) position: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) kind: u32,
    @location(5) sway: f32,
    @location(6) place: vec3<f32>,
    @location(7) turn: f32,
    @location(8) size: f32,
) -> Cast {
    let world = stood(position, place, turn, size, sway);
    return Cast(view.shadow * vec4<f32>(world, 1.0), position, uv, kind);
}

// What is cut from a leaf casts no shadow.
@fragment
fn shadow_fragment(falling: Cast) {
    if cut(falling.kind, falling.uv, falling.built) {
        discard;
    }
}

// ---- Light out of the windows at night ----

// What the lamp and the fire throw out of doors: a warm patch before each
// window and door, fading with distance.
fn spill(p: vec3<f32>) -> vec3<f32> {
    var places = array<vec3<f32>, 7>(
        vec3<f32>(-1.896, 1.4, 2.133),
        vec3<f32>(1.896, 1.4, 2.133),
        vec3<f32>(0.0, 1.1, -2.133),
        vec3<f32>(-2.844, 1.4, 0.0),
        // The kitchen's front, end and back.
        vec3<f32>(3.694, 1.4, 1.75),
        vec3<f32>(5.444, 1.4, 0.0),
        vec3<f32>(4.144, 1.4, -1.75),
    );
    var ways = array<vec3<f32>, 7>(
        vec3<f32>(0.0, 0.0, 1.0),
        vec3<f32>(0.0, 0.0, 1.0),
        vec3<f32>(0.0, 0.0, -1.0),
        vec3<f32>(-1.0, 0.0, 0.0),
        vec3<f32>(0.0, 0.0, 1.0),
        vec3<f32>(1.0, 0.0, 0.0),
        vec3<f32>(0.0, 0.0, -1.0),
    );
    var reach = 0.0;
    for (var i = 0; i < 7; i++) {
        let off = p - places[i];
        let far = dot(off, off);
        let out_way = dot(off, ways[i]) / sqrt(max(far, 0.0001));
        reach += smoothstep(0.15, 0.85, out_way) / (1.0 + 0.45 * far);
    }
    return vec3<f32>(1.0, 0.6, 0.24) * reach * 2.4;
}
