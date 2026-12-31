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

// What things are made of. For wood, which way its grain runs.
const FLOOR: u32 = 0u;
const WOOD_X: u32 = 1u;
const WOOD_Y: u32 = 2u;
const WOOD_Z: u32 = 3u;
const DARK_WOOD: u32 = 4u;
const IRON: u32 = 5u;
const STEEL: u32 = 6u;
const BLUE_CLOTH: u32 = 7u;
const GREEN_CLOTH: u32 = 8u;
const CREAM_CLOTH: u32 = 9u;
const LINEN: u32 = 10u;
const LEATHER: u32 = 11u;
const BLACK_PLASTIC: u32 = 12u;
const GREY_PLASTIC: u32 = 13u;
const SCREEN: u32 = 14u;
const LEAVES: u32 = 15u;
const SOIL: u32 = 16u;
const CLAY: u32 = 17u;
const RED_ENAMEL: u32 = 18u;
const BOOKS: u32 = 19u;
const BOARD: u32 = 20u;
const CANVAS: u32 = 21u;
const WATER: u32 = 22u;
const BRASS: u32 = 23u;
const LAMPSHADE: u32 = 24u;
const PAINTED: u32 = 25u;
const GREY_CLOTH: u32 = 26u;
const RUG: u32 = 27u;
const VELVET: u32 = 29u;

struct Hit {
    away: f32,
    stuff: u32,
};

fn add(hit: Hit, away: f32, stuff: u32) -> Hit {
    if away < hit.away {
        return Hit(away, stuff);
    }
    return hit;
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

// A box with its edges eased.
fn block(p: vec3<f32>, at: vec3<f32>, half: vec3<f32>, round: f32) -> f32 {
    let q = abs(p - at) - half + round;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - round;
}

// A round bar from one place to another.
fn rod(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, radius: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - radius;
}

// An upright drum.
fn drum(p: vec3<f32>, at: vec3<f32>, radius: f32, half: f32, round: f32) -> f32 {
    let q = p - at;
    let d = vec2<f32>(length(q.xz) - radius + round, abs(q.y) - half + round);
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0))) - round;
}

// A place turned about the upright.
fn turned(p: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec3<f32>(c * p.x + s * p.z, p.y, c * p.z - s * p.x);
}

fn fine() -> bool {
    return view.stage.x >= 3.0;
}

fn eased(round: f32) -> f32 {
    return select(0.001, round, fine());
}

// ---- Outdoors ----

fn park_bench(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.012);
    // Slats of the seat and of the back, which leans.
    for (var i = 0; i < 4; i++) {
        hit = add(hit, block(p, vec3<f32>(0.0, 0.45, -0.15 + 0.11 * f32(i)), vec3<f32>(0.8, 0.018, 0.045), r), WOOD_X);
    }
    for (var i = 0; i < 3; i++) {
        let y = 0.6 + 0.12 * f32(i);
        hit = add(hit, block(p, vec3<f32>(0.0, y, -0.23 - 0.18 * (y - 0.5)), vec3<f32>(0.8, 0.045, 0.016), r), WOOD_X);
    }
    // Cast iron at the ends.
    let q = vec3<f32>(abs(p.x) - 0.72, p.y, p.z);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.0, 0.22), vec3<f32>(0.0, 0.62, 0.2), 0.024), IRON);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.0, -0.26), vec3<f32>(0.0, 0.45, -0.21), 0.024), IRON);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.43, -0.21), vec3<f32>(0.0, 0.9, -0.31), 0.022), IRON);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.42, -0.21), vec3<f32>(0.0, 0.42, 0.2), 0.022), IRON);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.62, 0.22), vec3<f32>(0.0, 0.64, -0.23), 0.028), IRON);
    return hit;
}

fn picnic_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.01);
    for (var i = -2; i <= 2; i++) {
        hit = add(hit, block(p, vec3<f32>(0.0, 0.75, 0.145 * f32(i)), vec3<f32>(0.85, 0.022, 0.066), r), WOOD_X);
    }
    let q = vec3<f32>(p.x, p.y, abs(p.z));
    for (var i = 0; i < 2; i++) {
        hit = add(hit, block(q, vec3<f32>(0.0, 0.45, 0.62 + 0.125 * f32(i)), vec3<f32>(0.85, 0.022, 0.056), r), WOOD_X);
    }
    let end = vec3<f32>(abs(p.x) - 0.62, p.y, abs(p.z));
    hit = add(hit, rod(end, vec3<f32>(0.0, 0.73, 0.22), vec3<f32>(0.0, 0.0, 0.66), 0.038), WOOD_Y);
    hit = add(hit, block(end, vec3<f32>(0.0, 0.4, 0.0), vec3<f32>(0.028, 0.045, 0.82), r), WOOD_Z);
    hit = add(hit, block(end, vec3<f32>(0.0, 0.7, 0.0), vec3<f32>(0.028, 0.035, 0.34), r), WOOD_Z);
    return hit;
}

fn parasol_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.72, 0.0), 0.5, 0.016, eased(0.008)), PAINTED);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.02, 0.0), 0.3, 0.02, eased(0.012)), IRON);
    hit = add(hit, drum(p, vec3<f32>(0.0, 1.12, 0.0), 0.022, 1.1, 0.004), STEEL);
    // The parasol: a shallow cone of eight panels.
    let radius = length(p.xz);
    let angle = atan2(p.z, p.x);
    let sag = 0.02 * abs(sin(angle * 4.0)) * smoothstep(0.2, 1.05, radius);
    let cone = (p.y - (2.3 - 0.33 * radius - sag)) * 0.93;
    hit = add(hit, max(abs(cone) - 0.01, radius - 1.05), CANVAS);
    hit = add(hit, length(p - vec3<f32>(0.0, 2.34, 0.0)) - 0.035, BRASS);
    // Two chairs facing across it.
    let side = vec3<f32>(abs(p.x) - 0.82, p.y, p.z);
    let legs = vec3<f32>(abs(side.x) - 0.19, side.y, abs(side.z) - 0.19);
    hit = add(hit, rod(legs, vec3<f32>(0.0), vec3<f32>(0.0, 0.45, 0.0), 0.017), IRON);
    for (var i = -2; i <= 2; i++) {
        hit = add(hit, block(side, vec3<f32>(0.085 * f32(i), 0.46, 0.0), vec3<f32>(0.037, 0.012, 0.22), eased(0.006)), PAINTED);
    }
    let back = vec3<f32>(side.x, side.y, abs(side.z) - 0.19);
    hit = add(hit, rod(back, vec3<f32>(0.2, 0.45, 0.0), vec3<f32>(0.27, 0.88, 0.0), 0.017), IRON);
    for (var i = 0; i < 2; i++) {
        let y = 0.68 + 0.14 * f32(i);
        hit = add(hit, block(side, vec3<f32>(0.2 + 0.16 * (y - 0.45), y, 0.0), vec3<f32>(0.012, 0.045, 0.21), eased(0.006)), PAINTED);
    }
    return hit;
}

