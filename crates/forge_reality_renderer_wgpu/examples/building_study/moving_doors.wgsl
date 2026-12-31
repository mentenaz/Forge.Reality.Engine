// SPDX-License-Identifier: GPL-3.0-or-later
// Doors that do not just swing: sliding, turning, rolling, parting and
// folding. This follows window.wgsl and doors.wgsl in one program.

const LAMP: u32 = 10u;
// Brushed stainless steel, shaded as metal.
const METAL: u32 = 11u;

const AUTOMATIC: u32 = 0u;
const REVOLVING: u32 = 1u;
const BARN: u32 = 2u;
const ROLLER: u32 = 3u;
const LIFT: u32 = 4u;
const FOLDING: u32 = 5u;

// The middle of the revolving door, seen from above, and its wings' length.
const AXLE: vec2<f32> = vec2<f32>(0.0, -0.5);
const WING: f32 = 0.68;

// Whether the doors that move in other ways are shown.
fn moving_set() -> bool {
    return view.up.w > 1.5;
}

fn moving_shape(q: vec2<f32>) -> f32 {
    switch kind() {
        case 0u: {
            return rect(q - vec2<f32>(0.0, -0.05), vec2<f32>(0.8, 0.95));
        }
        case 1u: {
            return rect(q - vec2<f32>(0.0, -0.01), vec2<f32>(0.76, 0.99));
        }
        case 2u: {
            return rect(q - vec2<f32>(0.0, -0.09), vec2<f32>(0.38, 0.91));
        }
        case 3u: {
            return rect(q - vec2<f32>(0.0, -0.1), vec2<f32>(0.8, 0.9));
        }
        case 4u: {
            return rect(q - vec2<f32>(0.0, -0.1), vec2<f32>(0.55, 0.9));
        }
        default: {
            return rect(q - vec2<f32>(0.0, -0.02), vec2<f32>(0.74, 0.98));
        }
    }
}

fn moving_half() -> f32 {
    switch kind() {
        case 0u, 3u: {
            return 0.8;
        }
        case 1u: {
            return 0.76;
        }
        case 2u: {
            return 0.38;
        }
        case 4u: {
            return 0.55;
        }
        default: {
            return 0.74;
        }
    }
}

// A rectangle's border of the given width, as far as it is from a place.
fn border(q: vec2<f32>, half: vec2<f32>, width: f32) -> f32 {
    let outline = rect(q, half);
    return max(outline, -(outline + width));
}

// Glass that is always seen through.
fn clear(hit: Hit, away: f32, closed: vec3<f32>) -> Hit {
    return glaze(hit, away, closed, vec3<f32>(0.0, 0.0, 1.0), true);
}

fn automatic(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let outline = moving_shape(p.xy);
    let mirrored_x = vec3<f32>(abs(p.x), p.y, p.z);
    hit = take(hit, slab(max(outline, -(outline + 0.04)), p.z, -0.16, 0.06), STEEL, p);
    // The fixed lights at the sides and over the top.
    hit = take(hit, box_of(mirrored_x, vec3<f32>(0.41, -0.18, -0.14), vec3<f32>(0.022, 0.82, 0.025), 0.004), STEEL, p);
    hit = take(hit, box_of(p, vec3<f32>(0.0, 0.66, -0.15), vec3<f32>(0.78, 0.028, 0.035), 0.004), STEEL, p);
    let side = rect(mirrored_x.xy - vec2<f32>(0.595, -0.17), vec2<f32>(0.165, 0.805));
    hit = clear(hit, slab(side, p.z, -0.14, 0.002), p);
    let over = rect(p.xy - vec2<f32>(0.0, 0.775), vec2<f32>(0.76, 0.09));
    hit = clear(hit, slab(over, p.z, -0.15, 0.002), p);
    // The two leaves, sliding apart behind the side lights.
    let far = openness_of_window();
    let at = mirrored_x.xy - vec2<f32>(0.198 + far * 0.37, -0.18);
    let half = vec2<f32>(0.196, 0.81);
    hit = take(hit, slab(max(border(at, half, 0.035), outline), p.z, -0.2, 0.016), STEEL, p);
    hit = clear(hit, slab(max(rect(at, half - 0.03), outline), p.z, -0.2, 0.002), p);
    // The eye that watches for people, and its light.
    hit = take(hit, box_of(p, vec3<f32>(0.0, 0.79, -0.07), vec3<f32>(0.14, 0.045, 0.06), 0.012), IRON, p);
    hit = take(hit, length(p - vec3<f32>(0.07, 0.785, -0.008)) - 0.017, LAMP, p);
    return hit;
}

