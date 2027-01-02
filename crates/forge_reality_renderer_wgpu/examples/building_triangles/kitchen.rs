// SPDX-License-Identifier: GPL-3.0-or-later
//! The kitchen's tiled floor, its furniture from the kitchen study, and what of
//! it all is in a walker's way.

use crate::cottage::{
    DOORWAY, HALF_DEPTH, HALF_WIDTH, KITCHEN_HALF_DEPTH, KITCHEN_MIDDLE, KITCHEN_WIDTH, THICK,
};
use crate::larder;
use crate::pieces;
use crate::shapes::{Builder, V, stuff};
use crate::walk::SOLIDS;
use crate::washroom;

const QUARRY: [V; 2] = [[0.32, 0.1, 0.05], [0.2, 0.07, 0.045]];

/// The inner faces of the kitchen's end and back walls.
const END: f32 = HALF_WIDTH + KITCHEN_WIDTH - THICK;
const DEEP: f32 = KITCHEN_HALF_DEPTH - THICK;

/// Where the run of cupboards starts along x.
const RUN: f32 = HALF_WIDTH + 0.06;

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

/// Everything in the kitchen, placed in the world.
pub fn furnish(b: &mut Builder) {
    floor(b);
    pieces::kitchen(b, HALF_WIDTH, END, DEEP, KITCHEN_MIDDLE);
    larder::fill(b, HALF_WIDTH, END, DEEP);
}

/// What is in a walker's way with the kitchen built, each as its middle and
/// half its size.
pub fn solids() -> Vec<[f32; 4]> {
    let right = HALF_WIDTH - THICK / 2.0;
    // The house's things, less its right-hand wall and its dining table.
    let mut all: Vec<[f32; 4]> = SOLIDS
        .into_iter()
        .filter(|s| s[0].abs() != right && s[0] != 1.5)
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
    all.push([(RUN + END) / 2.0, -DEEP + 0.32, (END - RUN) / 2.0, 0.32]);
    all.push([END - 0.53, DEEP - 0.32, 0.52, 0.32]);
    all.extend(larder::solids(HALF_WIDTH, END, DEEP));
    all.extend(washroom::solids());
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
        // As far as the stools at the breakfast table.
        assert!(sideways([2.2, 0.0]) > END - 1.2);
        assert!(sideways([2.2, 1.2]) < HALF_WIDTH);
    }
}