fn lounger(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    let side = vec3<f32>(p.x, p.y, abs(p.z) - 0.33);
    hit = add(hit, block(side, vec3<f32>(0.0, 0.29, 0.0), vec3<f32>(0.95, 0.035, 0.025), r), WOOD_X);
    let leg = vec3<f32>(abs(p.x - 0.05) - 0.75, p.y, abs(p.z) - 0.33);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.14, 0.0), vec3<f32>(0.03, 0.14, 0.03), r), WOOD_Y);
    // A flat mattress and a raised head.
    hit = add(hit, block(p, vec3<f32>(0.22, 0.37, 0.0), vec3<f32>(0.73, 0.05, 0.3), eased(0.04)), CREAM_CLOTH);
    let c = cos(0.75);
    let s = sin(0.75);
    let off = p - vec3<f32>(-0.5, 0.37, 0.0);
    let head = vec3<f32>(c * off.x - s * off.y, s * off.x + c * off.y, off.z);
    hit = add(hit, block(head, vec3<f32>(-0.33, 0.0, 0.0), vec3<f32>(0.35, 0.05, 0.3), eased(0.04)), CREAM_CLOTH);
    hit = add(hit, block(head, vec3<f32>(-0.52, 0.09, 0.0), vec3<f32>(0.11, 0.05, 0.22), eased(0.048)), GREEN_CLOTH);
    hit = add(hit, rod(side, vec3<f32>(-0.55, 0.29, -0.02), vec3<f32>(-0.83, 0.64, -0.02), 0.016), WOOD_Y);
    // Wheels at the foot.
    let wheel = vec3<f32>(p.x + 0.82, p.y - 0.08, abs(p.z) - 0.38);
    hit = add(hit, max(length(wheel.xy) - 0.08, abs(wheel.z) - 0.025) - 0.004, IRON);
    return hit;
}

fn planter(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    var box = block(p, vec3<f32>(0.0, 0.24, 0.0), vec3<f32>(0.55, 0.22, 0.24), r);
    if fine() {
        // Boards, with a groove between.
        box = max(box, -max(abs(abs(p.y - 0.24) - 0.07) - 0.005, -max(abs(p.x) - 0.535, abs(p.z) - 0.225)));
    }
    box = max(box, -block(p, vec3<f32>(0.0, 0.48, 0.0), vec3<f32>(0.51, 0.08, 0.2), 0.0));
    hit = add(hit, box, WOOD_X);
    let post = vec3<f32>(abs(p.x) - 0.55, p.y, abs(p.z) - 0.24);
    hit = add(hit, block(post, vec3<f32>(0.0, 0.25, 0.0), vec3<f32>(0.035, 0.25, 0.035), r), WOOD_Y);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.39, 0.0), vec3<f32>(0.51, 0.02, 0.2), 0.005), SOIL);
    // Clipped shrubs.
    var bush = length(p - vec3<f32>(-0.3, 0.62, 0.0)) - 0.23;
    bush = min(bush, length(p - vec3<f32>(0.02, 0.72, 0.02)) - 0.28);
    bush = min(bush, length(p - vec3<f32>(0.33, 0.58, -0.02)) - 0.2);
    if fine() && bush < 0.12 {
        let leaf = sin(p.x * 61.0 + p.y * 17.0) * sin(p.y * 57.0 + p.z * 23.0) * sin(p.z * 63.0 + p.x * 19.0);
        bush = (bush - 0.035 * leaf) * 0.65;
    }
    hit = add(hit, bush, LEAVES);
    return hit;
}

fn barbecue(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    // A kettle on three legs, its lid resting on it.
    let bowl = p - vec3<f32>(0.0, 0.78, 0.0);
    let ball = length(bowl * vec3<f32>(1.0, 1.25, 1.0)) - 0.34;
    hit = add(hit, max(ball * 0.8, abs(bowl.y) - 0.3), RED_ENAMEL);
    hit = add(hit, max(length(vec2<f32>(length(bowl.xz) - 0.34, bowl.y)) - 0.014, -1.0), STEEL);
    hit = add(hit, rod(p, vec3<f32>(-0.1, 1.09, 0.0), vec3<f32>(0.1, 1.09, 0.0), 0.022), DARK_WOOD);
    hit = add(hit, rod(p, vec3<f32>(-0.09, 1.03, 0.0), vec3<f32>(-0.1, 1.09, 0.0), 0.01), STEEL);
    hit = add(hit, rod(p, vec3<f32>(0.09, 1.03, 0.0), vec3<f32>(0.1, 1.09, 0.0), 0.01), STEEL);
    hit = add(hit, rod(p, vec3<f32>(0.0, 0.58, 0.18), vec3<f32>(0.0, 0.06, 0.34), 0.016), STEEL);
    let legs = vec3<f32>(abs(p.x), p.y, p.z);
    hit = add(hit, rod(legs, vec3<f32>(0.18, 0.6, -0.1), vec3<f32>(0.32, 0.08, -0.2), 0.016), STEEL);
    let wheel = vec3<f32>(abs(p.x) - 0.34, p.y - 0.08, p.z + 0.21);
    hit = add(hit, max(length(wheel.yz) - 0.08, abs(wheel.x) - 0.022) - 0.004, BLACK_PLASTIC);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.33, 0.02), 0.2, 0.008, 0.003), STEEL);
    // A side shelf.
    hit = add(hit, block(p, vec3<f32>(0.53, 0.8, 0.0), vec3<f32>(0.16, 0.018, 0.22), eased(0.008)), WOOD_Z);
    return hit;
}

// ---- Indoors ----

fn sofa(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let soft = eased(0.07);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.25, 0.0), vec3<f32>(0.95, 0.12, 0.42), eased(0.04)), BLUE_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.6, -0.34), vec3<f32>(0.95, 0.3, 0.11), soft), BLUE_CLOTH);
    let arm = vec3<f32>(abs(p.x), p.y, p.z);
    hit = add(hit, block(arm, vec3<f32>(0.88, 0.43, 0.01), vec3<f32>(0.11, 0.2, 0.43), soft), BLUE_CLOTH);
    // Three seat cushions and three at the back.
    for (var i = -1; i <= 1; i++) {
        let x = 0.51 * f32(i);
        hit = add(hit, block(p, vec3<f32>(x, 0.43, 0.06), vec3<f32>(0.25, 0.075, 0.35), eased(0.06)), BLUE_CLOTH);
        hit = add(hit, block(p, vec3<f32>(x, 0.67, -0.2), vec3<f32>(0.245, 0.18, 0.08), eased(0.075)), BLUE_CLOTH);
    }
    hit = add(hit, block(p, vec3<f32>(-0.6, 0.62, -0.05), vec3<f32>(0.17, 0.15, 0.055), eased(0.05)), CREAM_CLOTH);
    let leg = vec3<f32>(abs(p.x) - 0.85, p.y, abs(p.z) - 0.33);
    hit = add(hit, rod(leg, vec3<f32>(0.03, 0.0, 0.02), vec3<f32>(0.0, 0.14, 0.0), 0.025), DARK_WOOD);
    return hit;
}

