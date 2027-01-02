// SPDX-License-Identifier: GPL-3.0-or-later
//! The cottage of the `building` example, built as triangles: the same walls,
//! windows, doors and furniture, in the same places.

use crate::engine_mug;
use crate::kitchen;
use crate::shapes::{Builder, Frame, V, add, scale, stuff};
use crate::washroom;

pub const HALF_WIDTH: f32 = 2.844;
pub const HALF_DEPTH: f32 = 2.133;
pub const HEIGHT: f32 = 2.61;
pub const THICK: f32 = 0.25;
pub const WINDOW_AT: f32 = 1.392;
pub const DOOR_AT: f32 = 1.044;
/// The kitchen built on to the right-hand end: how far it reaches out, and
/// half its depth from front to back.
pub const KITCHEN_WIDTH: f32 = 2.6;
pub const KITCHEN_HALF_DEPTH: f32 = 1.75;
/// The middle of the kitchen along x.
pub const KITCHEN_MIDDLE: f32 = HALF_WIDTH + KITCHEN_WIDTH / 2.0;
/// The middle of the bathroom along x: built on to the left-hand end, the same
/// size as the kitchen.
pub const BATH_MIDDLE: f32 = -KITCHEN_MIDDLE;
/// Half the clear width of the bathroom's doorway.
pub const BATH_DOOR: f32 = 0.43;
/// How far the bathroom's door swings, in radians.
pub const BATH_SWUNG: f32 = 1.5;
/// Half the width of the way through to it, and how high that is.
pub const DOORWAY: f32 = 0.55;
const DOORWAY_HIGH: f32 = 2.1;
/// The walls: the house's four, then the kitchen's front, end and back, then
/// the bathroom's.
pub const WALLS: usize = 10;
/// How many moving parts there may be, the still one included.
pub const PARTS: usize = 16;

/// A window or a door in one of the walls.
pub struct Opening {
    pub name: &'static str,
    /// 0 is the front; then the right, the back and the left; then the
    /// kitchen's front, end and back, and the bathroom's.
    pub wall: usize,
    /// Where along the wall, from its middle, left to right seen from outside.
    pub along: f32,
    pub door: bool,
    /// Half its width and height.
    pub half: [f32; 2],
}

pub const OPENINGS: [Opening; 9] = [
    Opening {
        name: "panelled front door",
        wall: 0,
        along: 0.0,
        door: true,
        half: [0.5, 0.99],
    },
    Opening {
        name: "left sash window",
        wall: 0,
        along: -1.896,
        door: false,
        half: [0.5, 0.7],
    },
    Opening {
        name: "right sash window",
        wall: 0,
        along: 1.896,
        door: false,
        half: [0.5, 0.7],
    },
    Opening {
        name: "french doors",
        wall: 2,
        along: 0.0,
        door: true,
        half: [0.74, 0.98],
    },
    Opening {
        name: "round window",
        wall: 5,
        along: 0.0,
        door: false,
        half: [0.55, 0.55],
    },
    Opening {
        name: "cottage window",
        wall: 8,
        along: 0.0,
        door: false,
        half: [0.42, 0.46],
    },
    Opening {
        name: "kitchen sash window",
        wall: 4,
        along: -0.45,
        door: false,
        half: [0.5, 0.7],
    },
    Opening {
        name: "window over the sink",
        wall: 6,
        along: 0.0,
        door: false,
        half: [0.42, 0.46],
    },
    Opening {
        name: "bathroom door",
        wall: 3,
        along: 0.0,
        door: true,
        half: [BATH_DOOR, 1.0],
    },
];

/// How a part moves as its window or door opens.
#[derive(Clone, Copy)]
pub enum Motion {
    Still,
    /// Turns about a line through `pivot`, by this angle when fully open.
    Turn {
        pivot: V,
        axis: V,
        angle: f32,
    },
    /// Slides this far when fully open.
    Slide(V),
}

#[derive(Clone, Copy)]
pub struct Part {
    pub opening: usize,
    pub motion: Motion,
}

pub struct Cottage {
    pub solid: Vec<crate::shapes::Vertex>,
    pub glass: Vec<crate::shapes::Vertex>,
    /// The stones along the wall tops, which a roof takes the place of.
    pub coping: Vec<crate::shapes::Vertex>,
    pub parts: Vec<Part>,
}

/// The frame of a wall: across it from left to right seen from outside, and out
/// of its face, which is at z = 0.
pub fn wall_frame(wall: usize) -> Frame {
    let (across, out, origin): (V, V, V) = match wall {
        0 => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, HALF_DEPTH]),
        1 => ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [HALF_WIDTH, 0.0, 0.0]),
        2 => ([-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 0.0, -HALF_DEPTH]),
        3 => ([0.0, 0.0, 1.0], [-1.0, 0.0, 0.0], [-HALF_WIDTH, 0.0, 0.0]),
        4 => (
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [KITCHEN_MIDDLE, 0.0, KITCHEN_HALF_DEPTH],
        ),
        5 => (
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [HALF_WIDTH + KITCHEN_WIDTH, 0.0, 0.0],
        ),
        6 => (
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [KITCHEN_MIDDLE, 0.0, -KITCHEN_HALF_DEPTH],
        ),
        7 => (
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [BATH_MIDDLE, 0.0, KITCHEN_HALF_DEPTH],
        ),
        8 => (
            [0.0, 0.0, 1.0],
            [-1.0, 0.0, 0.0],
            [-HALF_WIDTH - KITCHEN_WIDTH, 0.0, 0.0],
        ),
        _ => (
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [BATH_MIDDLE, 0.0, -KITCHEN_HALF_DEPTH],
        ),
    };
    Frame {
        origin,
        across,
        out,
    }
}