fn revolving(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let from_axle = vec2<f32>(p.x, p.z) - AXLE;
    let radius = length(from_axle);
    // The drum: curved glass at the sides, posts where it is open.
    let shell = max(abs(radius - 0.72) - 0.003, max(0.5 - abs(from_axle.x), abs(p.y + 0.09) - 0.9));
    hit = clear(hit, shell, p);
    let post = length(abs(from_axle) - vec2<f32>(0.51, 0.51)) - 0.022;
    hit = take(hit, max(post, abs(p.y + 0.09) - 0.9), STEEL, p);
    hit = take(hit, max(radius - 0.75, abs(p.y - 0.89) - 0.085) - 0.004, IRON, p);
    hit = take(hit, max(radius - 0.75, abs(p.y + 1.02) - 0.02), STEEL, p);
    // Four wings about the axle. They rest across the corners.
    let angle = view.forward.w + 0.785398;
    let c = cos(angle);
    let s = sin(angle);
    var q = vec2<f32>(from_axle.x * c + from_axle.y * s, from_axle.y * c - from_axle.x * s);
    if abs(q.y) > abs(q.x) {
        q = vec2<f32>(q.y, -q.x);
    }
    let wing = vec2<f32>(abs(q.x) - 0.5 * WING, p.y + 0.085);
    let half = vec2<f32>(0.5 * WING, 0.885);
    let closed = vec3<f32>(abs(q.x), p.y, q.y);
    hit = take(hit, max(border(wing, half, 0.04), abs(q.y) - 0.016), STEEL, closed);
    hit = clear(hit, max(rect(wing, half - 0.035), abs(q.y) - 0.002), closed);
    if deep {
        // A push bar across each wing.
        hit = take(hit, box_of(closed, vec3<f32>(0.34, -0.1, 0.0), vec3<f32>(0.26, 0.012, 0.04), 0.01), BRASS, closed);
    }
    hit = take(hit, max(radius - 0.035, abs(p.y + 0.09) - 0.9), STEEL, p);
    return hit;
}

fn barn(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let outline = moving_shape(p.xy);
    hit = take(hit, slab(max(outline, -(outline + 0.05)), p.z, -0.13, 0.08), DOOR_WOOD, p);
    // The door slides to the right along a rail in front of the wall.
    let far = openness_of_window();
    let q = p - vec3<f32>(far * 0.74, 0.0, 0.0);
    let shut = box_of(q, vec3<f32>(0.0, -0.075, 0.062), vec3<f32>(0.41, 0.925, 0.022), 0.004);
    var door = shut;
    if deep {
        let across = abs(fract(q.x / 0.137) - 0.5) * 0.137;
        door = max(door, -max(across - 0.004, 0.08 - q.z));
    }
    hit = take(hit, door, DOOR_WOOD, q);
    // Two ledges and a brace between them.
    let ledges = rect(vec2<f32>(q.x, abs(q.y + 0.075) - 0.66), vec2<f32>(0.39, 0.06));
    let brace = max(line(q.xy, vec2<f32>(-0.34, -0.7), vec2<f32>(0.34, 0.55)) - 0.055, abs(q.y + 0.075) - 0.62);
    hit = take(hit, slab(min(ledges, brace), q.z, 0.092, 0.01), DOOR_WOOD, q);
    hit = take(hit, box_of(p, vec3<f32>(0.37, 0.955, 0.075), vec3<f32>(0.8, 0.018, 0.012), 0.004), IRON, p);
    let hanger = vec3<f32>(abs(q.x) - 0.27, q.y, q.z);
    hit = take(hit, box_of(hanger, vec3<f32>(0.0, 0.885, 0.093), vec3<f32>(0.02, 0.09, 0.006), 0.003), IRON, q);
    let wheel = length(vec2<f32>(length(hanger.xy - vec2<f32>(0.0, 0.995)) - 0.03, hanger.z - 0.078)) - 0.012;
    hit = take(hit, wheel, IRON, q);
    if deep {
        hit = take(hit, box_of(q, vec3<f32>(-0.3, -0.08, 0.108), vec3<f32>(0.014, 0.12, 0.014), 0.012), IRON, q);
    }
    return hit;
}

