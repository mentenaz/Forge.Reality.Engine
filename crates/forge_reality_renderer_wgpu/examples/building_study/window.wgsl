// SPDX-License-Identifier: GPL-3.0-or-later
// A window in a brick wall, one of several kinds, traced through shapes described by how far off
// they are. A unit is about a metre. The wall faces +z.

struct Uniforms {
    // The eye, and in w the height of the picture in pixels.
    eye: vec4<f32>,
    // Where the screen points, scaled so that its edges are at -1 and 1.
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // Toward the sun; w is the width of the picture in pixels.
    light: vec4<f32>,
    // How much detail, 1 to 6, whether to draw quickly, as while moving, and
    // which kind of window.
    stage: vec4<f32>,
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
// Set while looking for shadows, which need no fine detail.
var<private> coarse: bool;

fn kind() -> u32 {
    return shown;
}

// Picks the window a place on the wall belongs to, and says where its middle
// is. With all of them shown there are two rows of three.
fn locate(q: vec2<f32>) -> vec2<f32> {
    let asked = u32(view.stage.z);
    if asked != ALL {
        shown = asked;
        return vec2<f32>(0.0);
    }
    let column = clamp(floor(q.x / (2.0 * CELL.x) + 1.5), 0.0, 2.0);
    let lower = q.y < 0.0;
    shown = u32(column) + select(0u, 3u, lower);
    return vec2<f32>((column - 1.0) * 2.0 * CELL.x, select(CELL.y, -CELL.y, lower));
}

fn rect(q: vec2<f32>, half: vec2<f32>) -> f32 {
    let d = abs(q) - half;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
}

// How far a place on the wall is outside the window's outline.
fn shape(q: vec2<f32>) -> f32 {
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
    if kind() == ARCHED && q.y > 0.25 {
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

// The frame, what opens in it and the bars across the glass.
fn joinery(p: vec3<f32>, deep: bool) -> Hit {
    let round = select(0.001, 0.006, deep);
    let outline = shape(p.xy);
    let width = select(0.06, 0.035, kind() == MODERN);
    var hit = Hit(slab(max(outline, -(outline + width)), p.z, -0.16, 0.04), PAINT);
    let side = vec3<f32>(abs(p.x) - 0.234, p.y, p.z);
    switch kind() {
        case 0u: {
            // The upright in the middle, the bar below the top lights, and two
            // casements with a bar each.
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.0, -0.155), vec3<f32>(0.028, 0.64, 0.035), round), PAINT);
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.3, -0.152), vec3<f32>(0.44, 0.026, 0.037), round), PAINT);
            let lower = box_of(side, vec3<f32>(0.0, -0.183, -0.165), vec3<f32>(0.206, 0.457, 0.025), round);
            let pane = box_of(side, vec3<f32>(0.0, -0.183, -0.165), vec3<f32>(0.165, 0.416, 0.2), 0.0);
            hit = nearer(hit, max(lower, -pane), PAINT);
            hit = nearer(hit, box_of(side, vec3<f32>(0.0, -0.183, -0.168), vec3<f32>(0.17, 0.009, 0.014), 0.003), PAINT);
            hit = nearer(hit, box_of(side, vec3<f32>(0.0, 0.47, -0.168), vec3<f32>(0.009, 0.17, 0.014), 0.003), PAINT);
            if deep {
                hit = nearer(hit, box_of(side, vec3<f32>(-0.185, -0.11, -0.13), vec3<f32>(0.008, 0.045, 0.008), 0.007), BRASS);
            }
        }
        case 1u: {
            // Two sashes that slide past each other, six panes each.
            for (var i = 0; i < 2; i++) {
                let middle = select(-0.32, 0.31, i == 0);
                let back = select(-0.165, -0.14, i == 0 && deep);
                let q = p.xy - vec2<f32>(0.0, middle);
                let sash = rect(q, vec2<f32>(0.445, 0.33));
                hit = nearer(hit, slab(max(sash, -(sash + 0.045)), p.z, back, 0.018), PAINT);
                let bars = min(abs(abs(q.x) - 0.135), abs(q.y)) - 0.008;
                hit = nearer(hit, slab(max(bars, sash), p.z, back, 0.012), PAINT);
            }
            if deep {
                hit = nearer(hit, box_of(p, vec3<f32>(0.0, -0.02, -0.115), vec3<f32>(0.04, 0.012, 0.012), 0.007), BRASS);
            }
        }
        case 2u: {
            // A fanlight of spokes over two tall casements.
            let q = p.xy - vec2<f32>(0.0, 0.25);
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.25, -0.155), vec3<f32>(0.47, 0.03, 0.035), round), PAINT);
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, -0.22, -0.155), vec3<f32>(0.028, 0.46, 0.035), round), PAINT);
            var spokes = abs(length(q) - 0.2) - 0.012;
            spokes = min(spokes, line(q, vec2<f32>(0.0, 0.2), vec2<f32>(0.0, 0.46)) - 0.01);
            spokes = min(spokes, line(vec2<f32>(abs(q.x), q.y), vec2<f32>(0.141, 0.141), vec2<f32>(0.33, 0.33)) - 0.01);
            hit = nearer(hit, slab(max(spokes, -q.y), p.z, -0.165, 0.016), PAINT);
            let casement = rect(vec2<f32>(side.x, p.y + 0.22), vec2<f32>(0.206, 0.43));
            hit = nearer(hit, slab(max(casement, -(casement + 0.04)), p.z, -0.165, 0.022), PAINT);
            let bars = max(min(abs(p.y + 0.08), abs(p.y + 0.36)) - 0.008, casement);
            hit = nearer(hit, slab(bars, p.z, -0.168, 0.012), PAINT);
            if deep {
                hit = nearer(hit, box_of(side, vec3<f32>(-0.185, -0.22, -0.13), vec3<f32>(0.008, 0.045, 0.008), 0.007), BRASS);
            }
        }
        case 3u: {
            // Two small leaded casements, and plank shutters folded back.
            hit = nearer(hit, box_of(p, vec3<f32>(0.0, 0.0, -0.155), vec3<f32>(0.025, 0.4, 0.035), round), PAINT);
            let casement = rect(vec2<f32>(abs(p.x) - 0.195, p.y), vec2<f32>(0.172, 0.4));
            hit = nearer(hit, slab(max(casement, -(casement + 0.035)), p.z, -0.165, 0.022), PAINT);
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
            // Slim metal, one wide light and one narrow.
            hit = nearer(hit, box_of(p, vec3<f32>(0.3, 0.0, -0.155), vec3<f32>(0.018, 0.62, 0.035), 0.002), PAINT);
            let opening = rect(p.xy - vec2<f32>(0.56, 0.0), vec2<f32>(0.228, 0.605));
            hit = nearer(hit, slab(max(opening, -(opening + 0.025)), p.z, -0.15, 0.02), PAINT);
            if deep {
                hit = nearer(hit, box_of(p, vec3<f32>(0.355, -0.05, -0.12), vec3<f32>(0.007, 0.07, 0.008), 0.003), IRON);
            }
        }
        default: {
            // A round light quartered, with a ring in the middle.
            var bars = min(abs(p.x), abs(p.y)) - 0.016;
            bars = max(bars, 0.2 - length(p.xy));
            bars = min(bars, abs(length(p.xy) - 0.2) - 0.018);
            hit = nearer(hit, slab(max(bars, outline + width), p.z, -0.16, 0.025), PAINT);
        }
    }
    return hit;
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
        if (kind() == ROUND || (kind() == ARCHED && p.y > 0.25)) && ring < 0.24 {
            face += 0.012;
        }
    }
    // Away from the window there is only wall, and how far off the window is.
    let window = box_of(p, vec3<f32>(0.0, 0.0, -0.1), vec3<f32>(0.98, 1.02, 0.22), 0.0);
    if window > 0.04 {
        return Hit(min(p.z - face, window), BRICK);
    }
    // The wall, with the opening cut out of it, down behind the sill.
    let foot = footing();
    var opening = shape(p.xy);
    if foot.z > 0.0 {
        opening = min(opening, rect(p.xy - vec2<f32>(0.0, foot.y), vec2<f32>(foot.x, 0.08)));
    }
    var reveal = 0.0;
    if deep && p.z < 0.01 && p.z > -0.2 && abs(opening) < 0.04 {
        reveal = relief(vec2<f32>(p.z, p.y));
    }
    var hit = Hit(max(p.z - face, -opening - reveal), BRICK);
    // Behind the frame the opening goes on into the room.
    if p.z < -0.21 && opening < 0.02 {
        hit.away = max(hit.away, 0.01);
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
    // The glass.
    hit = nearer(hit, slab(shape(p.xy) + 0.03, p.z, GLASS_AT, 0.002), GLASS);
    return hit;
}

