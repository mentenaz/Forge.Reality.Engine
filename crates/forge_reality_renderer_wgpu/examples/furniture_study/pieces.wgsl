// SPDX-License-Identifier: GPL-3.0-or-later
// The pieces of furniture themselves and what they are made of, shared by the
// furniture study and the cottage. A program that takes them in supplies the
// uniforms, `Hit`, `chance`, `grain`, `cloudy` and `floor_colour`.

// What things are made of. For wood, which way its grain runs.
const F_FLOOR: u32 = 0u;
const F_WOOD_X: u32 = 1u;
const F_WOOD_Y: u32 = 2u;
const F_WOOD_Z: u32 = 3u;
const F_DARK_WOOD: u32 = 4u;
const F_IRON: u32 = 5u;
const F_STEEL: u32 = 6u;
const F_BLUE_CLOTH: u32 = 7u;
const F_GREEN_CLOTH: u32 = 8u;
const F_CREAM_CLOTH: u32 = 9u;
const F_LINEN: u32 = 10u;
const F_LEATHER: u32 = 11u;
const F_BLACK_PLASTIC: u32 = 12u;
const F_GREY_PLASTIC: u32 = 13u;
const F_SCREEN: u32 = 14u;
const F_LEAVES: u32 = 15u;
const F_SOIL: u32 = 16u;
const F_CLAY: u32 = 17u;
const F_RED_ENAMEL: u32 = 18u;
const F_BOOKS: u32 = 19u;
const F_BOARD: u32 = 20u;
const F_CANVAS: u32 = 21u;
const F_WATER: u32 = 22u;
const F_BRASS: u32 = 23u;
const F_LAMPSHADE: u32 = 24u;
const F_PAINTED: u32 = 25u;
const F_GREY_CLOTH: u32 = 26u;
const F_RUG: u32 = 27u;
const F_VELVET: u32 = 29u;

fn add(hit: Hit, away: f32, stuff: u32) -> Hit {
    if away < hit.away {
        return Hit(away, stuff);
    }
    return hit;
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
fn spun(p: vec3<f32>, angle: f32) -> vec3<f32> {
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
        hit = add(hit, block(p, vec3<f32>(0.0, 0.45, -0.15 + 0.11 * f32(i)), vec3<f32>(0.8, 0.018, 0.045), r), F_WOOD_X);
    }
    for (var i = 0; i < 3; i++) {
        let y = 0.6 + 0.12 * f32(i);
        hit = add(hit, block(p, vec3<f32>(0.0, y, -0.23 - 0.18 * (y - 0.5)), vec3<f32>(0.8, 0.045, 0.016), r), F_WOOD_X);
    }
    // Cast iron at the ends.
    let q = vec3<f32>(abs(p.x) - 0.72, p.y, p.z);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.0, 0.22), vec3<f32>(0.0, 0.62, 0.2), 0.024), F_IRON);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.0, -0.26), vec3<f32>(0.0, 0.45, -0.21), 0.024), F_IRON);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.43, -0.21), vec3<f32>(0.0, 0.9, -0.31), 0.022), F_IRON);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.42, -0.21), vec3<f32>(0.0, 0.42, 0.2), 0.022), F_IRON);
    hit = add(hit, rod(q, vec3<f32>(0.0, 0.62, 0.22), vec3<f32>(0.0, 0.64, -0.23), 0.028), F_IRON);
    return hit;
}

fn picnic_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.01);
    for (var i = -2; i <= 2; i++) {
        hit = add(hit, block(p, vec3<f32>(0.0, 0.75, 0.145 * f32(i)), vec3<f32>(0.85, 0.022, 0.066), r), F_WOOD_X);
    }
    let q = vec3<f32>(p.x, p.y, abs(p.z));
    for (var i = 0; i < 2; i++) {
        hit = add(hit, block(q, vec3<f32>(0.0, 0.45, 0.62 + 0.125 * f32(i)), vec3<f32>(0.85, 0.022, 0.056), r), F_WOOD_X);
    }
    let end = vec3<f32>(abs(p.x) - 0.62, p.y, abs(p.z));
    hit = add(hit, rod(end, vec3<f32>(0.0, 0.73, 0.22), vec3<f32>(0.0, 0.0, 0.66), 0.038), F_WOOD_Y);
    hit = add(hit, block(end, vec3<f32>(0.0, 0.4, 0.0), vec3<f32>(0.028, 0.045, 0.82), r), F_WOOD_Z);
    hit = add(hit, block(end, vec3<f32>(0.0, 0.7, 0.0), vec3<f32>(0.028, 0.035, 0.34), r), F_WOOD_Z);
    return hit;
}

fn parasol_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.72, 0.0), 0.5, 0.016, eased(0.008)), F_PAINTED);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.02, 0.0), 0.3, 0.02, eased(0.012)), F_IRON);
    hit = add(hit, drum(p, vec3<f32>(0.0, 1.12, 0.0), 0.022, 1.1, 0.004), F_STEEL);
    // The parasol: a shallow cone of eight panels.
    let radius = length(p.xz);
    let angle = atan2(p.z, p.x);
    let sag = 0.02 * abs(sin(angle * 4.0)) * smoothstep(0.2, 1.05, radius);
    let cone = (p.y - (2.3 - 0.33 * radius - sag)) * 0.93;
    hit = add(hit, max(abs(cone) - 0.01, radius - 1.05), F_CANVAS);
    hit = add(hit, length(p - vec3<f32>(0.0, 2.34, 0.0)) - 0.035, F_BRASS);
    // Two chairs facing across it.
    let side = vec3<f32>(abs(p.x) - 0.82, p.y, p.z);
    let legs = vec3<f32>(abs(side.x) - 0.19, side.y, abs(side.z) - 0.19);
    hit = add(hit, rod(legs, vec3<f32>(0.0), vec3<f32>(0.0, 0.45, 0.0), 0.017), F_IRON);
    for (var i = -2; i <= 2; i++) {
        hit = add(hit, block(side, vec3<f32>(0.085 * f32(i), 0.46, 0.0), vec3<f32>(0.037, 0.012, 0.22), eased(0.006)), F_PAINTED);
    }
    let back = vec3<f32>(side.x, side.y, abs(side.z) - 0.19);
    hit = add(hit, rod(back, vec3<f32>(0.2, 0.45, 0.0), vec3<f32>(0.27, 0.88, 0.0), 0.017), F_IRON);
    for (var i = 0; i < 2; i++) {
        let y = 0.68 + 0.14 * f32(i);
        hit = add(hit, block(side, vec3<f32>(0.2 + 0.16 * (y - 0.45), y, 0.0), vec3<f32>(0.012, 0.045, 0.21), eased(0.006)), F_PAINTED);
    }
    return hit;
}