fn roller(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let far = openness_of_window();
    let bottom = -1.0 + far * 1.72;
    let q = p - vec3<f32>(0.0, far * 1.72, 0.0);
    // Slats, curved, winding up into the box.
    var rib = 0.0;
    if deep {
        rib = 0.007 * cos(fract((p.y - bottom) / 0.092) * 6.283185);
    }
    let curtain = rect(p.xy - vec2<f32>(0.0, 0.5 * (bottom + 0.82)), vec2<f32>(0.8, 0.5 * (0.82 - bottom)));
    hit = take(hit, slab(curtain, p.z - rib, -0.15, 0.01), STEEL, q);
    hit = take(hit, box_of(q, vec3<f32>(0.0, -0.975, -0.145), vec3<f32>(0.8, 0.028, 0.024), 0.006), IRON, q);
    hit = take(hit, box_of(q, vec3<f32>(0.0, -0.93, -0.12), vec3<f32>(0.07, 0.016, 0.012), 0.006), IRON, q);
    let guides = vec3<f32>(abs(p.x), p.y, p.z);
    hit = take(hit, box_of(guides, vec3<f32>(0.815, -0.1, -0.11), vec3<f32>(0.03, 0.9, 0.07), 0.004), IRON, p);
    hit = take(hit, box_of(p, vec3<f32>(0.0, 0.935, -0.03), vec3<f32>(0.87, 0.125, 0.11), 0.03), STEEL, p);
    return hit;
}

fn lift(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let outline = moving_shape(p.xy);
    let mirrored_x = vec3<f32>(abs(p.x), p.y, p.z);
    let soft = select(0.0, 0.008, deep);
    // A broad surround with its edges eased.
    hit = take(hit, slab(max(outline, -(outline + 0.075)) + soft, p.z, -0.1, 0.11 - soft) - soft, METAL, p);
    // Two leaves parting into the wall.
    let far = openness_of_window();
    let at = mirrored_x.xy - vec2<f32>(0.2415 + far * 0.45, -0.1);
    let closed = vec3<f32>(p.x - sign(p.x) * far * 0.45, p.y, p.z);
    let inner = outline + 0.065;
    hit = take(hit, slab(max(rect(at, vec2<f32>(0.24, 0.9)), inner), p.z, -0.17, 0.018), METAL, closed);
    if deep {
        // A dark rubber edge where they meet, and a plate against boots.
        let lip = rect(at - vec2<f32>(-0.2365, 0.0), vec2<f32>(0.0035, 0.9));
        hit = take(hit, slab(max(lip, inner), p.z, -0.152, 0.004), IRON, closed);
        let plate = rect(at - vec2<f32>(0.006, -0.68), vec2<f32>(0.215, 0.13));
        hit = take(hit, slab(max(plate, inner), p.z, -0.149, 0.004), METAL, closed);
        let screws = vec3<f32>(abs(at.x - 0.006) - 0.19, abs(at.y + 0.68) - 0.105, p.z + 0.145);
        hit = take(hit, max(length(screws) - 0.011, inner), METAL, closed);
    }
    // The sill the leaves run in.
    var sill = box_of(p, vec3<f32>(0.0, -1.035, -0.05), vec3<f32>(0.64, 0.037, 0.16), 0.005);
    if deep {
        let groove = abs(fract(p.z / 0.045) - 0.5) * 0.045;
        sill = max(sill, -max(groove - 0.007, -1.006 - p.y));
    }
    hit = take(hit, sill, METAL, p);
    // The floor it is at, lit above, and the button beside.
    hit = take(hit, box_of(p, vec3<f32>(0.0, 0.945, 0.0), vec3<f32>(0.19, 0.072, 0.016), 0.008), METAL, p);
    hit = take(hit, box_of(p, vec3<f32>(0.0, 0.945, 0.012), vec3<f32>(0.14, 0.045, 0.008), 0.003), IRON, p);
    let arrow = max(abs(p.x) * 1.7 + (p.y - 0.975), 0.925 - p.y);
    hit = take(hit, slab(arrow, p.z, 0.022, 0.004), LAMP, p);
    hit = take(hit, box_of(p, vec3<f32>(0.76, -0.1, 0.01), vec3<f32>(0.066, 0.155, 0.014), 0.008), METAL, p);
    let button = p - vec3<f32>(0.76, -0.06, 0.024);
    hit = take(hit, length(vec2<f32>(length(button.xy) - 0.031, button.z)) - 0.007, METAL, p);
    hit = take(hit, length(button) - 0.022, LAMP, p);
    if deep {
        let fixings = vec3<f32>(p.x - 0.76, abs(p.y + 0.1) - 0.128, p.z - 0.025);
        hit = take(hit, length(fixings) - 0.008, IRON, p);
    }
    return hit;
}

