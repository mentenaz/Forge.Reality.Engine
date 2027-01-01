// SPDX-License-Identifier: GPL-3.0-or-later
//! What is in the kitchen: a tiled floor, a run of cupboards with a sink under
//! the back window, a range at the front, and shelves and pans. And what of it
//! all is in a walker's way.

use crate::cottage::{
    DOORWAY, HALF_DEPTH, HALF_WIDTH, KITCHEN_HALF_DEPTH, KITCHEN_MIDDLE, KITCHEN_WIDTH, THICK,
};
use crate::shapes::{Builder, V, stuff};
use crate::walk::SOLIDS;

const CREAM: V = [0.62, 0.55, 0.38];
const OAK: V = [0.23, 0.12, 0.05];
const WHITE: V = [0.75, 0.74, 0.7];
const BRASS: V = [0.55, 0.36, 0.1];
const IRON: V = [0.02, 0.02, 0.022];
const COPPER: V = [0.5, 0.17, 0.07];
const QUARRY: [V; 2] = [[0.32, 0.1, 0.05], [0.2, 0.07, 0.045]];

/// The inner faces of the kitchen's end and back walls.
const END: f32 = HALF_WIDTH + KITCHEN_WIDTH - THICK;
const DEEP: f32 = KITCHEN_HALF_DEPTH - THICK;

/// Where the run of cupboards starts along x, and where the range does.
const RUN: f32 = HALF_WIDTH + 0.06;
const RANGE: f32 = END - 0.93;

fn floor(b: &mut Builder) {
    const TILE: f32 = 0.3;
    let (left, right) = (HALF_WIDTH - 0.2, END + 0.05);
    let mut x = left;
    let mut column = 0;
    while x < right - 0.01 {
        let wide = TILE.min(right - x);
        let mut z = -DEEP - 0.05;
        let mut row = 0;
        while z < DEEP + 0.04 {
            let deep = TILE.min(DEEP + 0.05 - z);
            b.block(
                [x + wide / 2.0, 0.0155, z + deep / 2.0],
                [wide / 2.0 - 0.002, 0.0155, deep / 2.0 - 0.002],
                0.0,
                stuff::SHINY,
                QUARRY[(column + row) % 2],
            );
            z += TILE;
            row += 1;
        }
        x += TILE;
        column += 1;
    }
}

/// Cupboards with an oak top along the back wall, and the sink let into it.
fn cupboards(b: &mut Builder) {
    let z = -DEEP + 0.28;
    let wide = (END - 0.02 - RUN) / 4.0;
    for i in 0..4_u8 {
        let x = RUN + wide * (f32::from(i) + 0.5);
        b.block(
            [x, 0.46, z],
            [wide / 2.0, 0.39, 0.27],
            0.006,
            stuff::SHINY,
            CREAM,
        );
        // A drawer over a door, each with its knob.
        for (y, half) in [(0.75, 0.07), (0.37, 0.27)] {
            b.block(
                [x, y, z + 0.275],
                [wide / 2.0 - 0.04, half, 0.012],
                0.006,
                stuff::SHINY,
                CREAM,
            );
        }
        for y in [0.75, 0.56] {
            b.block(
                [x, y, z + 0.3],
                [0.018, 0.018, 0.015],
                0.012,
                stuff::SHINY,
                BRASS,
            );
        }
    }
    let middle = (RUN + END) / 2.0;
    b.block(
        [middle, 0.875, z + 0.02],
        [(END - RUN) / 2.0, 0.028, 0.31],
        0.008,
        stuff::WOOD,
        OAK,
    );
    // The sink, its rim standing a little proud of the top, and the tap.
    let x = KITCHEN_MIDDLE;
    for side in [-1.0, 1.0] {
        b.block(
            [x + side * 0.3, 0.86, z + 0.06],
            [0.035, 0.075, 0.25],
            0.02,
            stuff::SHINY,
            WHITE,
        );
        b.block(
            [x, 0.86, z + 0.06 + side * 0.22],
            [0.3, 0.075, 0.035],
            0.02,
            stuff::SHINY,
            WHITE,
        );
    }
    b.block(
        [x, 0.905, z + 0.06],
        [0.27, 0.004, 0.2],
        0.0,
        stuff::SHINY,
        [0.4, 0.42, 0.42],
    );
    let spout = [x, 1.15, z - 0.2];
    b.rod([x, 0.9, z - 0.2], spout, 0.018, stuff::SHINY, BRASS);
    b.rod(spout, [x, 1.11, z - 0.03], 0.015, stuff::SHINY, BRASS);
    // A bowl and a jug on the top.
    b.turned(
        [RUN + 0.35, 0.9, z],
        &[
            [0.0, 0.0],
            [0.08, 0.01],
            [0.16, 0.09],
            [0.14, 0.085],
            [0.0, 0.03],
        ],
        stuff::SHINY,
        [0.45, 0.16, 0.07],
    );
    b.turned(
        [END - 0.3, 0.9, z],
        &[
            [0.0, 0.0],
            [0.07, 0.01],
            [0.09, 0.1],
            [0.05, 0.19],
            [0.065, 0.24],
            [0.0, 0.22],
        ],
        stuff::SHINY,
        [0.08, 0.16, 0.28],
    );
}