fn lounger(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    let side = vec3<f32>(p.x, p.y, abs(p.z) - 0.33);
    hit = add(hit, block(side, vec3<f32>(0.0, 0.29, 0.0), vec3<f32>(0.95, 0.035, 0.025), r), F_WOOD_X);
    let leg = vec3<f32>(abs(p.x - 0.05) - 0.75, p.y, abs(p.z) - 0.33);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.14, 0.0), vec3<f32>(0.03, 0.14, 0.03), r), F_WOOD_Y);
    // A flat mattress and a raised head.
    hit = add(hit, block(p, vec3<f32>(0.22, 0.37, 0.0), vec3<f32>(0.73, 0.05, 0.3), eased(0.04)), F_CREAM_CLOTH);
    let c = cos(0.75);
    let s = sin(0.75);
    let off = p - vec3<f32>(-0.5, 0.37, 0.0);
    let head = vec3<f32>(c * off.x - s * off.y, s * off.x + c * off.y, off.z);
    hit = add(hit, block(head, vec3<f32>(-0.33, 0.0, 0.0), vec3<f32>(0.35, 0.05, 0.3), eased(0.04)), F_CREAM_CLOTH);
    hit = add(hit, block(head, vec3<f32>(-0.52, 0.09, 0.0), vec3<f32>(0.11, 0.05, 0.22), eased(0.048)), F_GREEN_CLOTH);
    hit = add(hit, rod(side, vec3<f32>(-0.55, 0.29, -0.02), vec3<f32>(-0.83, 0.64, -0.02), 0.016), F_WOOD_Y);
    // Wheels at the foot.
    let wheel = vec3<f32>(p.x + 0.82, p.y - 0.08, abs(p.z) - 0.38);
    hit = add(hit, max(length(wheel.xy) - 0.08, abs(wheel.z) - 0.025) - 0.004, F_IRON);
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
    hit = add(hit, box, F_WOOD_X);
    let post = vec3<f32>(abs(p.x) - 0.55, p.y, abs(p.z) - 0.24);
    hit = add(hit, block(post, vec3<f32>(0.0, 0.25, 0.0), vec3<f32>(0.035, 0.25, 0.035), r), F_WOOD_Y);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.39, 0.0), vec3<f32>(0.51, 0.02, 0.2), 0.005), F_SOIL);
    // Clipped shrubs.
    var bush = length(p - vec3<f32>(-0.3, 0.62, 0.0)) - 0.23;
    bush = min(bush, length(p - vec3<f32>(0.02, 0.72, 0.02)) - 0.28);
    bush = min(bush, length(p - vec3<f32>(0.33, 0.58, -0.02)) - 0.2);
    if fine() && bush < 0.12 {
        let leaf = sin(p.x * 61.0 + p.y * 17.0) * sin(p.y * 57.0 + p.z * 23.0) * sin(p.z * 63.0 + p.x * 19.0);
        bush = (bush - 0.035 * leaf) * 0.65;
    }
    hit = add(hit, bush, F_LEAVES);
    return hit;
}

fn barbecue(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    // A kettle on three legs, its lid resting on it.
    let bowl = p - vec3<f32>(0.0, 0.78, 0.0);
    let ball = length(bowl * vec3<f32>(1.0, 1.25, 1.0)) - 0.34;
    hit = add(hit, max(ball * 0.8, abs(bowl.y) - 0.3), F_RED_ENAMEL);
    hit = add(hit, max(length(vec2<f32>(length(bowl.xz) - 0.34, bowl.y)) - 0.014, -1.0), F_STEEL);
    hit = add(hit, rod(p, vec3<f32>(-0.1, 1.09, 0.0), vec3<f32>(0.1, 1.09, 0.0), 0.022), F_DARK_WOOD);
    hit = add(hit, rod(p, vec3<f32>(-0.09, 1.03, 0.0), vec3<f32>(-0.1, 1.09, 0.0), 0.01), F_STEEL);
    hit = add(hit, rod(p, vec3<f32>(0.09, 1.03, 0.0), vec3<f32>(0.1, 1.09, 0.0), 0.01), F_STEEL);
    hit = add(hit, rod(p, vec3<f32>(0.0, 0.58, 0.18), vec3<f32>(0.0, 0.06, 0.34), 0.016), F_STEEL);
    let legs = vec3<f32>(abs(p.x), p.y, p.z);
    hit = add(hit, rod(legs, vec3<f32>(0.18, 0.6, -0.1), vec3<f32>(0.32, 0.08, -0.2), 0.016), F_STEEL);
    let wheel = vec3<f32>(abs(p.x) - 0.34, p.y - 0.08, p.z + 0.21);
    hit = add(hit, max(length(wheel.yz) - 0.08, abs(wheel.x) - 0.022) - 0.004, F_BLACK_PLASTIC);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.33, 0.02), 0.2, 0.008, 0.003), F_STEEL);
    // A side shelf.
    hit = add(hit, block(p, vec3<f32>(0.53, 0.8, 0.0), vec3<f32>(0.16, 0.018, 0.22), eased(0.008)), F_WOOD_Z);
    return hit;
}

// ---- Indoors ----

