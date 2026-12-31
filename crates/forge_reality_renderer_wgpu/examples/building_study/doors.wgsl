// SPDX-License-Identifier: GPL-3.0-or-later
// Six doors for the same wall as the windows, and the hall behind them. This
// follows window.wgsl in one program.

const DOOR_WOOD: u32 = 8u;
const STEEL: u32 = 9u;

const PLANK: u32 = 0u;
const PANELLED: u32 = 1u;
const DOUBLE: u32 = 2u;
const STABLE: u32 = 3u;
const PLAIN: u32 = 4u;
const FRENCH: u32 = 5u;

// Whether doors are shown, and not windows.
fn doors() -> bool {
    return view.up.w > 0.5;
}

// How far a place on the wall is outside the doorway. All stand on a
// threshold a metre under the middle.
fn door_shape(q: vec2<f32>) -> f32 {
    if moving_set() {
        return moving_shape(q);
    }
    switch kind() {
        case 0u: {
            return rect(q - vec2<f32>(0.0, -0.075), vec2<f32>(0.46, 0.925));
        }
        case 1u: {
            return rect(q - vec2<f32>(0.0, -0.01), vec2<f32>(0.5, 0.99));
        }
        case 2u: {
            return min(rect(q - vec2<f32>(0.0, -0.325), vec2<f32>(0.62, 0.675)), length(q - vec2<f32>(0.0, 0.35)) - 0.62);
        }
        case 3u: {
            return rect(q - vec2<f32>(0.0, -0.07), vec2<f32>(0.5, 0.93));
        }
        case 4u: {
            return rect(q - vec2<f32>(0.0, -0.02), vec2<f32>(0.55, 0.98));
        }
        default: {
            return rect(q - vec2<f32>(0.0, -0.02), vec2<f32>(0.74, 0.98));
        }
    }
}

// Half the width of the doorway.
fn door_half() -> f32 {
    if moving_set() {
        return moving_half();
    }
    switch kind() {
        case 0u: {
            return 0.46;
        }
        case 1u, 3u: {
            return 0.5;
        }
        case 2u: {
            return 0.62;
        }
        case 4u: {
            return 0.55;
        }
        default: {
            return 0.74;
        }
    }
}

// Upright boards, with a groove between each pair on the outer face.
fn boards(shut: f32, q: vec3<f32>, deep: bool) -> f32 {
    if !deep {
        return shut;
    }
    let across = abs(fract(q.x / 0.133) - 0.5) * 0.133;
    return max(shut, -max(across - 0.004, -0.147 - q.z));
}

// An iron strap reaching across from the hinges on the right.
fn strap(hit: Hit, q: vec3<f32>, y: f32, edge: f32) -> Hit {
    var next = take(hit, box_of(q, vec3<f32>(edge - 0.25, y, -0.137), vec3<f32>(0.25, 0.022, 0.007), 0.004), IRON, q);
    next = take(next, length(q - vec3<f32>(edge - 0.51, y, -0.137)) - 0.034, IRON, q);
    return next;
}

// A ring to pull the door by.
fn ring(q: vec3<f32>, at: vec2<f32>) -> f32 {
    return length(vec2<f32>(length(q.xy - at) - 0.045, q.z + 0.128)) - 0.009;
}

