// SPDX-License-Identifier: GPL-3.0-or-later
// A window in a wall of brick or plaster, one of several kinds, traced through shapes described by how far off
// they are. A unit is about a metre. The wall faces +z.

struct Uniforms {
    // The eye, and in w the height of the picture in pixels.
    eye: vec4<f32>,
    // Where the screen points, scaled so that its edges are at -1 and 1. In
    // right's w, how the plaster is worked.
    right: vec4<f32>,
    // In up's w, which set is shown: windows, doors, or the doors that move in
    // other ways. In forward's w, how far the revolving door has turned.
    up: vec4<f32>,
    forward: vec4<f32>,
    // Toward the sun; w is the width of the picture in pixels.
    light: vec4<f32>,
    // How much detail, 1 to 6, whether to draw quickly, as while moving, and
    // which kind of window and which finish of wall.
    stage: vec4<f32>,
    // How far open each kind of window is, 0 to 1.
    open: array<vec4<f32>, 2>,
};

@group(0) @binding(0) var<uniform> view: Uniforms;

const BRICK: u32 = 0u;
const STONE: u32 = 1u;
const PAINT: u32 = 2u;
const GLASS: u32 = 3u;
const BRASS: u32 = 4u;
const SHUTTER: u32 = 5u;
const IRON: u32 = 6u;
const OAK: u32 = 7u;

const CASEMENT: u32 = 0u;
const SASH: u32 = 1u;
const ARCHED: u32 = 2u;
const COTTAGE: u32 = 3u;
const MODERN: u32 = 4u;
const ROUND: u32 = 5u;

// A brick and the mortar beside it.
const BRICK_SIZE: vec2<f32> = vec2<f32>(0.237, 0.087);
const GLASS_AT: f32 = -0.168;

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

// Which brick a place on the wall is in, and how far it is from the joint.
fn brick_at(uv: vec2<f32>) -> vec3<f32> {
    let row = floor(uv.y / BRICK_SIZE.y);
    let along = uv.x / BRICK_SIZE.x + 0.5 * (row - 2.0 * floor(row / 2.0));
    let column = floor(along);
    let inside = vec2<f32>(fract(along), fract(uv.y / BRICK_SIZE.y)) * BRICK_SIZE;
    let edge = min(inside, BRICK_SIZE - inside);
    return vec3<f32>(column, row, min(edge.x, edge.y) - 0.006);
}

const ALL: u32 = 6u;
// Half a window's share of the wall when all are shown: whole bricks, so that
// the courses run on from one to the next.
const CELL: vec2<f32> = vec2<f32>(1.185, 1.218);

// The kind of window at the place last looked at.
var<private> shown: u32;
// Where the middle of that window's share of the wall is.
var<private> offset: vec2<f32>;
// Of the part last found nearest: the place on it as it was when shut, and for
// glass, whether it stands open and which way it faces.
var<private> part_at: vec3<f32>;
var<private> pane_swung: bool;
var<private> pane_normal: vec3<f32>;
// Set while looking for shadows, which need no fine detail.
var<private> coarse: bool;
// What follows lets another program set these windows and doors into walls of
// its own. Whether the opening looked at holds a door, and how far it is open.
var<private> as_door: bool;
var<private> far_open: f32;
// Whether the wall ends somewhere, and there how far outside it the place is:
// behind it, past its end or over its top. Else it goes on for ever.
var<private> bounded: bool;
var<private> wall_cut: f32;
// Whether shadows pass through shut glass as well as open.
var<private> clear_glass: bool;

fn kind() -> u32 {
    return shown;
}

// Picks the window a place on the wall belongs to, and says where its middle
// is. With all of them shown there are two rows of three.
fn locate(q: vec2<f32>) -> vec2<f32> {
    as_door = view.up.w > 0.5;
    let asked = u32(view.stage.z);
    if asked != ALL {
        shown = asked;
        far_open = view.open[shown / 4u][shown % 4u];
        offset = vec2<f32>(0.0);
        return offset;
    }
    let column = clamp(floor(q.x / (2.0 * CELL.x) + 1.5), 0.0, 2.0);
    let lower = q.y < 0.0;
    shown = u32(column) + select(0u, 3u, lower);
    far_open = view.open[shown / 4u][shown % 4u];
    offset = vec2<f32>((column - 1.0) * 2.0 * CELL.x, select(CELL.y, -CELL.y, lower));
    return offset;
}

fn rect(q: vec2<f32>, half: vec2<f32>) -> f32 {
    let d = abs(q) - half;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
}

// How far a place on the wall is outside the window's outline.
fn shape(q: vec2<f32>) -> f32 {
    if doors() {
        return door_shape(q);
    }
    switch kind() {
        case 2u: {
            return min(rect(q - vec2<f32>(0.0, -0.225), vec2<f32>(0.5, 0.475)), length(q - vec2<f32>(0.0, 0.25)) - 0.5);
        }
        case 3u: {
            return rect(q, vec2<f32>(0.42, 0.46));
        }
        case 4u: {
            return rect(q, vec2<f32>(0.82, 0.64));
        }
        case 5u: {
            return length(q) - 0.55;
        }
        default: {
            return rect(q, vec2<f32>(0.5, 0.7));
        }
    }
}

// Half the width of the opening at its foot, the height of the foot, and half
// the width of the sill under it; no sill where that is nothing.
fn footing() -> vec3<f32> {
    if doors() {
        // No sill: a door has its step instead.
        return vec3<f32>(door_half(), -1.0, 0.0);
    }
    switch kind() {
        case 3u: {
            return vec3<f32>(0.42, -0.46, 0.52);
        }
        case 4u: {
            return vec3<f32>(0.82, -0.64, 0.9);
        }
        case 5u: {
            return vec3<f32>(0.0, -0.55, 0.0);
        }
        default: {
            return vec3<f32>(0.5, -0.7, 0.62);
        }
    }
}

// The brick of the wall's face at a place: which one, and how far from a joint.
fn face_brick(q: vec2<f32>) -> vec3<f32> {
    var from_middle = q;
    var inner = 0.0;
    if doors() {
        if !moving_set() && kind() == DOUBLE && q.y > 0.35 {
            from_middle = q - vec2<f32>(0.0, 0.35);
            inner = 0.62;
        }
    } else if kind() == ARCHED && q.y > 0.25 {
        from_middle = q - vec2<f32>(0.0, 0.25);
        inner = 0.5;
    } else if kind() == ROUND {
        inner = 0.55;
    }
    let radius = length(from_middle);
    if inner > 0.0 && radius < inner + 0.24 {
        let along = atan2(from_middle.y, from_middle.x) * (inner + 0.12) / BRICK_SIZE.y;
        let side = min(fract(along), 1.0 - fract(along)) * BRICK_SIZE.y;
        let end = min(radius - inner, inner + 0.24 - radius);
        return vec3<f32>(floor(along), 77.0, min(side, end) - 0.006);
    }
    return brick_at(q);
}

// Whether the wall is plastered, and not left as bare brick.
fn plastered() -> bool {
    return view.stage.w > 0.5;
}