fn sofa(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let soft = eased(0.07);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.25, 0.0), vec3<f32>(0.95, 0.12, 0.42), eased(0.04)), F_BLUE_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.6, -0.34), vec3<f32>(0.95, 0.3, 0.11), soft), F_BLUE_CLOTH);
    let arm = vec3<f32>(abs(p.x), p.y, p.z);
    hit = add(hit, block(arm, vec3<f32>(0.88, 0.43, 0.01), vec3<f32>(0.11, 0.2, 0.43), soft), F_BLUE_CLOTH);
    // Three seat cushions and three at the back.
    for (var i = -1; i <= 1; i++) {
        let x = 0.51 * f32(i);
        hit = add(hit, block(p, vec3<f32>(x, 0.43, 0.06), vec3<f32>(0.25, 0.075, 0.35), eased(0.06)), F_BLUE_CLOTH);
        hit = add(hit, block(p, vec3<f32>(x, 0.67, -0.2), vec3<f32>(0.245, 0.18, 0.08), eased(0.075)), F_BLUE_CLOTH);
    }
    hit = add(hit, block(p, vec3<f32>(-0.6, 0.62, -0.05), vec3<f32>(0.17, 0.15, 0.055), eased(0.05)), F_CREAM_CLOTH);
    let leg = vec3<f32>(abs(p.x) - 0.85, p.y, abs(p.z) - 0.33);
    hit = add(hit, rod(leg, vec3<f32>(0.03, 0.0, 0.02), vec3<f32>(0.0, 0.14, 0.0), 0.025), F_DARK_WOOD);
    return hit;
}

fn bed(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.015);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.22, 0.02), vec3<f32>(0.77, 0.09, 1.0), r), F_WOOD_Z);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.55, -1.02), vec3<f32>(0.8, 0.45, 0.04), r), F_WOOD_X);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.25, 1.03), vec3<f32>(0.8, 0.17, 0.035), r), F_WOOD_X);
    let leg = vec3<f32>(abs(p.x) - 0.76, p.y, abs(p.z) - 1.0);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.07, 0.0), vec3<f32>(0.04, 0.07, 0.04), r), F_DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.4, 0.02), vec3<f32>(0.73, 0.1, 0.96), eased(0.05)), F_LINEN);
    // The cover, rumpled a little, and turned down at the head.
    var cover = block(p, vec3<f32>(0.0, 0.47, 0.25), vec3<f32>(0.76, 0.075, 0.74), eased(0.06));
    if fine() && cover < 0.05 {
        cover -= 0.012 * sin(p.x * 9.0 + sin(p.z * 7.0) * 2.0) * sin(p.z * 6.0) * smoothstep(0.46, 0.54, p.y);
        cover *= 0.85;
    }
    hit = add(hit, cover, F_GREEN_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.545, -0.5), vec3<f32>(0.765, 0.022, 0.12), eased(0.02)), F_LINEN);
    let pillow = vec3<f32>(abs(p.x) - 0.36, p.y, p.z);
    hit = add(hit, block(pillow, vec3<f32>(0.0, 0.56, -0.76), vec3<f32>(0.3, 0.06, 0.19), eased(0.058)), F_LINEN);
    return hit;
}

fn dining_chair(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    let leg = vec3<f32>(abs(p.x) - 0.19, p.y, abs(p.z) - 0.18);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.22, 0.0), vec3<f32>(0.022, 0.22, 0.022), r), F_DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.45, 0.0), vec3<f32>(0.23, 0.025, 0.22), r), F_DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.485, 0.01), vec3<f32>(0.19, 0.018, 0.18), eased(0.017)), F_CREAM_CLOTH);
    let post = vec3<f32>(abs(p.x) - 0.2, p.y, p.z);
    hit = add(hit, rod(post, vec3<f32>(0.0, 0.45, -0.19), vec3<f32>(0.0, 0.98, -0.25), 0.022), F_DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.93, -0.245), vec3<f32>(0.22, 0.05, 0.015), r), F_DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.72, -0.222), vec3<f32>(0.05, 0.18, 0.01), r), F_DARK_WOOD);
    return hit;
}

fn dining_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.012);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.74, 0.0), vec3<f32>(0.75, 0.022, 0.45), r), F_WOOD_X);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.69, 0.0), vec3<f32>(0.66, 0.035, 0.36), r), F_WOOD_X);
    let leg = vec3<f32>(abs(p.x) - 0.66, p.y, abs(p.z) - 0.36);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.36, 0.0), vec3<f32>(0.036, 0.36, 0.036), r), F_WOOD_Y);
    // Four chairs drawn up to it.
    let near = vec3<f32>(abs(p.x) - 0.36, p.y, -(abs(p.z) - 0.55));
    hit = dining_chair(hit, near);
    // A bowl on top.
    let bowl = p - vec3<f32>(0.05, 0.84, 0.0);
    hit = add(hit, max(abs(length(bowl) - 0.14) - 0.008, bowl.y + 0.03), F_CLAY);
    return hit;
}

fn bookcase(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.006);
    let side = vec3<f32>(abs(p.x) - 0.52, p.y, p.z);
    hit = add(hit, block(side, vec3<f32>(0.0, 0.93, 0.0), vec3<f32>(0.022, 0.93, 0.17), r), F_DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.93, -0.165), vec3<f32>(0.52, 0.93, 0.008), 0.0), F_DARK_WOOD);
    for (var i = 0; i < 6; i++) {
        hit = add(hit, block(p, vec3<f32>(0.0, 0.06 + 0.36 * f32(i), 0.0), vec3<f32>(0.53, 0.018, 0.17), r), F_DARK_WOOD);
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
                hit = add(hit, block(p, at, vec3<f32>(0.014 + 0.008 * which, tall, 0.12), eased(0.004)), F_BOOKS);
            }
        }
        hit.away = min(hit.away, 0.022);
    }
    return hit;
}

