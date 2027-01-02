// SPDX-License-Identifier: GPL-3.0-or-later
// The cottage drawn as triangles: brick, plaster, wood and cloth worked out on
// their faces, a sun with a map of its shadows, and a sky.

struct Uniforms {
    // From the world to the screen, and to the sun's map of shadows.
    screen: mat4x4<f32>,
    shadow: mat4x4<f32>,
    // The eye, with w below 0 at night and below -1.5 with the lamp lit then;
    // then the way to the sun, or the moon, and in its w 1 while the roof and
    // ceiling are on.
    eye: vec4<f32>,
    sun: vec4<f32>,
    // The ways of the screen, right and up scaled to reach its edges.
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // In x the finish of the walls, 0 for brick; in y the seconds gone by, in
    // z 1 while the fire is lit, and in w how high the chimney pots reach.
    finish: vec4<f32>,
    // Where each moving part now is.
    parts: array<mat4x4<f32>, 16>,
};

@group(0) @binding(0) var<uniform> view: Uniforms;
@group(0) @binding(1) var shadows: texture_depth_2d;
@group(0) @binding(2) var compare: sampler_comparison;

const WOOD: u32 = 1u;
const CLOTH: u32 = 2u;
const SHINY: u32 = 3u;
const WALL: u32 = 4u;
const STONE: u32 = 5u;
const PAINT: u32 = 6u;
const LEADED: u32 = 8u;
const GROUND: u32 = 9u;
const BOARDS: u32 = 10u;
const RUG: u32 = 11u;
const BRICK: u32 = 12u;
const BULB: u32 = 13u;
const METAL: u32 = 14u;
const ENAMEL: u32 = 15u;
const STEEL: u32 = 16u;
const COPPER: u32 = 17u;
const LIQUID: u32 = 18u;
const PICTURE: u32 = 19u;
// Where the bulb of the lamp over the table hangs.
const LAMP: vec3<f32> = vec3<f32>(1.15, 2.02, 0.2);

const HALF_WIDTH: f32 = 2.844;
const HALF_DEPTH: f32 = 2.133;
// The kitchen on the right-hand end, and the lamp in it.
const KITCHEN_END: f32 = 5.444;
const KITCHEN_HALF_DEPTH: f32 = 1.75;
const KITCHEN_LAMP: vec3<f32> = vec3<f32>(4.144, 2.02, 0.0);
const THICK: f32 = 0.25;
// The bathroom on the left-hand end, as deep as the kitchen.
const BATH_END: f32 = -5.444;
const BATH_LAMP: vec3<f32> = vec3<f32>(-4.144, 2.02, 0.0);
const WINDOW_AT: f32 = 1.392;
const DOOR_AT: f32 = 1.044;
const HEIGHT: f32 = 2.61;

struct Corner {
    @builtin(position) screen: vec4<f32>,
    // Where it is now, and where it was built, which its pattern stays with.
    @location(0) world: vec3<f32>,
    @location(1) built: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) built_normal: vec3<f32>,
    @location(4) color: vec3<f32>,
    @location(5) @interpolate(flat) look: u32,
};

@vertex
fn solid_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) look: u32,
) -> Corner {
    let part = view.parts[look >> 8u];
    let world = (part * vec4<f32>(position, 1.0)).xyz;
    let turned = (part * vec4<f32>(normal, 0.0)).xyz;
    return Corner(view.screen * vec4<f32>(world, 1.0), world, position, turned, normal, color, look & 255u);
}

@vertex
fn shadow_vertex(
    @location(0) position: vec3<f32>,
    @location(3) look: u32,
) -> @builtin(position) vec4<f32> {
    return view.shadow * view.parts[look >> 8u] * vec4<f32>(position, 1.0);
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

// The two directions along a face, for laying patterns on it.
fn on_face(p: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    if abs(n.x) > 0.7 {
        return vec2<f32>(p.z, p.y);
    }
    if abs(n.y) > 0.7 {
        return p.xz;
    }
    return p.xy;
}

// How far a drink's face reaches from the middle of its mug.
const DRINK_RADIUS: f32 = 0.0401;

// How far a place is from the nearest bubble's middle, as a share of that
// bubble's radius: one to a cell, set off its middle by chance.
fn bubbles(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    var nearest = 9.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let here = cell + vec2<f32>(f32(x), f32(y));
            let middle = here + vec2<f32>(chance(here + 3.1), chance(here + 8.7));
            let radius = 0.3 + 0.36 * chance(here + 5.9);
            nearest = min(nearest, distance(at, middle) / radius);
        }
    }
    return nearest;
}

// Froth as it lies on black coffee: packed bubbles in a ring against the wall,
// wider to one side, with fine ones outermost; and on a dark drink a soft arc
// of light in the middle. Milky drinks froth less, and tea not at all.
fn froth(p: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    var mugs = MUGS;
    var strength = array<f32, 5>(1.0, 0.0, 0.45, 0.55, 1.0);
    var crema = array<vec3<f32>, 5>(
        vec3<f32>(0.45, 0.17, 0.022),
        vec3<f32>(0.4, 0.15, 0.02),
        vec3<f32>(0.5, 0.31, 0.13),
        vec3<f32>(0.3, 0.13, 0.055),
        vec3<f32>(0.45, 0.17, 0.022),
    );
    for (var i = 0; i < 5; i++) {
        let q = (p.xz - mugs[i].xz) / DRINK_RADIUS;
        let far = length(q);
        if far > 1.1 || abs(p.y - mugs[i].y - 0.081) > 0.01 {
            continue;
        }
        let turn = atan2(q.y, q.x);
        let own = f32(i) * 1.7;
        var drink = color;
        // The arc of light, on coffee and tea.
        if i != 2 {
            let arc = exp(-pow((far - 0.46) / 0.07, 2.0)) * pow(max(cos(turn + 2.0), 0.0), 3.0);
            drink += vec3<f32>(0.07, 0.05, 0.04) * arc;
        }
        let inner = 0.7 - 0.2 * (0.5 + 0.5 * cos(turn - 2.4 - own)) + 0.16 * (cloudy(q * 3.5 + own) - 0.5);
        let ring = smoothstep(inner - 0.07, inner + 0.05, far) * strength[i];
        if ring <= 0.0 {
            return drink;
        }
        // Too far off to tell the bubbles apart, the froth is only its colour.
        let near = 1.0 - smoothstep(1.2, 2.8, distance(p, view.eye.xyz));
        let fine = smoothstep(inner + 0.12, 0.92, far);
        let big = bubbles(q * 9.0 + own * 11.0);
        let small = bubbles(q * 21.0 + own * 23.0);
        let size = mix(big, small, step(0.5, fine));
        var foam = crema[i] * (0.75 + 0.5 * cloudy(q * 11.0 + own));
        // Each bubble: a dark window into the drink, a bright skin round it.
        let hole = (1.0 - smoothstep(0.62, 0.8, size)) * (1.0 - 0.45 * fine);
        let skin = smoothstep(0.75, 0.9, size) * (1.0 - smoothstep(0.95, 1.15, size));
        foam = mix(foam, crema[i] * 0.1, hole * near * select(1.0, 0.35, i == 2));
        foam += crema[i] * 0.7 * skin * near;
        return mix(drink, foam, ring);
    }
    return color;
}