fn bed(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.015);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.22, 0.02), vec3<f32>(0.77, 0.09, 1.0), r), WOOD_Z);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.55, -1.02), vec3<f32>(0.8, 0.45, 0.04), r), WOOD_X);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.25, 1.03), vec3<f32>(0.8, 0.17, 0.035), r), WOOD_X);
    let leg = vec3<f32>(abs(p.x) - 0.76, p.y, abs(p.z) - 1.0);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.07, 0.0), vec3<f32>(0.04, 0.07, 0.04), r), DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.4, 0.02), vec3<f32>(0.73, 0.1, 0.96), eased(0.05)), LINEN);
    // The cover, rumpled a little, and turned down at the head.
    var cover = block(p, vec3<f32>(0.0, 0.47, 0.25), vec3<f32>(0.76, 0.075, 0.74), eased(0.06));
    if fine() && cover < 0.05 {
        cover -= 0.012 * sin(p.x * 9.0 + sin(p.z * 7.0) * 2.0) * sin(p.z * 6.0) * smoothstep(0.46, 0.54, p.y);
        cover *= 0.85;
    }
    hit = add(hit, cover, GREEN_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.545, -0.5), vec3<f32>(0.765, 0.022, 0.12), eased(0.02)), LINEN);
    let pillow = vec3<f32>(abs(p.x) - 0.36, p.y, p.z);
    hit = add(hit, block(pillow, vec3<f32>(0.0, 0.56, -0.76), vec3<f32>(0.3, 0.06, 0.19), eased(0.058)), LINEN);
    return hit;
}

fn dining_chair(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    let leg = vec3<f32>(abs(p.x) - 0.19, p.y, abs(p.z) - 0.18);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.22, 0.0), vec3<f32>(0.022, 0.22, 0.022), r), DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.45, 0.0), vec3<f32>(0.23, 0.025, 0.22), r), DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.485, 0.01), vec3<f32>(0.19, 0.018, 0.18), eased(0.017)), CREAM_CLOTH);
    let post = vec3<f32>(abs(p.x) - 0.2, p.y, p.z);
    hit = add(hit, rod(post, vec3<f32>(0.0, 0.45, -0.19), vec3<f32>(0.0, 0.98, -0.25), 0.022), DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.93, -0.245), vec3<f32>(0.22, 0.05, 0.015), r), DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.72, -0.222), vec3<f32>(0.05, 0.18, 0.01), r), DARK_WOOD);
    return hit;
}

fn dining_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.012);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.74, 0.0), vec3<f32>(0.75, 0.022, 0.45), r), WOOD_X);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.69, 0.0), vec3<f32>(0.66, 0.035, 0.36), r), WOOD_X);
    let leg = vec3<f32>(abs(p.x) - 0.66, p.y, abs(p.z) - 0.36);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.36, 0.0), vec3<f32>(0.036, 0.36, 0.036), r), WOOD_Y);
    // Four chairs drawn up to it.
    let near = vec3<f32>(abs(p.x) - 0.36, p.y, -(abs(p.z) - 0.55));
    hit = dining_chair(hit, near);
    // A bowl on top.
    let bowl = p - vec3<f32>(0.05, 0.84, 0.0);
    hit = add(hit, max(abs(length(bowl) - 0.14) - 0.008, bowl.y + 0.03), CLAY);
    return hit;
}

fn bookcase(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.006);
    let side = vec3<f32>(abs(p.x) - 0.52, p.y, p.z);
    hit = add(hit, block(side, vec3<f32>(0.0, 0.93, 0.0), vec3<f32>(0.022, 0.93, 0.17), r), DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.93, -0.165), vec3<f32>(0.52, 0.93, 0.008), 0.0), DARK_WOOD);
    for (var i = 0; i < 6; i++) {
        hit = add(hit, block(p, vec3<f32>(0.0, 0.06 + 0.36 * f32(i), 0.0), vec3<f32>(0.53, 0.018, 0.17), r), DARK_WOOD);
    }
    // Books, each its own thickness and height. From outside the space they
    // fill, that space stands for them.
    let shelf = floor((p.y - 0.078) / 0.36);
    let filled = block(p, vec3<f32>(0.0, 0.96, 0.01), vec3<f32>(0.5, 0.9, 0.125), 0.0);
    if filled > 0.02 {
        hit.away = min(hit.away, filled);
    } else if shelf >= 0.0 && shelf < 5.0 {
        // The book here and its neighbour on the nearer side, so that no
        // ray steps past one into the next.
        let width = 0.046;
        let here = floor(p.x / width + 0.5);
        for (var k = 0; k < 2; k++) {
            let n = clamp(here + f32(k) * select(-1.0, 1.0, p.x > here * width), -10.0, 10.0);
            let which = chance(vec2<f32>(n, shelf));
            if which > 0.14 {
                let tall = 0.09 + 0.045 * chance(vec2<f32>(n + 3.0, shelf));
                let at = vec3<f32>(n * width, 0.078 + shelf * 0.36 + tall, 0.01);
                hit = add(hit, block(p, at, vec3<f32>(0.014 + 0.008 * which, tall, 0.12), eased(0.004)), BOOKS);
            }
        }
        hit.away = min(hit.away, 0.022);
    }
    return hit;
}

fn armchair(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let soft = eased(0.09);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.3, 0.02), vec3<f32>(0.34, 0.09, 0.34), eased(0.03)), LEATHER);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.43, 0.07), vec3<f32>(0.29, 0.07, 0.3), eased(0.065)), LEATHER);
    // A high back with wings.
    let lean = vec3<f32>(p.x, p.y, p.z + 0.16 * (p.y - 0.4));
    hit = add(hit, block(lean, vec3<f32>(0.0, 0.76, -0.29), vec3<f32>(0.36, 0.4, 0.085), soft) * 0.95, LEATHER);
    let side = vec3<f32>(abs(p.x), p.y, p.z);
    hit = add(hit, block(side, vec3<f32>(0.37, 0.45, 0.02), vec3<f32>(0.09, 0.18, 0.37), eased(0.085)), LEATHER);
    let wing = vec3<f32>(abs(lean.x), lean.y, lean.z);
    hit = add(hit, block(wing, vec3<f32>(0.34, 0.93, -0.18), vec3<f32>(0.06, 0.2, 0.14), eased(0.055)) * 0.95, LEATHER);
    let leg = vec3<f32>(abs(p.x) - 0.36, p.y, abs(p.z) - 0.3);
    hit = add(hit, rod(leg, vec3<f32>(0.035, 0.0, 0.035), vec3<f32>(0.0, 0.22, 0.0), 0.028), DARK_WOOD);
    return hit;
}