/// Half the length of a wall, as far as it can be seen from outside.
pub fn wall_half(wall: usize) -> f32 {
    match wall {
        0 | 2 => HALF_WIDTH,
        1 | 3 => HALF_DEPTH,
        4 | 6 | 7 | 9 => KITCHEN_WIDTH / 2.0,
        _ => KITCHEN_HALF_DEPTH,
    }
}

// Colours, as light reflects them.
const WHITE: V = [0.74, 0.72, 0.65];
const STONE: V = [0.5, 0.45, 0.35];
const BRASS: V = [0.55, 0.36, 0.1];
const IRON: V = [0.02, 0.02, 0.022];
const RED: V = [0.27, 0.035, 0.028];
const TEAL: V = [0.05, 0.17, 0.2];
const OAK: V = [0.16, 0.085, 0.04];
const PINE: V = [0.42, 0.25, 0.11];
const DARK: V = [0.11, 0.048, 0.02];
const LEATHER: V = [0.2, 0.06, 0.028];
const CREAM: V = [0.66, 0.55, 0.36];
const GLAZE: V = [0.1, 0.14, 0.16];

impl Builder {
    fn painted(&mut self, middle: V, half: V, color: V) {
        self.block(middle, half, 0.006, stuff::PAINT, color);
    }

    fn stone(&mut self, middle: V, half: V) {
        self.block(middle, half, 0.008, stuff::STONE, STONE);
    }

    /// A pane, seen from both sides.
    fn pane(&mut self, middle: V, half: [f32; 2], stuff: u32) {
        let [w, h] = half;
        let [x, y, z] = middle;
        let face = [
            [x - w, y - h, z],
            [x + w, y - h, z],
            [x + w, y + h, z],
            [x - w, y + h, z],
        ];
        self.quad(face, [0.0, 0.0, 1.0], stuff, GLAZE);
        self.quad(face, [0.0, 0.0, -1.0], stuff, GLAZE);
    }

    /// A frame round a four-cornered opening, `width` wide.
    fn surround(&mut self, middle: V, half: [f32; 2], width: f32, depth: f32, color: V) {
        let [w, h] = half;
        let [x, y, z] = middle;
        let side = width / 2.0;
        for way in [-1.0, 1.0] {
            self.painted([x + way * (w - side), y, z], [side, h, depth], color);
            self.painted(
                [x, y + way * (h - side), z],
                [w - width, side, depth],
                color,
            );
        }
    }
}

/// A wall with its openings cut out. Holes are given as left, right, bottom and
/// top; a round one, as its middle and radius, is cut from its square.
fn wall(b: &mut Builder, length: f32, holes: &[[f32; 4]], round: Option<([f32; 2], f32)>) {
    let half = length / 2.0;
    let mut marks = vec![-half, half];
    marks.extend(holes.iter().flat_map(|h| [h[0], h[1]]));
    marks.sort_by(f32::total_cmp);
    for pair in marks.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        if right - left < 0.001 {
            continue;
        }
        let middle = (left + right) / 2.0;
        let mut cuts: Vec<[f32; 2]> = holes
            .iter()
            .filter(|h| h[0] < middle && middle < h[1])
            .map(|h| [h[2], h[3]])
            .collect();
        cuts.sort_by(|a, c| a[0].total_cmp(&c[0]));
        cuts.push([HEIGHT, HEIGHT]);
        let mut from = 0.0;
        for [bottom, top] in cuts {
            if bottom - from > 0.001 {
                b.block(
                    [middle, (from + bottom) / 2.0, -THICK / 2.0],
                    [(right - left) / 2.0, (bottom - from) / 2.0, THICK / 2.0],
                    0.0,
                    stuff::WALL,
                    [1.0; 3],
                );
            }
            from = top;
        }
    }
    if let Some(([x, y], radius)) = round {
        // What is left of the square round the circle, and the sides within.
        const SIDES: usize = 48;
        let around = |i: usize| (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
        let circle = |i: usize, z: f32| {
            let (sin, cos) = around(i);
            [x + radius * cos, y + radius * sin, z]
        };
        let square = |i: usize, z: f32| {
            let (sin, cos) = around(i);
            let reach = radius / sin.abs().max(cos.abs());
            [x + reach * cos, y + reach * sin, z]
        };
        for i in 0..SIDES {
            for (z, way) in [(0.0, 1.0), (-THICK, -1.0)] {
                let face = [
                    circle(i, z),
                    square(i, z),
                    square(i + 1, z),
                    circle(i + 1, z),
                ];
                b.quad(face, [0.0, 0.0, way], stuff::WALL, [1.0; 3]);
            }
            let inward = |j: usize| {
                let (sin, cos) = around(j);
                [-cos, -sin, 0.0]
            };
            let p = (circle(i, 0.0), inward(i));
            let q = (circle(i + 1, 0.0), inward(i + 1));
            let r = (circle(i + 1, -THICK), inward(i + 1));
            let s = (circle(i, -THICK), inward(i));
            b.triangle([p, q, r], stuff::WALL, [1.0; 3]);
            b.triangle([p, r, s], stuff::WALL, [1.0; 3]);
        }
    }
}