/// Shelves either side of the back window, with jars.
fn shelves(b: &mut Builder) {
    let z = -DEEP + 0.11;
    for (from, to) in [(RUN + 0.05, RUN + 0.68), (END - 0.68, END - 0.05)] {
        for y in [1.42, 1.82] {
            b.block(
                [(from + to) / 2.0, y, z],
                [(to - from) / 2.0, 0.018, 0.11],
                0.005,
                stuff::WOOD,
                OAK,
            );
            let mut x = from + 0.09;
            let mut n = 0;
            while x < to - 0.05 {
                let tall = [0.17, 0.13, 0.21][n % 3];
                b.turned(
                    [x, y + 0.018, z],
                    &[
                        [0.0, 0.0],
                        [0.06, 0.005],
                        [0.062, tall - 0.04],
                        [0.04, tall - 0.02],
                        [0.046, tall],
                        [0.0, tall],
                    ],
                    stuff::SHINY,
                    [[0.5, 0.42, 0.25], [0.12, 0.2, 0.14], [0.55, 0.53, 0.47]][n % 3],
                );
                x += 0.15;
                n += 1;
            }
        }
    }
}

/// A cream range against the front wall, its pipe, kettle and pans.
fn range(b: &mut Builder) {
    let (x, z) = (RANGE + 0.45, DEEP - 0.3);
    b.block([x, 0.46, z], [0.45, 0.4, 0.29], 0.025, stuff::SHINY, CREAM);
    b.block([x, 0.05, z], [0.42, 0.04, 0.26], 0.005, stuff::PLAIN, IRON);
    // The doors face into the room, with a rail above them.
    for (side, y) in [(-1.0, 0.6), (1.0, 0.6), (-1.0, 0.27), (1.0, 0.27)] {
        b.block(
            [x + side * 0.22, y, z - 0.3],
            [0.17, 0.13, 0.012],
            0.01,
            stuff::SHINY,
            CREAM,
        );
        b.block(
            [x + side * 0.22, y + 0.08, z - 0.325],
            [0.07, 0.012, 0.012],
            0.008,
            stuff::SHINY,
            IRON,
        );
    }
    b.rod(
        [x - 0.42, 0.8, z - 0.34],
        [x + 0.42, 0.8, z - 0.34],
        0.014,
        stuff::SHINY,
        BRASS,
    );
    b.block([x, 0.88, z], [0.47, 0.022, 0.3], 0.01, stuff::SHINY, IRON);
    for side in [-1.0, 1.0] {
        b.turned(
            [x + side * 0.22, 0.9, z],
            &[[0.15, 0.0], [0.15, 0.02], [0.11, 0.035], [0.0, 0.04]],
            stuff::SHINY,
            [0.35, 0.36, 0.37],
        );
    }
    b.turned(
        [x - 0.22, 0.94, z],
        &[
            [0.0, 0.0],
            [0.11, 0.005],
            [0.12, 0.09],
            [0.07, 0.15],
            [0.02, 0.16],
            [0.02, 0.19],
            [0.0, 0.19],
        ],
        stuff::SHINY,
        COPPER,
    );
    b.rod(
        [x - 0.13, 1.01, z],
        [x - 0.04, 1.08, z],
        0.016,
        stuff::SHINY,
        COPPER,
    );
    b.rod(
        [x + 0.3, 0.9, DEEP - 0.1],
        [x + 0.3, 2.57, DEEP - 0.1],
        0.07,
        stuff::PLAIN,
        IRON,
    );
    // Copper pans hanging from a rail.
    let rail = DEEP - 0.06;
    b.rod(
        [x - 0.45, 1.75, rail],
        [x + 0.18, 1.75, rail],
        0.012,
        stuff::SHINY,
        BRASS,
    );
    for (at, across) in [(-0.34, 0.11), (-0.1, 0.085), (0.09, 0.065)] {
        let hung = 1.75 - 0.14 - across;
        b.rod(
            [x + at, 1.75, rail],
            [x + at, hung, rail],
            0.009,
            stuff::SHINY,
            IRON,
        );
        b.ring(
            [x + at, hung - across / 2.0, rail],
            [0.0, across],
            0.02,
            stuff::SHINY,
            COPPER,
        );
    }
}

