// SPDX-License-Identifier: GPL-3.0-or-later
// A cottage of one room with no roof yet, its windows and doors the ones
// designed in the building study. This follows that study's three programs in
// one. A unit is a metre; the ground is at y = 0 and the front faces +z.

struct House {
    // Each opening: where along its wall, which wall, which design, and 1 for
    // a door or 0 for a window.
    openings: array<vec4<f32>, 6>,
    // How far open each is, 0 to 1.
    open: array<vec4<f32>, 2>,
};

@group(0) @binding(1) var<uniform> house: House;

const OPENINGS: u32 = 6u;
// Half the outside width and depth: whole bricks.
const HALF_WIDTH: f32 = 2.844;
const HALF_DEPTH: f32 = 2.133;
const HEIGHT: f32 = 2.61;
const THICK: f32 = 0.25;
// How high the middles of windows and doors stand: whole courses, so that the
// brick joints meet from one opening to the next.
const WINDOW_AT: f32 = 1.392;
const DOOR_AT: f32 = 1.044;

const COPING: u32 = 40u;
const GROUND: u32 = 41u;
const BOARDS: u32 = 42u;

// Of the wall part last found: which wall it is on.
var<private> on_wall: u32;

// The way a wall faces, and along it from left to right seen from outside.
fn outward(wall: u32) -> vec3<f32> {
    switch wall {
        case 0u: {
            return vec3<f32>(0.0, 0.0, 1.0);
        }
        case 1u: {
            return vec3<f32>(1.0, 0.0, 0.0);
        }
        case 2u: {
            return vec3<f32>(0.0, 0.0, -1.0);
        }
        default: {
            return vec3<f32>(-1.0, 0.0, 0.0);
        }
    }
}

fn along_wall(wall: u32) -> vec3<f32> {
    let n = outward(wall);
    return vec3<f32>(n.z, 0.0, -n.x);
}

// How far out a wall's face stands from the middle, and half its length.
fn measure(wall: u32) -> vec2<f32> {
    if wall == 0u || wall == 2u {
        return vec2<f32>(HALF_DEPTH, HALF_WIDTH);
    }
    return vec2<f32>(HALF_WIDTH, HALF_DEPTH);
}

// The opening on a wall nearest a place along it, and how far from there to
// where the next one's share begins.
fn nearest_opening(wall: u32, s: f32) -> vec2<f32> {
    var best = 0u;
    var near = 1.0e3;
    var next = 1.0e3;
    for (var i = 0u; i < OPENINGS; i++) {
        if u32(house.openings[i].y) != wall {
            continue;
        }
        let away = abs(s - house.openings[i].x);
        if away < near {
            next = near;
            near = away;
            best = i;
        } else {
            next = min(next, away);
        }
    }
    return vec2<f32>(f32(best), 0.5 * (next - near));
}

// Sets up the study's windows and doors to be this opening, and says where the
// place is as that opening sees it.
fn enter(which: u32, p: vec3<f32>) -> vec3<f32> {
    let opening = house.openings[which];
    let wall = u32(opening.y);
    let door = opening.w > 0.5;
    shown = u32(opening.z);
    as_door = door;
    far_open = house.open[which / 4u][which % 4u];
    let middle = vec2<f32>(opening.x, select(WINDOW_AT, DOOR_AT, door));
    // Each wall has its own run of bricks and patches.
    offset = middle + vec2<f32>(f32(wall) * 11.376, 0.0);
    return vec3<f32>(
        dot(p, along_wall(wall)) - middle.x,
        p.y - middle.y,
        dot(p, outward(wall)) - measure(wall).x,
    );
}

fn wall_hit(wall: u32, p: vec3<f32>) -> Hit {
    let size = measure(wall);
    let s = dot(p, along_wall(wall));
    let z = dot(p, outward(wall)) - size.x;
    // Nothing of a wall, open doors and windows included, is outside this.
    let bound = box_of(vec3<f32>(s, p.y, z), vec3<f32>(0.0, 1.35, -0.35), vec3<f32>(size.y + 0.08, 1.45, 0.95), 0.0);
    // For shadows a rough distance passes for a near miss, so it is only given
    // from well off.
    if bound > select(0.06, 0.4, coarse) {
        return Hit(bound, BRICK);
    }
    let found = nearest_opening(wall, s);
    let which = u32(found.x);
    let local = enter(which, p);
    bounded = true;
    wall_cut = max(-z - THICK, max(abs(s) - size.y, p.y - HEIGHT));
    var hit = one_window(local);
    bounded = false;
    // No step goes far past where the next opening's share begins.
    hit.away = min(hit.away, found.y + 0.12);
    // The stone along the top, where the roof will sit.
    let coping = box_of(vec3<f32>(s, p.y, z), vec3<f32>(0.0, HEIGHT + 0.035, -0.11), vec3<f32>(size.y + 0.05, 0.035, 0.18), 0.008);
    return nearer(hit, coping, COPING);
}