struct Surface {
    color: vec3<f32>,
    shine: f32,
    // How far the face is tipped from its true way, along and up it.
    tip: vec2<f32>,
};

const BRICK_SIZE: vec2<f32> = vec2<f32>(0.237, 0.087);

// How far from a joint a place on the brickwork is, and which brick.
fn brick_at(uv: vec2<f32>) -> vec3<f32> {
    let row = floor(uv.y / BRICK_SIZE.y);
    let along = uv.x / BRICK_SIZE.x + 0.5 * (row - 2.0 * floor(row / 2.0));
    let inside = vec2<f32>(fract(along), fract(uv.y / BRICK_SIZE.y)) * BRICK_SIZE;
    let edge = min(inside, BRICK_SIZE - inside);
    return vec3<f32>(floor(along), row, min(edge.x, edge.y) - 0.006);
}

// How high the finish of a wall stands at a place, for tipping its face.
fn height(uv: vec2<f32>) -> f32 {
    if view.finish.x < 0.5 {
        return 0.012 * smoothstep(-0.004, 0.006, brick_at(uv).z) + 0.003 * grain(uv * 60.0);
    }
    return 0.006 * grain(uv * 3.5) + 0.0025 * grain(uv * 13.0) + 0.0016 * grain(uv * 60.0);
}

fn plaster_colour() -> vec3<f32> {
    switch u32(view.finish.x) {
        case 2u: {
            return vec3<f32>(0.68, 0.53, 0.3);
        }
        case 3u: {
            return vec3<f32>(0.55, 0.29, 0.07);
        }
        case 4u: {
            return vec3<f32>(0.43, 0.14, 0.07);
        }
        case 5u: {
            return vec3<f32>(0.21, 0.29, 0.18);
        }
        case 6u: {
            return vec3<f32>(0.16, 0.26, 0.4);
        }
        default: {
            return vec3<f32>(0.68, 0.66, 0.61);
        }
    }
}

fn brickwork(uv: vec2<f32>) -> vec3<f32> {
    let brick = brick_at(uv);
    var clay = mix(vec3<f32>(0.3, 0.075, 0.035), vec3<f32>(0.42, 0.15, 0.06), chance(brick.xy + 0.5));
    clay = mix(clay, vec3<f32>(0.11, 0.045, 0.04), step(0.87, chance(brick.xy * 3.7)));
    clay *= 0.62 + 0.45 * cloudy(uv * 38.0) + 0.32 * grain(uv * 13.0 + brick.xy);
    let mortar = vec3<f32>(0.42, 0.37, 0.3) * (0.7 + 0.6 * grain(uv * 210.0));
    return mix(mortar, clay, smoothstep(0.0, 0.004, brick.z));
}

// How far inside the house's walls, and the kitchen's, a place is in x and z;
// below 0 in either, it is out of that room.
fn in_house(p: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(HALF_WIDTH - THICK, HALF_DEPTH - THICK) - abs(p.xz);
}

fn in_kitchen(p: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(min(p.x - HALF_WIDTH, KITCHEN_END - THICK - p.x), KITCHEN_HALF_DEPTH - THICK - abs(p.z));
}

fn in_bathroom(p: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(min(-HALF_WIDTH - p.x, p.x - BATH_END - THICK), KITCHEN_HALF_DEPTH - THICK - abs(p.z));
}

fn indoors(p: vec3<f32>) -> bool {
    let house = in_house(p);
    let kitchen = in_kitchen(p);
    let bathroom = in_bathroom(p);
    return min(house.x, house.y) > -0.002 || min(kitchen.x, kitchen.y) > -0.002
        || min(bathroom.x, bathroom.y) > -0.002;
}

// The lamp of the room a place is in.
fn lamp_of(p: vec3<f32>) -> vec3<f32> {
    if p.x > HALF_WIDTH - 0.002 {
        return KITCHEN_LAMP;
    }
    if p.x < 0.002 - HALF_WIDTH {
        return BATH_LAMP;
    }
    return LAMP;
}