// One leaf, measured where it was when shut. `side` is 1 for a leaf hung on
// the right and -1 for one hung on the left.
fn leaf(start: Hit, q: vec3<f32>, side: f32, normal: vec3<f32>, swung: bool, upper: bool, deep: bool) -> Hit {
    var hit = start;
    let edge = select(0.001, 0.005, deep);
    switch kind() {
        case 0u: {
            let shut = box_of(q, vec3<f32>(0.0, -0.075, -0.165), vec3<f32>(0.4, 0.865, 0.025), edge);
            hit = take(hit, boards(shut, q, deep), DOOR_WOOD, q);
            if deep {
                hit = strap(hit, q, 0.52, 0.4);
                hit = strap(hit, q, -0.66, 0.4);
                hit = take(hit, ring(q, vec2<f32>(-0.28, -0.08)), IRON, q);
            }
        }
        case 1u: {
            var shut = box_of(q, vec3<f32>(0.0, -0.19, -0.165), vec3<f32>(0.44, 0.75, 0.025), edge);
            if deep {
                // Four panels sunk in the face, each with a raised middle.
                let pair = vec2<f32>(abs(q.x) - 0.2, q.y);
                let sunk = min(rect(pair - vec2<f32>(0.0, 0.17), vec2<f32>(0.14, 0.27)), rect(pair - vec2<f32>(0.0, -0.53), vec2<f32>(0.14, 0.29)));
                shut = max(shut, -max(sunk, -0.156 - q.z));
                shut = min(shut, max(sunk + 0.045, abs(q.z + 0.157) - 0.012) - 0.003);
            }
            hit = take(hit, shut, DOOR_WOOD, q);
            if deep {
                hit = take(hit, length(q - vec3<f32>(-0.34, -0.14, -0.108)) - 0.034, BRASS, q);
                hit = take(hit, box_of(q, vec3<f32>(0.0, -0.17, -0.137), vec3<f32>(0.11, 0.028, 0.008), 0.004), BRASS, q);
            }
        }
        case 2u: {
            let flat = max(door_shape(q.xy) + 0.06, max(0.003 - side * q.x, -0.94 - q.y));
            hit = take(hit, boards(slab(flat, q.z, -0.165, 0.025), q, deep), DOOR_WOOD, q);
            if deep {
                // Rows of iron studs.
                let along = abs(q.x) - 0.09;
                let x = along - clamp(round(along / 0.13), 0.0, 3.0) * 0.13;
                let y = (q.y + 0.72) - clamp(round((q.y + 0.72) / 0.46), 0.0, 2.0) * 0.46;
                hit = take(hit, length(vec3<f32>(x, y, q.z + 0.14)) - 0.019, IRON, q);
                hit = take(hit, ring(q, vec2<f32>(side * 0.09, -0.03)), IRON, q);
            }
        }
        case 3u: {
            // Two halves, one above the other.
            let middle = select(-0.505, 0.37, upper);
            let tall = select(0.435, 0.43, upper);
            let shut = box_of(q, vec3<f32>(0.0, middle, -0.165), vec3<f32>(0.44, tall, 0.025), edge);
            hit = take(hit, boards(shut, q, deep), DOOR_WOOD, q);
            hit = take(hit, box_of(q, vec3<f32>(0.0, middle - tall + 0.075, -0.135), vec3<f32>(0.43, 0.055, 0.008), 0.003), DOOR_WOOD, q);
            if deep {
                hit = strap(hit, q, middle + tall - 0.12, 0.44);
                if !upper {
                    hit = take(hit, box_of(q, vec3<f32>(-0.33, -0.16, -0.132), vec3<f32>(0.09, 0.014, 0.01), 0.008), IRON, q);
                }
            }
        }
        case 4u: {
            let slot = rect(q.xy - vec2<f32>(-0.17, 0.0), vec2<f32>(0.065, 0.68));
            let shut = box_of(q, vec3<f32>(0.0, -0.02, -0.165), vec3<f32>(0.49, 0.92, 0.025), 0.002);
            hit = take(hit, max(shut, -slot), DOOR_WOOD, q);
            hit = take(hit, box_of(q, vec3<f32>(-0.38, -0.05, -0.095), vec3<f32>(0.013, 0.42, 0.013), 0.011), STEEL, q);
            let posts = vec3<f32>(q.x + 0.38, abs(q.y + 0.05) - 0.34, q.z);
            hit = take(hit, box_of(posts, vec3<f32>(0.0, 0.0, -0.12), vec3<f32>(0.01, 0.012, 0.025), 0.004), STEEL, q);
            return glaze(hit, max(slot - 0.004, abs(q.z + 0.165) - 0.002), q, normal, swung);
        }
        default: {
            let x = side * q.x;
            let outer = rect(vec2<f32>(x - 0.3415, q.y + 0.02), vec2<f32>(0.3385, 0.92));
            let pane = rect(vec2<f32>(x - 0.3415, q.y - 0.09), vec2<f32>(0.262, 0.73));
            hit = take(hit, slab(max(outer, -pane), q.z, -0.165, 0.025), DOOR_WOOD, q);
            let bars = min(abs(x - 0.3415), abs(abs(q.y - 0.09) - 0.243)) - 0.009;
            hit = take(hit, slab(max(bars, pane), q.z, -0.165, 0.014), DOOR_WOOD, q);
            if deep {
                hit = take(hit, box_of(q, vec3<f32>(side * 0.085, -0.08, -0.125), vec3<f32>(0.011, 0.07, 0.011), 0.01), BRASS, q);
            }
            return glaze(hit, slab(pane - 0.004, q.z, -0.165, 0.002), q, normal, swung);
        }
    }
    return hit;
}