fn armchair(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let soft = eased(0.09);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.3, 0.02), vec3<f32>(0.34, 0.09, 0.34), eased(0.03)), F_LEATHER);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.43, 0.07), vec3<f32>(0.29, 0.07, 0.3), eased(0.065)), F_LEATHER);
    // A high back with wings.
    let lean = vec3<f32>(p.x, p.y, p.z + 0.16 * (p.y - 0.4));
    hit = add(hit, block(lean, vec3<f32>(0.0, 0.76, -0.29), vec3<f32>(0.36, 0.4, 0.085), soft) * 0.95, F_LEATHER);
    let side = vec3<f32>(abs(p.x), p.y, p.z);
    hit = add(hit, block(side, vec3<f32>(0.37, 0.45, 0.02), vec3<f32>(0.09, 0.18, 0.37), eased(0.085)), F_LEATHER);
    let wing = vec3<f32>(abs(lean.x), lean.y, lean.z);
    hit = add(hit, block(wing, vec3<f32>(0.34, 0.93, -0.18), vec3<f32>(0.06, 0.2, 0.14), eased(0.055)) * 0.95, F_LEATHER);
    let leg = vec3<f32>(abs(p.x) - 0.36, p.y, abs(p.z) - 0.3);
    hit = add(hit, rod(leg, vec3<f32>(0.035, 0.0, 0.035), vec3<f32>(0.0, 0.22, 0.0), 0.028), F_DARK_WOOD);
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
    hit = add(hit, carcass, F_WOOD_Y);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.775, 0.0), vec3<f32>(0.75, 0.018, 0.245), r), F_WOOD_X);
    let leg = vec3<f32>(abs(p.x) - 0.64, p.y, abs(p.z) - 0.16);
    hit = add(hit, rod(leg, vec3<f32>(0.04, 0.0, 0.02), vec3<f32>(0.0, 0.19, 0.0), 0.022), F_DARK_WOOD);
    let knob = vec3<f32>(abs(abs(p.x) - 0.24) - 0.04, p.y - 0.52, p.z - 0.245);
    hit = add(hit, length(knob) - 0.018, F_BRASS);
    // A lamp and two books on top.
    let lamp = p - vec3<f32>(-0.45, 0.0, 0.0);
    hit = add(hit, length((lamp - vec3<f32>(0.0, 0.88, 0.0)) * vec3<f32>(1.0, 1.0, 1.0)) - 0.09, F_CLAY);
    hit = add(hit, drum(lamp, vec3<f32>(0.0, 1.02, 0.0), 0.01, 0.08, 0.003), F_BRASS);
    let shade = lamp - vec3<f32>(0.0, 1.17, 0.0);
    let cone = length(shade.xz) - (0.14 - 0.35 * shade.y);
    hit = add(hit, max(abs(cone) - 0.006, abs(shade.y) - 0.12) * 0.9, F_LAMPSHADE);
    hit = add(hit, block(p, vec3<f32>(0.4, 0.82, 0.02), vec3<f32>(0.16, 0.025, 0.12), 0.006), F_BLUE_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.42, 0.865, 0.01), vec3<f32>(0.13, 0.02, 0.1), 0.006), F_RED_ENAMEL);
    return hit;
}

// ---- The office ----

// A swivel chair facing +z.
fn swivel_chair(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    // Five spokes, each with a castor.
    let step_angle = 6.283185 / 5.0;
    let nearest = round(atan2(p.z, p.x) / step_angle) * step_angle;
    let spoke = spun(p, nearest);
    hit = add(hit, rod(spoke, vec3<f32>(0.0, 0.11, 0.0), vec3<f32>(0.3, 0.07, 0.0), 0.022), F_BLACK_PLASTIC);
    let castor = spoke - vec3<f32>(0.3, 0.032, 0.0);
    hit = add(hit, max(length(castor.xy) - 0.032, abs(castor.z) - 0.024) - 0.003, F_BLACK_PLASTIC);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.27, 0.0), 0.028, 0.17, 0.005), F_STEEL);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.17, 0.0), 0.045, 0.07, 0.008), F_BLACK_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.48, 0.01), vec3<f32>(0.24, 0.045, 0.23), eased(0.04)), F_BLUE_CLOTH);
    hit = add(hit, rod(p, vec3<f32>(0.0, 0.45, -0.18), vec3<f32>(0.0, 0.78, -0.29), 0.025), F_BLACK_PLASTIC);
    let curved = vec3<f32>(p.x, p.y, p.z - 0.6 * min(p.x * p.x, 0.06));
    hit = add(hit, block(curved, vec3<f32>(0.0, 0.84, -0.27), vec3<f32>(0.22, 0.25, 0.035), eased(0.034)) * 0.9, F_BLUE_CLOTH);
    let arm = vec3<f32>(abs(p.x) - 0.29, p.y, p.z);
    hit = add(hit, rod(arm, vec3<f32>(-0.06, 0.46, -0.05), vec3<f32>(0.0, 0.65, -0.05), 0.018), F_BLACK_PLASTIC);
    hit = add(hit, block(arm, vec3<f32>(0.0, 0.67, 0.0), vec3<f32>(0.035, 0.018, 0.14), eased(0.016)), F_BLACK_PLASTIC);
    return hit;
}