fn wall_surface(p: vec3<f32>, n: vec3<f32>) -> Surface {
    let uv = on_face(p, n);
    // The inside of the walls is painted, whatever the outside is.
    if indoors(p) {
        let paint = vec3<f32>(0.7, 0.66, 0.56) * (0.92 + 0.14 * cloudy(uv * 3.0)) * (0.96 + 0.08 * grain(uv * 60.0));
        return Surface(paint, 0.02, vec2<f32>(0.0));
    }
    let e = 0.003;
    let here = height(uv);
    let tip = vec2<f32>(height(uv + vec2<f32>(e, 0.0)) - here, height(uv + vec2<f32>(0.0, e)) - here) / e;
    if view.finish.x < 0.5 {
        return Surface(weathered(brickwork(uv), p, n), 0.02, tip);
    }
    var coat = plaster_colour() * (0.9 + 0.2 * cloudy(uv * 2.2)) * (0.95 + 0.1 * grain(uv * 170.0));
    // Hair cracks, and a few patches come down to the brick, mostly low.
    let crack = 1.0 - smoothstep(0.001, 0.004, abs(cloudy(uv * 1.4 + 40.0) - 0.5));
    coat *= 1.0 - 0.45 * crack * smoothstep(0.52, 0.66, cloudy(uv * 0.8 + 9.0));
    let low = 0.07 * smoothstep(0.7, 0.0, p.y);
    let fallen = smoothstep(0.79, 0.8, cloudy(uv * 1.6 + 5.0) + low + 0.05 * (grain(uv * 17.0) - 0.5));
    let under = brickwork(uv);
    // Streaks and soot.
    var color = mix(coat, under, fallen);
    color *= 1.0 - 0.3 * smoothstep(0.45, 0.8, cloudy(uv * 2.3 + 11.0));
    return Surface(weathered(color, p, n), 0.02, tip);
}

// How strongly rain has streaked the outside of a wall at a place: down from
// the ends of the sill under each window.
fn streaked(p: vec3<f32>, n: vec3<f32>) -> f32 {
    // Where the place is from the window's middle, and half the width of its sill.
    var x = 100.0;
    var reach = 0.62;
    var lift = 0.0;
    if n.z > 0.5 && p.z > HALF_DEPTH - 0.2 {
        x = abs(p.x) - 1.896;
    } else if n.x > 0.5 && p.x > HALF_WIDTH - 0.2 {
        x = p.z;
        reach = 0.3;
        lift = 0.15;
    } else if n.x < -0.5 && p.x < 0.2 + BATH_END {
        x = p.z;
        reach = 0.52;
        lift = 0.24;
    }
    let below = p.y - WINDOW_AT - lift;
    let under = smoothstep(-0.8, -0.9, below) * smoothstep(-1.9, -0.9, below);
    let ends = exp(-pow((abs(x) - reach + 0.02) * 11.0, 2.0)) + 0.35 * smoothstep(reach, reach - 0.12, abs(x));
    let across = select(p.x, p.z, abs(n.x) > 0.5);
    return under * ends * smoothstep(0.35, 0.75, grain(vec2<f32>(across * 45.0, p.y * 3.0)));
}

// Years on the outside: the streaks, and salts blooming pale here and there.
fn weathered(color: vec3<f32>, p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let bloom = 0.3 * smoothstep(0.66, 0.85, cloudy(on_face(p, n) * 3.7 + 31.0));
    return mix(color * (1.0 - 0.6 * streaked(p, n)), vec3<f32>(0.45, 0.42, 0.38), bloom);
}

// The grain of brushed steel at a place, about -0.8 to 0.8: fine lines running
// level, which fade before they are too small to draw.
fn brushed(p: vec3<f32>, n: vec3<f32>, world: vec3<f32>) -> f32 {
    var over = p.y;
    if abs(n.y) > 0.7 {
        over = p.z;
    }
    let along = p.x + p.z * 0.3;
    let near = 1.0 - smoothstep(2.5, 6.0, length(world - view.eye.xyz));
    let fine = cloudy(vec2<f32>(along * 3.0, over * 380.0)) - 0.5;
    let coarse = cloudy(vec2<f32>(along * 1.3, over * 90.0)) - 0.5;
    return fine * near + coarse * 0.6;
}