/// Everything in the kitchen, placed in the world.
pub fn furnish(b: &mut Builder) {
    floor(b);
    cupboards(b);
    shelves(b);
    range(b);
}

/// What is in a walker's way with the kitchen built, each as its middle and
/// half its size.
pub fn solids() -> Vec<[f32; 4]> {
    let right = HALF_WIDTH - THICK / 2.0;
    // The house's things, less its right-hand wall and its dining table.
    let mut all: Vec<[f32; 4]> = SOLIDS
        .into_iter()
        .filter(|s| s[0] != right && s[0] != 1.5)
        .collect();
    let clear = DOORWAY - 0.035;
    for side in [-1.0, 1.0] {
        all.push([
            right,
            side * (clear + HALF_DEPTH) / 2.0,
            THICK / 2.0,
            (HALF_DEPTH - clear) / 2.0,
        ]);
        all.push([
            KITCHEN_MIDDLE,
            side * (KITCHEN_HALF_DEPTH - THICK / 2.0),
            KITCHEN_WIDTH / 2.0,
            THICK / 2.0,
        ]);
    }
    all.push([END + THICK / 2.0, 0.0, THICK / 2.0, KITCHEN_HALF_DEPTH]);
    // The dining table where it now stands, the cupboards and the range.
    all.push([1.15, 0.2, 0.75, 0.75]);
    all.push([(RUN + END) / 2.0, -DEEP + 0.3, (END - RUN) / 2.0, 0.3]);
    all.push([RANGE + 0.45, DEEP - 0.3, 0.47, 0.32]);
    all
}

#[cfg(test)]
mod tests {
    use super::{END, HALF_WIDTH, solids};
    use crate::walk::Walker;

    /// Steps to the right from a place, and says how far along x that gets.
    fn sideways(from: [f32; 2]) -> f32 {
        let mut walker = Walker::among(solids());
        walker.at = from;
        for _ in 0..100 {
            walker.advance(0.0, 1.0, 0.05, &[0.0; 8]);
        }
        walker.at[0]
    }

    #[test]
    fn the_doorway_leads_to_the_kitchen() {
        assert!(sideways([2.2, 0.0]) > END - 0.3);
        assert!(sideways([2.2, 1.2]) < HALF_WIDTH);
    }
}