fn desk(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.735, -0.2), vec3<f32>(0.8, 0.018, 0.4), r), F_WOOD_X);
    let frame = vec3<f32>(abs(p.x) - 0.74, p.y, abs(p.z + 0.2) - 0.34);
    hit = add(hit, block(frame, vec3<f32>(0.0, 0.36, 0.0), vec3<f32>(0.022, 0.36, 0.022), 0.004), F_STEEL);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.5, -0.555), vec3<f32>(0.72, 0.16, 0.008), 0.002), F_GREY_PLASTIC);
    // The screen on its foot.
    hit = add(hit, block(p, vec3<f32>(0.0, 1.07, -0.4), vec3<f32>(0.31, 0.19, 0.014), 0.008), F_BLACK_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.075, -0.385), vec3<f32>(0.295, 0.172, 0.004), 0.001), F_SCREEN);
    hit = add(hit, rod(p, vec3<f32>(0.0, 0.76, -0.45), vec3<f32>(0.0, 0.92, -0.42), 0.022), F_STEEL);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.76, -0.43), 0.11, 0.008, 0.004), F_STEEL);
    var keys = block(p, vec3<f32>(-0.04, 0.765, -0.06), vec3<f32>(0.22, 0.01, 0.075), 0.004);
    if fine() && keys < 0.02 {
        let cell = abs(fract(p.xz / 0.029) - 0.5) * 0.029;
        keys = max(keys, -max(0.004 - max(cell.x, cell.y) + 0.009, 0.771 - p.y));
    }
    hit = add(hit, keys, F_GREY_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.3, 0.77, -0.05), vec3<f32>(0.03, 0.016, 0.052), eased(0.015)), F_BLACK_PLASTIC);
    hit = add(hit, drum(p, vec3<f32>(-0.55, 0.805, -0.12), 0.042, 0.052, 0.006), F_RED_ENAMEL);
    hit = add(hit, block(p, vec3<f32>(0.55, 0.762, -0.2), vec3<f32>(0.11, 0.009, 0.15), 0.002), F_LINEN);
    // A chair pushed back from it, a little askew.
    let chair = spun(p - vec3<f32>(0.12, 0.0, 0.5), -0.35);
    return swivel_chair(hit, spun(chair, 3.141593));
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
    hit = add(hit, body, F_GREY_PLASTIC);
    let out = p - vec3<f32>(0.0, 0.815, 0.25);
    var tray = block(out, vec3<f32>(0.0), vec3<f32>(0.215, 0.135, 0.3), 0.005);
    tray = max(tray, -block(out, vec3<f32>(0.0, 0.06, -0.012), vec3<f32>(0.195, 0.17, 0.27), 0.0));
    hit = add(hit, tray, F_GREY_PLASTIC);
    // Folders standing in it.
    let n = clamp(round(out.z / 0.05), -4.0, 4.0);
    hit = add(hit, block(out, vec3<f32>(0.0, 0.02 + 0.03 * chance(vec2<f32>(n, 2.0)), n * 0.05), vec3<f32>(0.18, 0.09, 0.006), 0.002), F_BOOKS);
    if abs(out.x) < 0.2 && abs(out.y) < 0.2 && abs(out.z) < 0.27 {
        hit.away = min(hit.away, 0.02);
    }
    for (var i = 0; i < 4; i++) {
        let y = 0.25 + 0.31 * f32(i);
        let z = select(0.325, 0.565, i == 2);
        hit = add(hit, block(p, vec3<f32>(0.0, y, z), vec3<f32>(0.075, 0.012, 0.012), 0.008), F_STEEL);
    }
    // A plant on top.
    hit = add(hit, drum(p, vec3<f32>(0.0, 1.39, 0.0), 0.08, 0.07, 0.01), F_CLAY);
    var tuft = length(p - vec3<f32>(0.0, 1.55, 0.0)) - 0.12;
    if fine() && tuft < 0.1 {
        tuft = (tuft - 0.022 * sin(p.x * 80.0) * sin(p.y * 70.0) * sin(p.z * 75.0)) * 0.6;
    }
    return add(hit, tuft, F_LEAVES);
}

fn meeting_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.735, 0.0), 0.62, 0.018, eased(0.01)), F_WOOD_X);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.37, 0.0), 0.06, 0.36, 0.01), F_STEEL);
    hit = add(hit, drum(p, vec3<f32>(0.0, 0.015, 0.0), 0.36, 0.015, eased(0.012)), F_STEEL);
    hit = add(hit, block(p, vec3<f32>(0.1, 0.76, 0.05), vec3<f32>(0.17, 0.007, 0.12), 0.004), F_GREY_PLASTIC);
    // Three chairs round it.
    let third = 6.283185 / 3.0;
    let angle = atan2(p.z, p.x) - 0.5235988;
    let nearest = round(angle / third) * third + 0.5235988;
    var local = spun(p, nearest) - vec3<f32>(0.86, 0.0, 0.0);
    local = spun(local, 1.570796);
    return swivel_chair(hit, local);
}

fn whiteboard(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.008);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.3, 0.0), vec3<f32>(0.8, 0.52, 0.018), r), F_STEEL);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.3, 0.016), vec3<f32>(0.775, 0.495, 0.006), 0.001), F_BOARD);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.765, 0.04), vec3<f32>(0.6, 0.012, 0.04), 0.004), F_STEEL);
    hit = add(hit, rod(p, vec3<f32>(-0.2, 0.79, 0.05), vec3<f32>(-0.08, 0.79, 0.05), 0.012), F_RED_ENAMEL);
    hit = add(hit, rod(p, vec3<f32>(0.02, 0.79, 0.05), vec3<f32>(0.14, 0.79, 0.05), 0.012), F_BLACK_PLASTIC);
    let side = vec3<f32>(abs(p.x) - 0.83, p.y, p.z);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.07, 0.0), vec3<f32>(0.0, 1.85, 0.0), 0.022), F_STEEL);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.07, -0.3), vec3<f32>(0.0, 0.07, 0.3), 0.022), F_STEEL);
    let castor = vec3<f32>(side.x, side.y - 0.032, abs(side.z) - 0.3);
    return add(hit, length(castor) - 0.032, F_BLACK_PLASTIC);
}

fn water_cooler(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    var body = block(p, vec3<f32>(0.0, 0.5, 0.0), vec3<f32>(0.18, 0.5, 0.17), eased(0.03));
    body = max(body, -block(p, vec3<f32>(0.0, 0.72, 0.17), vec3<f32>(0.13, 0.13, 0.07), eased(0.02)));
    hit = add(hit, body, F_GREY_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.6, 0.14), vec3<f32>(0.11, 0.008, 0.045), 0.003), F_STEEL);
    let tap = vec3<f32>(abs(p.x) - 0.05, p.y, p.z);
    hit = add(hit, block(tap, vec3<f32>(0.0, 0.79, 0.135), vec3<f32>(0.018, 0.02, 0.028), 0.008), select(F_BLUE_CLOTH, F_RED_ENAMEL, p.x > 0.0));
    // The bottle, upside down on top.
    var bottle = drum(p, vec3<f32>(0.0, 1.26, 0.0), 0.14, 0.19, eased(0.06));
    bottle = min(bottle, drum(p, vec3<f32>(0.0, 1.045, 0.0), 0.05, 0.05, 0.012));
    if fine() {
        bottle = max(bottle, -(length(vec2<f32>(length(p.xz) - 0.147, abs(p.y - 1.26) - 0.07)) - 0.012));
    }
    return add(hit, bottle, F_WATER);
}

// ---- The lounge ----