fn surface(corner: Corner) -> Surface {
    let p = corner.built;
    let n = normalize(corner.built_normal);
    let uv = on_face(p, n);
    let color = corner.color;
    switch corner.look {
        case 1u: {
            let lines = grain(vec2<f32>(uv.x * 5.0 + p.z * 2.0, uv.y * 75.0 + grain(uv * 7.0) * 5.0));
            return Surface(color * (0.55 + 0.9 * lines) * (0.88 + 0.24 * grain(uv * 2.3)), 0.18, vec2<f32>(0.0));
        }
        case 2u: {
            let weave = grain((p.xy + p.z) * 260.0) + grain((p.zx - p.y) * 260.0);
            return Surface(color * (0.8 + 0.2 * weave), 0.02, vec2<f32>(0.0));
        }
        case 3u: {
            return Surface(color * (0.85 + 0.3 * cloudy((p.xy + p.z) * 45.0)), 0.45, vec2<f32>(0.0));
        }
        case 4u: {
            return wall_surface(p, n);
        }
        case 5u: {
            let speckle = (0.78 + 0.35 * cloudy(uv * 14.0 + p.z * 9.0)) * (0.85 + 0.3 * grain((p.xy + p.z) * 260.0));
            return Surface(weathered(color * speckle, p, n), 0.04, vec2<f32>(0.0));
        }
        case 6u: {
            var paint = color * (0.95 + 0.1 * grain(vec2<f32>(p.x * 60.0, p.y * 420.0)));
            // Grimy and lifting here and there, worst low down; a door's foot is
            // near the ground.
            let door = abs(p.x) < 0.8 && abs(p.z) > HALF_DEPTH - 0.35;
            let from_middle = select(p.y - WINDOW_AT, p.y - DOOR_AT + 0.3, door);
            let low = smoothstep(-0.1, -0.68, from_middle);
            let lifted = smoothstep(0.79, 0.83, cloudy(uv * 32.0) + 0.15 * low);
            paint *= 1.0 - 0.3 * smoothstep(0.4, 0.8, cloudy(uv * 9.0)) * (0.4 + low);
            let bare = vec3<f32>(0.17, 0.11, 0.065) * (0.6 + 0.8 * grain(vec2<f32>(uv.x * 40.0, uv.y * 500.0)));
            paint = mix(paint, bare, lifted);
            return Surface(paint, 0.25 * (1.0 - lifted), vec2<f32>(0.0));
        }
        case 9u: {
            // Grass, and a path of flags to the front door.
            if abs(p.x) < 0.75 && p.z > 0.0 {
                let cell = floor(p.xz / 0.5);
                let edge = min(fract(p.xz / 0.5), 1.0 - fract(p.xz / 0.5)) * 0.5;
                let stone = vec3<f32>(0.3, 0.27, 0.23) * (0.75 + 0.4 * chance(cell) + 0.3 * cloudy(p.xz * 11.0));
                let joint = smoothstep(0.004, 0.014, min(edge.x, edge.y));
                return Surface(mix(vec3<f32>(0.07, 0.09, 0.03), stone, joint), 0.02, vec2<f32>(0.0));
            }
            let grass = cloudy(p.xz * 2.3) * 0.6 + grain(p.xz * 45.0) * 0.4;
            return Surface(mix(vec3<f32>(0.035, 0.085, 0.016), vec3<f32>(0.13, 0.23, 0.045), grass), 0.0, vec2<f32>(0.0));
        }
        case 10u: {
            let row = floor(p.z / 0.15);
            let run = p.x + chance(vec2<f32>(row, 1.0)) * 1.3;
            let lines = grain(vec2<f32>(p.x * 3.0 + grain(p.xz * 2.0) * 3.0, p.z * 90.0));
            let wood = mix(vec3<f32>(0.19, 0.095, 0.038), vec3<f32>(0.37, 0.21, 0.095), lines)
                * (0.75 + 0.5 * chance(vec2<f32>(floor(run / 1.3), row)));
            let gap = min(min(fract(p.z / 0.15), 1.0 - fract(p.z / 0.15)) * 0.15, min(fract(run / 1.3), 1.0 - fract(run / 1.3)) * 1.3);
            return Surface(wood * (0.35 + 0.65 * smoothstep(0.0, 0.004, gap)), 0.1, vec2<f32>(0.0));
        }
        case 11u: {
            // The rug, measured from its middle where it lies.
            let q = p.xz - vec2<f32>(-1.56, -0.43);
            let diamond = abs(fract(q.x / 0.3) - 0.5) + abs(fract(q.y / 0.3) - 0.5);
            var rug = mix(vec3<f32>(0.28, 0.05, 0.035), vec3<f32>(0.55, 0.42, 0.25), step(abs(diamond - 0.4), 0.05));
            let inside = max(abs(q.x) - 0.76, abs(q.y) - 0.52);
            if inside > 0.0 {
                rug = mix(vec3<f32>(0.05, 0.08, 0.16), vec3<f32>(0.55, 0.42, 0.25), step(abs(inside - 0.06), 0.015));
            }
            return Surface(rug * (0.85 + 0.3 * grain(p.xz * 260.0)), 0.01, vec2<f32>(0.0));
        }
        case 12u: {
            // The chimney stays brick whatever the walls are finished in.
            var uv = p.xy;
            if abs(corner.built_normal.x) > 0.7 {
                uv = p.zy;
            }
            return Surface(brickwork(uv), 0.02, vec2<f32>(0.0));
        }
        case 14u: {
            // Most of what polished metal shows is what it reflects, added after.
            return Surface(color * (0.3 + 0.1 * cloudy((p.xy + p.z) * 60.0)), 0.7, vec2<f32>(0.0));
        }
        case 16u: {
            let grain = brushed(p, n, corner.world);
            return Surface(color * 0.2 * (1.0 + grain * 0.5), 0.0, vec2<f32>(0.0));
        }
        case 17u: {
            return Surface(color * 0.05, 0.25, vec2<f32>(0.0));
        }
        case 15u: {
            return Surface(color * (0.96 + 0.08 * cloudy((p.xy + p.z) * 25.0)), 0.6, vec2<f32>(0.0));
        }
        case 18u: {
            // A drink: faintly clouded, as milk and crema lie unevenly in it.
            let swirl = cloudy(p.xz * 75.0 + grain(p.xz * 130.0));
            return Surface(froth(p, color * (0.72 + 0.56 * swirl)), 0.25, vec2<f32>(0.0));
        }
        default: {
            return Surface(color, 0.15, vec2<f32>(0.0));
        }
    }
}

// How much of the sun reaches a place, from the map of what it sees.
fn sunlit(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let seen = view.shadow * vec4<f32>(world + normal * 0.012, 1.0);
    let at = seen.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let size = 1.0 / f32(textureDimensions(shadows).x);
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let off = vec2<f32>(f32(x), f32(y)) * size;
            lit += textureSampleCompareLevel(shadows, compare, at + off, seen.z - 0.001);
        }
    }
    if any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0)) {
        return 1.0;
    }
    return lit / 9.0;
}

// How near a place is to one of the windows or the glazed doors, from 0 to 1.
fn by_a_window(p: vec3<f32>) -> f32 {
    var openings = array<vec3<f32>, 7>(
        vec3<f32>(-1.896, WINDOW_AT, HALF_DEPTH),
        vec3<f32>(1.896, WINDOW_AT, HALF_DEPTH),
        vec3<f32>(0.0, DOOR_AT, -HALF_DEPTH),
        vec3<f32>(BATH_END, WINDOW_AT, 0.0),
        vec3<f32>(3.694, WINDOW_AT, KITCHEN_HALF_DEPTH),
        vec3<f32>(KITCHEN_END, WINDOW_AT, 0.0),
        vec3<f32>(4.144, WINDOW_AT, -KITCHEN_HALF_DEPTH),
    );
    var near = 0.0;
    for (var i = 0; i < 7; i++) {
        near = max(near, 1.0 - smoothstep(0.3, 2.4, distance(p, openings[i])));
    }
    return near;
}