fn house_scene(p: vec3<f32>) -> Hit {
    var hit = Hit(p.y, GROUND);
    let floor_slab = box_of(p, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(HALF_WIDTH - 0.2, 0.03, HALF_DEPTH - 0.2), 0.0);
    hit = nearer(hit, floor_slab, BOARDS);
    for (var wall = 0u; wall < 4u; wall++) {
        let found = wall_hit(wall, p);
        if found.away < hit.away {
            hit = found;
            on_wall = wall;
        }
    }
    let piece = furnishings(p);
    return nearer(hit, piece.away, piece.stuff);
}

fn house_facing(p: vec3<f32>) -> vec3<f32> {
    let e = 0.0012;
    let a = vec3<f32>(1.0, -1.0, -1.0);
    let b = vec3<f32>(-1.0, -1.0, 1.0);
    let c = vec3<f32>(-1.0, 1.0, -1.0);
    let d = vec3<f32>(1.0, 1.0, 1.0);
    return normalize(a * house_scene(p + a * e).away + b * house_scene(p + b * e).away + c * house_scene(p + c * e).away + d * house_scene(p + d * e).away);
}

fn house_sunlit(origin: vec3<f32>, sun: vec3<f32>) -> f32 {
    var lit = 1.0;
    var along = 0.01;
    for (var i = 0; i < 90; i++) {
        let p = origin + sun * along;
        let near = house_scene(p).away;
        lit = min(lit, 24.0 * near / along);
        along += clamp(near * 0.7, 0.008, 0.22);
        if lit < 0.01 || along > 7.0 || p.y > HEIGHT + 0.3 {
            break;
        }
    }
    return clamp(lit, 0.0, 1.0);
}

fn house_openness(p: vec3<f32>, normal: vec3<f32>) -> f32 {
    var hidden = 0.0;
    var weight = 1.0;
    for (var i = 1; i <= 5; i++) {
        let out = 0.012 * f32(i * i) * 0.7;
        hidden += max(out - house_scene(p + normal * out).away, 0.0) * weight / out;
        weight *= 0.7;
    }
    return clamp(1.0 - 0.45 * hidden, 0.2, 1.0);
}

// Paving round about, and boards within.
fn ground_colour(p: vec3<f32>, stuff: u32) -> vec3<f32> {
    if view.stage.x < 2.0 {
        return vec3<f32>(0.3);
    }
    if stuff == BOARDS {
        let row = floor(p.z / 0.15);
        let run = p.x + chance(vec2<f32>(row, 1.0)) * 1.3;
        let lines = grain(vec2<f32>(p.x * 3.0 + grain(p.xz * 2.0) * 3.0, p.z * 90.0));
        let wood = mix(vec3<f32>(0.19, 0.095, 0.038), vec3<f32>(0.37, 0.21, 0.095), lines) * (0.75 + 0.5 * chance(vec2<f32>(floor(run / 1.3), row)));
        let gap = min(min(fract(p.z / 0.15), 1.0 - fract(p.z / 0.15)) * 0.15, min(fract(run / 1.3), 1.0 - fract(run / 1.3)) * 1.3);
        return wood * (0.35 + 0.65 * smoothstep(0.0, 0.004, gap));
    }
    // A path of flags to the front door, and grass.
    if abs(p.x) < 0.75 && p.z > 0.0 {
        let cell = floor(p.xz / 0.5);
        let edge = min(fract(p.xz / 0.5), 1.0 - fract(p.xz / 0.5)) * 0.5;
        let stone = vec3<f32>(0.3, 0.27, 0.23) * (0.75 + 0.4 * chance(cell) + 0.3 * cloudy(p.xz * 11.0));
        return mix(vec3<f32>(0.07, 0.09, 0.03), stone, smoothstep(0.004, 0.014, min(edge.x, edge.y)));
    }
    return mix(vec3<f32>(0.035, 0.085, 0.016), vec3<f32>(0.13, 0.23, 0.045), cloudy(p.xz * 2.3) * 0.6 + grain(p.xz * 45.0) * 0.4);
}