fn fireplace(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.012);
    var front = block(p, vec3<f32>(0.0, 0.57, -0.08), vec3<f32>(0.72, 0.57, 0.2), r);
    front = max(front, -block(p, vec3<f32>(0.0, 0.38, 0.1), vec3<f32>(0.42, 0.36, 0.26), 0.0));
    hit = add(hit, front, F_PAINTED);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.38, -0.17), vec3<f32>(0.44, 0.38, 0.02), 0.0), F_IRON);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.17, -0.04), vec3<f32>(0.84, 0.04, 0.27), r), F_DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.0, 1.49, -0.16), vec3<f32>(0.54, 0.29, 0.12), r), F_PAINTED);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.025, 0.14), vec3<f32>(0.86, 0.025, 0.28), r), F_IRON);
    // Logs in a basket of iron. The fire on them is drawn afterwards.
    hit = add(hit, block(p, vec3<f32>(0.0, 0.1, 0.0), vec3<f32>(0.3, 0.012, 0.11), 0.004), F_IRON);
    hit = add(hit, rod(p, vec3<f32>(-0.26, 0.16, 0.05), vec3<f32>(0.24, 0.17, -0.04), 0.05), F_DARK_WOOD);
    hit = add(hit, rod(p, vec3<f32>(-0.22, 0.17, -0.07), vec3<f32>(0.26, 0.16, 0.06), 0.045), F_DARK_WOOD);
    // On the mantel, a clock and two vases.
    let face = p - vec3<f32>(0.0, 1.34, 0.02);
    hit = add(hit, max(length(face.xy) - 0.13, abs(face.z) - 0.05) - 0.004, F_BRASS);
    hit = add(hit, max(length(face.xy) - 0.105, abs(face.z - 0.052) - 0.006), F_LINEN);
    hit = add(hit, rod(face, vec3<f32>(0.0, 0.0, 0.062), vec3<f32>(0.0, 0.075, 0.062), 0.006), F_IRON);
    hit = add(hit, rod(face, vec3<f32>(0.0, 0.0, 0.062), vec3<f32>(0.05, 0.02, 0.062), 0.006), F_IRON);
    hit = add(hit, drum(p, vec3<f32>(-0.6, 1.33, 0.0), 0.06, 0.12, 0.05), F_CLAY);
    hit = add(hit, drum(p, vec3<f32>(0.6, 1.29, 0.0), 0.08, 0.08, 0.06), F_BLUE_CLOTH);
    return hit;
}

fn television(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.01);
    var cabinet = block(p, vec3<f32>(0.0, 0.3, 0.0), vec3<f32>(0.85, 0.16, 0.22), r);
    cabinet = max(cabinet, -block(p, vec3<f32>(0.0, 0.3, 0.2), vec3<f32>(0.27, 0.11, 0.2), 0.0));
    hit = add(hit, cabinet, F_DARK_WOOD);
    let leg = vec3<f32>(abs(p.x) - 0.76, p.y, abs(p.z) - 0.15);
    hit = add(hit, rod(leg, vec3<f32>(0.04, 0.0, 0.02), vec3<f32>(0.0, 0.15, 0.0), 0.022), F_BRASS);
    hit = add(hit, block(p, vec3<f32>(0.05, 0.24, 0.08), vec3<f32>(0.19, 0.04, 0.12), 0.01), F_BLACK_PLASTIC);
    let knob = vec3<f32>(abs(p.x) - 0.34, p.y - 0.3, p.z - 0.225);
    hit = add(hit, length(knob) - 0.018, F_BRASS);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.5, 0.11), vec3<f32>(0.4, 0.04, 0.045), eased(0.025)), F_BLACK_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.93, -0.08), vec3<f32>(0.62, 0.36, 0.018), 0.008), F_BLACK_PLASTIC);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.93, -0.062), vec3<f32>(0.6, 0.34, 0.004), 0.001), F_SCREEN);
    hit = add(hit, rod(p, vec3<f32>(0.0, 0.47, -0.11), vec3<f32>(0.0, 0.62, -0.1), 0.025), F_BLACK_PLASTIC);
    return add(hit, block(p, vec3<f32>(0.0, 0.47, -0.09), vec3<f32>(0.22, 0.008, 0.1), 0.004), F_BLACK_PLASTIC);
}

fn corner_sofa(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let soft = eased(0.07);
    // An L: the long side at the back, and the left end run forward.
    hit = add(hit, block(p, vec3<f32>(0.0, 0.2, -0.32), vec3<f32>(0.98, 0.11, 0.35), eased(0.03)), F_GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(-0.63, 0.2, 0.32), vec3<f32>(0.35, 0.11, 0.38), eased(0.03)), F_GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.5, -0.62), vec3<f32>(0.98, 0.25, 0.09), soft), F_GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(-0.91, 0.5, -0.12), vec3<f32>(0.08, 0.25, 0.56), soft), F_GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(0.92, 0.38, -0.3), vec3<f32>(0.08, 0.18, 0.37), soft), F_GREY_CLOTH);
    for (var i = 0; i < 3; i++) {
        let x = -0.56 + 0.555 * f32(i);
        hit = add(hit, block(p, vec3<f32>(x, 0.37, -0.25), vec3<f32>(0.27, 0.07, 0.29), eased(0.055)), F_GREY_CLOTH);
        hit = add(hit, block(p, vec3<f32>(x, 0.59, -0.47), vec3<f32>(0.265, 0.16, 0.075), eased(0.07)), F_GREY_CLOTH);
    }
    hit = add(hit, block(p, vec3<f32>(-0.56, 0.37, 0.37), vec3<f32>(0.27, 0.07, 0.33), eased(0.055)), F_GREY_CLOTH);
    hit = add(hit, block(p, vec3<f32>(-0.75, 0.59, -0.02), vec3<f32>(0.075, 0.16, 0.24), eased(0.07)), F_GREY_CLOTH);
    // Two loose cushions.
    hit = add(hit, block(p, vec3<f32>(-0.62, 0.56, -0.33), vec3<f32>(0.14, 0.13, 0.06), eased(0.055)), F_VELVET);
    hit = add(hit, block(p, vec3<f32>(0.68, 0.56, -0.33), vec3<f32>(0.14, 0.13, 0.06), eased(0.055)), F_CREAM_CLOTH);
    let back = vec3<f32>(abs(p.x) - 0.9, p.y, p.z + 0.6);
    hit = add(hit, drum(back, vec3<f32>(0.0, 0.045, 0.0), 0.03, 0.045, 0.006), F_BLACK_PLASTIC);
    hit = add(hit, drum(p, vec3<f32>(-0.9, 0.045, 0.63), 0.03, 0.045, 0.006), F_BLACK_PLASTIC);
    return add(hit, drum(p, vec3<f32>(0.9, 0.045, -0.02), 0.03, 0.045, 0.006), F_BLACK_PLASTIC);
}