fn plaster_colour() -> vec3<f32> {
    switch u32(view.stage.w) {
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

const TROWELLED: u32 = 0u;
const SMOOTH: u32 = 1u;
const ROUGHCAST: u32 = 2u;
const SWIRLED: u32 = 3u;
const BLOCKED: u32 = 4u;
const TIMBERED: u32 = 5u;
const WASHED: u32 = 6u;

fn style() -> u32 {
    return u32(view.right.w);
}

// How far a place on a window's share of the wall is outside the timbers.
fn timbers(at: vec2<f32>) -> f32 {
    let q = at - round(at / (2.0 * CELL)) * 2.0 * CELL;
    let posts = abs(abs(q.x) - 1.11) - 0.065;
    // Doors have no rail at the height of a sill.
    let sill = select(abs(q.y + 0.91) - 0.052, 1.0, doors());
    let rails = min(abs(abs(q.y) - 1.15) - 0.07, sill);
    // A brace in each upper corner.
    let brace = line(vec2<f32>(abs(q.x), q.y), vec2<f32>(1.11, 0.55), vec2<f32>(0.72, 1.12)) - 0.045;
    return min(posts, min(rails, brace));
}

// How far from the nearest joint of the blocks marked out in the plaster.
fn joints(wall: vec2<f32>) -> f32 {
    let size = vec2<f32>(0.79, 0.348);
    let row = floor(wall.y / size.y);
    let along = wall.x / size.x + 0.5 * (row - 2.0 * floor(row / 2.0));
    let inside = vec2<f32>(fract(along), fract(wall.y / size.y)) * size;
    let edge = min(inside, size - inside);
    return min(edge.x, edge.y);
}

// Ridges left by a float swept round and round, each sweep over the last.
fn sweeps(wall: vec2<f32>) -> f32 {
    let cell = floor(wall / 0.2);
    var height = 0.0;
    var newest = -1.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let here = cell + vec2<f32>(f32(x), f32(y));
            let middle = (here + vec2<f32>(chance(here), chance(here + 7.3))) * 0.2;
            let away = length(wall - middle);
            let age = chance(here + 3.1);
            if away < 0.23 && age > newest {
                newest = age;
                height = sin(away * 125.0 + turned(wall * 26.0) * 4.0) * smoothstep(0.23, 0.18, away)
                    * (0.25 + 0.75 * smoothstep(0.3, 0.7, turned(wall * 11.0 + here)));
            }
        }
    }
    return height;
}

// The larger shapes worked into a plastered wall, which show even from far
// off: blocks marked out, timbers standing proud, courses under a thin wash.
fn worked(uv: vec2<f32>, wall: vec2<f32>, brick: vec3<f32>) -> f32 {
    switch style() {
        case 4u: {
            return -0.016 * (1.0 - smoothstep(0.004, 0.018, joints(wall)));
        }
        case 5u: {
            return 0.016 * (1.0 - smoothstep(-0.006, 0.002, timbers(uv)));
        }
        case 6u: {
            return -0.006 * (1.0 - smoothstep(0.0, 0.012, brick.z));
        }
        default: {
            return 0.0;
        }
    }
}

// The finer surface the plasterer left.
fn finish(wall: vec2<f32>) -> f32 {
    switch style() {
        case 1u: {
            return (turned(wall * 3.0) - 0.5) * 0.0018;
        }
        case 2u: {
            // Small stones thrown at it.
            return (turned(wall * 52.0) - 0.5) * 0.008 + (turned(wall * 115.0 + 3.0) - 0.5) * 0.0035;
        }
        case 3u: {
            return sweeps(wall) * 0.002 + (turned(wall * 30.0) - 0.5) * 0.0022;
        }
        case 4u: {
            return (turned(wall * 40.0) - 0.5) * 0.0016;
        }
        case 6u: {
            return (turned(wall * 9.0) - 0.5) * 0.003;
        }
        default: {
            // Trowelled by hand, never quite flat.
            return (turned(wall * 3.5) - 0.5) * 0.006 + (turned(wall * 13.0) - 0.5) * 0.0025 + (turned(wall * 48.0) - 0.5) * 0.0012;
        }
    }
}

// Where the years have brought the plaster down and bare brick shows: a few
// patches, mostly low on the wall. A place given on the wall as a whole.
fn fallen(wall: vec2<f32>) -> f32 {
    if view.stage.x < 5.0 || (style() != TROWELLED && style() != ROUGHCAST && style() != SWIRLED) {
        return 0.0;
    }
    let low = 0.07 * smoothstep(-0.7, -1.6, wall.y);
    let ragged_edge = 0.05 * (turned(wall * 17.0) - 0.5);
    return smoothstep(0.79, 0.802, cloudy(wall * 1.6 + 5.0) + low + ragged_edge);
}

// Small round marks scattered about: 1 in one, 0 between them.
fn dots(uv: vec2<f32>, scale: f32) -> f32 {
    let q = uv * scale;
    let cell = floor(q);
    if chance(cell + 11.1) < 0.66 {
        return 0.0;
    }
    let middle = vec2<f32>(chance(cell), chance(cell + 19.7)) * 0.5 + 0.25;
    let size = 0.08 + 0.17 * chance(cell + 5.3);
    return 1.0 - smoothstep(size * 0.5, size, length(q - cell - middle));
}

// Noise turned aside from the courses, so that its squares do not show.
fn turned(uv: vec2<f32>) -> f32 {
    return grain(vec2<f32>(0.8 * uv.x - 0.6 * uv.y, 0.6 * uv.x + 0.8 * uv.y));
}

// How far the edges of the bricks are broken in or out.
fn ragged(uv: vec2<f32>) -> f32 {
    return (turned(uv * 55.0) - 0.5) * 0.009 + (turned(uv * 140.0) - 0.5) * 0.004;
}

// How far the face of the brickwork stands out from, or back into, the wall.
fn relief(uv: vec2<f32>) -> f32 {
    let brick = face_brick(uv);
    if plastered() {
        // Everything is placed on the wall as a whole, so that no seam shows
        // between one window's share and the next.
        let wall = uv + offset;
        let bare_here = fallen(wall);
        // While moving, and for shadows, the larger shapes will do, and the
        // bare patches still lie back.
        let broad = worked(uv, wall, brick);
        if view.stage.y > 0.5 || coarse {
            return mix(broad, -0.015 + 0.009 * smoothstep(0.0, 0.006, brick.z), bare_here);
        }
        let bare = -0.015 + 0.009 * smoothstep(0.0, 0.006, brick.z + ragged(uv));
        return mix(broad + finish(wall), bare, bare_here);
    }
    // While moving, and for shadows, plain bricks and joints will do.
    if view.stage.y > 0.5 || coarse {
        return mix(-0.013, 0.0, smoothstep(0.0, 0.006, brick.z));
    }
    let face = smoothstep(0.0, 0.006, brick.z + ragged(uv));
    // No two bricks are laid quite level with each other.
    let lean = (chance(brick.xy) - 0.5) * 0.009;
    let rough = (turned(uv * 26.0) - 0.5) * 0.006 + (turned(uv * 70.0 + 9.0) - 0.5) * 0.0035;
    let mortar = -0.016 + turned(uv * 95.0) * 0.005;
    return mix(mortar, lean + rough, face);
}

// The finest roughness, too small to shape and only shaded.
fn tooth(uv: vec2<f32>) -> f32 {
    if plastered() && fallen(uv) < 0.5 {
        // The sand in it, hardly any where it is smoothed.
        let sand = turned(uv * 95.0) * 0.0017 + turned(uv * 260.0 + 4.0) * 0.0008;
        if style() == SMOOTH {
            return sand * 0.25;
        }
        if style() == ROUGHCAST {
            return sand * 1.7;
        }
        return sand;
    }
    return turned(uv * 130.0) * 0.0024 + turned(uv * 310.0 + 4.0) * 0.001 - dots(uv, 160.0) * 0.0022;
}

