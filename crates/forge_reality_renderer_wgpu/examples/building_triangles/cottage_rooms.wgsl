// SPDX-License-Identifier: GPL-3.0-or-later
// What cottage.wgsl needs to know of the cottage itself: which places are
// indoors, its lamps and windows, its ground and rug. Read after it.

// Where the far off begins to fade into the sky, and where it is gone.
const HAZE: vec2<f32> = vec2<f32>(22.0, 55.0);
// How much the years have done to the plaster.
const WEAR: f32 = 1.0;

fn ceiling_at(p: vec3<f32>) -> f32 {
    return HEIGHT;
}

// Light from anything besides the sun, the sky and the lamps.
fn extra_light(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(0.0);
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

fn ground_surface(p: vec3<f32>) -> Surface {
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

fn rug_surface(p: vec3<f32>) -> Surface {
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
