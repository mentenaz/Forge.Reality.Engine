// SPDX-License-Identifier: GPL-3.0-or-later
//! The bathroom built on to the cottage's left-hand end: the bathroom study's
//! pieces stood round it, its tiles, and what of it is in a walker's way.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::bathroom::{self, SAGE};
use crate::cottage::{
    BATH_DOOR, BATH_MIDDLE, BATH_SWUNG, HALF_DEPTH, HALF_WIDTH, KITCHEN_HALF_DEPTH, KITCHEN_WIDTH,
    OPENINGS, THICK,
};
use crate::shapes::{Builder, Frame, stuff};
use crate::walk::Inner;

/// The inner faces of the end wall and of the front and back ones.
const END: f32 = -(HALF_WIDTH + KITCHEN_WIDTH - THICK);
const DEEP: f32 = KITCHEN_HALF_DEPTH - THICK;
/// The middle of the floor along x, and half its width.
const MIDDLE: f32 = (END - HALF_WIDTH) / 2.0;
const HALF: f32 = (-HALF_WIDTH - END) / 2.0;

/// The door, as a walker meets it.
pub const DOOR: Inner = Inner {
    which: OPENINGS.len() - 1,
    hinge: [-HALF_WIDTH + 0.02, BATH_DOOR - 0.04],
    length: 2.0 * (BATH_DOOR - 0.04),
    swung: BATH_SWUNG,
};

/// Everything in the bathroom, placed in the world.
pub fn furnish(b: &mut Builder) {
    b.frame = None;
    bathroom::floor(b, [END, -HALF_WIDTH], [-DEEP, DEEP]);
    // Each wall in turn: x along it and z out from it into the room. The end
    // wall's tiles stop under the window.
    let facing = |x: f32, z: f32, angle: f32| Some(Frame::WORLD.turned([x, 0.0, z], angle));
    b.frame = facing(MIDDLE, -DEEP, 0.0);
    bathroom::dado(b, [-HALF, HALF], 0.0, 12);
    b.frame = facing(MIDDLE, DEEP, PI);
    bathroom::dado(b, [-HALF, HALF], 0.0, 12);
    b.frame = facing(END, 0.0, -FRAC_PI_2);
    bathroom::dado(b, [-DEEP, DEEP], 0.0, 7);
    // Either side of the door.
    b.frame = facing(-HALF_WIDTH, 0.0, FRAC_PI_2);
    for side in [[-DEEP, -BATH_DOOR - 0.04], [BATH_DOOR + 0.04, DEEP]] {
        bathroom::dado(b, side, 0.0, 12);
    }

    // The bath, shelf and towels along the back.
    b.frame = Some(Frame::WORLD.turned([MIDDLE, 0.03, -DEEP + 0.01], 0.0));
    bathroom::bath(b, [-0.31, 0.47]);
    bathroom::shelf(b, [-0.31, 1.52], 0.55);
    bathroom::towel_rail(b, 0.87);
    b.block(
        [-0.2, 0.008, 1.08],
        [0.38, 0.008, 0.19],
        0.007,
        stuff::CLOTH,
        SAGE,
    );
    // The basin and toilet along the front, where x runs the other way.
    b.frame = Some(Frame::WORLD.turned([MIDDLE, 0.03, DEEP - 0.01], PI));
    bathroom::basin(b, 0.53);
    bathroom::mirror(b, [0.53, 1.55]);
    bathroom::toilet(b, -0.57);
    b.frame = None;
}

/// The bathroom's walls, the house wall either side of its door, and what
/// stands in it, each as its middle and half its size.
pub fn solids() -> Vec<[f32; 4]> {
    let wall = KITCHEN_HALF_DEPTH - THICK / 2.0;
    let clear = BATH_DOOR - 0.03;
    let mut all = vec![
        [BATH_MIDDLE, wall, KITCHEN_WIDTH / 2.0, THICK / 2.0],
        [BATH_MIDDLE, -wall, KITCHEN_WIDTH / 2.0, THICK / 2.0],
        [END - THICK / 2.0, 0.0, THICK / 2.0, KITCHEN_HALF_DEPTH],
        // The bath, the basin, the toilet and the towels.
        [MIDDLE - 0.31, -DEEP + 0.47, 0.82, 0.42],
        [MIDDLE - 0.53, DEEP - 0.25, 0.3, 0.25],
        [MIDDLE + 0.57, DEEP - 0.38, 0.24, 0.3],
        [MIDDLE + 0.87, -DEEP + 0.05, 0.26, 0.07],
    ];
    for side in [-1.0, 1.0] {
        all.push([
            -(HALF_WIDTH - THICK / 2.0),
            side * (clear + HALF_DEPTH) / 2.0,
            THICK / 2.0,
            (HALF_DEPTH - clear) / 2.0,
        ]);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::{DOOR, END};
    use crate::cottage::HALF_WIDTH;
    use crate::kitchen;
    use crate::walk::Walker;

    /// Steps left from the living room, and says how far along x that gets.
    fn leftward(open: f32) -> f32 {
        let mut walker = Walker::among(kitchen::solids());
        walker.inner = Some(DOOR);
        walker.at = [-2.25, 0.0];
        let mut doors = [0.0; 9];
        doors[DOOR.which] = open;
        for _ in 0..100 {
            walker.advance(0.0, -1.0, 0.05, &doors);
        }
        walker.at[0]
    }

    #[test]
    fn the_door_keeps_one_out_until_it_is_opened() {
        assert!(leftward(0.0) > -HALF_WIDTH);
        assert!(leftward(1.0) < END + 0.4);
    }
}