/// Notes a new moving part and builds what follows on it.
fn part(b: &mut Builder, parts: &mut Vec<Part>, opening: usize, motion: Motion) {
    b.part = parts.len() as u32;
    parts.push(Part { opening, motion });
}

/// A turn about a line given in a wall's frame.
fn hinge(frame: Frame, pivot: V, axis: V, angle: f32) -> Motion {
    Motion::Turn {
        pivot: frame.place(pivot),
        axis: frame.way(axis),
        angle,
    }
}

const UPRIGHT: V = [0.0, 1.0, 0.0];

fn front_door(b: &mut Builder, parts: &mut Vec<Part>, frame: Frame, which: usize) {
    let y = |v: f32| DOOR_AT + v;
    b.surround([0.0, y(-0.01), -0.12], [0.5, 0.99], 0.06, 0.085, WHITE);
    b.stone([0.0, y(-1.065), -0.04], [0.66, 0.065, 0.2]);
    b.stone([0.0, y(1.075), -0.09], [0.64, 0.085, 0.125]);
    // The bar under the fanlight, the two in it and its glass.
    b.painted([0.0, y(0.6), -0.15], [0.45, 0.04, 0.045], WHITE);
    for x in [-0.147, 0.147] {
        b.painted([x, y(0.78), -0.165], [0.01, 0.15, 0.015], WHITE);
    }
    b.pane([0.0, y(0.78), -0.168], [0.44, 0.15], stuff::GLASS);

    part(
        b,
        parts,
        which,
        hinge(frame, [0.44, 0.0, -0.165], UPRIGHT, -1.15),
    );
    panelled_leaf(b);
    b.ball([-0.34, y(-0.14), -0.108], 0.034, stuff::SHINY, BRASS);
    b.block(
        [0.0, y(-0.17), -0.135],
        [0.11, 0.028, 0.008],
        0.004,
        stuff::SHINY,
        BRASS,
    );
    b.part = 0;
}

/// The front door's leaf: four panels sunk into each face, each with a raised
/// middle.
fn panelled_leaf(b: &mut Builder) {
    let y = |v: f32| DOOR_AT + v;
    // The thin board the panels are sunk down to, a little shaded.
    let shaded = scale(RED, 0.75);
    b.painted([0.0, y(-0.19), -0.165], [0.438, 0.748, 0.009], shaded);
    let panels: [[f32; 2]; 2] = [[-0.82, -0.24], [-0.10, 0.44]];
    for z in [-0.148, -0.182] {
        // The uprights, and the rails between them.
        for (x, wide) in [(-0.39, 0.05), (0.0, 0.06), (0.39, 0.05)] {
            b.painted([x, y(-0.19), z], [wide, 0.75, 0.008], RED);
        }
        for [low, high] in [[-0.94, -0.82], [-0.24, -0.10], [0.44, 0.56]] {
            for x in [-0.2, 0.2] {
                b.painted(
                    [x, y((low + high) / 2.0), z],
                    [0.14, (high - low) / 2.0, 0.008],
                    RED,
                );
            }
        }
    }
    for z in [-0.1505, -0.1795] {
        for [low, high] in panels {
            for x in [-0.2, 0.2] {
                let half = [0.095, (high - low) / 2.0 - 0.045, 0.0055];
                b.painted([x, y((low + high) / 2.0), z], half, RED);
            }
        }
    }
}