fn coffee_table(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.012);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.006, 0.0), vec3<f32>(0.9, 0.006, 0.66), 0.004), F_RUG);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.39, 0.0), vec3<f32>(0.56, 0.024, 0.32), r), F_WOOD_X);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.16, 0.0), vec3<f32>(0.5, 0.012, 0.27), r), F_WOOD_X);
    let leg = vec3<f32>(abs(p.x) - 0.49, p.y, abs(p.z) - 0.26);
    hit = add(hit, block(leg, vec3<f32>(0.0, 0.19, 0.0), vec3<f32>(0.028, 0.19, 0.028), r), F_DARK_WOOD);
    // Magazines below, a bowl of fruit and a mug above.
    hit = add(hit, block(p, vec3<f32>(-0.18, 0.19, 0.0), vec3<f32>(0.14, 0.018, 0.1), 0.003), F_LINEN);
    hit = add(hit, block(p, vec3<f32>(-0.16, 0.218, 0.01), vec3<f32>(0.13, 0.01, 0.095), 0.003), F_RED_ENAMEL);
    let bowl = p - vec3<f32>(0.15, 0.51, 0.0);
    hit = add(hit, max(abs(length(bowl) - 0.14) - 0.008, bowl.y + 0.03), F_CLAY);
    hit = add(hit, length(bowl - vec3<f32>(-0.045, -0.065, 0.02)) - 0.052, F_RED_ENAMEL);
    hit = add(hit, length(bowl - vec3<f32>(0.05, -0.065, 0.025)) - 0.05, F_VELVET);
    hit = add(hit, length(bowl - vec3<f32>(0.005, -0.06, -0.05)) - 0.05, F_LEAVES);
    return add(hit, drum(p, vec3<f32>(-0.28, 0.464, 0.08), 0.042, 0.05, 0.006), F_BLUE_CLOTH);
}

fn chaise(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.02);
    hit = add(hit, block(p, vec3<f32>(0.0, 0.28, 0.0), vec3<f32>(0.82, 0.055, 0.31), r), F_DARK_WOOD);
    hit = add(hit, block(p, vec3<f32>(0.02, 0.39, 0.0), vec3<f32>(0.8, 0.075, 0.3), eased(0.06)), F_VELVET);
    // The raised end, leaning out, with its roll.
    let lean = vec3<f32>(p.x + 0.3 * (p.y - 0.4), p.y, p.z);
    hit = add(hit, block(lean, vec3<f32>(-0.75, 0.57, 0.0), vec3<f32>(0.08, 0.2, 0.3), eased(0.07)) * 0.9, F_VELVET);
    let roll = p - vec3<f32>(-0.83, 0.76, 0.0);
    hit = add(hit, max(length(roll.xy) - 0.085, abs(roll.z) - 0.31) - 0.008, F_VELVET);
    hit = add(hit, block(p, vec3<f32>(-0.36, 0.57, -0.26), vec3<f32>(0.42, 0.14, 0.05), eased(0.048)), F_VELVET);
    let bolster = p - vec3<f32>(-0.56, 0.54, 0.03);
    hit = add(hit, max(length(bolster.xy) - 0.08, abs(bolster.z) - 0.2) - 0.012, F_CREAM_CLOTH);
    // Turned legs.
    let leg = vec3<f32>(abs(p.x) - 0.74, p.y, abs(p.z) - 0.24);
    hit = add(hit, rod(leg, vec3<f32>(0.0, 0.02, 0.0), vec3<f32>(0.0, 0.25, 0.0), 0.022), F_DARK_WOOD);
    hit = add(hit, length(leg - vec3<f32>(0.0, 0.17, 0.0)) - 0.045, F_DARK_WOOD);
    return add(hit, length(leg - vec3<f32>(0.0, 0.022, 0.0)) - 0.022, F_BRASS);
}

fn rocking_chair(start: Hit, p: vec3<f32>) -> Hit {
    var hit = start;
    let r = eased(0.01);
    let q = p - vec3<f32>(-0.22, 0.0, 0.0);
    let side = vec3<f32>(abs(q.x) - 0.25, q.y, q.z);
    // The rockers it stands on.
    let curve = 0.03 + 0.34 * min(side.z * side.z, 0.3);
    let rocker = max(max(abs(side.x) - 0.022, abs(side.y - curve) * 0.9 - 0.025), abs(side.z) - 0.48);
    hit = add(hit, rocker, F_DARK_WOOD);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.07, 0.24), vec3<f32>(0.0, 0.63, 0.2), 0.022), F_DARK_WOOD);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.07, -0.24), vec3<f32>(0.0, 0.43, -0.19), 0.024), F_DARK_WOOD);
    hit = add(hit, rod(side, vec3<f32>(0.0, 0.43, -0.19), vec3<f32>(0.0, 1.08, -0.38), 0.022), F_DARK_WOOD);
    hit = add(hit, block(side, vec3<f32>(0.01, 0.645, -0.01), vec3<f32>(0.04, 0.018, 0.26), r), F_DARK_WOOD);
    hit = add(hit, block(q, vec3<f32>(0.0, 0.42, 0.0), vec3<f32>(0.26, 0.022, 0.23), r), F_DARK_WOOD);
    hit = add(hit, block(q, vec3<f32>(0.0, 0.465, 0.01), vec3<f32>(0.22, 0.03, 0.2), eased(0.028)), F_VELVET);
    hit = add(hit, block(q, vec3<f32>(0.0, 1.04, -0.368), vec3<f32>(0.25, 0.055, 0.018), r), F_DARK_WOOD);
    for (var i = -2; i <= 2; i++) {
        let x = 0.08 * f32(i);
        hit = add(hit, rod(q, vec3<f32>(x, 0.44, -0.2), vec3<f32>(x, 1.02, -0.362), 0.012), F_DARK_WOOD);
    }
    // A lamp standing beside it.
    let lamp = p - vec3<f32>(0.52, 0.0, -0.2);
    hit = add(hit, drum(lamp, vec3<f32>(0.0, 0.018, 0.0), 0.17, 0.018, 0.012), F_BRASS);
    hit = add(hit, drum(lamp, vec3<f32>(0.0, 0.75, 0.0), 0.014, 0.74, 0.003), F_BRASS);
    let shade = lamp - vec3<f32>(0.0, 1.55, 0.0);
    let cone = length(shade.xz) - (0.17 - 0.3 * shade.y);
    return add(hit, max(abs(cone) - 0.006, abs(shade.y) - 0.14) * 0.9, F_LAMPSHADE);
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