// How open a place is to the sky: a little less in the corners of the room and
// at the foot of the walls.
fn openness(p: vec3<f32>, normal: vec3<f32>) -> f32 {
    var within = in_house(p);
    if within.x < -0.001 || within.y < -0.001 {
        within = in_kitchen(p);
    }
    if within.x < -0.001 || within.y < -0.001 {
        within = in_bathroom(p);
    }
    if within.x < -0.001 || within.y < -0.001 {
        return 0.65 + 0.35 * smoothstep(0.0, 0.25, p.y + max(normal.y, 0.0));
    }
    var open = 1.0;
    // Under a ceiling the sky is only seen through the windows.
    if view.sun.w > 0.5 && p.y < HEIGHT {
        open = mix(0.34, 0.85, by_a_window(p));
    }
    if abs(normal.x) < 0.5 {
        open *= 0.6 + 0.4 * smoothstep(0.0, 0.35, within.x);
    }
    if abs(normal.z) < 0.5 {
        open *= 0.6 + 0.4 * smoothstep(0.0, 0.35, within.y);
    }
    if abs(normal.y) < 0.5 {
        open *= 0.7 + 0.3 * smoothstep(0.0, 0.4, p.y);
    }
    return open;
}

// The middles of the bases of the mugs on the tables, and their radius.
const MUGS = array<vec3<f32>, 5>(
    // On the coffee table.
    vec3<f32>(-1.84, 0.444, -0.35),
    vec3<f32>(-1.16, 0.444, -0.27),
    // On the dining table.
    vec3<f32>(0.88, 0.792, -0.2),
    vec3<f32>(0.9, 0.792, 0.58),
    vec3<f32>(1.42, 0.792, 0.56),
);
const MUG_RADIUS: f32 = 0.042;

// How much light a table top keeps round the foot of each mug, which shuts out
// most of it close in: a soft shadow that sets the mug down.
fn under_the_mugs(p: vec3<f32>, normal: vec3<f32>) -> f32 {
    if normal.y < 0.9 {
        return 1.0;
    }
    var mugs = MUGS;
    var kept = 1.0;
    for (var i = 0; i < 5; i++) {
        if abs(p.y - mugs[i].y) < 0.004 {
            let away = distance(p.xz, mugs[i].xz) / MUG_RADIUS;
            kept *= 1.0 - 0.6 * (1.0 - smoothstep(0.85, 1.9, away));
        }
    }
    return kept;
}

fn night() -> bool {
    return view.eye.w < 0.0;
}

fn sky(ray: vec3<f32>) -> vec3<f32> {
    let up = clamp(ray.y, 0.0, 1.0);
    if night() {
        var dark = mix(vec3<f32>(0.02, 0.03, 0.065), vec3<f32>(0.003, 0.006, 0.022), pow(up, 0.5));
        let way = normalize(ray);
        // Stars, one to a small cell of the sky at most.
        let cell = floor(way * 190.0);
        let pick = chance(cell.xy + cell.z * 37.0);
        let middle = length(fract(way * 190.0) - 0.5);
        dark += vec3<f32>(0.9, 0.93, 1.0) * step(0.985, pick) * (1.0 - smoothstep(0.05, 0.4, middle)) * fract(pick * 91.0) * 2.2 * step(0.04, ray.y);
        // The moon, where the sun would be.
        let toward = dot(way, normalize(view.sun.xyz));
        dark += vec3<f32>(1.5, 1.55, 1.6) * smoothstep(0.99975, 0.99985, toward) * (0.75 + 0.4 * cloudy(way.xz * 140.0));
        dark += vec3<f32>(0.12, 0.15, 0.22) * pow(max(toward, 0.0), 220.0);
        return dark;
    }
    var color = mix(vec3<f32>(0.55, 0.68, 0.85), vec3<f32>(0.13, 0.27, 0.62), pow(up, 0.6));
    let at = ray.xz / (ray.y + 0.25);
    color = mix(color, vec3<f32>(0.85, 0.87, 0.9), smoothstep(0.45, 0.8, cloudy(at * 2.0)) * smoothstep(0.0, 0.15, ray.y));
    return color;
}

fn rolled(light: vec3<f32>) -> vec3<f32> {
    return light / (1.0 + light * 0.22) * 1.12;
}

// ---- The fire, from the furniture study ----

// Where the fireplace stands, on the boards.
const HEARTH: vec3<f32> = vec3<f32>(-1.66, 0.03, -1.55);
// The box the flames stay within, measured from there.
const FLAMES_LOW: vec3<f32> = vec3<f32>(-0.36, 0.13, -0.14);
const FLAMES_HIGH: vec3<f32> = vec3<f32>(0.36, 0.74, 0.11);

// Smooth chance in three directions.
fn drift(p: vec3<f32>) -> f32 {
    let level = floor(p.y);
    let t = fract(p.y);
    let below = grain(p.xz + vec2<f32>(level * 17.3, level * 9.1));
    let above = grain(p.xz + vec2<f32>((level + 1.0) * 17.3, (level + 1.0) * 9.1));
    return mix(below, above, t * t * (3.0 - 2.0 * t));
}

fn flicker() -> f32 {
    let time = view.finish.y;
    return 0.7 + 0.45 * drift(vec3<f32>(0.3, time * 6.0, 0.7)) + 0.12 * sin(time * 13.0);
}

// What the fire adds to a surface: its light on the hearth and the floor, and
// the cracks of ember in the logs.
fn firelit(color: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let time = view.finish.y;
    let p = world - HEARTH;
    let off = (p - vec3<f32>(0.0, 0.3, 0.03)) * vec3<f32>(1.0, 1.3, 1.0);
    var reach = 1.0 / (1.0 + 9.0 * dot(off, off));
    reach *= smoothstep(-0.24, -0.1, p.z);
    // The face of the surround looks away from the fire.
    if p.z > 0.075 && p.z < 0.16 && p.y > 0.06 && (abs(p.x) > 0.408 || p.y > 0.728) {
        reach *= 0.15;
    }
    var lit = color + (color * 2.6 + 0.02) * vec3<f32>(1.0, 0.42, 0.11) * reach * flicker();
    if abs(p.x) < 0.33 && p.y > 0.105 && p.y < 0.23 && abs(p.z) < 0.125 {
        let cracked = drift(p * 42.0);
        let breathing = 0.65 + 0.35 * sin(time * 2.6 + cracked * 31.0 + p.x * 20.0);
        lit += vec3<f32>(1.5, 0.3, 0.02) * smoothstep(0.5, 0.72, cracked) * breathing;
    }
    return lit;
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
    // Coarse, middling and fine, the finer rising the faster.
    let coarse = drift(vec3<f32>(bent.x * 13.0, bent.y * 6.0 - time * 3.2, bent.z * 6.0));
    let middle = drift(vec3<f32>(bent.x * 30.0 + 3.1, bent.y * 13.0 - time * 6.6, bent.z * 11.0));
    let fine = drift(vec3<f32>(bent.x * 66.0 + 7.7, bent.y * 27.0 - time * 12.5, bent.z * 20.0));
    let torn = coarse * 0.54 + middle * 0.31 + fine * 0.15;
    // Upright streaks that part it into tongues.
    let tongue = drift(vec3<f32>(bent.x * 24.0, bent.y * 3.0 - time * 2.6, 0.5));
    let heat = body + (torn - 0.5) * 2.7 + (tongue - 0.5) * 1.3 * (0.3 + lift);
    return clamp(heat, 0.0, 1.0) * smoothstep(-0.04, 0.1, height);
}