/// The door to the bathroom: four panels in a painted leaf, in an oak frame,
/// swinging into the bathroom.
fn bathroom_door(b: &mut Builder, parts: &mut Vec<Part>, frame: Frame, which: usize) {
    let high = DOOR_AT + 1.0;
    for side in [-1.0, 1.0] {
        b.block(
            [side * BATH_DOOR, high / 2.0, -THICK / 2.0],
            [0.035, high / 2.0, THICK / 2.0 + 0.015],
            0.01,
            stuff::WOOD,
            OAK,
        );
    }
    b.block(
        [0.0, high + 0.035, -THICK / 2.0],
        [BATH_DOOR + 0.07, 0.045, THICK / 2.0 + 0.015],
        0.01,
        stuff::WOOD,
        OAK,
    );
    // A threshold between the boards and the tiles.
    b.block(
        [0.0, 0.025, -THICK / 2.0],
        [BATH_DOOR - 0.035, 0.025, THICK / 2.0],
        0.006,
        stuff::WOOD,
        OAK,
    );
    let half = BATH_DOOR - 0.04;
    part(
        b,
        parts,
        which,
        hinge(frame, [half, 0.0, -0.02], UPRIGHT, BATH_SWUNG),
    );
    let middle = (0.054 + high - 0.05) / 2.0;
    let tall = (high - 0.05 - 0.054) / 2.0;
    b.block(
        [0.0, middle, -0.04],
        [half - 0.002, tall, 0.018],
        0.006,
        stuff::SHINY,
        CREAM,
    );
    for z in [-0.018, -0.062] {
        for x in [-0.17, 0.17] {
            b.block(
                [x, 0.52, z],
                [0.12, 0.34, 0.006],
                0.006,
                stuff::SHINY,
                CREAM,
            );
            b.block(
                [x, 1.45, z],
                [0.12, 0.44, 0.006],
                0.006,
                stuff::SHINY,
                CREAM,
            );
        }
        b.ball(
            [-half + 0.07, 1.0, z + (z + 0.04).signum() * 0.03],
            0.03,
            stuff::SHINY,
            BRASS,
        );
    }
    b.part = 0;
}

fn french_doors(b: &mut Builder, parts: &mut Vec<Part>, frame: Frame, which: usize) {
    let y = |v: f32| DOOR_AT + v;
    b.surround([0.0, y(-0.02), -0.12], [0.74, 0.98], 0.06, 0.085, WHITE);
    b.stone([0.0, y(-1.065), -0.04], [0.9, 0.065, 0.2]);
    b.stone([0.0, y(1.03), -0.09], [0.86, 0.065, 0.11]);
    for side in [-1.0_f32, 1.0] {
        part(
            b,
            parts,
            which,
            hinge(frame, [side * 0.68, 0.0, -0.165], UPRIGHT, -1.15 * side),
        );
        let x = side * 0.3415;
        b.surround([x, y(-0.02), -0.165], [0.3385, 0.92], 0.075, 0.025, WHITE);
        // The solid foot, and the bars between the panes.
        b.painted([x, y(-0.79), -0.165], [0.265, 0.075, 0.022], WHITE);
        b.painted([x, y(0.09), -0.165], [0.009, 0.73, 0.014], WHITE);
        for at in [-0.153, 0.333] {
            b.painted([x, y(at), -0.165], [0.265, 0.009, 0.014], WHITE);
        }
        b.pane([x, y(0.09), -0.165], [0.262, 0.73], stuff::GLASS);
        for z in [-0.125, -0.205] {
            b.block(
                [side * 0.085, y(-0.08), z],
                [0.011, 0.07, 0.011],
                0.01,
                stuff::SHINY,
                BRASS,
            );
        }
    }
    b.part = 0;
}

fn sill_and_lintel(b: &mut Builder) {
    let y = |v: f32| WINDOW_AT + v;
    b.stone([0.0, y(0.787), -0.09], [0.62, 0.093, 0.112]);
    b.stone([0.0, y(-0.755), -0.07], [0.62, 0.057, 0.16]);
}

fn sash_window(b: &mut Builder, parts: &mut Vec<Part>, frame: Frame, which: usize) {
    let y = |v: f32| WINDOW_AT + v;
    sill_and_lintel(b);
    b.surround([0.0, y(0.0), -0.16], [0.5, 0.7], 0.06, 0.04, WHITE);
    let sash = |b: &mut Builder, middle: f32, z: f32| {
        b.surround([0.0, y(middle), z], [0.445, 0.33], 0.045, 0.018, WHITE);
        for x in [-0.135, 0.135] {
            b.painted([x, y(middle), z], [0.008, 0.285, 0.012], WHITE);
        }
        b.painted([0.0, y(middle), z], [0.4, 0.008, 0.012], WHITE);
        b.pane([0.0, y(middle), z], [0.4, 0.285], stuff::GLASS);
    };
    sash(b, 0.31, -0.14);
    part(b, parts, which, Motion::Slide(frame.way([0.0, 0.54, 0.0])));
    sash(b, -0.32, -0.18);
    b.block(
        [0.0, y(-0.02), -0.155],
        [0.04, 0.012, 0.012],
        0.007,
        stuff::SHINY,
        BRASS,
    );
    b.part = 0;
}

fn round_window(b: &mut Builder, parts: &mut Vec<Part>, frame: Frame, which: usize) {
    let y = WINDOW_AT;
    // A smooth pale surround, and the fixed frame.
    b.ring([0.0, y, -0.004], [0.55, 0.79], 0.016, stuff::STONE, WHITE);
    b.ring([0.0, y, -0.16], [0.49, 0.55], 0.04, stuff::PAINT, WHITE);
    part(
        b,
        parts,
        which,
        hinge(frame, [0.0, y, -0.16], [1.0, 0.0, 0.0], 0.5),
    );
    b.ring([0.0, y, -0.16], [0.447, 0.489], 0.025, stuff::PAINT, WHITE);
    b.ring([0.0, y, -0.16], [0.182, 0.218], 0.025, stuff::PAINT, WHITE);
    for way in [-1.0, 1.0] {
        b.painted([way * 0.33, y, -0.16], [0.125, 0.016, 0.022], WHITE);
        b.painted([0.0, y + way * 0.33, -0.16], [0.016, 0.125, 0.022], WHITE);
    }
    b.ring([0.0, y, -0.168], [0.0, 0.46], 0.001, stuff::GLASS, GLAZE);
    b.part = 0;
}