fn sideboard(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    var carcass = block(p, vec3<f32>(0.0, 0.47, 0.0), vec3<f32>(0.72, 0.29, 0.23), r);
    if fine() {
        // Three doors, marked out by their gaps.
        let gap = abs(abs(p.x) - 0.24) - 0.004;
        carcass = max(carcass, -max(gap, max(0.215 - p.z, abs(p.y - 0.47) - 0.26)));
    }
    hit = add(hit, carcass, WOOD_Y);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.775, 0.0), vec3<f32>(0.75, 0.018, 0.245), r), WOOD_X);
    let leg = vec3<f32>(abs(p.x) - 0.64, p.y, abs(p.z) - 0.16);
    hit = add(hit, rod(leg, vec3<f32>(0.04, 0.0, 0.02), vec3<f32>(0.0, 0.19, 0.0), 0.022), DARK_WOOD);
    let knob = vec3<f32>(abs(abs(p.x) - 0.24) - 0.04, p.y - 0.52, p.z - 0.245);
    hit = add(hit, length(knob) - 0.018, BRASS);
    // A lamp and two books on top.
    let lamp = p - vec3<f32>(-0.45, 0.0, 0.0);
    hit = add(hit, length((lamp - vec3<f32>(0.0, 0.88, 0.0)) * vec3<f32>(1.0, 1.0, 1.0)) - 0.09, CLAY);
    hit = add(hit, drum(lamp, vec3<f32>(0.0, 1.02, 0.0), 0.01, 0.08, 0.003), BRASS);
    let shade = lamp - vec3<f32>(0.0, 1.17, 0.0);
    let cone = length(shade.xz) - (0.14 - 0.35 * shade.y);
    hit = add(hit, max(abs(cone) - 0.006, abs(shade.y) - 0.12) * 0.9, LAMPSHADE);
    hit = add(hit, block(p, vec3<f32>(0.4, 0.82, 0.02), vec3<f32>(0.16, 0.025, 0.12), 0.006), BLUE_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.42, 0.865, 0.01), vec3<f32>(0.13, 0.02, 0.1), 0.006), RED_ENAMEL);
    return hit;
}

// ---- The office ----

// A swivel chair facing +z.
fn swivel_chair(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    // Five spokes, each with a castor.
    let step_angle = 6.283185 / 5.0;
    let nearest = round(atan2(p.z, p.x) / step_angle) * step_angle;
    let spoke = turned(p, nearest);
    hit = add(hit, rod(spoke, vec3<f32>(0.0, 0.11, 0.0), vec3<f32>(0.3, 0.07, 0.0), 0.022), BLACK_PLASTIC);
    let castor = spoke - vec3<f32>(0.3, 0.032, 0.0);
    hit = add(hit, max(length(castor.xy) - 0.032, abs(castor.z) - 0.024) - 0.003, BLACK_PLASTIC);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.27, 0.0), 0.028, 0.17, 0.005), STEEL);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.17, 0.0), 0.045, 0.07, 0.008), BLACK_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.48, 0.01), vec3<f32>(0.24, 0.045, 0.23), eased(0.04)), BLUE_CLOTH);
    hit = add(hit, rod(p, vec3<f32>(0.0, 0.45, -0.18), vec3<f32>(0.0, 0.78, -0.29), 0.025), BLACK_PLASTIC);
    let curved = vec3<f32>(p.x, p.y, p.z - 0.6 * min(p.x * p.x, 0.06));
    hit = add(hit, block(curved, vec3<f32>(0.0, 0.84, -0.27), vec3<f32>(0.22, 0.25, 0.035), eased(0.034)) * 0.9, BLUE_CLOTH);
    let arm = vec3<f32>(abs(p.x) - 0.29, p.y, p.z);
    hit = add(hit, rod(arm, vec3<f32>(-0.06, 0.46, -0.05), vec3<f32>(0.0, 0.65, -0.05), 0.018), BLACK_PLASTIC);
    hit = add(hit, block(arm, vec3<f32>(0.0, 0.67, 0.0), vec3<f32>(0.035, 0.018, 0.14), eased(0.016)), BLACK_PLASTIC);
    return hit;
}

fn desk(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.735, -0.2), vec3<f32>(0.8, 0.018, 0.4), r), WOOD_X);
    let frame = vec3<f32>(abs(p.x) - 0.74, p.y, abs(p.z + 0.2) - 0.34);
    hit = add(hit, block(frame, vec3<f32>(0.0, 0.36, 0.0), vec3<f32>(0.022, 0.36, 0.022), 0.004), STEEL);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.5, -0.555), vec3<f32>(0.72, 0.16, 0.008), 0.002), GREY_PLASTIC);
    // The screen on its foot.
    hit = add(hit, block(p, vec3<f32>(0.0, 1.07, -0.4), vec3<f32>(0.31, 0.19, 0.014), 0.008), BLACK_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.075, -0.385), vec3<f32>(0.295, 0.172, 0.004), 0.001), SCREEN);
    hit = add(hit, rod(p, vec3<f32>(0.0, 0.76, -0.45), vec3<f32>(0.0, 0.92, -0.42), 0.022), STEEL);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.76, -0.43), 0.11, 0.008, 0.004), STEEL);
    var keys = block(p, vec3<f32>(-0.04, 0.765, -0.06), vec3<f32>(0.22, 0.01, 0.075), 0.004);
    if fine() && keys < 0.02 {
        let cell = abs(fract(p.xz / 0.029) - 0.5) * 0.029;
        keys = max(keys, -max(0.004 - max(cell.x, cell.y) + 0.009, 0.771 - p.y));
    }
    hit = add(hit, keys, GREY_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.3, 0.77, -0.05), vec3<f32>(0.03, 0.016, 0.052), eased(0.015)), BLACK_PLASTIC);
    hit = add(hit, drum(p, vec3<f32>(-0.55, 0.805, -0.12), 0.042, 0.052, 0.006), RED_ENAMEL);
    hit = add(hit, block(p, vec3<f32>(0.55, 0.762, -0.2), vec3<f32>(0.11, 0.009, 0.15), 0.002), LINEN);
    // A chair pushed back from it, a little askew.
    let chair = turned(p - vec3<f32>(0.12, 0.0, 0.5), -0.35);
    return swivel_chair(hit, turned(chair, 3.141593));
}