fn folding(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let outline = moving_shape(p.xy);
    hit = take(hit, slab(max(outline, -(outline + 0.06)), p.z, -0.12, 0.085), IRON, p);
    let far = openness_of_window();
    let fold = far * 1.3;
    let width = 0.34;
    // Two panels a side: the first turns on the jamb and the second turns
    // back on the first, so that its end stays in the line of the track.
    for (var i = 0; i < 4; i++) {
        let side = select(1.0, -1.0, i >= 2);
        let second = i % 2 == 1;
        let first = vec2<f32>(-side * cos(fold), -sin(fold));
        var start_at = vec2<f32>(side * 0.68, -0.165);
        var way = first;
        if second {
            start_at += width * first;
            way = vec2<f32>(-side * cos(fold), sin(fold));
        }
        let off = vec2<f32>(p.x, p.z) - start_at;
        let u = dot(off, way);
        let v = dot(off, vec2<f32>(-way.y, way.x));
        let q = vec3<f32>(u, p.y, v);
        // Where this place was with the doors shut.
        let closed = vec3<f32>(side * (0.68 - select(0.0, width, second) - u), p.y, v - 0.165);
        let panel = box_of(q, vec3<f32>(0.5 * width, -0.02, 0.0), vec3<f32>(0.5 * width - 0.003, 0.92, 0.018), 0.003);
        let pane = rect(vec2<f32>(u - 0.5 * width, p.y - 0.2), vec2<f32>(0.115, 0.6));
        hit = take(hit, max(panel, -pane), DOOR_WOOD, closed);
        hit = glaze(hit, max(pane - 0.004, abs(v) - 0.002), closed, vec3<f32>(-way.y, 0.0, way.x), far > 0.001);
        if deep && second {
            hit = take(hit, box_of(q, vec3<f32>(width - 0.04, -0.12, 0.03), vec3<f32>(0.01, 0.06, 0.012), 0.008), STEEL, closed);
        }
    }
    return hit;
}

// Everything in a doorway of this set, with the step or sill of the opening.
fn moving_door(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    if kind() != REVOLVING && kind() != LIFT {
        hit = take(hit, box_of(p, vec3<f32>(0.0, -1.045, -0.04), vec3<f32>(moving_half() + 0.1, 0.045, 0.15), 0.008), STONE, p);
    }
    switch kind() {
        case 0u: {
            return automatic(hit, p, deep);
        }
        case 1u: {
            return revolving(hit, p, deep);
        }
        case 2u: {
            return barn(hit, p, deep);
        }
        case 3u: {
            return roller(hit, p, deep);
        }
        case 4u: {
            return lift(hit, p, deep);
        }
        default: {
            return folding(hit, p, deep);
        }
    }
}

// The colour of the wooden parts.
fn moving_colour(p: vec3<f32>) -> vec3<f32> {
    let streaks = grain(vec2<f32>(p.x * 110.0 + grain(p.xy * vec2<f32>(9.0, 2.0)) * 5.0, p.y * 5.0));
    if kind() == BARN {
        let board = chance(vec2<f32>(floor(p.x / 0.137), 5.0));
        return mix(vec3<f32>(0.1, 0.028, 0.018), vec3<f32>(0.29, 0.085, 0.045), streaks) * (0.8 + 0.4 * board);
    }
    return mix(vec3<f32>(0.2, 0.11, 0.045), vec3<f32>(0.44, 0.27, 0.12), streaks);
}

// A lamp shines of itself: green while its door is moving or open, red else.
fn lamp_colour() -> vec3<f32> {
    if openness_of_window() > 0.0 {
        return vec3<f32>(0.25, 1.4, 0.45);
    }
    return vec3<f32>(1.3, 0.2, 0.1);
}