fn cottage_window(b: &mut Builder, parts: &mut Vec<Part>, frame: Frame, which: usize) {
    let y = |v: f32| WINDOW_AT + v;
    b.surround([0.0, y(0.0), -0.16], [0.42, 0.46], 0.06, 0.04, WHITE);
    b.painted([0.0, y(0.0), -0.155], [0.025, 0.4, 0.035], WHITE);
    b.block(
        [0.0, y(0.535), -0.09],
        [0.56, 0.078, 0.115],
        0.01,
        stuff::WOOD,
        OAK,
    );
    b.stone([0.0, y(-0.515), -0.07], [0.52, 0.057, 0.16]);
    // Plank shutters folded back.
    for side in [-1.0_f32, 1.0] {
        for plank in -1..=1 {
            let x = side * 0.65 + plank as f32 * 0.134;
            b.painted([x, y(0.0), 0.035], [0.064, 0.47, 0.02], TEAL);
        }
        for at in [-0.3, 0.3] {
            b.painted([side * 0.65, y(at), 0.06], [0.19, 0.035, 0.012], TEAL);
            b.block(
                [side * 0.58, y(at), 0.074],
                [0.14, 0.009, 0.004],
                0.002,
                stuff::SHINY,
                IRON,
            );
        }
    }
    for side in [-1.0_f32, 1.0] {
        part(
            b,
            parts,
            which,
            hinge(frame, [side * 0.367, 0.0, -0.165], UPRIGHT, 1.45 * side),
        );
        let x = side * 0.195;
        b.surround([x, y(0.0), -0.165], [0.172, 0.4], 0.035, 0.022, WHITE);
        b.pane([x, y(0.0), -0.168], [0.14, 0.37], stuff::LEADED);
    }
    b.part = 0;
}

fn fireplace(b: &mut Builder) {
    let plaster: V = [0.62, 0.66, 0.6];
    for way in [-1.0, 1.0] {
        b.block(
            [way * 0.57, 0.57, -0.08],
            [0.15, 0.57, 0.2],
            0.012,
            stuff::PLAIN,
            plaster,
        );
    }
    b.block(
        [0.0, 0.94, -0.08],
        [0.43, 0.2, 0.2],
        0.012,
        stuff::PLAIN,
        plaster,
    );
    b.block(
        [0.0, 0.38, -0.17],
        [0.43, 0.38, 0.02],
        0.0,
        stuff::PLAIN,
        IRON,
    );
    b.block(
        [0.0, 1.17, -0.04],
        [0.84, 0.04, 0.27],
        0.012,
        stuff::WOOD,
        DARK,
    );
    b.block(
        [0.0, 1.49, -0.16],
        [0.54, 0.29, 0.12],
        0.012,
        stuff::PLAIN,
        plaster,
    );
    b.block(
        [0.0, 0.025, 0.14],
        [0.86, 0.025, 0.28],
        0.012,
        stuff::SHINY,
        IRON,
    );
    b.block(
        [0.0, 0.1, 0.0],
        [0.3, 0.012, 0.11],
        0.004,
        stuff::SHINY,
        IRON,
    );
    b.rod(
        [-0.26, 0.16, 0.05],
        [0.24, 0.17, -0.04],
        0.05,
        stuff::WOOD,
        DARK,
    );
    b.rod(
        [-0.22, 0.17, -0.07],
        [0.26, 0.16, 0.06],
        0.045,
        stuff::WOOD,
        DARK,
    );
    b.ring([0.0, 1.34, 0.02], [0.0, 0.13], 0.05, stuff::SHINY, BRASS);
    b.ring(
        [0.0, 1.34, 0.075],
        [0.0, 0.105],
        0.004,
        stuff::PLAIN,
        [0.76, 0.75, 0.7],
    );
    b.rod(
        [0.0, 1.34, 0.084],
        [0.0, 1.415, 0.084],
        0.006,
        stuff::PLAIN,
        IRON,
    );
    b.rod(
        [0.0, 1.34, 0.084],
        [0.05, 1.36, 0.084],
        0.006,
        stuff::PLAIN,
        IRON,
    );
    b.turned(
        [-0.6, 1.21, 0.0],
        &[
            [0.0, 0.0],
            [0.05, 0.01],
            [0.062, 0.09],
            [0.058, 0.2],
            [0.03, 0.24],
            [0.0, 0.24],
        ],
        stuff::SHINY,
        [0.42, 0.15, 0.065],
    );
    b.turned(
        [0.6, 1.21, 0.0],
        &[
            [0.0, 0.0],
            [0.06, 0.005],
            [0.085, 0.07],
            [0.07, 0.14],
            [0.03, 0.16],
            [0.0, 0.16],
        ],
        stuff::SHINY,
        [0.055, 0.12, 0.24],
    );
}