fn filing_cabinet(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    var body = block(p, vec3<f32>(0.0, 0.66, 0.0), vec3<f32>(0.24, 0.66, 0.31), eased(0.01));
    // Four drawers, the second left open.
    let row = clamp(floor((p.y - 0.04) / 0.31), 0.0, 3.0);
    let gap = abs(p.y - 0.04 - 0.31 * (row + 1.0)) - 0.004;
    if fine() {
        body = max(body, -max(gap, 0.295 - p.z));
    }
    body = max(body, -block(p, vec3<f32>(0.0, 0.815, 0.2), vec3<f32>(0.22, 0.14, 0.2), 0.0));
    hit = add(hit, body, GREY_PLASTIC);
    let out = p - vec3<f32>(0.0, 0.815, 0.25);
    var tray = block(out, vec3<f32>(0.0), vec3<f32>(0.215, 0.135, 0.3), 0.005);
    tray = max(tray, -block(out, vec3<f32>(0.0, 0.06, -0.012), vec3<f32>(0.195, 0.17, 0.27), 0.0));
    hit = add(hit, tray, GREY_PLASTIC);
    // Folders standing in it.
    let n = clamp(round(out.z / 0.05), -4.0, 4.0);
    hit = add(hit, block(out, vec3<f32>(0.0, 0.02 + 0.03 * chance(vec2<f32>(n, 2.0)), n * 0.05), vec3<f32>(0.18, 0.09, 0.006), 0.002), BOOKS);
    if abs(out.x) < 0.2 && abs(out.y) < 0.2 && abs(out.z) < 0.27 {
        hit.away = min(hit.away, 0.02);
    }
    for (var i = 0; i < 4; i++) {
        let y = 0.25 + 0.31 * f32(i);
        let z = select(0.325, 0.565, i == 2);
        hit = add(hit, block(p, vec3<f32>(0.0, y, z), vec3<f32>(0.075, 0.012, 0.012), 0.008), STEEL);
    }
    // A plant on top.
    hit = add(hit, drum(p, vec3<f32>(0.0, 1.39, 0.0), 0.08, 0.07, 0.01), CLAY);
    var tuft = length(p - vec3<f32>(0.0, 1.55, 0.0)) - 0.12;
    if fine() && tuft < 0.1 {
        tuft = (tuft - 0.022 * sin(p.x * 80.0) * sin(p.y * 70.0) * sin(p.z * 75.0)) * 0.6;
    }
    return add(hit, tuft, LEAVES);
}

fn meeting_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.735, 0.0), 0.62, 0.018, eased(0.01)), WOOD_X);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.37, 0.0), 0.06, 0.36, 0.01), STEEL);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.015, 0.0), 0.36, 0.015, eased(0.012)), STEEL);
    hit = add(hit, block(p, vec3<f32>(0.1, 0.76, 0.05), vec3<f32>(0.17, 0.007, 0.12), 0.004), GREY_PLASTIC);
    // Three chairs round it.
    let third = 6.283185 / 3.0;
    let angle = atan2(p.z, p.x) - 0.5235988;
    let nearest = round(angle / third) * third + 0.5235988;
    var local = turned(p, nearest) - vec3<f32>(0.86, 0.0, 0.0);
    local = turned(local, 1.570796);
    return swivel_chair(hit, local);
}

fn whiteboard(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.3, 0.0), vec3<f32>(0.8, 0.52, 0.018), r), STEEL);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.3, 0.016), vec3<f32>(0.775, 0.495, 0.006), 0.001), BOARD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.765, 0.04), vec3<f32>(0.6, 0.012, 0.04), 0.004), STEEL);
    hit = add(hit, rod(p, vec3<f32>(-0.2, 0.79, 0.05), vec3<f32>(-0.08, 0.79, 0.05), 0.012), RED_ENAMEL);
    hit = add(hit, rod(p, vec3<f32>(0.02, 0.79, 0.05), vec3<f32>(0.14, 0.79, 0.05), 0.012), BLACK_PLASTIC);
    let side = vec3<f32>(abs(p.x) - 0.83, p.y, p.z);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.07, 0.0), vec3<f32>(0.0, 1.85, 0.0), 0.022), STEEL);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.07, -0.3), vec3<f32>(0.0, 0.07, 0.3), 0.022), STEEL);
    let castor = vec3<f32>(side.x, side.y - 0.032, abs(side.z) - 0.3);
    return add(hit, length(castor) - 0.032, BLACK_PLASTIC);
}

fn water_cooler(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    var body = block(p, vec3<f32>(0.0, 0.5, 0.0), vec3<f32>(0.18, 0.5, 0.17), eased(0.03));
    body = max(body, -block(p, vec3<f32>(0.0, 0.72, 0.17), vec3<f32>(0.13, 0.13, 0.07), eased(0.02)));
    hit = add(hit, body, GREY_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.6, 0.14), vec3<f32>(0.11, 0.008, 0.045), 0.003), STEEL);
    let tap = vec3<f32>(abs(p.x) - 0.05, p.y, p.z);
    hit = add(hit, block(tap, vec3<f32>(0.0, 0.79, 0.135), vec3<f32>(0.018, 0.02, 0.028), 0.008), select(BLUE_CLOTH, RED_ENAMEL, p.x > 0.0));
    // The bottle, upside down on top.
    var bottle = drum(p, vec3<f32>(0.0, 1.26, 0.0), 0.14, 0.19, eased(0.06));
    bottle = min(bottle, drum(p, vec3<f32>(0.0, 1.045, 0.0), 0.05, 0.05, 0.012));
    if fine() {
        bottle = max(bottle, -(length(vec2<f32>(length(p.xz) - 0.147, abs(p.y - 1.26) - 0.07)) - 0.012));
    }
    return add(hit, bottle, WATER);
}

// ---- The lounge ----

fn fireplace(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.012);
    var front = block(p, vec3<f32>(0.0, 0.57, -0.08), vec3<f32>(0.72, 0.57, 0.2), r);
    front = max(front, -block(p, vec3<f32>(0.0, 0.38, 0.1), vec3<f32>(0.42, 0.36, 0.26), 0.0));
    hit = add(hit, front, PAINTED);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.38, -0.17), vec3<f32>(0.44, 0.38, 0.02), 0.0), IRON);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.17, -0.04), vec3<f32>(0.84, 0.04, 0.27), r), DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.49, -0.16), vec3<f32>(0.54, 0.29, 0.12), r), PAINTED);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.025, 0.14), vec3<f32>(0.86, 0.025, 0.28), r), IRON);
    // Logs in a basket of iron. The fire on them is drawn afterwards.
    hit = add(hit, block(p, vec3<f32>(0.0, 0.1, 0.0), vec3<f32>(0.3, 0.012, 0.11), 0.004), IRON);
    hit = add(hit, rod(p, vec3<f32>(-0.26, 0.16, 0.05), vec3<f32>(0.24, 0.17, -0.04), 0.05), DARK_WOOD);
    hit = add(hit, rod(p, vec3<f32>(-0.22, 0.17, -0.07), vec3<f32>(0.26, 0.16, 0.06), 0.045), DARK_WOOD);
    // On the mantel, a clock and two vases.
    let face = p - vec3<f32>(0.0, 1.34, 0.02);
    hit = add(hit, max(length(face.xy) - 0.13, abs(face.z) - 0.05) - 0.004, BRASS);
    hit = add(hit, max(length(face.xy) - 0.105, abs(face.z - 0.052) - 0.006), LINEN);
    hit = add(hit, rod(face, vec3<f32>(0.0, 0.0, 0.062), vec3<f32>(0.0, 0.075, 0.062), 0.006), IRON);
    hit = add(hit, rod(face, vec3<f32>(0.0, 0.0, 0.062), vec3<f32>(0.05, 0.02, 0.062), 0.006), IRON);
    hit = add(hit, drum(p, vec3<f32>(-0.6, 1.33, 0.0), 0.06, 0.12, 0.05), CLAY);
    hit = add(hit, drum(p, vec3<f32>(0.6, 1.29, 0.0), 0.08, 0.08, 0.06), BLUE_CLOTH);
    return hit;
}

