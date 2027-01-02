// SPDX-License-Identifier: GPL-3.0-or-later
// What cottage.wgsl needs to know of the big house. Read after it, and after
// the lists of rooms, lamps, lights and windows written out from plan.rs.

const HAZE: vec2<f32> = vec2<f32>(60.0, 150.0);
// The plaster is new.
const WEAR: f32 = 0.0;

// The candles on the dining table light what is close about them.
fn extra_light(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var wicks = WICKS;
    var reach = 0.0;
    for (var i = 0; i < 2; i++) {
        let to = wicks[i] + vec3<f32>(0.0, 0.04, 0.0) - p;
        let far = dot(to, to);
        if far < 6.0 {
            let flick = 0.9 + 0.1 * sin(view.finish.y * 11.0 + f32(i) * 2.7);
            let facing = 0.3 + 0.7 * max(dot(n, to / sqrt(max(far, 0.0001))), 0.0);
            reach += facing * flick / (1.0 + 7.0 * far);
        }
    }
    return vec3<f32>(1.0, 0.55, 0.18) * reach * select(0.25, 1.3, night());
}

// The room a place is in, counted from 0, or -1 out of doors.
fn room_of(p: vec3<f32>) -> i32 {
    var rooms = ROOM_FLOORS;
    for (var i = 0; i < ROOM_COUNT; i++) {
        let r = rooms[i];
        if p.x > r.x - 0.07 && p.x < r.y + 0.07 && p.z > r.z - 0.07 && p.z < r.w + 0.07 {
            return i;
        }
    }
    return -1;
}

// How high the ceiling is over a place: the house stands up on its base.
fn ceiling_at(p: vec3<f32>) -> f32 {
    return HEIGHT + select(0.0, RISE, p.x < HOUSE_RIGHT - 0.01);
}

fn indoors(p: vec3<f32>) -> bool {
    return room_of(p) >= 0;
}

fn lamp_of(p: vec3<f32>) -> vec3<f32> {
    let room = max(room_of(p), 0);
    // The entry and passage are open to one another, and share their fittings.
    let share = select(room, PASSAGE, room == ENTRY);
    var fittings = FITTINGS;
    var lamps = ROOM_LAMPS;
    var nearest = lamps[room];
    var least = 1000000.0;
    for (var i = 0; i < FITTING_COUNT; i++) {
        let far = distance(p.xz, fittings[i].xz);
        if i32(fittings[i].w) == share && far < least {
            least = far;
            nearest = fittings[i].xyz;
        }
    }
    return nearest;
}

fn streaked(p: vec3<f32>, n: vec3<f32>) -> f32 {
    return 0.0;
}

fn openness(p: vec3<f32>, normal: vec3<f32>) -> f32 {
    let room = room_of(p);
    if room < 0 {
        return 0.65 + 0.35 * smoothstep(0.0, 0.25, p.y + max(normal.y, 0.0));
    }
    var rooms = ROOM_FLOORS;
    let r = rooms[room];
    let within = vec2<f32>(min(p.x - r.x, r.y - p.x), min(p.z - r.z, r.w - p.z));
    var open = 1.0;
    // Under a ceiling the sky is only seen through the windows.
    if view.sun.w > 0.5 && p.y < ceiling_at(p) {
        var windows = WINDOWS;
        var near = 0.0;
        for (var i = 0; i < WINDOW_COUNT; i++) {
            near = max(near, 1.0 - smoothstep(0.4, 3.0, distance(p, windows[i])));
        }
        open = mix(0.38, 0.85, near);
    }
    if abs(normal.x) < 0.5 {
        open *= 0.65 + 0.35 * smoothstep(0.0, 0.35, within.x);
    }
    if abs(normal.z) < 0.5 {
        open *= 0.65 + 0.35 * smoothstep(0.0, 0.35, within.y);
    }
    return open;
}

// What the garden lights and the windows throw on the ground at night.
fn spill(p: vec3<f32>) -> vec3<f32> {
    var lights = LIGHTS;
    var reach = 0.0;
    for (var i = 0; i < LIGHT_COUNT; i++) {
        let off = p - lights[i];
        reach += 1.4 / (1.0 + 1.6 * dot(off, off));
    }
    var windows = WINDOWS;
    for (var i = 0; i < WINDOW_COUNT; i++) {
        let off = p - windows[i];
        reach += 0.35 / (1.0 + 0.8 * dot(off, off));
    }
    var street = STREET_LAMPS;
    for (var i = 0; i < STREET_LAMP_COUNT; i++) {
        let off = p - street[i];
        // Thrown downward, and gone a good way off.
        let flat_off = dot(off.xz, off.xz);
        reach += 0.75 * (1.0 - smoothstep(0.0, 0.5, off.y)) / (1.0 + 0.09 * flat_off * flat_off / 4.0 + 0.1 * flat_off);
    }
    return vec3<f32>(1.0, 0.66, 0.3) * reach * 2.2;
}

fn ground_surface(p: vec3<f32>) -> Surface {
    if p.z > ROAD.x && p.z < ROAD.y {
        // Asphalt: pale stones in dark tar, worn where wheels run.
        let grit = grain(p.xz * 90.0);
        let stones = step(0.72, grain(p.xz * 37.0));
        let cloud = cloudy(p.xz * 0.7);
        let lane = (p.z - ROAD.x) / (ROAD.y - ROAD.x);
        let track = 1.0 - smoothstep(0.02, 0.09, abs(abs(fract(lane * 2.0) - 0.5) - 0.2));
        let tar = vec3<f32>(0.028, 0.029, 0.032) * (0.7 + 0.6 * grit) * (0.8 + 0.4 * cloud) * (1.0 + 0.3 * track);
        return Surface(tar + vec3<f32>(0.07, 0.065, 0.058) * stones, 0.06 + 0.06 * track, vec2<f32>(0.0));
    }
    let grass = cloudy(p.xz * 2.3) * 0.6 + grain(p.xz * 45.0) * 0.4;
    return Surface(mix(vec3<f32>(0.035, 0.085, 0.016), vec3<f32>(0.13, 0.23, 0.045), grass), 0.0, vec2<f32>(0.0));
}

fn rug_surface(p: vec3<f32>) -> Surface {
    let diamond = abs(fract(p.x / 0.34) - 0.5) + abs(fract(p.z / 0.34) - 0.5);
    let rug = mix(vec3<f32>(0.24, 0.045, 0.04), vec3<f32>(0.5, 0.4, 0.25), step(abs(diamond - 0.4), 0.05));
    return Surface(rug * (0.85 + 0.3 * grain(p.xz * 260.0)), 0.01, vec2<f32>(0.0));
}