// What a brushed surface dimly mirrors in a given direction: the street below,
// the bright band at the horizon, the sky, and soft upright shapes of what
// stands about.
fn surroundings(way: vec3<f32>) -> vec3<f32> {
    var color = mix(vec3<f32>(0.09, 0.08, 0.07), vec3<f32>(0.85, 0.82, 0.76), smoothstep(-0.45, 0.02, way.y));
    color = mix(color, vec3<f32>(0.24, 0.36, 0.58), smoothstep(0.02, 0.6, way.y));
    let about = way.x / max(abs(way.z), 0.3);
    return color * (0.55 + 0.9 * smoothstep(0.25, 0.8, grain(vec2<f32>(about * 4.5 + 11.0, 0.5))));
}

// Brushed steel: its grain runs up and down, so it smears what it mirrors and
// draws the sun out into a level band.
fn metal(at: vec3<f32>, normal: vec3<f32>, ray: vec3<f32>, direct: f32, open: f32) -> vec3<f32> {
    if view.stage.x < 2.0 {
        return vec3<f32>(0.45) * (0.4 + direct);
    }
    // The fine lines, fading where they are too fine to see.
    let pixel = length(at - view.eye.xyz) * 0.0006;
    let fine = (grain(vec2<f32>((at.x + at.z) * 620.0, at.y * 5.0)) - 0.5) * clamp(1.6 - pixel * 1200.0, 0.0, 1.0);
    let broad = grain(vec2<f32>((at.x + at.z) * 90.0, at.y * 2.0)) - 0.5;
    // Never quite flat, which bends the reflections.
    let wave = vec2<f32>(grain(at.xy * 2.3), grain(at.xy * 1.7 + 9.0)) - 0.5;
    let bent = normalize(normal + vec3<f32>(wave.x * 0.09 + fine * 0.08, wave.y * 0.04, 0.0));
    let steel = vec3<f32>(0.56, 0.57, 0.585) * (1.0 + 0.24 * fine + 0.1 * broad);
    var color = steel * (surroundings(reflect(ray, bent)) * (0.35 + 0.65 * open) + 0.28 * direct);
    let half = normalize(view.light.xyz - ray);
    let along = half.y - bent.y * dot(half, bent);
    let band = exp(-along * along * 8.0) * pow(max(dot(bent, half), 0.0), 3.0);
    color += vec3<f32>(1.0, 0.95, 0.86) * band * 0.5 * smoothstep(0.0, 0.12, direct) * (1.0 + 1.2 * fine);
    return color;
}

// The car behind the lift doors.
fn car(origin: vec3<f32>, ray: vec3<f32>) -> vec3<f32> {
    let low = vec3<f32>(-0.8, -1.0, -1.7);
    let high = vec3<f32>(0.8, 1.05, 0.0);
    let far = (select(low, high, ray > vec3<f32>(0.0)) - origin) / ray;
    let away = min(far.x, min(far.y, far.z));
    let p = origin + ray * away;
    let brushed = 0.9 + 0.2 * grain(vec2<f32>((p.x + p.z) * 300.0, p.y * 6.0));
    var color = vec3<f32>(0.34, 0.35, 0.36) * brushed;
    if away == far.y && ray.y < 0.0 {
        color = vec3<f32>(0.06, 0.055, 0.05) * (0.7 + 0.6 * grain(p.xz * 90.0));
    } else if away == far.y {
        color = vec3<f32>(0.25);
        if abs(p.x) < 0.45 && abs(p.z + 0.85) < 0.45 {
            color = vec3<f32>(1.2, 1.15, 1.0);
        }
    } else if abs(p.y + 0.1) < 0.025 {
        // The hand rail.
        color = vec3<f32>(0.75, 0.55, 0.22);
    } else if away == far.z && abs(p.x) < 0.5 && p.y > 0.0 {
        // A mirror at the back.
        color = surroundings(reflect(ray, vec3<f32>(0.0, 0.0, 1.0))) * vec3<f32>(0.45, 0.5, 0.52);
    } else {
        // Sheets of brushed steel, with a seam between and the light on them.
        let along = select(p.x, p.z, away == far.x);
        color *= 1.0 - 0.5 * (1.0 - smoothstep(0.003, 0.009, abs(fract(along / 0.4) - 0.5) * 0.4));
        color *= 0.75 + 0.6 * grain(vec2<f32>(along * 7.0, 2.0));
    }
    return color * (0.55 + 0.5 * smoothstep(-1.0, 1.0, p.y));
}
