// SPDX-License-Identifier: GPL-3.0-or-later
//! The big house itself: floors, walls with their windows and doorways, doors,
//! ceiling, porch and gable ends.

use crate::plan::{
    DOOR_HIGH, DOORS, Door, FITTINGS, Fill, GARAGE, HEIGHT, HOUSE, Hole, OUTER, PORCH, RISE, ROOMS,
    STEPS, Swing, WALLS, Wall, rise_at,
};
use crate::shapes::{Builder, V, stuff};

pub const OAK: V = [0.3, 0.17, 0.07];
pub const DARK_OAK: V = [0.13, 0.06, 0.025];
pub const CREAM: V = [0.62, 0.58, 0.47];
pub const STONE: V = [0.42, 0.39, 0.33];
const FRAME: V = [0.72, 0.7, 0.66];
const GLASS: V = [0.55, 0.65, 0.72];
const BRASS: V = [0.5, 0.36, 0.1];
const GARAGE_DOOR: V = [0.34, 0.37, 0.4];
/// How steep the roofs are, in degrees, as their tiles are laid.
pub const PITCH: f32 = 35.0;
/// How far the roof reaches past the walls.
pub const EAVES_OUT: f32 = 0.35;

/// Builds, then lifts what was built.
pub fn raised(b: &mut Builder, rise: f32, build: impl FnOnce(&mut Builder)) {
    let (solid, glass) = (b.solid.len(), b.glass.len());
    build(b);
    let (new_solid, new_glass) = (&mut b.solid[solid..], &mut b.glass[glass..]);
    for vertex in new_solid.iter_mut().chain(new_glass) {
        vertex.position[1] += rise;
    }
}

/// The stone the house stands on, round under its outer walls.
fn base(b: &mut Builder) {
    let [left, right, back, front] = HOUSE;
    // A touch proud of the walls, but for the side the garage is against.
    let (l, k, f) = (left - 0.04, back - 0.04, front + 0.04);
    for sides in [
        [l, right, front - OUTER, f],
        [l, right, k, back + OUTER],
        [l, left + OUTER, back + OUTER, front - OUTER],
        [right - OUTER, right, back + OUTER, front - OUTER],
    ] {
        slab(b, sides, [0.0, RISE], 0.015, stuff::STONE, STONE);
    }
}

/// A box from its sides, and from a bottom to a top.
pub fn slab(
    b: &mut Builder,
    [left, right, back, front]: [f32; 4],
    [low, high]: [f32; 2],
    round: f32,
    look: u32,
    color: V,
) {
    b.block(
        [
            (left + right) / 2.0,
            (low + high) / 2.0,
            (back + front) / 2.0,
        ],
        [
            (right - left) / 2.0,
            (high - low) / 2.0,
            (front - back) / 2.0,
        ],
        round,
        look,
        color,
    );
}

/// A piece of a wall, from one place along it to another.
fn piece(b: &mut Builder, wall: &Wall, [from, to]: [f32; 2], height: [f32; 2]) {
    if to - from < 0.001 || height[1] - height[0] < 0.001 {
        return;
    }
    let (near, far) = (wall.at - wall.thick / 2.0, wall.at + wall.thick / 2.0);
    let sides = if wall.along_x {
        [from, to, near, far]
    } else {
        [near, far, from, to]
    };
    slab(b, sides, height, 0.0, stuff::WALL, [1.0; 3]);
}

/// A bar in a wall, given along it, up it and through it.
fn bar(b: &mut Builder, wall: &Wall, along: [f32; 2], height: [f32; 2], thick: f32, color: V) {
    let (near, far) = (wall.at - thick / 2.0, wall.at + thick / 2.0);
    let sides = if wall.along_x {
        [along[0], along[1], near, far]
    } else {
        [near, far, along[0], along[1]]
    };
    slab(b, sides, height, 0.006, stuff::SHINY, color);
}