fn coffee_table(b: &mut Builder) {
    b.block(
        [0.0, 0.006, 0.0],
        [0.9, 0.006, 0.66],
        0.004,
        stuff::RUG,
        [1.0; 3],
    );
    b.block(
        [0.0, 0.39, 0.0],
        [0.56, 0.024, 0.32],
        0.012,
        stuff::WOOD,
        PINE,
    );
    b.block(
        [0.0, 0.16, 0.0],
        [0.5, 0.012, 0.27],
        0.006,
        stuff::WOOD,
        PINE,
    );
    for x in [-0.49, 0.49] {
        for z in [-0.26, 0.26] {
            b.block([x, 0.19, z], [0.028, 0.19, 0.028], 0.008, stuff::WOOD, DARK);
        }
    }
    b.block(
        [-0.18, 0.19, 0.0],
        [0.14, 0.018, 0.1],
        0.003,
        stuff::PLAIN,
        [0.76, 0.75, 0.7],
    );
    b.block(
        [-0.16, 0.218, 0.01],
        [0.13, 0.01, 0.095],
        0.003,
        stuff::PLAIN,
        RED,
    );
    // A bowl of fruit and a mug.
    b.turned(
        [0.15, 0.414, 0.0],
        &[
            [0.0, 0.0],
            [0.08, 0.004],
            [0.125, 0.03],
            [0.142, 0.068],
            [0.128, 0.064],
            [0.075, 0.018],
            [0.0, 0.012],
        ],
        stuff::SHINY,
        [0.42, 0.15, 0.065],
    );
    b.ball(
        [0.105, 0.475, 0.02],
        0.048,
        stuff::SHINY,
        [0.33, 0.025, 0.018],
    );
    b.ball([0.2, 0.475, 0.025], 0.046, stuff::SHINY, [0.5, 0.26, 0.03]);
    b.ball(
        [0.155, 0.48, -0.05],
        0.046,
        stuff::SHINY,
        [0.07, 0.17, 0.03],
    );
    // Mugs the engine drafted from a photo: one as it was, one glazed blue.
    // The coffees hold what was cut from a photo, where one has been saved.
    engine_mug::stand(
        b,
        [-0.28, 0.414, 0.08],
        0.0,
        None,
        engine_mug::COFFEE,
        engine_mug::Picture::saved(0.0).as_ref(),
    );
    engine_mug::stand(
        b,
        [0.4, 0.414, 0.16],
        -0.7,
        Some([0.05, 0.12, 0.27]),
        engine_mug::TEA,
        None,
    );
}

fn armchair(b: &mut Builder) {
    let hide = stuff::SHINY;
    b.block([0.0, 0.3, 0.02], [0.34, 0.09, 0.34], 0.03, hide, LEATHER);
    b.block([0.0, 0.43, 0.07], [0.29, 0.07, 0.3], 0.065, hide, LEATHER);
    // The back leans, so it is built in three stepped lengths.
    for (i, z) in [-0.29, -0.33, -0.37].into_iter().enumerate() {
        let y = 0.5 + i as f32 * 0.24;
        b.block([0.0, y + 0.02, z], [0.36, 0.16, 0.085], 0.08, hide, LEATHER);
    }
    for way in [-1.0, 1.0] {
        b.block(
            [way * 0.37, 0.45, 0.02],
            [0.09, 0.18, 0.37],
            0.085,
            hide,
            LEATHER,
        );
        b.block(
            [way * 0.34, 0.93, -0.25],
            [0.06, 0.2, 0.14],
            0.055,
            hide,
            LEATHER,
        );
        for z in [-0.3, 0.3] {
            b.rod(
                [way * 0.395, 0.0, z * 1.1],
                [way * 0.36, 0.22, z],
                0.028,
                stuff::WOOD,
                DARK,
            );
        }
    }
}

fn dining_chair(b: &mut Builder) {
    let wood = stuff::WOOD;
    for x in [-0.19, 0.19] {
        for z in [-0.18, 0.18] {
            b.block([x, 0.22, z], [0.022, 0.22, 0.022], 0.006, wood, DARK);
        }
    }
    b.block([0.0, 0.45, 0.0], [0.23, 0.025, 0.22], 0.008, wood, DARK);
    b.block(
        [0.0, 0.485, 0.01],
        [0.19, 0.018, 0.18],
        0.017,
        stuff::CLOTH,
        CREAM,
    );
    for x in [-0.2, 0.2] {
        b.rod([x, 0.45, -0.19], [x, 0.98, -0.25], 0.022, wood, DARK);
    }
    b.block([0.0, 0.93, -0.245], [0.22, 0.05, 0.015], 0.008, wood, DARK);
    b.block([0.0, 0.72, -0.222], [0.05, 0.18, 0.01], 0.006, wood, DARK);
}