// Which way a rough surface faces at a place, given which way it lies.
fn roughened(at: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var across = vec3<f32>(1.0, 0.0, 0.0);
    var up = vec3<f32>(0.0, 1.0, 0.0);
    if abs(normal.x) > 0.7 {
        across = vec3<f32>(0.0, 0.0, 1.0);
    } else if abs(normal.y) > 0.7 {
        up = vec3<f32>(0.0, 0.0, 1.0);
    }
    let uv = vec2<f32>(dot(at, across), dot(at, up));
    let e = 0.0012;
    let here = tooth(uv);
    let slope = vec2<f32>(tooth(uv + vec2<f32>(e, 0.0)) - here, tooth(uv + vec2<f32>(0.0, e)) - here) / e;
    return normalize(normal - across * slope.x - up * slope.y);
}

fn box_of(p: vec3<f32>, middle: vec3<f32>, half: vec3<f32>, round: f32) -> f32 {
    let q = abs(p - middle) - half + round;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - round;
}

struct Hit {
    away: f32,
    stuff: u32,
};

fn nearer(a: Hit, away: f32, stuff: u32) -> Hit {
    if away < a.away {
        return Hit(away, stuff);
    }
    return a;
}

// Something of an outline on the wall, given depth.
fn slab(flat: f32, z: f32, middle: f32, half: f32) -> f32 {
    return max(flat, abs(z - middle) - half);
}

// How far from the line between two places.
fn line(q: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let along = clamp(dot(q - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
    return length(q - a - (b - a) * along);
}

// How far open the window now looked at is.
fn openness_of_window() -> f32 {
    return far_open;
}

// The fixed frame and the bars that never move.
fn joinery(p: vec3<f32>, deep: bool) -> Hit {
    let round = select(0.001, 0.006, deep);
    let outline = shape(p.xy);
    let width = select(0.06, 0.035, kind() == MODERN);
    var hit = Hit(slab(max(outline, -(outline + width)), p.z, -0.16, 0.04), PAINT);
    let side = vec3<f32>(abs(p.x) - 0.234, p.y, p.z);
    switch kind() {
        case 0u: {
            // The upright in the middle, the bar below the top lights and
            // theirs.
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.0, -0.155), vec3<f32>(0.028, 0.64, 0.035), round), PAINT);
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.3, -0.152), vec3<f32>(0.44, 0.026, 0.037), round), PAINT);
            hit = nearer(hit, box_of(side, vec3<f32>(0.0, 0.47, -0.168), vec3<f32>(0.009, 0.17, 0.014), 0.003), PAINT);
        }
        case 1u: {
            // The upper sash stays where it is.
            let back = select(-0.165, -0.14, deep);
            let q = p.xy - vec2<f32>(0.0, 0.31);
            let sash = rect(q, vec2<f32>(0.445, 0.33));
            hit = nearer(hit, slab(max(sash, -(sash + 0.045)), p.z, back, 0.018), PAINT);
            let bars = min(abs(abs(q.x) - 0.135), abs(q.y)) - 0.008;
            hit = nearer(hit, slab(max(bars, sash), p.z, back, 0.012), PAINT);
        }
        case 2u: {
            // A fanlight of spokes over the casements.
            let q = p.xy - vec2<f32>(0.0, 0.25);
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.25, -0.155), vec3<f32>(0.47, 0.03, 0.035), round), PAINT);
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, -0.22, -0.155), vec3<f32>(0.028, 0.46, 0.035), round), PAINT);
            var spokes = abs(length(q) - 0.2) - 0.012;
            spokes = min(spokes, line(q, vec2<f32>(0.0, 0.2), vec2<f32>(0.0, 0.46)) - 0.01);
            spokes = min(spokes, line(vec2<f32>(abs(q.x), q.y), vec2<f32>(0.141, 0.141), vec2<f32>(0.33, 0.33)) - 0.01);
            hit = nearer(hit, slab(max(spokes, -q.y), p.z, -0.165, 0.016), PAINT);
        }
        case 3u: {
            // Plank shutters folded back beside the middle post.
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.0, -0.155), vec3<f32>(0.025, 0.4, 0.035), round), PAINT);
            let leaf = vec3<f32>(abs(p.x) - 0.65, p.y, p.z);
            var shutter = box_of(leaf, vec3<f32>(0.0, 0.0, 0.035), vec3<f32>(0.2, 0.47, 0.02), round);
            if deep {
                // Grooves between the planks.
                shutter = max(shutter, -max(abs(abs(leaf.x) - 0.067) - 0.004, 0.045 - p.z));
            }
            hit = nearer(hit, shutter, SHUTTER);
            let across = vec3<f32>(leaf.x, abs(p.y) - 0.3, p.z);
            hit = nearer(hit, box_of(across, vec3<f32>(0.0, 0.0, 0.06), vec3<f32>(0.19, 0.035, 0.012), 0.004), SHUTTER);
            if deep {
                hit = nearer(hit, box_of(across, vec3<f32>(-0.07, 0.0, 0.074), vec3<f32>(0.14, 0.009, 0.004), 0.002), IRON);
            }
        }
        case 4u: {
            hit = nearer(hit, box_of(p, vec3<f32>(0.3, 0.0, -0.155), vec3<f32>(0.018, 0.62, 0.035), 0.002), PAINT);
        }
        default: {}
    }
    return hit;
}

// Takes a part that may have moved if it is the nearest so far, noting where on
// it the place is.
fn take(hit: Hit, away: f32, stuff: u32, closed: vec3<f32>) -> Hit {
    if away < hit.away {
        part_at = closed;
        return Hit(away, stuff);
    }
    return hit;
}

// The same for a pane of glass.
fn glaze(hit: Hit, away: f32, closed: vec3<f32>, normal: vec3<f32>, swung: bool) -> Hit {
    // Open glass lets light by.
    if away < hit.away && !((swung || clear_glass) && coarse) {
        part_at = closed;
        pane_swung = swung;
        pane_normal = normal;
        return Hit(away, GLASS);
    }
    return hit;
}