fn house_shade(p: vec3<f32>, ray: vec3<f32>, stuff: u32) -> vec3<f32> {
    let sun = view.light.xyz;
    let full = view.stage.x >= 6.0 && view.stage.y < 0.5;
    let normal = house_facing(p);
    // Look once more, to know the wall; then at that wall alone, for where on a
    // moved part this is, since the walls looked at after it leave their own.
    house_scene(p);
    let wall = on_wall;
    wall_hit(wall, p);
    let moved_to = part_at;
    var color_here = vec3<f32>(0.0);
    var shine = 0.0;
    var bumped = normal;
    var local = vec3<f32>(0.0);
    var local_normal = vec3<f32>(0.0);
    if stuff >= FURNITURE {
        // Look at the furniture alone, to know which piece this is part of.
        furnishings(p);
        let turn = vec3<f32>(on_piece.x, 0.0, on_piece.y);
        let on = spun(p - vec3<f32>(piece_at.x, BOARDS_TOP, piece_at.y), turn.x);
        let what = piece_surface(on, spun(normal, turn.x), stuff - FURNITURE);
        color_here = what.color;
        shine = what.shine;
    } else if stuff == GROUND || stuff == BOARDS {
        color_here = ground_colour(p, stuff);
        shine = select(0.0, 0.1, stuff == BOARDS);
    } else {
        let found = nearest_opening(wall, dot(p, along_wall(wall)));
        local = enter(u32(found.x), p);
        local_normal = vec3<f32>(dot(normal, along_wall(wall)), normal.y, dot(normal, outward(wall)));
        var on = local;
        let moves = stuff == PAINT || stuff == BRASS || stuff == DOOR_WOOD || stuff == STEEL || stuff == IRON;
        if moves && far_open > 0.0 {
            on = moved_to;
        }
        let what = surface(on, offset, local_normal, select(stuff, STONE, stuff == COPING));
        color_here = what.color;
        shine = what.shine;
        // The inside of the walls is painted, whatever the outside is.
        let z = dot(p, outward(wall)) - measure(wall).x;
        if stuff == BRICK && z < -THICK + 0.004 && view.stage.x >= 2.0 {
            color_here = vec3<f32>(0.7, 0.66, 0.56) * (0.92 + 0.14 * cloudy(local.xy * 3.0)) * (0.96 + 0.08 * turned(local.xy * 60.0));
            shine = 0.02;
        } else if (stuff == BRICK || stuff == COPING) && view.stage.x >= 3.0 {
            let rough = roughened(local, local_normal);
            bumped = normalize(along_wall(wall) * rough.x + vec3<f32>(0.0, rough.y, 0.0) + outward(wall) * rough.z);
        }
    }
    let lifted = p + normal * 0.007;
    var direct = max(dot(bumped, sun), 0.0);
    var open = 1.0;
    if full {
        coarse = true;
        clear_glass = true;
        if direct > 0.0 {
            direct *= house_sunlit(lifted, sun);
        }
        open = house_openness(p, normal);
        coarse = false;
        clear_glass = false;
    }
    let sky_light = mix(vec3<f32>(0.18, 0.15, 0.11), vec3<f32>(0.3, 0.42, 0.62), bumped.y * 0.5 + 0.5);
    var color = color_here * (vec3<f32>(1.5, 1.35, 1.12) * direct + sky_light * open * 1.15);
    if view.stage.x >= 4.0 {
        let half = normalize(sun - ray);
        color += vec3<f32>(1.0, 0.93, 0.8) * shine * direct * pow(max(dot(normal, half), 0.0), 60.0);
    }
    return color;
}

fn house_trace(ray: vec3<f32>) -> vec3<f32> {
    let eye = view.eye.xyz;
    var along = 0.0;
    // What the glass mirrors on the way, and how much still comes through.
    var veil = vec3<f32>(0.0);
    var through = 1.0;
    for (var i = 0; i < 300; i++) {
        let p = eye + ray * along;
        let hit = house_scene(p);
        if hit.away < 0.0004 * along {
            if hit.stuff == GLASS {
                let wall = on_wall;
                wall_hit(wall, p);
                let n = outward(wall);
                let facing_way = dot(ray, vec3<f32>(dot(n, vec3<f32>(1.0, 0.0, 0.0)), 0.0, n.z));
                let local_pane = part_at;
                if !as_door && kind() == COTTAGE && leaded(local_pane.xy) {
                    return veil + through * vec3<f32>(0.1, 0.105, 0.11);
                }
                // The pane's own facing, turned with its wall.
                let pane = along_wall(wall) * pane_normal.x + vec3<f32>(0.0, pane_normal.y, 0.0) + n * pane_normal.z;
                let steep = select(facing_way, dot(ray, pane), pane_swung);
                let shine = 0.08 + 0.8 * pow(1.0 - clamp(abs(steep), 0.0, 1.0), 5.0);
                if view.stage.x >= 4.0 {
                    let flat_normal = select(n, pane, pane_swung);
                    veil += through * shine * sky(reflect(ray, flat_normal * select(1.0, -1.0, dot(ray, flat_normal) > 0.0)));
                    through *= (1.0 - shine) * 0.9;
                } else {
                    through *= 0.7;
                }
                // On past the pane.
                along += 0.008 / max(abs(steep), 0.15);
                continue;
            }
            var color = house_shade(p, ray, hit.stuff);
            color = mix(color, sky(vec3<f32>(ray.x, 0.02, ray.z)), smoothstep(14.0, 45.0, along));
            return veil + through * color;
        }
        // The relief's edges are steep, so steps are taken short of it.
        along += hit.away * 0.6;
        if along > 60.0 {
            break;
        }
    }
    if ray.y < 0.0 {
        return veil + through * sky(vec3<f32>(ray.x, 0.02, ray.z));
    }
    return veil + through * sky(ray);
}

@fragment
fn house_fragment(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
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
        let seen = house_trace(ray);
        color += seen / (1.0 + seen * 0.22) * 1.12;
    }
    return vec4<f32>(color / f32(looks), 1.0);
}