fn television(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.01);
    var cabinet = block(p, vec3<f32>(0.0, 0.3, 0.0), vec3<f32>(0.85, 0.16, 0.22), r);
    cabinet = max(cabinet, -block(p, vec3<f32>(0.0, 0.3, 0.2), vec3<f32>(0.27, 0.11, 0.2), 0.0));
    hit = add(hit, cabinet, DARK_WOOD);
    let leg = vec3<f32>(abs(p.x) - 0.76, p.y, abs(p.z) - 0.15);
    hit = add(hit, rod(leg, vec3<f32>(0.04, 0.0, 0.02), vec3<f32>(0.0, 0.15, 0.0), 0.022), BRASS);
    hit = add(hit, block(p, vec3<f32>(0.05, 0.24, 0.08), vec3<f32>(0.19, 0.04, 0.12), 0.01), BLACK_PLASTIC);
    let knob = vec3<f32>(abs(p.x) - 0.34, p.y - 0.3, p.z - 0.225);
    hit = add(hit, length(knob) - 0.018, BRASS);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.5, 0.11), vec3<f32>(0.4, 0.04, 0.045), eased(0.025)), BLACK_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.93, -0.08), vec3<f32>(0.62, 0.36, 0.018), 0.008), BLACK_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.93, -0.062), vec3<f32>(0.6, 0.34, 0.004), 0.001), SCREEN);
    hit = add(hit, rod(p, vec3<f32>(0.0, 0.47, -0.11), vec3<f32>(0.0, 0.62, -0.1), 0.025), BLACK_PLASTIC);
    return add(hit, block(p, vec3<f32>(0.0, 0.47, -0.09), vec3<f32>(0.22, 0.008, 0.1), 0.004), BLACK_PLASTIC);
}

fn corner_sofa(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let soft = eased(0.07);
    // An L: the long side at the back, and the left end run forward.
    hit = add(hit, block(p, vec3<f32>(0.0, 0.2, -0.32), vec3<f32>(0.98, 0.11, 0.35), eased(0.03)), GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(-0.63, 0.2, 0.32), vec3<f32>(0.35, 0.11, 0.38), eased(0.03)), GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.5, -0.62), vec3<f32>(0.98, 0.25, 0.09), soft), GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(-0.91, 0.5, -0.12), vec3<f32>(0.08, 0.25, 0.56), soft), GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.92, 0.38, -0.3), vec3<f32>(0.08, 0.18, 0.37), soft), GREY_CLOTH);
    for (var i = 0; i < 3; i++) {
        let x = -0.56 + 0.555 * f32(i);
        hit = add(hit, block(p, vec3<f32>(x, 0.37, -0.25), vec3<f32>(0.27, 0.07, 0.29), eased(0.055)), GREY_CLOTH);
        hit = add(hit, block(p, vec3<f32>(x, 0.59, -0.47), vec3<f32>(0.265, 0.16, 0.075), eased(0.07)), GREY_CLOTH);
    }
    hit = add(hit, block(p, vec3<f32>(-0.56, 0.37, 0.37), vec3<f32>(0.27, 0.07, 0.33), eased(0.055)), GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(-0.75, 0.59, -0.02), vec3<f32>(0.075, 0.16, 0.24), eased(0.07)), GREY_CLOTH);
    // Two loose cushions.
    hit = add(hit, block(p, vec3<f32>(-0.62, 0.56, -0.33), vec3<f32>(0.14, 0.13, 0.06), eased(0.055)), VELVET);
    hit = add(hit, block(p, vec3<f32>(0.68, 0.56, -0.33), vec3<f32>(0.14, 0.13, 0.06), eased(0.055)), CREAM_CLOTH);
    let back = vec3<f32>(abs(p.x) - 0.9, p.y, p.z + 0.6);
    hit = add(hit, drum(back, vec3<f32>(0.0, 0.045, 0.0), 0.03, 0.045, 0.006), BLACK_PLASTIC);
    hit = add(hit, drum(p, vec3<f32>(-0.9, 0.045, 0.63), 0.03, 0.045, 0.006), BLACK_PLASTIC);
    return add(hit, drum(p, vec3<f32>(0.9, 0.045, -0.02), 0.03, 0.045, 0.006), BLACK_PLASTIC);
}

fn coffee_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.012);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.006, 0.0), vec3<f32>(0.9, 0.006, 0.66), 0.004), RUG);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.39, 0.0), vec3<f32>(0.56, 0.024, 0.32), r), WOOD_X);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.16, 0.0), vec3<f32>(0.5, 0.012, 0.27), r), WOOD_X);
    let leg = vec3<f32>(abs(p.x) - 0.49, p.y, abs(p.z) - 0.26);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.19, 0.0), vec3<f32>(0.028, 0.19, 0.028), r), DARK_WOOD);
    // Magazines below, a bowl of fruit and a mug above.
    hit = add(hit, block(p, vec3<f32>(-0.18, 0.19, 0.0), vec3<f32>(0.14, 0.018, 0.1), 0.003), LINEN);
    hit = add(hit, block(p, vec3<f32>(-0.16, 0.218, 0.01), vec3<f32>(0.13, 0.01, 0.095), 0.003), RED_ENAMEL);
    let bowl = p - vec3<f32>(0.15, 0.51, 0.0);
    hit = add(hit, max(abs(length(bowl) - 0.14) - 0.008, bowl.y + 0.03), CLAY);
    hit = add(hit, length(bowl - vec3<f32>(-0.045, -0.065, 0.02)) - 0.052, RED_ENAMEL);
    hit = add(hit, length(bowl - vec3<f32>(0.05, -0.065, 0.025)) - 0.05, VELVET);
    hit = add(hit, length(bowl - vec3<f32>(0.005, -0.06, -0.05)) - 0.05, LEAVES);
    return add(hit, drum(p, vec3<f32>(-0.28, 0.464, 0.08), 0.042, 0.05, 0.006), BLUE_CLOTH);
}