// The leaves, swung in from their hinges at the sides.
fn door_leaves(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let which = kind();
    let far = openness_of_window();
    let pair = which == DOUBLE || which == FRENCH;
    // A stable door has its second part above, not beside.
    let parts = select(1, 2, pair || which == STABLE);
    let hinge = door_half() - 0.06;
    for (var i = 0; i < parts; i++) {
        let side = select(1.0, -1.0, pair && i == 1);
        let upper = which == STABLE && i == 1;
        var open = far;
        if which == STABLE {
            // The top goes first and further.
            open = select(clamp((far - 0.35) / 0.65, 0.0, 1.0) * 0.75, clamp(far / 0.7, 0.0, 1.0), upper);
        }
        let angle = open * 1.15;
        let c = cos(angle);
        let t = -sin(angle);
        let x = p.x - side * hinge;
        let z = p.z + 0.165;
        let q = vec3<f32>(side * hinge + x * c - side * z * t, p.y, side * x * t + z * c - 0.165);
        let normal = vec3<f32>(side * t, 0.0, c);
        hit = leaf(hit, q, side, normal, open > 0.001, upper, deep);
    }
    return hit;
}

// The frame, the lintel over it and the step under it, which never move.
fn door_frame(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let outline = door_shape(p.xy);
    hit = nearer(hit, slab(max(outline, -(outline + 0.06)), p.z, -0.12, 0.085), PAINT);
    let soft = select(0.001, 0.01, deep);
    let grainy = select(0.0, (grain(p.xy * 60.0) - 0.5) * 0.002, deep);
    let half = door_half();
    hit = nearer(hit, box_of(p, vec3<f32>(0.0, -1.065, -0.04), vec3<f32>(half + 0.16, 0.065, select(0.14, 0.2, deep)), soft) + grainy, STONE);
    switch kind() {
        case 0u, 3u: {
            let top = select(0.935, 0.945, kind() == PLANK);
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, top, -0.09), vec3<f32>(half + 0.13, 0.08, select(0.092, 0.115, deep)), soft) + grainy * 2.0, OAK);
        }
        case 1u: {
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 1.075, -0.09), vec3<f32>(0.64, 0.085, select(0.092, 0.125, deep)), soft) + grainy, STONE);
            // The bar under the fanlight and the two in it.
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.6, -0.15), vec3<f32>(0.45, 0.04, 0.045), soft), PAINT);
            hit = nearer(hit, box_of(vec3<f32>(abs(p.x), p.y, p.z), vec3<f32>(0.147, 0.78, -0.165), vec3<f32>(0.01, 0.15, 0.015), 0.003), PAINT);
        }
        case 4u: {
            // A flat hood against the rain.
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 1.06, 0.0), vec3<f32>(0.76, 0.028, 0.22), 0.004), STONE);
        }
        case 5u: {
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 1.03, -0.09), vec3<f32>(0.86, 0.065, select(0.092, 0.11, deep)), 0.003), STONE);
        }
        default: {}
    }
    return hit;
}

// The glass that never moves: the fanlight over the panelled door.
fn door_fixed_glass(p: vec3<f32>) -> f32 {
    if kind() != PANELLED {
        return 1.0;
    }
    return slab(max(door_shape(p.xy) + 0.05, 0.63 - p.y), p.z, -0.168, 0.002);
}