struct Burning {
    @builtin(position) screen: vec4<f32>,
    @location(0) world: vec3<f32>,
};

// The front of the box; the stone round the fireplace hides its other sides.
@vertex
fn fire_vertex(@builtin(vertex_index) vertex: u32) -> Burning {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let at = mix(FLAMES_LOW.xy, FLAMES_HIGH.xy, corners[vertex]);
    let world = HEARTH + vec3<f32>(at, FLAMES_HIGH.z);
    return Burning(view.screen * vec4<f32>(world, 1.0), world);
}

// Flames and sparks: their own light in the colour, and in the alpha how much
// of what is behind still comes through.
@fragment
fn fire_fragment(burning: Burning) -> @location(0) vec4<f32> {
    let time = view.finish.y;
    let ray = normalize(burning.world - view.eye.xyz);
    let origin = view.eye.xyz - HEARTH;
    let one = (FLAMES_LOW - origin) / ray;
    let other = (FLAMES_HIGH - origin) / ray;
    let near = min(one, other);
    let far = max(one, other);
    let start = max(max(near.x, max(near.y, near.z)), 0.0);
    let end = min(far.x, min(far.y, far.z));
    var glow = vec3<f32>(0.0);
    var through = 1.0;
    if end > start {
        let step = (end - start) / 56.0;
        // Starting each pixel a little differently hides the steps.
        var along = start + step * chance(burning.screen.xy);
        for (var i = 0; i < 56; i++) {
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
    }
    var color = (vec3<f32>(1.0) - exp(-glow * 1.15)) * 1.04;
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
        let miss = length(origin + ray * toward - spark);
        color += vec3<f32>(1.6, 0.65, 0.1) * exp(-miss * miss / 0.000012) * (1.0 - age);
    }
    return vec4<f32>(color, through);
}