fn chaise(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.02);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.28, 0.0), vec3<f32>(0.82, 0.055, 0.31), r), DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.02, 0.39, 0.0), vec3<f32>(0.8, 0.075, 0.3), eased(0.06)), VELVET);
    // The raised end, leaning out, with its roll.
    let lean = vec3<f32>(p.x + 0.3 * (p.y - 0.4), p.y, p.z);
    hit = add(hit, block(lean, vec3<f32>(-0.75, 0.57, 0.0), vec3<f32>(0.08, 0.2, 0.3), eased(0.07)) * 0.9, VELVET);
    let roll = p - vec3<f32>(-0.83, 0.76, 0.0);
    hit = add(hit, max(length(roll.xy) - 0.085, abs(roll.z) - 0.31) - 0.008, VELVET);
    hit = add(hit, block(p, vec3<f32>(-0.36, 0.57, -0.26), vec3<f32>(0.42, 0.14, 0.05), eased(0.048)), VELVET);
    let bolster = p - vec3<f32>(-0.56, 0.54, 0.03);
    hit = add(hit, max(length(bolster.xy) - 0.08, abs(bolster.z) - 0.2) - 0.012, CREAM_CLOTH);
    // Turned legs.
    let leg = vec3<f32>(abs(p.x) - 0.74, p.y, abs(p.z) - 0.24);
    hit = add(hit, rod(leg, vec3<f32>(0.0, 0.02, 0.0), vec3<f32>(0.0, 0.25, 0.0), 0.022), DARK_WOOD);
    hit = add(hit, length(leg - vec3<f32>(0.0, 0.17, 0.0)) - 0.045, DARK_WOOD);
    return add(hit, length(leg - vec3<f32>(0.0, 0.022, 0.0)) - 0.022, BRASS);
}

fn rocking_chair(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.01);
    let q = p - vec3<f32>(-0.22, 0.0, 0.0);
    let side = vec3<f32>(abs(q.x) - 0.25, q.y, q.z);
    // The rockers it stands on.
    let curve = 0.03 + 0.34 * min(side.z * side.z, 0.3);
    let rocker = max(max(abs(side.x) - 0.022, abs(side.y - curve) * 0.9 - 0.025), abs(side.z) - 0.48);
    hit = add(hit, rocker, DARK_WOOD);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.07, 0.24), vec3<f32>(0.0, 0.63, 0.2), 0.022), DARK_WOOD);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.07, -0.24), vec3<f32>(0.0, 0.43, -0.19), 0.024), DARK_WOOD);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.43, -0.19), vec3<f32>(0.0, 1.08, -0.38), 0.022), DARK_WOOD);
    hit = add(hit, block(side, vec3<f32>(0.01, 0.645, -0.01), vec3<f32>(0.04, 0.018, 0.26), r), DARK_WOOD);
    hit = add(hit, block(q, vec3<f32>(0.0, 0.42, 0.0), vec3<f32>(0.26, 0.022, 0.23), r), DARK_WOOD);
    hit = add(hit, block(q, vec3<f32>(0.0, 0.465, 0.01), vec3<f32>(0.22, 0.03, 0.2), eased(0.028)), VELVET);
    hit = add(hit, block(q, vec3<f32>(0.0, 1.04, -0.368), vec3<f32>(0.25, 0.055, 0.018), r), DARK_WOOD);
    for (var i = -2; i <= 2; i++) {
        let x = 0.08 * f32(i);
        hit = add(hit, rod(q, vec3<f32>(x, 0.44, -0.2), vec3<f32>(x, 1.02, -0.362), 0.012), DARK_WOOD);
    }
    // A lamp standing beside it.
    let lamp = p - vec3<f32>(0.52, 0.0, -0.2);
    hit = add(hit, drum(lamp, vec3<f32>(0.0, 0.018, 0.0), 0.17, 0.018, 0.012), BRASS);
    hit = add(hit, drum(lamp, vec3<f32>(0.0, 0.75, 0.0), 0.014, 0.74, 0.003), BRASS);
    let shade = lamp - vec3<f32>(0.0, 1.55, 0.0);
    let cone = length(shade.xz) - (0.17 - 0.3 * shade.y);
    return add(hit, max(abs(cone) - 0.006, abs(shade.y) - 0.14) * 0.9, LAMPSHADE);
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
            return swivel_chair(start, turned(p, -0.6));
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
    var hit = Hit(1.0e3, FLOOR);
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
            hit = add(hit, bound, FLOOR);
        } else {
            hit = piece(hit, i, p);
        }
    }
    return hit;
}