/// The frame, sill, bars and glass of a window.
fn window(b: &mut Builder, wall: &Wall, hole: &Hole) {
    let (left, right) = (hole.at - hole.half, hole.at + hole.half);
    let (low, high) = (hole.low, hole.high);
    let deep = wall.thick * 0.6;
    for x in [left, right - 0.05] {
        bar(b, wall, [x, x + 0.05], [low, high], deep, FRAME);
    }
    for y in [low, high - 0.05] {
        bar(b, wall, [left, right], [y, y + 0.05], deep, FRAME);
    }
    // Lights about two thirds of a metre wide, and a bar across near the top.
    let panes = (2.0 * hole.half / 0.65).round().max(1.0) as usize;
    for i in 1..panes {
        let x = left + 2.0 * hole.half * i as f32 / panes as f32;
        bar(b, wall, [x - 0.02, x + 0.02], [low, high], 0.06, FRAME);
    }
    if high - low > 0.9 {
        let y = high - 0.38;
        bar(b, wall, [left, right], [y, y + 0.035], 0.055, FRAME);
    }
    let sill = wall.thick + 0.08;
    let (near, far) = (wall.at - sill / 2.0, wall.at + sill / 2.0);
    let along = [left - 0.06, right + 0.06];
    let sides = if wall.along_x {
        [along[0], along[1], near, far]
    } else {
        [near, far, along[0], along[1]]
    };
    slab(
        b,
        sides,
        [low - 0.05, low + 0.004],
        0.01,
        stuff::STONE,
        STONE,
    );
    // One pane of glass behind the bars, seen from either side.
    let (l, r) = (left + 0.05, right - 0.05);
    let (near, far) = (wall.at - 0.004, wall.at + 0.004);
    let sides = if wall.along_x {
        [l, r, near, far]
    } else {
        [near, far, l, r]
    };
    slab(
        b,
        sides,
        [low + 0.05, high - 0.05],
        0.0,
        stuff::GLASS,
        GLASS,
    );
}

fn walls(b: &mut Builder) {
    for wall in &WALLS {
        let [from, to] = wall.run;
        let middle = (from + to) / 2.0;
        let rise = if wall.along_x {
            rise_at(middle, 0.0)
        } else {
            rise_at(wall.at, 0.0)
        };
        raised(b, rise, |b| one_wall(b, wall));
    }
}

fn one_wall(b: &mut Builder, wall: &Wall) {
    let mut from = wall.run[0];
    for hole in wall.holes {
        let (left, right) = (hole.at - hole.half, hole.at + hole.half);
        piece(b, wall, [from, left], [0.0, HEIGHT]);
        piece(b, wall, [left, right], [0.0, hole.low]);
        piece(b, wall, [left, right], [hole.high, HEIGHT]);
        from = right;
        match hole.fill {
            Fill::Window => window(b, wall, hole),
            Fill::Way => {
                // A lining round the doorway.
                let deep = wall.thick + 0.02;
                for x in [left, right - 0.03] {
                    bar(b, wall, [x, x + 0.03], [0.0, hole.high], deep, DARK_OAK);
                }
                let head = [hole.high - 0.03, hole.high];
                bar(b, wall, [left, right], head, deep, DARK_OAK);
            }
        }
    }
    piece(b, wall, [from, wall.run[1]], [0.0, HEIGHT]);
}

fn floors(b: &mut Builder) {
    for room in &ROOMS {
        let [left, right, back, front] = room.floor;
        // Out to the middle of the walls, so that no gap shows in a doorway.
        let sides = [left - 0.1, right + 0.1, back - 0.1, front + 0.1];
        let (look, color) = match room.name {
            "kitchen" => (stuff::STONE, [0.36, 0.32, 0.27]),
            "washroom" => (stuff::ENAMEL, [0.5, 0.52, 0.5]),
            "garage" => (stuff::STONE, [0.2, 0.2, 0.2]),
            "entry" | "passage" => (stuff::STONE, [0.34, 0.22, 0.14]),
            _ => (stuff::BOARDS, [1.0; 3]),
        };
        let rise = if room.name == "garage" { 0.0 } else { RISE };
        slab(b, sides, [rise, rise + 0.03], 0.0, look, color);
    }
    // Tiles in squares over the stone of the washroom, kitchen and halls.
    for room in ROOMS
        .iter()
        .filter(|r| matches!(r.name, "kitchen" | "washroom" | "entry" | "passage"))
    {
        let [left, right, back, front] = room.floor;
        let mut x = left;
        while x < right {
            slab(
                b,
                [x, x + 0.008, back, front],
                [RISE + 0.03, RISE + 0.031],
                0.0,
                stuff::PLAIN,
                [0.12, 0.1, 0.09],
            );
            x += 0.45;
        }
        let mut z = back;
        while z < front {
            slab(
                b,
                [left, right, z, z + 0.008],
                [RISE + 0.03, RISE + 0.0312],
                0.0,
                stuff::PLAIN,
                [0.12, 0.1, 0.09],
            );
            z += 0.45;
        }
    }
}