struct PieceSurface {
    color: vec3<f32>,
    shine: f32,
    metal: f32,
};

fn cloth(p: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    let weave = grain((p.xy + p.z) * 260.0) + grain((p.zx - p.y) * 260.0);
    return color * (0.8 + 0.2 * weave) * (0.9 + 0.2 * cloudy((p.xz + p.y) * 6.0));
}

fn piece_surface(p: vec3<f32>, normal: vec3<f32>, stuff: u32) -> PieceSurface {
    if view.stage.x < 2.0 {
        return PieceSurface(vec3<f32>(select(0.45, 0.3, stuff == F_FLOOR)), 0.02, 0.0);
    }
    switch stuff {
        case 0u: {
            return PieceSurface(floor_colour(p), 0.06, 0.0);
        }
        case 1u, 2u, 3u: {
            return PieceSurface(wood(p, stuff, vec3<f32>(0.23, 0.115, 0.042), vec3<f32>(0.5, 0.31, 0.14)), 0.12, 0.0);
        }
        case 4u: {
            return PieceSurface(wood(p, 2u, vec3<f32>(0.045, 0.018, 0.008), vec3<f32>(0.15, 0.065, 0.028)), 0.25, 0.0);
        }
        case 5u: {
            return PieceSurface(vec3<f32>(0.018, 0.019, 0.022), 0.25, 0.0);
        }
        case 6u: {
            return PieceSurface(vec3<f32>(0.55, 0.56, 0.58), 0.6, 1.0);
        }
        case 7u: {
            return PieceSurface(cloth(p, vec3<f32>(0.055, 0.12, 0.24)), 0.02, 0.0);
        }
        case 8u: {
            return PieceSurface(cloth(p, vec3<f32>(0.08, 0.19, 0.12)), 0.02, 0.0);
        }
        case 9u: {
            return PieceSurface(cloth(p, vec3<f32>(0.66, 0.55, 0.36)), 0.02, 0.0);
        }
        case 10u: {
            return PieceSurface(cloth(p, vec3<f32>(0.76, 0.75, 0.7)), 0.02, 0.0);
        }
        case 11u: {
            return PieceSurface(vec3<f32>(0.2, 0.06, 0.028) * (0.8 + 0.4 * cloudy((p.xy + p.z) * 45.0)), 0.3, 0.0);
        }
        case 12u: {
            return PieceSurface(vec3<f32>(0.022, 0.024, 0.028), 0.2, 0.0);
        }
        case 13u: {
            return PieceSurface(vec3<f32>(0.46, 0.47, 0.48), 0.2, 0.0);
        }
        case 14u: {
            return PieceSurface(vec3<f32>(0.01, 0.015, 0.025), 0.9, 0.0);
        }
        case 15u: {
            return PieceSurface(mix(vec3<f32>(0.025, 0.07, 0.012), vec3<f32>(0.13, 0.27, 0.045), cloudy((p.xy + p.z) * 38.0)), 0.08, 0.0);
        }
        case 16u: {
            return PieceSurface(vec3<f32>(0.06, 0.035, 0.02) * (0.6 + 0.8 * grain(p.xz * 90.0)), 0.01, 0.0);
        }
        case 17u: {
            return PieceSurface(vec3<f32>(0.42, 0.15, 0.065) * (0.85 + 0.3 * cloudy((p.xy + p.z) * 25.0)), 0.08, 0.0);
        }
        case 18u: {
            return PieceSurface(vec3<f32>(0.33, 0.025, 0.018), 0.55, 0.0);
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
            return PieceSurface(mix(color, vec3<f32>(0.62, 0.5, 0.22), band * 0.7), 0.12, 0.0);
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
            return PieceSurface(color, 0.5, 0.0);
        }
        case 21u: {
            let panel = step(0.0, sin(atan2(p.z, p.x) * 4.0));
            return PieceSurface(cloth(p, mix(vec3<f32>(0.75, 0.68, 0.5), vec3<f32>(0.45, 0.09, 0.05), panel)), 0.03, 0.0);
        }
        case 22u: {
            return PieceSurface(vec3<f32>(0.14, 0.34, 0.55), 0.9, 0.55);
        }
        case 23u: {
            return PieceSurface(vec3<f32>(0.72, 0.5, 0.18), 0.7, 0.8);
        }
        case 24u: {
            return PieceSurface(vec3<f32>(0.9, 0.68, 0.4), 0.02, 0.0);
        }
        case 26u: {
            return PieceSurface(cloth(p, vec3<f32>(0.2, 0.2, 0.21)), 0.02, 0.0);
        }
        case 27u: {
            // A border round a field of diamonds.
            let diamond = abs(fract(p.x / 0.3) - 0.5) + abs(fract(p.z / 0.3) - 0.5);
            var color = mix(vec3<f32>(0.28, 0.05, 0.035), vec3<f32>(0.55, 0.42, 0.25), step(abs(diamond - 0.4), 0.05));
            let inside = max(abs(p.x) - 0.76, abs(p.z) - 0.52);
            if inside > 0.0 {
                color = mix(vec3<f32>(0.05, 0.08, 0.16), vec3<f32>(0.55, 0.42, 0.25), step(abs(inside - 0.06), 0.015));
            }
            return PieceSurface(cloth(p, color), 0.01, 0.0);
        }
        case 29u: {
            return PieceSurface(cloth(p, vec3<f32>(0.5, 0.26, 0.03)), 0.08, 0.0);
        }
        default: {
            return PieceSurface(vec3<f32>(0.62, 0.66, 0.6), 0.2, 0.0);
        }
    }
}