// What opens: casements swung out on their side hinges, a sash slid up, or a
// round light tipped about its middle. Each is measured where it was when shut.
fn moving(start: Hit, p: vec3<f32>, deep: bool) -> Hit {
    var hit = start;
    let round = select(0.001, 0.006, deep);
    let far = openness_of_window();
    let swung = far > 0.001;
    let which = kind();
    if which == SASH {
        let q = p - vec3<f32>(0.0, far * 0.54, 0.0);
        let flat = q.xy - vec2<f32>(0.0, -0.32);
        let sash = rect(flat, vec2<f32>(0.445, 0.33));
        hit = take(hit, slab(max(sash, -(sash + 0.045)), q.z, -0.165, 0.018), PAINT, q);
        let bars = min(abs(abs(flat.x) - 0.135), abs(flat.y)) - 0.008;
        hit = take(hit, slab(max(bars, sash), q.z, -0.165, 0.012), PAINT, q);
        if deep {
            hit = take(hit, box_of(q, vec3<f32>(0.0, -0.02, -0.14), vec3<f32>(0.04, 0.012, 0.012), 0.007), BRASS, q);
        }
        return glaze(hit, slab(sash + 0.04, q.z, -0.17, 0.002), q, vec3<f32>(0.0, 0.0, 1.0), swung);
    }
    if which == ROUND {
        let angle = far * 0.5;
        let c = cos(angle);
        let s = sin(angle);
        let d = p.z + 0.16;
        let q = vec3<f32>(p.x, p.y * c + d * s, -p.y * s + d * c - 0.16);
        let radius = length(q.xy);
        var bars = min(abs(q.x), abs(q.y)) - 0.016;
        bars = max(bars, 0.2 - radius);
        bars = min(bars, abs(radius - 0.2) - 0.018);
        bars = min(max(bars, radius - 0.49), abs(radius - 0.468) - 0.021);
        hit = take(hit, slab(bars, q.z, -0.16, 0.025), PAINT, q);
        return glaze(hit, slab(radius - 0.46, q.z, GLASS_AT, 0.002), q, vec3<f32>(0.0, -s, c), swung);
    }
    // Hinged at the sides; the modern window has only its narrow light.
    for (var i = 0; i < 2; i++) {
        let s = select(-1.0, 1.0, i == 0);
        if which == MODERN && i == 1 {
            break;
        }
        var hinge = 0.44;
        var most = 1.45;
        if which == COTTAGE {
            hinge = 0.367;
        } else if which == MODERN {
            hinge = 0.788;
            most = 1.15;
        }
        let angle = far * most;
        let c = cos(angle);
        let t = sin(angle);
        let x = p.x - s * hinge;
        let z = p.z + 0.165;
        let q = vec3<f32>(s * hinge + x * c - s * z * t, p.y, s * x * t + z * c - 0.165);
        let normal = vec3<f32>(s * t, 0.0, c);
        let side = vec3<f32>(s * q.x, q.y, q.z);
        switch which {
            case 0u: {
                let at = side - vec3<f32>(0.234, 0.0, 0.0);
                let lower = box_of(at, vec3<f32>(0.0, -0.183, -0.165), vec3<f32>(0.206, 0.457, 0.025), round);
                let pane = box_of(at, vec3<f32>(0.0, -0.183, -0.165), vec3<f32>(0.165, 0.416, 0.2), 0.0);
                hit = take(hit, max(lower, -pane), PAINT, q);
                hit = take(hit, box_of(at, vec3<f32>(0.0, -0.183, -0.168), vec3<f32>(0.17, 0.009, 0.014), 0.003), PAINT, q);
                if deep {
                    hit = take(hit, box_of(at, vec3<f32>(-0.185, -0.11, -0.13), vec3<f32>(0.008, 0.045, 0.008), 0.007), BRASS, q);
                }
                hit = glaze(hit, box_of(at, vec3<f32>(0.0, -0.183, -0.168), vec3<f32>(0.17, 0.42, 0.002), 0.0), q, normal, swung);
            }
            case 2u: {
                let at = side - vec3<f32>(0.234, -0.22, 0.0);
                let casement = rect(at.xy, vec2<f32>(0.206, 0.43));
                hit = take(hit, slab(max(casement, -(casement + 0.04)), q.z, -0.165, 0.022), PAINT, q);
                let bars = max(min(abs(q.y + 0.08), abs(q.y + 0.36)) - 0.008, casement);
                hit = take(hit, slab(bars, q.z, -0.168, 0.012), PAINT, q);
                if deep {
                    hit = take(hit, box_of(side, vec3<f32>(0.049, -0.22, -0.13), vec3<f32>(0.008, 0.045, 0.008), 0.007), BRASS, q);
                }
                hit = glaze(hit, slab(casement + 0.035, q.z, GLASS_AT, 0.002), q, normal, swung);
            }
            case 3u: {
                let casement = rect(side.xy - vec2<f32>(0.195, 0.0), vec2<f32>(0.172, 0.4));
                hit = take(hit, slab(max(casement, -(casement + 0.035)), q.z, -0.165, 0.022), PAINT, q);
                hit = glaze(hit, slab(casement + 0.03, q.z, GLASS_AT, 0.002), q, normal, swung);
            }
            default: {
                let opening = rect(q.xy - vec2<f32>(0.56, 0.0), vec2<f32>(0.228, 0.605));
                hit = take(hit, slab(max(opening, -(opening + 0.025)), q.z, -0.15, 0.02), PAINT, q);
                if deep {
                    hit = take(hit, box_of(q, vec3<f32>(0.355, -0.05, -0.12), vec3<f32>(0.007, 0.07, 0.008), 0.003), IRON, q);
                }
                hit = glaze(hit, slab(opening + 0.02, q.z, GLASS_AT, 0.002), q, normal, swung);
            }
        }
    }
    return hit;
}

// The glass that never moves: top lights, the fanlight, the upper sash and the
// wide modern light.
fn fixed_glass(p: vec3<f32>) -> f32 {
    let inside = shape(p.xy) + 0.03;
    switch kind() {
        case 0u: {
            return slab(max(inside, 0.29 - p.y), p.z, GLASS_AT, 0.002);
        }
        case 1u: {
            return slab(max(inside, -p.y), p.z, -0.145, 0.002);
        }
        case 2u: {
            return slab(max(inside, 0.25 - p.y), p.z, GLASS_AT, 0.002);
        }
        case 4u: {
            return slab(max(inside, p.x - 0.31), p.z, GLASS_AT, 0.002);
        }
        default: {
            return 1.0;
        }
    }
}

fn scene(at: vec3<f32>) -> Hit {
    let middle = locate(at.xy);
    var hit = one_window(at - vec3<f32>(middle, 0.0));
    if u32(view.stage.z) == ALL {
        // No step goes far past where the next window's share begins.
        let border = min(CELL.x - abs(at.x - middle.x), CELL.y - abs(at.y - middle.y));
        hit.away = min(hit.away, max(border, 0.0) + 0.15);
    }
    return hit;
}