/// One door or gate leaf, built shut, in the part `part`.
fn leaf(b: &mut Builder, door: &Door, part: u32) {
    let [x, z] = door.at;
    b.part = part;
    let sides = |from: f32, to: f32, thick: f32| {
        if door.along_x {
            [x + from, x + to, z - thick, z + thick]
        } else {
            [x - thick, x + thick, z + from, z + to]
        }
    };
    let half = door.half - 0.035;
    match door.name {
        "garage" => {
            for i in 0..5 {
                let low = 0.05 + 0.42 * i as f32;
                let s = sides(-half, half, 0.025);
                slab(b, s, [low, low + 0.41], 0.012, stuff::ENAMEL, GARAGE_DOOR);
            }
            let s = sides(-0.12, 0.12, 0.05);
            slab(b, s, [0.9, 0.94], 0.01, stuff::METAL, BRASS);
        }
        name if name.ends_with("gate") => {
            let paint = [0.035, 0.04, 0.045];
            for y in [0.18, 0.62, 1.05] {
                slab(
                    b,
                    sides(-half, half, 0.018),
                    [y, y + 0.05],
                    0.008,
                    stuff::METAL,
                    paint,
                );
            }
            let count = (2.0 * half / 0.14).floor() as usize;
            for i in 0..=count {
                let at = -half + 2.0 * half * i as f32 / count as f32;
                let tall = 1.16 + 0.22 * (std::f32::consts::PI * i as f32 / count as f32).sin();
                slab(
                    b,
                    sides(at - 0.014, at + 0.014, 0.012),
                    [0.1, tall],
                    0.006,
                    stuff::METAL,
                    paint,
                );
                let [l, r, back, front] = sides(at, at, 0.0);
                b.ball(
                    [(l + r) / 2.0, tall + 0.02, (back + front) / 2.0],
                    0.026,
                    stuff::METAL,
                    BRASS,
                );
            }
        }
        name => {
            let outer = name.contains("front") || name.contains("back");
            let color = if outer { [0.16, 0.035, 0.03] } else { CREAM };
            slab(
                b,
                sides(-half, half, 0.022),
                [0.04, DOOR_HIGH - 0.04],
                0.006,
                stuff::SHINY,
                color,
            );
            // Four raised panels on either face.
            for (from, to) in [(-half + 0.08, -0.04), (0.04, half - 0.08)] {
                for [low, high] in [[0.22, 0.92], [1.08, 1.92]] {
                    slab(
                        b,
                        sides(from, to, 0.032),
                        [low, high],
                        0.012,
                        stuff::SHINY,
                        color,
                    );
                }
            }
            // A knob on each face, at the edge away from the hinges.
            let at = -door.hung * (half - 0.09);
            let [l, r, back, front] = sides(at, at, 0.0);
            let (cx, cz) = ((l + r) / 2.0, (back + front) / 2.0);
            let (dx, dz) = if door.along_x {
                (0.0, 0.06)
            } else {
                (0.06, 0.0)
            };
            for way in [-1.0, 1.0] {
                b.ball(
                    [cx + way * dx, 1.0, cz + way * dz],
                    0.032,
                    stuff::METAL,
                    BRASS,
                );
            }
        }
    }
    b.part = 0;
}

/// Where a door turns or tips, about which way and how far when full open.
pub fn hinge(door: &Door) -> (V, V, f32) {
    let [x, z] = door.at;
    match door.swing {
        Swing::Up => ([x, DOOR_HIGH, z], [1.0, 0.0, 0.0], 1.45),
        Swing::Side(angle) => {
            let off = door.hung * (door.half - 0.035);
            // Turning about the upright, so its height does not matter.
            let pivot = if door.along_x {
                [x + off, 0.0, z]
            } else {
                [x, 0.0, z + off]
            };
            (pivot, [0.0, 1.0, 0.0], angle)
        }
    }
}

/// The porch: a stone floor, a step, posts, a rail and its own low roof.
fn porch(b: &mut Builder) {
    slab(b, PORCH, [0.0, RISE + 0.07], 0.015, stuff::STONE, STONE);
    for (step, high) in STEPS {
        slab(b, step, [0.0, high], 0.015, stuff::STONE, STONE);
    }
    raised(b, RISE, porch_frame);
}

/// The porch's posts, rails and beam, as from its floor's foot.
fn porch_frame(b: &mut Builder) {
    let [left, right, back, front] = PORCH;
    for x in [left + 0.12, -2.55, -0.45, right - 0.12] {
        let z = front - 0.14;
        b.block(
            [x, 1.28, z],
            [0.055, 1.21, 0.055],
            0.012,
            stuff::SHINY,
            FRAME,
        );
        b.block(
            [x, 0.14, z],
            [0.085, 0.07, 0.085],
            0.012,
            stuff::SHINY,
            FRAME,
        );
        b.block(
            [x, 2.42, z],
            [0.085, 0.07, 0.085],
            0.012,
            stuff::SHINY,
            FRAME,
        );
    }
    // Rails between the outer pairs of posts and at the two ends.
    let mut rail = |from: [f32; 2], to: [f32; 2]| {
        for y in [0.2, 0.92] {
            b.rod(
                [from[0], y, from[1]],
                [to[0], y, to[1]],
                0.03,
                stuff::SHINY,
                FRAME,
            );
        }
        let long = (to[0] - from[0]).hypot(to[1] - from[1]);
        let count = (long / 0.17).floor() as usize;
        for i in 1..count {
            let t = i as f32 / count as f32;
            let (x, z) = (
                from[0] + (to[0] - from[0]) * t,
                from[1] + (to[1] - from[1]) * t,
            );
            b.rod([x, 0.2, z], [x, 0.92, z], 0.014, stuff::SHINY, FRAME);
        }
    };
    let z = front - 0.14;
    rail([left + 0.12, z], [-2.55, z]);
    rail([-0.45, z], [right - 0.12, z]);
    rail([left + 0.12, back], [left + 0.12, z]);
    rail([right - 0.12, back], [right - 0.12, z]);
    slab(
        b,
        [left, right, front - 0.22, front - 0.06],
        [2.48, 2.62],
        0.015,
        stuff::SHINY,
        FRAME,
    );
}