// The colour of a door's own wood or paint.
fn door_colour(p: vec3<f32>) -> vec3<f32> {
    if moving_set() {
        return moving_colour(p);
    }
    let streaks = grain(vec2<f32>(p.x * 130.0 + grain(p.xy * vec2<f32>(9.0, 2.0)) * 5.0, p.y * 5.0));
    let board = chance(vec2<f32>(floor(p.x / 0.133), 3.0));
    let oak = mix(vec3<f32>(0.07, 0.032, 0.014), vec3<f32>(0.24, 0.125, 0.052), streaks) * (0.8 + 0.4 * board);
    let brushed = 0.95 + 0.1 * grain(vec2<f32>(p.x * 420.0, p.y * 40.0));
    switch kind() {
        case 0u: {
            return vec3<f32>(0.075, 0.17, 0.12) * brushed * (0.85 + 0.3 * board);
        }
        case 1u: {
            return vec3<f32>(0.27, 0.035, 0.028) * brushed;
        }
        case 2u: {
            return oak;
        }
        case 3u: {
            return vec3<f32>(0.05, 0.14, 0.24) * brushed * (0.85 + 0.3 * board);
        }
        case 4u: {
            return vec3<f32>(0.045, 0.05, 0.056) * brushed;
        }
        default: {
            return vec3<f32>(0.74, 0.73, 0.68) * brushed;
        }
    }
}

// The hall behind the door: a tiled floor, plain walls, a stair going up at
// the back and a lamp.
fn hall(origin: vec3<f32>, ray: vec3<f32>) -> vec3<f32> {
    let low = vec3<f32>(-1.1, -1.0, -3.0);
    let high = vec3<f32>(1.1, 1.4, 0.0);
    let far = (select(low, high, ray > vec3<f32>(0.0)) - origin) / ray;
    let away = min(far.x, min(far.y, far.z));
    let p = origin + ray * away;
    var color = vec3<f32>(0.42, 0.34, 0.22);
    if away == far.y && ray.y < 0.0 {
        let tile = floor(p.xz / 0.24);
        let dark = tile.x + tile.y - 2.0 * floor((tile.x + tile.y) / 2.0);
        color = mix(vec3<f32>(0.34, 0.3, 0.23), vec3<f32>(0.06, 0.045, 0.035), dark);
    } else if away == far.y {
        color = vec3<f32>(0.45, 0.43, 0.38);
    } else if p.y < -0.15 {
        // Boarding up to a rail.
        color = vec3<f32>(0.11, 0.07, 0.04) * (0.85 + 0.3 * chance(vec2<f32>(floor((p.x + p.z) * 9.0), 1.0)));
    }
    if away == far.z && p.x > -0.2 {
        // The stair, seen from the side.
        let step_up = floor((p.x + 0.2) / 0.2);
        let top = -1.0 + 0.19 * (step_up + 1.0);
        if p.y < top {
            color = select(vec3<f32>(0.09, 0.048, 0.022), vec3<f32>(0.24, 0.13, 0.055), p.y > top - 0.045);
        }
    }
    let lamp = vec3<f32>(-0.35, 0.75, -2.2);
    let glow = 0.3 / (0.2 + dot(p - lamp, p - lamp));
    color *= 0.2 + 0.6 * smoothstep(-3.2, -0.2, p.z) + vec3<f32>(1.2, 0.85, 0.45) * glow;
    // The shade, on its cord.
    let to_lamp = (lamp.z - origin.z) / ray.z;
    let hung = origin + ray * to_lamp - lamp;
    if to_lamp < away && abs(hung.y) < 0.1 && abs(hung.x) < 0.11 - hung.y * 0.5 {
        color = vec3<f32>(1.0, 0.7, 0.36) * (0.85 - hung.y * 1.5);
    }
    if to_lamp < away && abs(hung.x) < 0.008 && hung.y > 0.1 {
        color = vec3<f32>(0.03);
    }
    return color;
}