fn one_window(p: vec3<f32>) -> Hit {
    let deep = view.stage.x >= 3.0;
    // No brick stands further out than this, so from beyond it that is near
    // enough, and the roughness need not be worked out.
    var face = 0.0;
    if deep && p.z >= 0.035 {
        face = 0.025;
    } else if deep && p.z > -0.03 {
        face = relief(p.xy);
        // Arches stand a little proud.
        let ring = shape(p.xy);
        if pale_surround(p.y) && ring < 0.24 {
            face += 0.012;
        }
    }
    // Away from the window there is only wall, and how far off the window is.
    let swung = openness_of_window() > 0.0;
    let out = select(select(0.12, 0.24, doors()), 0.34, swung);
    // The foot of a tipped round light goes back into the room, and a door
    // swings far in.
    var back = select(0.32, select(0.5, 1.3, doors()), swung);
    var front = out;
    var wide = 0.98;
    let tall = select(1.02, 1.15, doors());
    // A revolving door stands deep and proud even at rest, and a barn door
    // slides well past its opening.
    if moving_set() {
        front = 0.32;
        back = 1.35;
        wide = 1.18;
    }
    let window = box_of(p, vec3<f32>(0.0, 0.0, 0.5 * (front - back)), vec3<f32>(wide, tall, 0.5 * (front + back)), 0.0);
    var solid = p.z - face;
    if bounded {
        solid = max(solid, wall_cut);
    }
    if window > select(0.04, 0.4, bounded && coarse) {
        return Hit(min(solid, window), BRICK);
    }
    // The wall, with the opening cut out of it, down behind the sill.
    let foot = footing();
    var opening = shape(p.xy);
    if foot.z > 0.0 {
        opening = min(opening, rect(p.xy - vec2<f32>(0.0, foot.y), vec2<f32>(foot.x, 0.08)));
    }
    var reveal = 0.0;
    // Plaster is kept whole inside an opening.
    if deep && !plastered() && p.z < 0.01 && p.z > -0.2 && abs(opening) < 0.04 {
        reveal = relief(vec2<f32>(p.z, p.y));
    }
    var hit = Hit(max(solid, -opening - reveal), BRICK);
    // Behind the frame the opening goes on into the room.
    if p.z < -0.21 && opening < 0.02 {
        hit.away = max(hit.away, 0.01);
    }
    if moving_set() {
        part_at = p;
        return moving_door(hit, p, deep);
    }
    if doors() {
        hit = door_frame(hit, p, deep);
        if hit.away < 1.0 {
            part_at = p;
        }
        hit = glaze(hit, door_fixed_glass(p), p, vec3<f32>(0.0, 0.0, 1.0), false);
        return door_leaves(hit, p, deep);
    }
    let grainy = select(0.0, (grain(p.xy * 60.0) - 0.5) * 0.002, deep);
    let soft = select(0.001, 0.008, deep);
    switch kind() {
        case 0u, 1u: {
            let lintel = box_of(p, vec3<f32>(0.0, 0.787, -0.09), vec3<f32>(0.62, 0.093, select(0.092, 0.112, deep)), soft);
            hit = nearer(hit, lintel + grainy, STONE);
        }
        case 3u: {
            let beam = box_of(p, vec3<f32>(0.0, 0.535, -0.09), vec3<f32>(0.56, 0.078, select(0.092, 0.115, deep)), soft);
            hit = nearer(hit, beam + grainy * 2.0, OAK);
        }
        case 4u: {
            let lintel = box_of(p, vec3<f32>(0.0, 0.69, -0.09), vec3<f32>(0.9, 0.052, select(0.092, 0.11, deep)), 0.002);
            hit = nearer(hit, lintel, STONE);
        }
        default: {}
    }
    // The sill slopes to throw off the rain and has a groove under its nose.
    if foot.z > 0.0 {
        let q = p - vec3<f32>(0.0, foot.y + 0.7, 0.0);
        var sill = box_of(q, vec3<f32>(0.0, -0.755, -0.07), vec3<f32>(foot.z, 0.057, select(0.09, 0.16, deep)), select(0.001, 0.01, deep));
        if deep {
            sill = max(sill, dot(q - vec3<f32>(0.0, -0.705, -0.1), vec3<f32>(0.0, 0.982, 0.19)));
            sill = max(sill, -box_of(q, vec3<f32>(0.0, -0.815, 0.062), vec3<f32>(foot.z + 0.1, 0.008, 0.008), 0.0));
        }
        hit = nearer(hit, sill, STONE);
    }
    let wood = joinery(p, deep);
    hit = nearer(hit, wood.away, wood.stuff);
    // Everything so far stands where it was built.
    if hit.away < 1.0 {
        part_at = p;
    }
    hit = glaze(hit, fixed_glass(p), p, vec3<f32>(0.0, 0.0, 1.0), false);
    return moving(hit, p, deep);
}

fn facing(p: vec3<f32>) -> vec3<f32> {
    let e = 0.0012;
    let a = vec3<f32>(1.0, -1.0, -1.0);
    let b = vec3<f32>(-1.0, -1.0, 1.0);
    let c = vec3<f32>(-1.0, 1.0, -1.0);
    let d = vec3<f32>(1.0, 1.0, 1.0);
    return normalize(a * scene(p + a * e).away + b * scene(p + b * e).away + c * scene(p + c * e).away + d * scene(p + d * e).away);
}

// Whether this part of the wall round an opening is smooth and pale.
fn pale_surround(y: f32) -> bool {
    if doors() {
        return !moving_set() && kind() == DOUBLE && y > 0.35;
    }
    return kind() == ROUND || (kind() == ARCHED && y > 0.25);
}

// What is seen behind the glass or through an opening.
fn inside(origin: vec3<f32>, ray: vec3<f32>) -> vec3<f32> {
    if moving_set() && kind() == LIFT {
        return car(origin, ray);
    }
    if doors() {
        return hall(origin, ray);
    }
    return room(origin, ray);
}

fn sky(ray: vec3<f32>) -> vec3<f32> {
    let height = clamp(ray.y, 0.0, 1.0);
    var color = mix(vec3<f32>(0.55, 0.68, 0.85), vec3<f32>(0.13, 0.27, 0.62), pow(height, 0.6));
    let at = ray.xz / (ray.y + 0.25);
    color = mix(color, vec3<f32>(0.85, 0.87, 0.9), smoothstep(0.45, 0.8, cloudy(at * 2.0)) * smoothstep(0.0, 0.15, ray.y));
    return color;
}

// What the glass mirrors: the sky, and below it the houses across the street.
fn mirrored(ray: vec3<f32>) -> vec3<f32> {
    let across = ray.x / max(abs(ray.z), 0.2) * 3.0;
    let roof = 0.1 + 0.12 * step(0.5, chance(vec2<f32>(floor(across), 3.0))) + 0.05 * grain(vec2<f32>(across * 3.0, 1.0));
    if ray.y > roof {
        return sky(ray);
    }
    if ray.y < -0.25 {
        return vec3<f32>(0.11, 0.1, 0.09);
    }
    let pane = vec2<f32>(across * 1.6, ray.y * 8.0);
    let window = step(0.3, fract(pane.x)) * step(0.35, fract(pane.y));
    let house = mix(vec3<f32>(0.16, 0.085, 0.06), vec3<f32>(0.2, 0.17, 0.13), chance(vec2<f32>(floor(across), 8.0)));
    return mix(house, vec3<f32>(0.08, 0.085, 0.1), window);
}

// The curtains at a place, and whether there is any there. They are tied back
// to each side, the folds drawn together at the tie; a modern window has plain
// straight ones.
fn drapes(at: vec2<f32>) -> vec4<f32> {
    let foot = footing();
    var half = foot.x;
    var top = 0.7;
    switch kind() {
        case 2u: {
            top = 0.75;
        }
        case 3u: {
            top = 0.46;
        }
        case 4u: {
            top = 0.64;
        }
        case 5u: {
            half = 0.55;
            top = 0.55;
        }
        default: {}
    }
    // How far down the window, and how far in from its side.
    let down = clamp((top - at.y) / (top - foot.y), 0.0, 1.0);
    let inward = half - abs(at.x);
    let tied = kind() != MODERN;
    var share = 0.34;
    if tied {
        if down < 0.66 {
            let t = down / 0.66;
            share = mix(0.74, 0.2, t * t * (1.6 - 0.6 * t));
        } else {
            share = mix(0.2, 0.42, sqrt((down - 0.66) / 0.34));
        }
    }
    let width = share * half;
    // Where across the cloth, from the window's side to the hem.
    let across = clamp(inward / width, -0.6, 1.0);
    let pinch = select(0.0, exp(-pow((down - 0.66) * 7.0, 2.0)), tied);
    let band = tied && abs(down - 0.66 - 0.025 * across) < 0.022 && inward < width + 0.008;
    if band {
        return vec4<f32>(vec3<f32>(0.2, 0.055, 0.035) * (0.75 + 0.45 * sin(across * 3.0)), 1.0);
    }
    if inward > width {
        return vec4<f32>(0.0);
    }
    let side = select(0.0, 2.4, at.x > 0.0);
    let wander = grain(vec2<f32>(across * 3.0 + side, down * 2.5));
    let turn = across * 27.0 + side + wander * 2.2;
    // Deep folds with smaller ones between, deepest where they are gathered.
    let fold = sin(turn) * 0.75 + sin(turn * 2.3 + 1.7) * 0.25;
    var light = 0.62 + (0.26 + 0.14 * pinch) * fold;
    // The hem catches the light, and the pelmet shades the head.
    light += 0.16 * smoothstep(0.9, 1.0, across);
    light *= 0.6 + 0.4 * smoothstep(0.0, 0.16, down);
    let weave = 0.9 + 0.2 * grain(at * vec2<f32>(420.0, 130.0));
    return vec4<f32>(vec3<f32>(0.6, 0.47, 0.3) * light * weave, 1.0);
}