@fragment
fn solid_fragment(corner: Corner) -> @location(0) vec4<f32> {
    let what = surface(corner);
    let sun = view.sun.xyz;
    let normal = normalize(corner.normal);
    var bumped = normal;
    if any(what.tip != vec2<f32>(0.0)) {
        var across = vec3<f32>(1.0, 0.0, 0.0);
        var up = vec3<f32>(0.0, 1.0, 0.0);
        if abs(normal.x) > 0.7 {
            across = vec3<f32>(0.0, 0.0, 1.0);
        } else if abs(normal.y) > 0.7 {
            up = vec3<f32>(0.0, 0.0, 1.0);
        }
        bumped = normalize(normal - across * what.tip.x - up * what.tip.y);
    }
    var direct = max(dot(bumped, sun), 0.0);
    // Taken always, as sampling must not depend on the place.
    let lit = sunlit(corner.world, normal);
    direct *= lit;
    let sky_light = mix(vec3<f32>(0.18, 0.15, 0.11), vec3<f32>(0.3, 0.42, 0.62), bumped.y * 0.5 + 0.5);
    var color = what.color * (vec3<f32>(1.5, 1.35, 1.12) * direct + sky_light * openness(corner.world, normal) * 1.15);
    if night() {
        let sky_night = mix(vec3<f32>(0.012, 0.012, 0.016), vec3<f32>(0.05, 0.075, 0.14), bumped.y * 0.5 + 0.5);
        color = what.color * (vec3<f32>(0.16, 0.23, 0.4) * direct + sky_night * openness(corner.world, normal));
        let outside = !indoors(corner.world);
        if outside && (view.eye.w < -1.5 || view.finish.z > 0.5) {
            color += what.color * spill(corner.world);
        }
    }
    let ray = normalize(corner.world - view.eye.xyz);
    let half = normalize(sun - ray);
    color += vec3<f32>(1.0, 0.93, 0.8) * what.shine * direct * select(1.0, 0.2, night()) * pow(max(dot(normal, half), 0.0), 60.0);
    // Far off, the ground fades into the sky.
    let away = length(corner.world - view.eye.xyz);
    color = mix(color, sky(vec3<f32>(ray.x, 0.02, ray.z)), smoothstep(22.0, 55.0, away));
    // In w of the way to the right, 1 while the lamp is on. It lights only what
    // is indoors, under its own ceiling.
    let lamp = view.right.w * view.sun.w;
    if lamp > 0.5 && indoors(corner.world) && corner.world.y < HEIGHT {
        // Each room has its own lamp.
        let lamp_at = lamp_of(corner.world);
        let to = lamp_at - corner.world;
        let far = dot(to, to);
        var reach = 3.0 / (1.0 + 0.8 * far);
        // The shade keeps most of the light off what is above it.
        reach *= mix(1.0, 0.25, smoothstep(-0.05, 0.15, -to.y));
        let facing = 0.35 + 0.65 * max(dot(bumped, to / sqrt(max(far, 0.0001))), 0.0);
        color += what.color * vec3<f32>(1.0, 0.72, 0.4) * reach * facing;
    }
    // Metal and glaze mirror the room: dark floor, pale walls and the bright
    // of the windows, and the lamp where it is lit.
    if corner.look == COPPER {
        // Polished copper mirrors a white studio: a pale floor and ceiling, and
        // upright bands of light and dark round about.
        let back = reflect(ray, normal);
        let turn = atan2(back.x, back.z);
        let band = 0.12 + 1.1 * smoothstep(0.25, 0.8, 0.5 + 0.5 * sin(turn * 3.0 + 0.6))
            + 0.6 * pow(0.5 + 0.5 * sin(turn * 7.0 + 2.0), 6.0);
        var room = mix(0.45, 0.85, smoothstep(-0.6, 0.6, back.y)) * band;
        room *= select(1.0, 0.18, night());
        let facing = clamp(-dot(ray, normal), 0.0, 1.0);
        color += corner.color * room + vec3<f32>(0.5, 0.42, 0.36) * pow(1.0 - facing, 4.0) * room;
        if lamp > 0.5 && indoors(corner.world) {
            let toward = max(dot(back, normalize(KITCHEN_LAMP - corner.world)), 0.0);
            color += corner.color * vec3<f32>(1.0, 0.75, 0.45) * pow(toward, 30.0) * 2.0;
        }
    }
    if corner.look == METAL || corner.look == ENAMEL {
        let back = reflect(ray, normal);
        var room = mix(vec3<f32>(0.1, 0.06, 0.035), vec3<f32>(0.6, 0.55, 0.47), smoothstep(-0.35, 0.35, back.y));
        room += vec3<f32>(0.75, 0.82, 0.95) * smoothstep(0.55, 0.85, back.z * 0.75 + back.y * 0.55) ;
        room *= select(1.0, 0.18, night());
        var glint = vec3<f32>(0.0);
        if lamp > 0.5 && indoors(corner.world) {
            let lamp_at = lamp_of(corner.world);
            let toward = max(dot(back, normalize(lamp_at - corner.world)), 0.0);
            glint = vec3<f32>(1.0, 0.75, 0.45) * pow(toward, 40.0) * 2.0;
            room += vec3<f32>(0.25, 0.18, 0.1);
        }
        let facing = clamp(-dot(ray, normal), 0.0, 1.0);
        if corner.look == METAL {
            color += corner.color * (room * 0.85 + glint);
        } else {
            color += (room * (0.04 + 0.5 * pow(1.0 - facing, 4.0)) + glint * 0.6);
        }
    }
    // Brushing smears what steel reflects up and down, leaving soft upright
    // bands of light and dark, and draws each highlight out the same way.
    if corner.look == STEEL {
        let grain = brushed(corner.built, normalize(corner.built_normal), corner.world);
        let back = reflect(ray, normal);
        let turn = atan2(back.x, back.z);
        var room = mix(vec3<f32>(0.08, 0.075, 0.07), vec3<f32>(0.55, 0.56, 0.58), smoothstep(-0.7, 0.5, back.y));
        // Across a flat face the place changes more than the way reflected.
        let sweep = turn * 3.0 + corner.world.x * 7.5 + corner.world.y * 1.2;
        room *= 0.4 + 1.0 * smoothstep(-0.9, 0.9, sin(sweep));
        room += vec3<f32>(0.55, 0.62, 0.75) * pow(max(sin(sweep * 0.5 + 2.2), 0.0), 14.0);
        room *= select(1.0, 0.18, night());
        var along = vec3<f32>(1.0, 0.0, 0.0);
        if abs(normal.y) <= 0.7 {
            along = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), normal));
        }
        var shone = vec3<f32>(1.0, 0.94, 0.84) * lit * select(0.7, 0.12, night())
            * pow(max(1.0 - pow(dot(along, half), 2.0), 0.0), 60.0) * pow(max(dot(normal, half), 0.0), 3.0);
        if lamp > 0.5 && indoors(corner.world) {
            let lamp_at = lamp_of(corner.world);
            let between = normalize(normalize(lamp_at - corner.world) - ray);
            shone += vec3<f32>(1.0, 0.72, 0.4) * pow(max(1.0 - pow(dot(along, between), 2.0), 0.0), 60.0)
                * pow(max(dot(normal, between), 0.0), 3.0) * 0.8;
            room += vec3<f32>(0.14, 0.1, 0.06);
        }
        let edge = pow(1.0 - clamp(-dot(ray, normal), 0.0, 1.0), 5.0);
        color += corner.color * room * (1.0 + grain * 0.35) + room * edge * 0.4 + shone * (1.0 + grain);
    }
    // A drink's face is a dark mirror: the room shows in it, faintly from
    // above and brightly seen low across.
    if corner.look == LIQUID {
        let back = reflect(ray, normal);
        var room = mix(vec3<f32>(0.05, 0.03, 0.02), vec3<f32>(0.3, 0.27, 0.23), smoothstep(-0.1, 0.6, back.y));
        // The windows, as two soft bright patches.
        room += vec3<f32>(0.8, 0.86, 0.95) * pow(max(dot(back, normalize(vec3<f32>(0.35, 0.6, 0.72))), 0.0), 24.0);
        room += vec3<f32>(0.5, 0.54, 0.6) * pow(max(dot(back, normalize(vec3<f32>(-0.8, 0.55, -0.2))), 0.0), 60.0);
        room *= select(1.0, 0.18, night());
        let facing = clamp(-dot(ray, normal), 0.0, 1.0);
        color += room * (0.02 + 0.6 * pow(1.0 - facing, 4.0));
    }
    if corner.look == BULB && lamp > 0.5 {
        color = vec3<f32>(3.2, 2.5, 1.4);
    }
    var seen = rolled(color);
    if view.finish.z > 0.5 {
        seen = firelit(seen, corner.world);
    }
    // A picture taken from a photo was lit when it was taken.
    if corner.look == PICTURE {
        seen = corner.color * select(1.0, 0.4, night());
    }
    // Only the wood: the floor inside the mug is all but level with it.
    if corner.look == WOOD {
        seen *= under_the_mugs(corner.world, normal);
    }
    return vec4<f32>(seen, 1.0);
}