/// A glass bowl close under the ceiling, in a brass ring.
fn fitting(b: &mut Builder, [x, z]: [f32; 2]) {
    let under = HEIGHT - 0.01;
    b.turned(
        [x, under - 0.03, z],
        &[
            [0.0, 0.0],
            [0.17, 0.0],
            [0.18, 0.015],
            [0.17, 0.03],
            [0.0, 0.03],
        ],
        stuff::METAL,
        BRASS,
    );
    b.turned(
        [x, under - 0.12, z],
        &[
            [0.0, 0.0],
            [0.08, 0.015],
            [0.13, 0.05],
            [0.145, 0.09],
            [0.0, 0.09],
        ],
        stuff::BULB,
        [1.0, 0.85, 0.6],
    );
}

/// The porch's roof, and the ceiling, which come off with the house's.
fn covers(b: &mut Builder) {
    let [left, right, back, front] = PORCH;
    slab(
        b,
        [left - 0.1, right + 0.1, back, front + 0.1],
        [RISE + 2.62, RISE + 2.7],
        0.012,
        stuff::SHINY,
        [0.2, 0.08, 0.05],
    );
    // The garage's left wall is the house's, which ends where the garage begins.
    for ([l, r, back, front], shared) in [(HOUSE, false), (GARAGE, true)] {
        let sides = [
            if shared { l } else { l + OUTER / 2.0 },
            r - OUTER / 2.0,
            back + OUTER / 2.0,
            front - OUTER / 2.0,
        ];
        // A touch under the walls' height: the shader lights only what is below
        // it, and a ceiling level with it would flicker.
        slab(
            b,
            sides,
            if shared {
                [HEIGHT - 0.01, HEIGHT + 0.04]
            } else {
                [RISE + HEIGHT - 0.01, RISE + HEIGHT + 0.04]
            },
            0.0,
            stuff::PLAIN,
            [0.72, 0.7, 0.66],
        );
    }
    for (name, at) in FITTINGS {
        let rise = if name == "garage" { 0.0 } else { RISE };
        raised(b, rise, |b| fitting(b, at));
    }
}

/// The walls that fill the ends of a roof over a plan, whose ridge runs along
/// x.
fn gables(b: &mut Builder, [left, right, back, front]: [f32; 4], ends: &[f32]) {
    let rise = PITCH.to_radians().tan();
    let half = (front - back) / 2.0;
    let middle = (back + front) / 2.0;
    let eaves = HEIGHT + 0.1 - EAVES_OUT * rise;
    let ridge = eaves + (half + EAVES_OUT) * rise - 0.06;
    let low = eaves + EAVES_OUT * rise - 0.06;
    for &way in ends {
        let outside = if way < 0.0 { left } else { right };
        for (x, normal) in [(outside, way), (outside - way * OUTER, -way)] {
            let outline = [
                [x, HEIGHT, middle + half],
                [x, low, middle + half],
                [x, ridge, middle],
                [x, low, middle - half],
                [x, HEIGHT, middle - half],
            ];
            for i in 1..outline.len() - 1 {
                let corners =
                    [outline[0], outline[i], outline[i + 1]].map(|p| (p, [normal, 0.0, 0.0]));
                b.triangle(corners, stuff::WALL, [1.0; 3]);
            }
        }
    }
}

/// What the house is built of: what is always there, and what goes with the
/// roof.
pub fn build(b: &mut Builder, roof: &mut Builder) {
    floors(b);
    base(b);
    walls(b);
    porch(b);
    for (i, door) in DOORS.iter().enumerate() {
        let [x, z] = door.at;
        raised(b, rise_at(x, z), |b| leaf(b, door, i as u32 + 1));
    }
    covers(roof);
    raised(roof, RISE, |roof| gables(roof, HOUSE, &[-1.0, 1.0]));
    gables(roof, GARAGE, &[1.0]);
}