// The room behind the glass: curtains at the sides, a floor, a far wall with a
// picture on it and a lamp.
fn room(origin: vec3<f32>, ray: vec3<f32>) -> vec3<f32> {
    // Curtains hang just inside.
    let to_curtain = (-0.3 - origin.z) / ray.z;
    let cloth = drapes((origin + ray * to_curtain).xy);
    if cloth.a > 0.5 {
        return cloth.rgb;
    }
    let half = vec3<f32>(1.3, 1.1, 1.3);
    let middle = vec3<f32>(0.0, 0.0, -1.55);
    let far = (middle + sign(ray) * half - origin) / ray;
    let away = min(far.x, min(far.y, far.z));
    let p = origin + ray * away;
    var color = vec3<f32>(0.2, 0.17, 0.13);
    if away == far.y && ray.y < 0.0 {
        color = vec3<f32>(0.13, 0.07, 0.035) * (0.8 + 0.4 * chance(vec2<f32>(floor(p.x * 8.0), 0.0)));
    } else if away == far.y {
        color = vec3<f32>(0.3, 0.29, 0.26);
    } else if away == far.z {
        if abs(p.x + 0.35) < 0.28 && abs(p.y - 0.15) < 0.2 {
            color = vec3<f32>(0.5, 0.4, 0.2);
            if abs(p.x + 0.35) < 0.24 && abs(p.y - 0.15) < 0.16 {
                color = mix(vec3<f32>(0.05, 0.12, 0.07), vec3<f32>(0.2, 0.3, 0.45), smoothstep(0.08, 0.2, p.y + 0.06 * cloudy(p.xy * 9.0)));
            }
        }
        // A sideboard under it.
        if p.y < -0.55 && abs(p.x + 0.3) < 0.65 {
            color = vec3<f32>(0.07, 0.035, 0.018);
        }
    }
    // Daylight fades inward, and the lamp warms its corner.
    let lamp = vec3<f32>(0.55, -0.12, -2.45);
    let glow = 0.14 / (0.12 + dot(p - lamp, p - lamp));
    color *= 0.25 + 0.55 * smoothstep(-2.8, -0.3, p.z) + vec3<f32>(1.3, 0.85, 0.4) * glow;
    // The lampshade itself.
    let to_lamp = (lamp.z - origin.z) / ray.z;
    let hung = origin + ray * to_lamp - lamp;
    if to_lamp < away && abs(hung.y) < 0.13 && abs(hung.x) < 0.14 - hung.y * 0.35 {
        color = vec3<f32>(1.0, 0.66, 0.3) * (0.8 - hung.y * 1.5);
    }
    if to_lamp < away && abs(hung.x) < 0.012 && hung.y < -0.13 && hung.y > -0.45 {
        color = vec3<f32>(0.05, 0.035, 0.015);
    }
    return color;
}

// How much of the sun reaches a place.
fn sunlit(origin: vec3<f32>, sun: vec3<f32>) -> f32 {
    var lit = 1.0;
    var along = 0.008;
    for (var i = 0; i < 70; i++) {
        let p = origin + sun * along;
        let near = scene(p).away;
        lit = min(lit, 40.0 * near / along);
        along += clamp(near * 0.7, 0.004, 0.08);
        if lit < 0.01 || along > 1.2 {
            break;
        }
    }
    return clamp(lit, 0.0, 1.0);
}

// How open a place is to the light of the whole sky.
fn openness(p: vec3<f32>, normal: vec3<f32>) -> f32 {
    var hidden = 0.0;
    var weight = 1.0;
    for (var i = 1; i <= 5; i++) {
        let step_out = 0.012 * f32(i * i) * 0.6;
        hidden += max(step_out - scene(p + normal * step_out).away, 0.0) * weight / step_out;
        weight *= 0.7;
    }
    return clamp(1.0 - 0.45 * hidden, 0.15, 1.0);
}

struct Surface {
    color: vec3<f32>,
    shine: f32,
};