fn scene(at: vec3<f32>) -> Hit {
    return add(things(at), at.y, FLOOR);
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

fn wood(p: vec3<f32>, along: u32, dark: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    var q = p;
    if along == 2u {
        q = p.yxz;
    } else if along == 3u {
        q = p.zyx;
    }
    let lines = grain(vec2<f32>(q.x * 5.0, (q.y + q.z) * 75.0 + grain(q.xy * 7.0 + q.z) * 5.0));
    return mix(dark, light, lines) * (0.88 + 0.24 * grain((q.xy + q.z) * 2.3));
}

struct Surface {
    color: vec3<f32>,
    shine: f32,
    metal: f32,
};

fn cloth(p: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    let weave = grain((p.xy + p.z) * 260.0) + grain((p.zx - p.y) * 260.0);
    return color * (0.8 + 0.2 * weave) * (0.9 + 0.2 * cloudy((p.xz + p.y) * 6.0));
}

fn surface(p: vec3<f32>, normal: vec3<f32>, stuff: u32) -> Surface {
    if view.stage.x < 2.0 {
        return Surface(vec3<f32>(select(0.45, 0.3, stuff == FLOOR)), 0.02, 0.0);
    }
    switch stuff {
        case 0u: {
            return Surface(floor_colour(p), 0.06, 0.0);
        }
        case 1u, 2u, 3u: {
            return Surface(wood(p, stuff, vec3<f32>(0.23, 0.115, 0.042), vec3<f32>(0.5, 0.31, 0.14)), 0.12, 0.0);
        }
        case 4u: {
            return Surface(wood(p, 2u, vec3<f32>(0.045, 0.018, 0.008), vec3<f32>(0.15, 0.065, 0.028)), 0.25, 0.0);
        }
        case 5u: {
            return Surface(vec3<f32>(0.018, 0.019, 0.022), 0.25, 0.0);
        }
        case 6u: {
            return Surface(vec3<f32>(0.55, 0.56, 0.58), 0.6, 1.0);
        }
        case 7u: {
            return Surface(cloth(p, vec3<f32>(0.055, 0.12, 0.24)), 0.02, 0.0);
        }
        case 8u: {
            return Surface(cloth(p, vec3<f32>(0.08, 0.19, 0.12)), 0.02, 0.0);
        }
        case 9u: {
            return Surface(cloth(p, vec3<f32>(0.66, 0.55, 0.36)), 0.02, 0.0);
        }
        case 10u: {
            return Surface(cloth(p, vec3<f32>(0.76, 0.75, 0.7)), 0.02, 0.0);
        }
        case 11u: {
            return Surface(vec3<f32>(0.2, 0.06, 0.028) * (0.8 + 0.4 * cloudy((p.xy + p.z) * 45.0)), 0.3, 0.0);
        }
        case 12u: {
            return Surface(vec3<f32>(0.022, 0.024, 0.028), 0.2, 0.0);
        }
        case 13u: {
            return Surface(vec3<f32>(0.46, 0.47, 0.48), 0.2, 0.0);
        }
        case 14u: {
            return Surface(vec3<f32>(0.01, 0.015, 0.025), 0.9, 0.0);
        }
        case 15u: {
            return Surface(mix(vec3<f32>(0.025, 0.07, 0.012), vec3<f32>(0.13, 0.27, 0.045), cloudy((p.xy + p.z) * 38.0)), 0.08, 0.0);
        }
        case 16u: {
            return Surface(vec3<f32>(0.06, 0.035, 0.02) * (0.6 + 0.8 * grain(p.xz * 90.0)), 0.01, 0.0);
        }
        case 17u: {
            return Surface(vec3<f32>(0.42, 0.15, 0.065) * (0.85 + 0.3 * cloudy((p.xy + p.z) * 25.0)), 0.08, 0.0);
        }
        case 18u: {
            return Surface(vec3<f32>(0.33, 0.025, 0.018), 0.55, 0.0);
        }
        case 19u: {
            // Each book or folder its own colour, with a band on the spine.
            let which = chance(vec2<f32>(floor(p.x / 0.046 + 0.5), floor((p.y - 0.078) / 0.36) + floor(p.z / 0.05) * 7.0));
            var color = vec3<f32>(0.22, 0.05, 0.04);
            if which > 0.8 {
                color = vec3<f32>(0.55, 0.45, 0.25);
            } else if which > 0.6 {
                color = vec3<f32>(0.05, 0.12, 0.2);
            } else if which > 0.4 {
                color = vec3<f32>(0.04, 0.13, 0.08);
            } else if which > 0.2 {
                color = vec3<f32>(0.45, 0.2, 0.06);
            }
            let band = step(abs(fract((p.y - 0.078) / 0.36 * 3.2) - 0.5), 0.04);
            return Surface(mix(color, vec3<f32>(0.62, 0.5, 0.22), band * 0.7), 0.12, 0.0);
        }
        case 20u: {
            // Scribbles left from a meeting.
            var color = vec3<f32>(0.82, 0.84, 0.84);
            let q = p.xy - vec2<f32>(0.0, 1.3);
            let line = abs(q.y - 0.28 + 0.004 * sin(q.x * 90.0));
            let row = abs(fract(q.y / 0.14) - 0.5) * 0.14;
            let words = step(0.45, grain(vec2<f32>(q.x * 34.0, floor(q.y / 0.14) * 7.0)));
            if (line < 0.006 && abs(q.x + 0.2) < 0.45) || (row < 0.005 + 0.004 * sin(q.x * 160.0) && q.x < -0.05 && q.x > -0.66 && q.y < 0.18 && q.y > -0.36 && words > 0.5) {
                color = vec3<f32>(0.04, 0.08, 0.3);
            }
            let boxes = vec2<f32>(abs(q.x - 0.38) - 0.17, abs(abs(q.y + 0.05) - 0.17) - 0.085);
            if abs(max(boxes.x, boxes.y)) < 0.006 {
                color = vec3<f32>(0.4, 0.03, 0.02);
            }
            return Surface(color, 0.5, 0.0);
        }
        case 21u: {
            let panel = step(0.0, sin(atan2(p.z, p.x) * 4.0));
            return Surface(cloth(p, mix(vec3<f32>(0.75, 0.68, 0.5), vec3<f32>(0.45, 0.09, 0.05), panel)), 0.03, 0.0);
        }
        case 22u: {
            return Surface(vec3<f32>(0.14, 0.34, 0.55), 0.9, 0.55);
        }
        case 23u: {
            return Surface(vec3<f32>(0.72, 0.5, 0.18), 0.7, 0.8);
        }
        case 24u: {
            return Surface(vec3<f32>(0.9, 0.68, 0.4), 0.02, 0.0);
        }
        case 26u: {
            return Surface(cloth(p, vec3<f32>(0.2, 0.2, 0.21)), 0.02, 0.0);
        }
        case 27u: {
            // A border round a field of diamonds.
            let diamond = abs(fract(p.x / 0.3) - 0.5) + abs(fract(p.z / 0.3) - 0.5);
            var color = mix(vec3<f32>(0.28, 0.05, 0.035), vec3<f32>(0.55, 0.42, 0.25), step(abs(diamond - 0.4), 0.05));
            let inside = max(abs(p.x) - 0.76, abs(p.z) - 0.52);
            if inside > 0.0 {
                color = mix(vec3<f32>(0.05, 0.08, 0.16), vec3<f32>(0.55, 0.42, 0.25), step(abs(inside - 0.06), 0.015));
            }
            return Surface(cloth(p, color), 0.01, 0.0);
        }
        case 29u: {
            return Surface(cloth(p, vec3<f32>(0.5, 0.26, 0.03)), 0.08, 0.0);
        }
        default: {
            return Surface(vec3<f32>(0.62, 0.66, 0.6), 0.2, 0.0);
        }
    }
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
    if asked == ALL && stuff != FLOOR {
        let column = clamp(round(p.x / 2.45), -1.0, 1.0);
        on -= vec3<f32>(column * 2.45, 0.0, select(-1.35, 1.35, p.z > 0.0));
    }
    let what = surface(on, normal, stuff);
    var color = what.color;
    if view.stage.x >= 5.0 {
        // Years: dirt low down and in patches, and pale rubbed edges.
        let dirt = smoothstep(0.55, 0.8, cloudy((on.xz + on.y) * 5.0));
        color *= 1.0 - 0.18 * dirt;
        if u32(view.stage.z) == OUTDOOR && stuff >= WOOD_X && stuff <= WOOD_Z {
            color = mix(color, vec3<f32>(0.27, 0.25, 0.21), 0.55 * smoothstep(0.45, 0.75, cloudy((on.xz + on.y) * 3.0 + 9.0)));
        }
        if stuff == FLOOR {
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
    if stuff == LAMPSHADE {
        lit += vec3<f32>(0.7, 0.45, 0.2);
    }
    if stuff == SCREEN && u32(view.stage.z) == LOUNGE && view.stage.x >= 4.0 && normal.z > 0.7 {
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
    if stuff == SCREEN && view.stage.x >= 4.0 && normal.z > 0.7 {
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