@fragment
fn glass_fragment(corner: Corner) -> @location(0) vec4<f32> {
    let normal = normalize(corner.normal);
    let ray = normalize(corner.world - view.eye.xyz);
    let facing = dot(ray, normal);
    let shine = 0.1 + 0.8 * pow(1.0 - clamp(abs(facing), 0.0, 1.0), 5.0);
    let back = reflect(ray, normal * select(1.0, -1.0, facing > 0.0));
    var color = rolled(sky(back));
    var cover = shine + 0.06;
    if corner.look == LEADED {
        // Diamonds of glass held in lead.
        let q = on_face(corner.built, normalize(corner.built_normal));
        let a = abs(fract((q.x + q.y * 0.72) * 6.5) - 0.5);
        let b = abs(fract((q.x - q.y * 0.72) * 6.5) - 0.5);
        if min(a, b) < 0.04 {
            color = vec3<f32>(0.1, 0.105, 0.11);
            cover = 1.0;
        }
    }
    return vec4<f32>(color, cover);
}

struct Behind {
    @builtin(position) screen: vec4<f32>,
    @location(0) at: vec2<f32>,
};

@vertex
fn sky_vertex(@builtin(vertex_index) vertex: u32) -> Behind {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u)) * 2.0 - 1.0;
    return Behind(vec4<f32>(corner, 1.0, 1.0), corner);
}

@fragment
fn sky_fragment(behind: Behind) -> @location(0) vec4<f32> {
    let ray = normalize(view.forward.xyz + view.right.xyz * behind.at.x + view.up.xyz * behind.at.y);
    return vec4<f32>(rolled(sky(vec3<f32>(ray.x, max(ray.y, 0.02), ray.z))), 1.0);
}

// ---- Smoke from the chimney ----

// How many puffs are in the air, from both pots together.
const PUFFS: f32 = 90.0;

struct Puff {
    @builtin(position) screen: vec4<f32>,
    // Across the puff from -1 to 1, how old it is, and its own number.
    @location(0) at: vec2<f32>,
    @location(1) age: f32,
    @location(2) own: f32,
};

// A wisp of steam rising off one of the drinks, thin and swaying.
fn steam(corner: vec2<f32>, wisp: u32, own: f32) -> Puff {
    var mugs = MUGS;
    let mug = wisp % 5u;
    // Twelve to a mug, following one another up.
    let age = fract(view.finish.y * 0.4 + f32(wisp / 5u) / 12.0 + f32(mug) * 0.37);
    let sway = sin(age * 8.0 + f32(mug) * 2.1 + view.finish.y * 1.4);
    var place = mugs[mug] + vec3<f32>(0.0, 0.085 + 0.13 * age, 0.0);
    place.x += (own - 0.5) * 0.02 + 0.016 * age * sway;
    place.z += 0.012 * age * cos(age * 7.0 + own * 6.3 + view.finish.y);
    let size = 0.007 + 0.016 * age;
    let world = place + normalize(view.right.xyz) * corner.x * size + normalize(view.up.xyz) * corner.y * size * 1.8;
    // Its own number past 1 marks it as steam.
    return Puff(view.screen * vec4<f32>(world, 1.0), corner, age, own + 2.0);
}

@vertex
fn smoke_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) puff: u32) -> Puff {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let own = chance(vec2<f32>(f32(puff), 3.7));
    // Past the chimney's puffs are the wisps over the drinks.
    if puff >= u32(PUFFS) {
        return steam(corners[vertex], puff - u32(PUFFS), own);
    }
    // Each puff rises for five seconds and begins again. A fifth of a turn a
    // second comes out whole when the clock goes round.
    let age = fract(view.finish.y * 0.2 + f32(puff) / PUFFS);
    let side = select(-0.14, 0.14, puff % 2u == 1u);
    var place = vec3<f32>(-1.66 + side, view.finish.w, -1.66);
    // Up, slowing as it cools, and off with the wind, curling.
    place.y += 2.6 * age - 0.7 * age * age;
    place.x += 1.5 * age * age + 0.22 * age * sin(age * 9.0 + own * 6.3 + view.finish.y * 0.9);
    place.z += 0.3 * age * age + 0.2 * age * cos(age * 7.0 + own * 6.3 + view.finish.y * 0.7);
    let size = 0.06 + 0.36 * age * (0.7 + 0.6 * own);
    let corner = corners[vertex];
    let world = place + (normalize(view.right.xyz) * corner.x + normalize(view.up.xyz) * corner.y) * size;
    return Puff(view.screen * vec4<f32>(world, 1.0), corner, age, own);
}

@fragment
fn smoke_fragment(puff: Puff) -> @location(0) vec4<f32> {
    let churn = cloudy(puff.at * 2.2 + puff.own * 40.0 + vec2<f32>(0.0, -view.finish.y * 0.6));
    let round = 1.0 - smoothstep(0.35, 1.0, length(puff.at) + 0.55 * (churn - 0.5));
    let fade = smoothstep(0.0, 0.08, puff.age) * (1.0 - puff.age) * (1.0 - puff.age);
    if puff.own > 1.5 {
        let white = vec3<f32>(0.82, 0.83, 0.85) * select(1.0, 0.5, night());
        return vec4<f32>(white, round * fade * 0.08);
    }
    var grey = mix(vec3<f32>(0.2, 0.19, 0.19), vec3<f32>(0.62, 0.64, 0.68), puff.age) * (0.85 + 0.35 * churn);
    if night() {
        grey *= 0.2;
    }
    return vec4<f32>(rolled(grey), round * fade * 0.5);
}

// ---- Light out of the windows at night ----

// What the lamp and the fire throw out of doors: a warm patch before each
// window and door, fading with distance.
fn spill(p: vec3<f32>) -> vec3<f32> {
    var places = array<vec3<f32>, 7>(
        vec3<f32>(-1.896, 1.4, 2.133),
        vec3<f32>(1.896, 1.4, 2.133),
        vec3<f32>(0.0, 1.1, -2.133),
        vec3<f32>(-5.444, 1.4, 0.0),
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