fn surface(p: vec3<f32>, middle: vec2<f32>, normal: vec3<f32>, stuff: u32) -> Surface {
    let wall = p.xy + middle;
    let colored = view.stage.x >= 2.0;
    let aged = view.stage.x >= 5.0;
    // Which way the brickwork runs across this face.
    var uv = p.xy;
    if abs(normal.x) > 0.7 {
        uv = vec2<f32>(p.z, p.y);
    } else if abs(normal.y) > 0.7 {
        uv = p.xz;
    }
    var out = Surface(vec3<f32>(0.5), 0.02);
    switch stuff {
        case 0u: {
            out.color = vec3<f32>(0.18, 0.072, 0.045);
            if colored {
                var brick = brick_at(uv);
                if normal.z > 0.7 {
                    brick = face_brick(p.xy);
                    // Not the same bricks over again at every window.
                    if brick.y != 77.0 {
                        brick = brick_at(wall);
                    } else {
                        brick.x += middle.x * 7.0 + middle.y * 13.0;
                    }
                }
                let which = chance(brick.xy + 0.5);
                var clay = mix(vec3<f32>(0.3, 0.075, 0.035), vec3<f32>(0.42, 0.15, 0.06), which);
                clay = mix(clay, vec3<f32>(0.11, 0.045, 0.04), step(0.87, chance(brick.xy * 3.7)));
                // Blotches from the kiln, then pits and pale grit.
                clay *= 0.62 + 0.45 * cloudy(uv * 38.0) + 0.32 * turned(uv * 13.0 + brick.xy);
                clay *= 1.0 - 0.55 * dots(uv, 160.0);
                clay *= 1.0 - 0.4 * dots(uv + 7.7, 75.0);
                clay = mix(clay, vec3<f32>(0.45, 0.33, 0.22), 0.6 * dots(uv + 3.3, 240.0));
                var mortar = vec3<f32>(0.42, 0.37, 0.3) * (0.7 + 0.6 * turned(uv * 210.0));
                mortar *= 1.0 - 0.45 * dots(uv + 1.9, 190.0);
                out.color = mix(mortar, clay, smoothstep(0.0, 0.004, brick.z + ragged(uv)));
            }
            if plastered() {
                var coat = vec3<f32>(0.4);
                if colored {
                    let mottle = select(0.2, 0.08, style() == SMOOTH);
                    coat = plaster_colour() * (1.0 - 0.5 * mottle + mottle * cloudy(wall * 2.2)) * (0.95 + 0.1 * turned(uv * 170.0));
                    if style() == ROUGHCAST {
                        // Stones of several colours show in it.
                        coat = mix(coat, vec3<f32>(0.16, 0.13, 0.1), 0.7 * dots(wall, 70.0));
                        coat = mix(coat, vec3<f32>(0.75, 0.72, 0.65), 0.6 * dots(wall + 5.5, 55.0));
                    } else if style() == BLOCKED {
                        coat *= 0.65 + 0.35 * smoothstep(0.004, 0.018, joints(wall));
                    } else if style() == WASHED {
                        // So thin a coat that the brick comes through.
                        coat = mix(out.color, coat, 0.6 + 0.36 * smoothstep(0.35, 0.65, cloudy(wall * 2.6 + 2.0)));
                    }
                    // Arches have a smooth pale surround.
                    if pale_surround(p.y) && shape(p.xy) < 0.24 && normal.z > 0.7 {
                        coat = vec3<f32>(0.66, 0.63, 0.55) * (0.95 + 0.1 * cloudy(wall * 6.0));
                    }
                }
                if aged {
                    // Hair cracks here and there.
                    let crack = 1.0 - smoothstep(0.001, 0.004, abs(cloudy(wall * 1.4 + 40.0) - 0.5));
                    coat *= 1.0 - 0.45 * crack * smoothstep(0.52, 0.66, cloudy(wall * 0.8 + 9.0));
                }
                // Bare patches are only on the face of the wall.
                out.color = mix(coat, out.color, fallen(wall) * step(0.7, normal.z));
                // Oak timbers over the plaster.
                if style() == TIMBERED && timbers(p.xy) < 0.002 {
                    out.color = vec3<f32>(0.09);
                    if colored {
                        let flat_run = abs(abs(p.y) - 1.15) < 0.08 || abs(p.y + 0.91) < 0.06;
                        let run = select(vec2<f32>(wall.x * 90.0, wall.y * 6.0), vec2<f32>(wall.x * 6.0, wall.y * 90.0), flat_run);
                        out.color = mix(vec3<f32>(0.035, 0.018, 0.009), vec3<f32>(0.13, 0.068, 0.032), grain(run + grain(wall * 8.0) * 3.0));
                    }
                }
            }
        }
        case 1u: {
            out.color = vec3<f32>(0.3, 0.3, 0.3);
            if colored {
                out.color = vec3<f32>(0.5, 0.45, 0.35) * (0.78 + 0.35 * cloudy(p.xy * 14.0 + p.z * 9.0));
                out.color *= 0.85 + 0.3 * grain((p.xy + p.z) * 260.0);
                out.shine = 0.04;
            }
        }
        case 2u: {
            out.color = vec3<f32>(0.62, 0.62, 0.62);
            if colored {
                var paint = vec3<f32>(0.74, 0.72, 0.65);
                if doors() {
                    if kind() == PLAIN {
                        paint = vec3<f32>(0.035, 0.04, 0.048);
                    } else if kind() == DOUBLE {
                        paint = vec3<f32>(0.09, 0.045, 0.022);
                    }
                } else if kind() == SASH || kind() == ROUND {
                    paint = vec3<f32>(0.78, 0.79, 0.78);
                } else if kind() == ARCHED {
                    paint = vec3<f32>(0.035, 0.11, 0.075);
                } else if kind() == MODERN {
                    paint = vec3<f32>(0.035, 0.04, 0.048);
                }
                out.color = paint * (0.95 + 0.1 * grain(vec2<f32>(p.x * 60.0, p.y * 420.0)));
                out.shine = 0.25;
            }
        }
        case 4u: {
            out.color = select(vec3<f32>(0.62), vec3<f32>(0.55, 0.36, 0.1), colored);
            out.shine = 0.8;
        }
        case 5u: {
            out.color = select(vec3<f32>(0.4), vec3<f32>(0.05, 0.17, 0.2), colored) * (0.85 + 0.3 * grain(vec2<f32>(p.x * 70.0, p.y * 6.0)));
            out.shine = 0.15;
        }
        case 6u: {
            out.color = vec3<f32>(0.02, 0.02, 0.022);
            out.shine = 0.3;
        }
        case 7u: {
            out.color = vec3<f32>(0.25);
            if colored {
                let rings = grain(vec2<f32>(p.x * 7.0, (p.y + p.z) * 90.0 + grain(p.xy * 9.0) * 4.0));
                out.color = mix(vec3<f32>(0.09, 0.045, 0.02), vec3<f32>(0.24, 0.13, 0.06), rings);
            }
        }
        case 8u: {
            out.color = vec3<f32>(0.4);
            if colored {
                out.color = door_colour(p);
                out.shine = select(0.22, 0.08, kind() == DOUBLE);
            }
        }
        case 9u: {
            out.color = vec3<f32>(0.4, 0.41, 0.42) * (0.92 + 0.16 * grain(vec2<f32>(p.x * 500.0, p.y * 7.0)));
            out.shine = 0.9;
        }
        default: {}
    }
    if !aged {
        return out;
    }
    // Years: soot and damp on the brick, streaks under the sill's ends, moss in
    // the joints near it, paint lifting off the wood low down.
    let foot = footing();
    let below = p.y - foot.y - 0.7;
    let under = smoothstep(-0.8, -0.9, below) * smoothstep(-1.9, -0.9, below);
    let reach = max(foot.z, 0.3);
    let ends = exp(-pow((abs(p.x) - reach + 0.02) * 11.0, 2.0)) + 0.35 * smoothstep(reach, reach - 0.12, abs(p.x));
    let streak = select(under * ends * smoothstep(0.35, 0.75, grain(vec2<f32>(p.x * 45.0, p.y * 3.0))), 0.0, doors());
    if stuff == BRICK || stuff == STONE {
        out.color *= 1.0 - 0.6 * streak;
        out.color *= 1.0 - 0.3 * smoothstep(0.45, 0.8, cloudy(wall * 2.3 + 11.0));
        // Salts bloom pale here and there.
        let oak = plastered() && style() == TIMBERED && timbers(p.xy) < 0.002;
        let salt = select(0.3, 0.0, oak);
        out.color = mix(out.color, vec3<f32>(0.45, 0.42, 0.38), salt * smoothstep(0.66, 0.85, cloudy(wall * 3.7 + 31.0)));
    }
    if stuff == STONE {
        let top = smoothstep(0.5, 0.9, normal.y);
        out.color *= 1.0 - 0.35 * top * cloudy(p.xz * 17.0);
        out.color = mix(out.color, vec3<f32>(0.3, 0.32, 0.18), smoothstep(0.68, 0.8, cloudy(p.xz * 21.0 + p.y * 30.0)) * 0.6);
    }
    if stuff == BRICK && !plastered() && face_brick(p.xy).z < 0.003 {
        let damp = exp(-pow((below + 0.95) * 3.0, 2.0)) * smoothstep(0.5, 0.75, cloudy(p.xy * 7.0));
        out.color = mix(out.color, vec3<f32>(0.06, 0.11, 0.025) * (0.5 + grain(p.xy * 300.0)), damp);
    }
    var new_paint = (doors() && kind() == PLAIN) || (!doors() && kind() == MODERN);
    if moving_set() {
        new_paint = kind() != BARN;
    }
    if ((stuff == PAINT || stuff == DOOR_WOOD) && !new_paint) || stuff == SHUTTER {
        // Lifting worst at the foot, which on a door is near the ground.
        let low = smoothstep(-0.1, -0.68, p.y + select(0.0, 0.3, doors()));
        let lifted = smoothstep(0.79, 0.83, cloudy(p.xy * 32.0) + 0.15 * low);
        out.color *= 1.0 - 0.3 * smoothstep(0.4, 0.8, cloudy(p.xy * 9.0)) * (0.4 + low);
        out.color = mix(out.color, vec3<f32>(0.17, 0.11, 0.065) * (0.6 + 0.8 * grain(vec2<f32>(p.x * 40.0, p.y * 500.0))), lifted);
        out.shine *= 1.0 - lifted;
    }
    return out;
}