fn dining_table(b: &mut Builder, at: Frame) {
    b.block(
        [0.0, 0.74, 0.0],
        [0.75, 0.022, 0.45],
        0.012,
        stuff::WOOD,
        PINE,
    );
    b.block(
        [0.0, 0.69, 0.0],
        [0.66, 0.035, 0.36],
        0.012,
        stuff::WOOD,
        PINE,
    );
    for x in [-0.66, 0.66] {
        for z in [-0.36, 0.36] {
            b.block([x, 0.36, z], [0.036, 0.36, 0.036], 0.01, stuff::WOOD, PINE);
        }
    }
    b.turned(
        [0.05, 0.762, 0.0],
        &[
            [0.0, 0.0],
            [0.08, 0.004],
            [0.125, 0.03],
            [0.142, 0.068],
            [0.128, 0.064],
            [0.075, 0.018],
            [0.0, 0.012],
        ],
        stuff::SHINY,
        [0.42, 0.15, 0.065],
    );
    // Breakfast for three.
    for (x, z, turn, glaze, drink) in [
        (
            -0.4,
            0.27,
            2.6,
            Some([0.36, 0.06, 0.035]),
            engine_mug::MILKY,
        ),
        (0.38, 0.25, 0.5, None, engine_mug::CHOCOLATE),
        (
            0.36,
            -0.27,
            -0.4,
            Some([0.16, 0.26, 0.12]),
            engine_mug::COFFEE,
        ),
    ] {
        // The last of them is the other coffee.
        let picture = (x > 0.0 && z < 0.0)
            .then(|| engine_mug::Picture::saved(2.2))
            .flatten();
        engine_mug::stand(b, [x, 0.762, z], turn, glaze, drink, picture.as_ref());
    }
    for x in [-0.36, 0.36] {
        for (z, turn) in [(0.55, std::f32::consts::PI), (-0.55, 0.0)] {
            b.frame = Some(at.turned([x, 0.0, z], turn));
            dining_chair(b);
        }
    }
    b.frame = Some(at);
}

/// The same scattering of numbers the drawing programs use.
fn chance(x: f32, y: f32) -> f32 {
    let mut p = [x, y, x].map(|v| (v * 0.1031).rem_euclid(1.0));
    let d = p[0] * (p[1] + 33.33) + p[1] * (p[2] + 33.33) + p[2] * (p[0] + 33.33);
    p = p.map(|v| v + d);
    ((p[0] + p[1]) * p[2]).rem_euclid(1.0)
}

fn bookcase(b: &mut Builder) {
    for way in [-1.0, 1.0] {
        b.block(
            [way * 0.52, 0.93, 0.0],
            [0.022, 0.93, 0.17],
            0.006,
            stuff::WOOD,
            DARK,
        );
    }
    b.block(
        [0.0, 0.93, -0.165],
        [0.52, 0.93, 0.008],
        0.0,
        stuff::WOOD,
        DARK,
    );
    for i in 0..6 {
        let y = 0.06 + 0.36 * i as f32;
        b.block([0.0, y, 0.0], [0.53, 0.018, 0.17], 0.006, stuff::WOOD, DARK);
    }
    let covers: [V; 5] = [
        [0.22, 0.05, 0.04],
        [0.45, 0.2, 0.06],
        [0.04, 0.13, 0.08],
        [0.05, 0.12, 0.2],
        [0.55, 0.45, 0.25],
    ];
    for shelf in 0..5 {
        for n in -10..=10 {
            let which = chance(n as f32, shelf as f32);
            if which <= 0.14 {
                continue;
            }
            let tall = 0.09 + 0.045 * chance(n as f32 + 3.0, shelf as f32);
            let color = covers[((which * 5.0) as usize).min(4)];
            let at = [n as f32 * 0.046, 0.078 + shelf as f32 * 0.36 + tall, 0.01];
            let half = [0.014 + 0.008 * which, tall, 0.12];
            b.block(at, half, 0.004, stuff::PLAIN, color);
        }
    }
}