fn facing(p: vec3<f32>) -> vec3<f32> {
    let e = 0.0012;
    let a = vec3<f32>(1.0, -1.0, -1.0);
    let b = vec3<f32>(-1.0, -1.0, 1.0);
    let c = vec3<f32>(-1.0, 1.0, -1.0);
    let d = vec3<f32>(1.0, 1.0, 1.0);
    return normalize(a * scene(p + a * e).away + b * scene(p + b * e).away + c * scene(p + c * e).away + d * scene(p + d * e).away);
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
                if kind() == SASH || kind() == ROUND {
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
    let streak = under * ends * smoothstep(0.35, 0.75, grain(vec2<f32>(p.x * 45.0, p.y * 3.0)));
    if stuff == BRICK || stuff == STONE {
        out.color *= 1.0 - 0.6 * streak;
        out.color *= 1.0 - 0.3 * smoothstep(0.45, 0.8, cloudy(wall * 2.3 + 11.0));
        // Salts bloom pale here and there.
        out.color = mix(out.color, vec3<f32>(0.45, 0.42, 0.38), 0.3 * smoothstep(0.66, 0.85, cloudy(wall * 3.7 + 31.0)));
    }
    if stuff == STONE {
        let top = smoothstep(0.5, 0.9, normal.y);
        out.color *= 1.0 - 0.35 * top * cloudy(p.xz * 17.0);
        out.color = mix(out.color, vec3<f32>(0.3, 0.32, 0.18), smoothstep(0.68, 0.8, cloudy(p.xz * 21.0 + p.y * 30.0)) * 0.6);
    }
    if stuff == BRICK && face_brick(p.xy).z < 0.003 {
        let damp = exp(-pow((below + 0.95) * 3.0, 2.0)) * smoothstep(0.5, 0.75, cloudy(p.xy * 7.0));
        out.color = mix(out.color, vec3<f32>(0.06, 0.11, 0.025) * (0.5 + grain(p.xy * 300.0)), damp);
    }
    if (stuff == PAINT && kind() != MODERN) || stuff == SHUTTER {
        let low = smoothstep(-0.1, -0.68, p.y);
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
        if kind() == COTTAGE {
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
        var color = mix(room(q, ray), mirrored(back), shine + 0.08);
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
    let normal = facing(p);
    let middle = locate(p.xy);
    let what = surface(p - vec3<f32>(middle, 0.0), middle, normal, stuff);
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
    // Nothing stands further out from the wall than this.
    var along = max((0.12 - eye.z) / min(ray.z, -0.01), 0.0);
    for (var i = 0; i < 180; i++) {
        let p = eye + ray * along;
        let hit = scene(p);
        if hit.away < 0.0004 * along {
            return shade(p, ray, hit.stuff);
        }
        // The relief's edges are steep, so steps are taken short of it.
        along += hit.away * 0.55;
        if along > 60.0 || p.z < -0.5 {
            break;
        }
    }
    return sky(ray);
}

@vertex
fn window_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn window_fragment(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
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