fn shade(p: vec3<f32>, ray: vec3<f32>, stuff: u32) -> vec3<f32> {
    let sun = view.light.xyz;
    let full = view.stage.x >= 6.0 && view.stage.y < 0.5;
    if stuff == GLASS {
        let middle = locate(p.xy);
        let q = p - vec3<f32>(middle, 0.0);
        if view.stage.x < 4.0 {
            return select(vec3<f32>(0.09, 0.11, 0.14), vec3<f32>(0.035, 0.06, 0.09), view.stage.x >= 2.0);
        }
        if !doors() && kind() == COTTAGE {
            // Diamonds of glass held in lead.
            let a = abs(fract((q.x + q.y * 0.72) * 6.5) - 0.5);
            let b = abs(fract((q.x - q.y * 0.72) * 6.5) - 0.5);
            if min(a, b) < 0.04 {
                return vec3<f32>(0.11, 0.115, 0.12) * (0.6 + max(sun.z, 0.0));
            }
        }
        // Old glass is never quite flat.
        let wave = vec2<f32>(grain(q.xy * 9.0), grain(q.xy * 9.0 + 40.0)) - 0.5;
        let normal = normalize(vec3<f32>(wave * 0.003 + floor((q.xy + 3.0) * vec2<f32>(2.2, 1.4)) * 0.002 - 0.006, 1.0));
        let shine = 0.09 + 0.91 * pow(1.0 - clamp(-dot(ray, normal), 0.0, 1.0), 5.0);
        let back = reflect(ray, normal);
        var color = mix(inside(q, ray), mirrored(back), shine + 0.08);
        color += vec3<f32>(8.0, 7.0, 5.5) * pow(max(dot(back, sun), 0.0), 900.0);
        if view.stage.x >= 5.0 {
            // Dirt gathered in the corners of each pane.
            let edge = smoothstep(0.55, 0.64, abs(q.y)) + smoothstep(0.36, 0.44, abs(q.x));
            color = mix(color, vec3<f32>(0.16, 0.14, 0.11), 0.35 * clamp(edge, 0.0, 1.0) * cloudy(q.xy * 25.0));
        }
        if full {
            color *= 0.55 + 0.45 * sunlit(p + vec3<f32>(0.0, 0.0, 0.006), sun);
        }
        return color;
    }
    if stuff == LAMP {
        locate(p.xy);
        return lamp_colour();
    }
    let normal = facing(p);
    let middle = locate(p.xy);
    var on = p - vec3<f32>(middle, 0.0);
    // Paint weathers with the part it is on, so look once more to know where on
    // a moved part this is.
    let moves = stuff == PAINT || stuff == BRASS || stuff == DOOR_WOOD || stuff == STEEL || stuff == IRON || stuff == METAL;
    if moves && openness_of_window() > 0.0 {
        scene(p);
        on = part_at;
    }
    let what = surface(on, middle, normal, stuff);
    let lifted = p + normal * 0.006;
    var bumped = normal;
    if (stuff == BRICK || stuff == STONE) && view.stage.x >= 3.0 {
        bumped = roughened(p, normal);
    }
    var direct = max(dot(bumped, sun), 0.0);
    var open = 1.0;
    if full {
        coarse = true;
        if direct > 0.0 {
            direct *= sunlit(lifted, sun);
        }
        open = openness(p, normal);
        coarse = false;
    }
    if stuff == METAL {
        return metal(on, normal, ray, direct, open);
    }
    let sky_light = mix(vec3<f32>(0.16, 0.13, 0.1), vec3<f32>(0.3, 0.42, 0.62), bumped.y * 0.5 + 0.5);
    var color = what.color * (vec3<f32>(1.5, 1.35, 1.12) * direct + sky_light * open * 1.15);
    if view.stage.x >= 4.0 {
        let half = normalize(sun - ray);
        color += vec3<f32>(1.0, 0.93, 0.8) * what.shine * direct * pow(max(dot(normal, half), 0.0), 60.0);
    }
    return color;
}

fn trace(ray: vec3<f32>) -> vec3<f32> {
    let eye = view.eye.xyz;
    // Nothing stands further out from the wall than this, open windows
    // included.
    let all_open = view.open[0] + view.open[1];
    var out = select(select(0.12, 0.26, doors()), 0.36, any(all_open > vec4<f32>(0.0)));
    if moving_set() {
        out = 0.36;
    }
    var along = max((out - eye.z) / min(ray.z, -0.01), 0.0);
    // What open glass mirrors on the way, and how much still comes through.
    var veil = vec3<f32>(0.0);
    var through = 1.0;
    for (var i = 0; i < 220; i++) {
        let p = eye + ray * along;
        // Gone in through an open window.
        // Nothing swings back further than this.
        if p.z < select(-0.45, -1.25, doors()) {
            let middle = locate(p.xy);
            let q = p - vec3<f32>(middle, 0.0);
            if shape(q.xy) < 0.1 {
                let at_window = q + ray * ((-0.2 - q.z) / ray.z);
                return veil + through * inside(at_window, ray);
            }
            break;
        }
        let hit = scene(p);
        if hit.away < 0.0004 * along {
            // The sides of the opening end just behind the frame: further back
            // is the room.
            if hit.stuff == BRICK && p.z < -0.22 {
                let middle = locate(p.xy);
                let q = p - vec3<f32>(middle, 0.0);
                if shape(q.xy) < 0.1 {
                    return veil + through * inside(q + ray * ((-0.2 - q.z) / ray.z), ray);
                }
            }
            if hit.stuff == GLASS && pane_swung {
                if !doors() && kind() == COTTAGE && leaded(part_at.xy) {
                    return veil + through * vec3<f32>(0.1, 0.105, 0.11);
                }
                let facing_way = dot(ray, pane_normal);
                let shine = 0.17 + 0.83 * pow(1.0 - clamp(abs(facing_way), 0.0, 1.0), 5.0);
                let back = reflect(ray, pane_normal * select(1.0, -1.0, facing_way > 0.0));
                veil += through * shine * mirrored(back);
                through *= 1.0 - shine;
                // On past the pane.
                along += 0.008 / max(abs(facing_way), 0.15);
                continue;
            }
            return veil + through * shade(p, ray, hit.stuff);
        }
        // The relief's edges are steep, so steps are taken short of it.
        along += hit.away * 0.55;
        if along > 60.0 {
            break;
        }
    }
    return veil + through * sky(ray);
}

// Whether a place on a leaded light is lead.
fn leaded(at: vec2<f32>) -> bool {
    let a = abs(fract((at.x + at.y * 0.72) * 6.5) - 0.5);
    let b = abs(fract((at.x - at.y * 0.72) * 6.5) - 0.5);
    return min(a, b) < 0.04;
}

@vertex
fn window_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn window_fragment(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    // Needed before the first place is looked at.
    as_door = view.up.w > 0.5;
    let size = vec2<f32>(view.light.w, view.eye.w);
    var color = vec3<f32>(0.0);
    // Four looks through each pixel, so edges are smooth; one while moving.
    let looks = select(4, 1, view.stage.y > 0.5);
    for (var i = 0; i < looks; i++) {
        var within = vec2<f32>(f32(i % 2), f32(i / 2)) * 0.5 - 0.25;
        if looks == 1 {
            within = vec2<f32>(0.0);
        }
        let at = (pixel.xy + within) / size * 2.0 - 1.0;
        let ray = normalize(view.forward.xyz + view.right.xyz * at.x - view.up.xyz * at.y);
        let seen = trace(ray);
        // Bright light rolls off instead of clipping.
        color += seen / (1.0 + seen * 0.22) * 1.12;
    }
    return vec4<f32>(color / f32(looks), 1.0);
}