/// Builds the whole cottage.
pub fn build() -> Cottage {
    let mut b = Builder::default();
    let mut parts = vec![Part {
        opening: 0,
        motion: Motion::Still,
    }];

    // The ground, the floorboards and the walls.
    let far = 60.0;
    let ground = [
        [-far, 0.0, -far],
        [far, 0.0, -far],
        [far, 0.0, far],
        [-far, 0.0, far],
    ];
    b.quad(ground, UPRIGHT, stuff::GROUND, [1.0; 3]);
    let inner = [HALF_WIDTH - 0.2, HALF_DEPTH - 0.2];
    b.block(
        [0.0, 0.015, 0.0],
        [inner[0], 0.015, inner[1]],
        0.0,
        stuff::BOARDS,
        [1.0; 3],
    );
    let mut coping = Builder::default();
    for side in 0..WALLS {
        // The fronts and backs run the whole width; the ends fit between them.
        let whole = matches!(side, 0 | 2 | 4 | 6 | 7 | 9);
        let length = 2.0 * (wall_half(side) - if whole { 0.0 } else { THICK });
        let mut holes = Vec::new();
        let mut round = None;
        if side == 1 {
            // The way through to the kitchen.
            holes.push([-DOORWAY, DOORWAY, -0.1, DOORWAY_HIGH]);
        }
        for o in OPENINGS.iter().filter(|o| o.wall == side) {
            let middle = if o.door { DOOR_AT } else { WINDOW_AT };
            if o.name == "round window" {
                round = Some(([o.along, middle], o.half[0]));
            }
            let top = if o.name == "panelled front door" {
                0.99
            } else {
                o.half[1]
            };
            let bottom = if o.door { -1.0 } else { -o.half[1] };
            holes.push([
                o.along - o.half[0],
                o.along + o.half[0],
                middle + bottom,
                middle + top,
            ]);
        }
        let frame = wall_frame(side);
        b.frame = Some(frame);
        wall(&mut b, length, &holes, round);
        // The stone along the top.
        coping.frame = Some(frame);
        coping.stone(
            [0.0, HEIGHT + 0.035, -0.11],
            [length / 2.0 + if whole { 0.05 } else { 0.0 }, 0.035, 0.18],
        );
    }

    for (which, o) in OPENINGS.iter().enumerate() {
        let mut frame = wall_frame(o.wall);
        frame.origin = add(frame.origin, scale(frame.across, o.along));
        b.frame = Some(frame);
        match which {
            0 => front_door(&mut b, &mut parts, frame, which),
            1 | 2 | 6 => sash_window(&mut b, &mut parts, frame, which),
            3 => french_doors(&mut b, &mut parts, frame, which),
            4 => round_window(&mut b, &mut parts, frame, which),
            8 => bathroom_door(&mut b, &mut parts, frame, which),
            _ => cottage_window(&mut b, &mut parts, frame, which),
        }
    }

    // The frame of the way through, in oak.
    b.frame = Some(wall_frame(1));
    for side in [-1.0, 1.0] {
        b.block(
            [side * DOORWAY, DOORWAY_HIGH / 2.0, -THICK / 2.0],
            [0.035, DOORWAY_HIGH / 2.0, THICK / 2.0 + 0.015],
            0.01,
            stuff::WOOD,
            OAK,
        );
    }
    b.block(
        [0.0, DOORWAY_HIGH + 0.035, -THICK / 2.0],
        [DOORWAY + 0.07, 0.045, THICK / 2.0 + 0.015],
        0.01,
        stuff::WOOD,
        OAK,
    );

    b.frame = None;
    kitchen::furnish(&mut b);
    washroom::furnish(&mut b);

    // The furniture, standing on the boards where the other cottage has it.
    let stand = |x: f32, z: f32, angle: f32| {
        // The other program turns the place looked at, so this turns back.
        Frame::WORLD.turned([x, 0.03, z], angle)
    };
    let at = stand(-1.66, -1.55, 0.0);
    b.frame = Some(at);
    fireplace(&mut b);
    b.frame = Some(stand(-1.56, -0.43, 0.0));
    coffee_table(&mut b);
    b.frame = Some(stand(-1.55, 0.95, 3.02));
    armchair(&mut b);
    let at = stand(1.15, 0.2, std::f32::consts::FRAC_PI_2);
    b.frame = Some(at);
    dining_table(&mut b, at);
    b.frame = Some(stand(1.72, -1.68, 0.0));
    bookcase(&mut b);

    Cottage {
        coping: coping.solid,
        solid: b.solid,
        glass: b.glass,
        parts,
    }
}

#[cfg(test)]
mod tests {
    use super::{PARTS, build};
    use crate::shapes::stuff;

    #[test]
    fn a_mug_stands_wherever_the_shader_shades_one() {
        let shader = include_str!("cottage.wgsl");
        let list = shader.split("const MUGS = ").nth(1).expect("the list");
        let list = list.split(");").next().expect("its end");
        let mugs: Vec<[f32; 3]> = list
            .lines()
            .filter_map(|line| line.trim().strip_prefix("vec3<f32>("))
            .map(|line| {
                let mut numbers = line
                    .trim_end_matches(['(', ')', ','])
                    .split(", ")
                    .map(|n| n.parse().expect("a number"));
                std::array::from_fn(|_| numbers.next().expect("three"))
            })
            .collect();
        assert_eq!(mugs.len(), 5);
        let cottage = build();
        for [x, y, z] in mugs {
            // The lowest enamel there is the mug's base, on the table.
            let base = cottage
                .solid
                .iter()
                .filter(|v| v.look & 255 == stuff::ENAMEL)
                .filter(|v| (v.position[0] - x).hypot(v.position[2] - z) < 0.035)
                .filter(|v| (v.position[1] - y).abs() < 0.08)
                .map(|v| v.position[1])
                .fold(f32::MAX, f32::min);
            assert!((base - y).abs() < 0.003, "{x} {y} {z}: {base}");
        }
    }

    #[test]
    fn every_corner_is_on_a_known_part() {
        let cottage = build();
        assert!(cottage.parts.len() <= PARTS);
        assert!(!cottage.glass.is_empty());
        for vertex in cottage.solid.iter().chain(&cottage.glass) {
            assert!((vertex.look >> 8) < cottage.parts.len() as u32);
            assert!(vertex.position.iter().all(|v| v.is_finite()));
        }
    }
}
