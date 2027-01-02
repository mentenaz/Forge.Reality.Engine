// SPDX-License-Identifier: GPL-3.0-or-later
//! What stands in each room. The appliances and the dining table come from the
//! fittings study and the washroom's pieces from the bathroom study; the beds,
//! seats and cupboards are built here. Each is placed in a frame whose x runs
//! along a wall and z out from it into the room.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::bathroom;
use crate::house::raised;
use crate::house::{CREAM, DARK_OAK, OAK, slab};
use crate::plan::RISE;
use crate::plan::ROOMS;
use crate::sets;
use crate::shapes::{Builder, Frame, V, stuff};

const WHITE: V = [0.72, 0.71, 0.67];
const BRASS: V = [0.5, 0.36, 0.1];
const CHROME: V = [0.55, 0.57, 0.6];
const BLACK: V = [0.012, 0.012, 0.015];
const TEAL: V = [0.035, 0.13, 0.16];
const RUST: V = [0.38, 0.09, 0.035];
const MUSTARD: V = [0.5, 0.3, 0.035];
const NAVY: V = [0.025, 0.05, 0.14];
const GREEN: V = [0.07, 0.15, 0.08];

/// Which way out from a wall a thing faces.
#[derive(Clone, Copy)]
enum Faces {
    /// Into the room from its back wall, toward +z.
    Front,
    Back,
    Right,
    Left,
}

/// Builds against a wall: `at` is a place on its face as x and z, on the floor.
fn against(b: &mut Builder, at: [f32; 2], faces: Faces, build: impl FnOnce(&mut Builder)) {
    let angle = match faces {
        Faces::Front => 0.0,
        Faces::Back => PI,
        Faces::Right => -FRAC_PI_2,
        Faces::Left => FRAC_PI_2,
    };
    b.frame = Some(Frame::WORLD.turned([at[0], 0.03, at[1]], angle));
    build(b);
    b.frame = None;
}

fn legs(b: &mut Builder, [x, z]: [f32; 2], [wide, deep]: [f32; 2], high: f32, color: V) {
    for dx in [-wide, wide] {
        for dz in [-deep, deep] {
            b.rod(
                [x + dx, 0.0, z + dz],
                [x + dx, high, z + dz],
                0.025,
                stuff::WOOD,
                color,
            );
        }
    }
}

fn rug(b: &mut Builder, sides: [f32; 4]) {
    slab(b, sides, [0.03, 0.038], 0.003, stuff::RUG, [1.0; 3]);
}

/// A bed with its head against the wall.
fn bed(b: &mut Builder, wide: f32, cover: V) {
    let half = wide / 2.0;
    legs(b, [0.0, 1.06], [half - 0.06, 0.98], 0.2, DARK_OAK);
    b.block(
        [0.0, 0.25, 1.06],
        [half + 0.03, 0.09, 1.04],
        0.02,
        stuff::WOOD,
        OAK,
    );
    b.block(
        [0.0, 0.7, 0.04],
        [half + 0.06, 0.5, 0.035],
        0.03,
        stuff::WOOD,
        DARK_OAK,
    );
    b.block(
        [0.0, 0.43, 1.07],
        [half - 0.02, 0.11, 1.0],
        0.07,
        stuff::CLOTH,
        WHITE,
    );
    // The cover, turned down below the pillows and hanging at the sides.
    b.block(
        [0.0, 0.5, 1.34],
        [half + 0.015, 0.075, 0.76],
        0.05,
        stuff::CLOTH,
        cover,
    );
    b.block(
        [0.0, 0.555, 0.62],
        [half + 0.018, 0.03, 0.1],
        0.025,
        stuff::CLOTH,
        WHITE,
    );
    b.block(
        [0.0, 0.565, 1.75],
        [half + 0.022, 0.025, 0.2],
        0.018,
        stuff::CLOTH,
        CREAM,
    );
    let pillows: &[f32] = if wide > 1.2 { &[-0.25, 0.25] } else { &[0.0] };
    for &at in pillows {
        b.block(
            [at * wide, 0.6, 0.3],
            [if wide > 1.2 { wide * 0.21 } else { 0.34 }, 0.075, 0.18],
            0.07,
            stuff::CLOTH,
            WHITE,
        );
    }
}

/// A bedside table with a lamp on it.
fn bedside(b: &mut Builder, x: f32) {
    legs(b, [x, 0.22], [0.17, 0.15], 0.34, OAK);
    b.block([x, 0.43, 0.22], [0.22, 0.11, 0.2], 0.012, stuff::WOOD, OAK);
    b.ball([x, 0.45, 0.43], 0.02, stuff::METAL, BRASS);
    b.turned(
        [x, 0.54, 0.2],
        &[[0.07, 0.0], [0.03, 0.03], [0.02, 0.2], [0.0, 0.22]],
        stuff::SHINY,
        TEAL,
    );
    b.turned(
        [x, 0.74, 0.2],
        &[
            [0.13, 0.0],
            [0.08, 0.16],
            [0.07, 0.16],
            [0.11, 0.01],
            [0.13, 0.0],
        ],
        stuff::CLOTH,
        CREAM,
    );
}

/// A wardrobe with two doors.
fn wardrobe(b: &mut Builder, wide: f32, color: V) {
    let half = wide / 2.0;
    b.block(
        [0.0, 1.08, 0.3],
        [half, 1.06, 0.29],
        0.015,
        stuff::SHINY,
        color,
    );
    b.block(
        [0.0, 2.17, 0.31],
        [half + 0.03, 0.035, 0.32],
        0.015,
        stuff::WOOD,
        OAK,
    );
    for side in [-1.0, 1.0] {
        b.block(
            [side * half / 2.0, 1.1, 0.6],
            [half / 2.0 - 0.02, 0.98, 0.012],
            0.008,
            stuff::SHINY,
            color,
        );
        b.block(
            [side * half / 2.0, 1.1, 0.615],
            [half / 2.0 - 0.1, 0.86, 0.006],
            0.004,
            stuff::SHINY,
            color,
        );
        b.rod(
            [side * 0.05, 0.98, 0.645],
            [side * 0.05, 1.22, 0.645],
            0.012,
            stuff::METAL,
            BRASS,
        );
    }
}

/// A picture in a frame, its colours in bands.
fn picture(b: &mut Builder, [x, y]: [f32; 2], [wide, high]: [f32; 2], colors: [V; 3]) {
    b.block(
        [x, y, 0.015],
        [wide / 2.0 + 0.04, high / 2.0 + 0.04, 0.015],
        0.008,
        stuff::WOOD,
        DARK_OAK,
    );
    for (i, color) in colors.into_iter().enumerate() {
        let part = high / 3.0;
        let at = y + high / 2.0 - part * (i as f32 + 0.5);
        b.block(
            [x, at, 0.032],
            [wide / 2.0, part / 2.0, 0.002],
            0.0,
            stuff::PLAIN,
            color,
        );
    }
}

fn bookcase(b: &mut Builder, wide: f32) {
    let half = wide / 2.0;
    for x in [-half, half] {
        b.block([x, 0.95, 0.17], [0.02, 0.95, 0.16], 0.005, stuff::WOOD, OAK);
    }
    b.block(
        [0.0, 0.95, 0.015],
        [half, 0.95, 0.012],
        0.0,
        stuff::WOOD,
        DARK_OAK,
    );
    let colors = [RUST, NAVY, GREEN, MUSTARD, TEAL, CREAM];
    for (row, y) in [0.06, 0.52, 0.98, 1.44, 1.9].into_iter().enumerate() {
        b.block([0.0, y, 0.17], [half, 0.018, 0.16], 0.005, stuff::WOOD, OAK);
        if row == 4 {
            continue;
        }
        let mut x = -half + 0.05;
        let mut i = row * 5;
        while x < half - 0.14 {
            let thick = 0.016 + 0.006 * (i % 4) as f32;
            let tall = 0.13 + 0.022 * (i * 3 % 6) as f32;
            b.block(
                [x + thick, y + 0.018 + tall, 0.18],
                [thick - 0.002, tall, 0.11],
                0.004,
                stuff::CLOTH,
                colors[i % 6],
            );
            x += 2.0 * thick;
            i += 1;
        }
    }
}

/// A sofa of so many seats, its back to the wall side of the frame.
fn sofa(b: &mut Builder, seats: usize, color: V) {
    let half = 0.34 * seats as f32;
    legs(b, [0.0, 0.45], [half + 0.08, 0.34], 0.1, DARK_OAK);
    b.block(
        [0.0, 0.23, 0.45],
        [half + 0.14, 0.13, 0.43],
        0.05,
        stuff::CLOTH,
        color,
    );
    b.block(
        [0.0, 0.62, 0.14],
        [half + 0.14, 0.28, 0.12],
        0.1,
        stuff::CLOTH,
        color,
    );
    for side in [-1.0, 1.0] {
        b.block(
            [side * (half + 0.07), 0.45, 0.47],
            [0.1, 0.16, 0.41],
            0.09,
            stuff::CLOTH,
            color,
        );
    }
    for i in 0..seats {
        let x = -half + 0.68 * (i as f32 + 0.5);
        b.block(
            [x - 0.0, 0.42, 0.55],
            [0.325, 0.08, 0.31],
            0.07,
            stuff::CLOTH,
            color,
        );
        b.block(
            [x, 0.68, 0.3],
            [0.31, 0.2, 0.09],
            0.085,
            stuff::CLOTH,
            color,
        );
    }
    b.block(
        [-half + 0.16, 0.65, 0.42],
        [0.17, 0.17, 0.07],
        0.065,
        stuff::CLOTH,
        MUSTARD,
    );
    b.block(
        [half - 0.16, 0.65, 0.42],
        [0.17, 0.17, 0.07],
        0.065,
        stuff::CLOTH,
        RUST,
    );
}

fn lounge(b: &mut Builder, [left, right, back, front]: [f32; 4]) {
    let mx = -7.6;
    rug(b, [mx - 1.5, mx + 1.5, back + 0.75, front - 0.55]);
    // The long sofa faces the television on the back wall.
    against(b, [mx, front - 0.05], Faces::Back, |b| sofa(b, 3, TEAL));
    against(b, [mx - 2.0, 2.0], Faces::Right, |b| sofa(b, 1, MUSTARD));
    against(b, [mx, back], Faces::Front, |b| {
        legs(b, [0.0, 0.26], [0.85, 0.16], 0.14, DARK_OAK);
        b.block(
            [0.0, 0.33, 0.26],
            [0.95, 0.19, 0.22],
            0.015,
            stuff::WOOD,
            OAK,
        );
        for x in [-0.46, 0.46] {
            b.block(
                [x, 0.33, 0.485],
                [0.4, 0.14, 0.008],
                0.005,
                stuff::WOOD,
                DARK_OAK,
            );
        }
        b.block(
            [0.0, 0.57, 0.24],
            [0.2, 0.012, 0.13],
            0.004,
            stuff::ENAMEL,
            BLACK,
        );
        b.rod(
            [0.0, 0.57, 0.22],
            [0.0, 0.75, 0.22],
            0.02,
            stuff::ENAMEL,
            BLACK,
        );
        b.block(
            [0.0, 1.12, 0.22],
            [0.76, 0.43, 0.022],
            0.01,
            stuff::ENAMEL,
            BLACK,
        );
    });
    // A low table before the sofa.
    legs(b, [mx, 2.05], [0.48, 0.22], 0.38, DARK_OAK);
    b.block(
        [mx, 0.42, 2.05],
        [0.56, 0.025, 0.3],
        0.012,
        stuff::WOOD,
        OAK,
    );
    b.block(
        [mx - 0.2, 0.47, 2.0],
        [0.16, 0.022, 0.11],
        0.006,
        stuff::CLOTH,
        RUST,
    );
    b.turned(
        [mx + 0.22, 0.445, 2.08],
        &[
            [0.05, 0.0],
            [0.13, 0.07],
            [0.12, 0.075],
            [0.04, 0.012],
            [0.0, 0.012],
        ],
        stuff::SHINY,
        TEAL,
    );
    against(b, [right - 0.0, 2.65], Faces::Left, |b| bookcase(b, 1.3));
    against(b, [left, 0.9], Faces::Right, |b| {
        // A standard lamp in the corner.
        b.turned(
            [0.0, 0.0, 0.3],
            &[[0.15, 0.0], [0.13, 0.03], [0.02, 0.06], [0.0, 0.06]],
            stuff::METAL,
            BRASS,
        );
        b.rod(
            [0.0, 0.05, 0.3],
            [0.0, 1.5, 0.3],
            0.016,
            stuff::METAL,
            BRASS,
        );
        b.turned(
            [0.0, 1.45, 0.3],
            &[
                [0.22, 0.0],
                [0.12, 0.28],
                [0.11, 0.28],
                [0.2, 0.01],
                [0.22, 0.0],
            ],
            stuff::CLOTH,
            CREAM,
        );
        b.ball([0.0, 1.55, 0.3], 0.05, stuff::BULB, [1.0, 0.85, 0.6]);
    });
    against(b, [right, 1.35], Faces::Left, |b| {
        picture(
            b,
            [0.0, 1.5],
            [0.8, 0.55],
            [[0.3, 0.45, 0.65], [0.15, 0.25, 0.12], [0.45, 0.33, 0.1]],
        );
    });
}

fn dining_room(b: &mut Builder, [_, right, back, _]: [f32; 4]) {
    let mx = 3.6;
    rug(b, [mx - 1.55, mx + 1.55, back + 0.55, back + 2.75]);
    against(b, [mx, back], Faces::Front, |b| sets::laid(b, 1.65, true));
    // The dresser along the end wall, and pictures on the kitchen wall.
    against(b, [right, 2.15], Faces::Left, sets::dressers);
    for (x, colors) in [(1.0, [RUST, CREAM, GREEN]), (2.25, [NAVY, TEAL, CREAM])] {
        against(b, [x, back], Faces::Front, |b| {
            picture(b, [0.0, 1.55], [0.55, 0.7], colors)
        });
    }
}

fn kitchen(b: &mut Builder, [left, right, back, _]: [f32; 4]) {
    // The sink under the window, and along the sides the ovens, the fridge and
    // dishwasher, and the worktop with its small appliances.
    against(b, [4.12, back], Faces::Front, sets::sink);
    against(b, [right, -4.4], Faces::Left, sets::ovens);
    against(b, [right, -1.9], Faces::Left, sets::machines);
    against(b, [left, -3.9], Faces::Right, sets::electrics);
    // An island with stools.
    let (x, z) = (4.5, -2.5);
    slab(
        b,
        [x - 0.4, x + 0.4, z - 0.9, z + 0.9],
        [0.03, 0.9],
        0.015,
        stuff::SHINY,
        [0.07, 0.17, 0.2],
    );
    slab(
        b,
        [x - 0.5, x + 0.72, z - 1.0, z + 1.0],
        [0.9, 0.945],
        0.012,
        stuff::WOOD,
        OAK,
    );
    for dz in [-0.55, 0.55] {
        for dx in [-0.412, 0.412] {
            b.rod(
                [x + dx, 0.72, z + dz - 0.16],
                [x + dx, 0.72, z + dz + 0.16],
                0.012,
                stuff::METAL,
                CHROME,
            );
        }
    }
    for dz in [-0.55, 0.0, 0.55] {
        let (sx, sz) = (x + 0.75, z + dz);
        legs(b, [sx, sz], [0.11, 0.11], 0.66, DARK_OAK);
        b.turned(
            [sx, 0.64, sz],
            &[
                [0.0, 0.0],
                [0.17, 0.0],
                [0.18, 0.04],
                [0.15, 0.06],
                [0.0, 0.065],
            ],
            stuff::WOOD,
            OAK,
        );
    }
    b.turned(
        [x - 0.1, 0.945, z + 0.4],
        &[
            [0.0, 0.0],
            [0.09, 0.0],
            [0.19, 0.09],
            [0.17, 0.095],
            [0.08, 0.02],
            [0.0, 0.02],
        ],
        stuff::SHINY,
        CREAM,
    );
    for (dx, dz, color) in [
        (-0.16, 0.37, RUST),
        (-0.04, 0.43, MUSTARD),
        (-0.08, 0.33, GREEN),
    ] {
        b.ball([x + dx, 1.02, z + dz], 0.055, stuff::SHINY, color);
    }
}

fn washroom(b: &mut Builder, [left, right, back, front]: [f32; 4]) {
    let mx = (left + right) / 2.0;
    against(b, [mx, back], Faces::Front, |b| {
        bathroom::filled(b, [-0.3, 0.47], false);
        bathroom::towel_rail(b, 0.86);
        bathroom::tiles(b, [-1.15, 1.15], 0.0, 12);
    });
    against(b, [left, -3.0], Faces::Right, |b| {
        bathroom::basin(b, 0.0);
        bathroom::mirror_frame(b, [0.0, 1.55]);
        bathroom::tiles(b, [-2.0, 2.8], 0.0, 12);
    });
    against(b, [right, -3.0], Faces::Left, |b| {
        bathroom::toilet(b, -0.6);
        bathroom::tiles(b, [-2.8, 1.95], 0.0, 12);
    });
    b.block(
        [mx - 0.2, 0.038, back + 1.1],
        [0.38, 0.008, 0.19],
        0.007,
        stuff::CLOTH,
        [0.22, 0.32, 0.22],
    );
    let _ = front;
}

fn bedrooms(b: &mut Builder) {
    // The main bedroom: a wide bed against its outer wall.
    let [left, right, back, front] = ROOMS[0].floor;
    rug(b, [left + 1.0, right - 0.35, -4.6, -2.2]);
    against(b, [left, -3.4], Faces::Right, |b| {
        bed(b, 1.7, NAVY);
        bedside(b, -1.15);
        bedside(b, 1.15);
    });
    // By the door: the wall behind the headboard has the window in it.
    against(b, [-9.7, -1.05], Faces::Back, |b| {
        picture(b, [0.0, 1.65], [1.0, 0.45], [TEAL, CREAM, RUST]);
    });
    against(b, [right, -3.3], Faces::Left, |b| wardrobe(b, 1.8, WHITE));
    let _ = (back, front);

    // The second: a bed, a wardrobe and a desk under the window.
    let [left, right, back, _] = ROOMS[1].floor;
    against(b, [left, -3.7], Faces::Right, |b| {
        bed(b, 1.35, GREEN);
        bedside(b, 0.98);
    });
    against(b, [right, -2.2], Faces::Left, |b| wardrobe(b, 1.2, CREAM));
    against(b, [-5.0, back], Faces::Front, |b| {
        legs(b, [0.0, 0.3], [0.55, 0.22], 0.72, OAK);
        b.block([0.0, 0.74, 0.3], [0.62, 0.022, 0.3], 0.01, stuff::WOOD, OAK);
        b.block(
            [0.15, 0.77, 0.3],
            [0.17, 0.008, 0.12],
            0.004,
            stuff::ENAMEL,
            CHROME,
        );
        b.block(
            [0.15, 0.88, 0.17],
            [0.17, 0.11, 0.008],
            0.004,
            stuff::ENAMEL,
            BLACK,
        );
        legs(b, [0.0, 0.85], [0.18, 0.17], 0.45, DARK_OAK);
        b.block(
            [0.0, 0.47, 0.85],
            [0.23, 0.025, 0.22],
            0.01,
            stuff::WOOD,
            DARK_OAK,
        );
        b.block(
            [0.0, 0.78, 1.06],
            [0.22, 0.16, 0.018],
            0.01,
            stuff::WOOD,
            DARK_OAK,
        );
        for x in [-0.19, 0.19] {
            b.rod(
                [x, 0.47, 1.05],
                [x, 0.9, 1.07],
                0.018,
                stuff::WOOD,
                DARK_OAK,
            );
        }
    });
    let _ = right;

    // The third, a child's: a bed, a wardrobe, books and toys.
    let [left, right, back, _] = ROOMS[3].floor;
    rug(b, [left + 0.7, right - 0.3, -3.2, -1.9]);
    against(b, [left, -4.0], Faces::Right, |b| {
        bed(b, 1.0, RUST);
        bedside(b, 0.8);
    });
    against(b, [right, -4.5], Faces::Left, |b| wardrobe(b, 1.1, WHITE));
    against(b, [right, -2.5], Faces::Left, |b| bookcase(b, 0.9));
    for (i, color) in [MUSTARD, TEAL, RUST, GREEN].into_iter().enumerate() {
        let y = 0.1 + 0.14 * i as f32;
        b.block(
            [0.9, y, -1.7],
            [0.07, 0.07, 0.07],
            0.012,
            stuff::SHINY,
            color,
        );
    }
    b.ball([0.55, 0.15, -2.1], 0.12, stuff::SHINY, RUST);
    let _ = back;
}

fn halls(b: &mut Builder) {
    // By the front door: a bench with shoes, hooks and coats.
    let [left, right, _, front] = ROOMS[7].floor;
    against(b, [left, 2.1], Faces::Right, |b| {
        legs(b, [0.0, 0.2], [0.55, 0.13], 0.4, OAK);
        b.block(
            [0.0, 0.43, 0.2],
            [0.65, 0.025, 0.19],
            0.012,
            stuff::WOOD,
            OAK,
        );
        for x in [-0.4, -0.22, 0.2, 0.38] {
            b.block(
                [x, 0.05, 0.2],
                [0.055, 0.045, 0.14],
                0.035,
                stuff::SHINY,
                DARK_OAK,
            );
        }
        b.block(
            [0.0, 1.65, 0.015],
            [0.65, 0.05, 0.015],
            0.008,
            stuff::WOOD,
            DARK_OAK,
        );
        for (x, color) in [(-0.35, NAVY), (0.05, RUST), (0.42, GREEN)] {
            b.block(
                [x, 1.25, 0.1],
                [0.14, 0.4, 0.06],
                0.055,
                stuff::CLOTH,
                color,
            );
        }
    });
    rug(b, [-2.1, -0.9, front - 1.6, front - 0.2]);
    against(b, [right, 0.9], Faces::Left, |b| {
        picture(b, [0.0, 1.5], [0.5, 0.65], [CREAM, TEAL, NAVY])
    });
    // Along the passage.
    let [_, _, back, _] = ROOMS[5].floor;
    rug(b, [-7.4, -0.5, -0.65, 0.15]);
    for x in [-9.6, -6.4, -3.4, 1.3] {
        against(b, [x, back], Faces::Front, |b| {
            picture(b, [0.0, 1.55], [0.4, 0.5], [GREEN, MUSTARD, CREAM])
        });
    }
}

/// A car, its nose toward -z.
fn car(b: &mut Builder, [x, z]: [f32; 2], paint: V) {
    b.block([x, 0.52, z], [0.88, 0.24, 2.05], 0.16, stuff::ENAMEL, paint);
    b.block(
        [x, 0.94, z + 0.28],
        [0.8, 0.26, 1.05],
        0.24,
        stuff::ENAMEL,
        paint,
    );
    // Windows, standing a little proud of the cabin.
    b.block(
        [x, 0.98, z + 0.28],
        [0.806, 0.14, 0.84],
        0.03,
        stuff::ENAMEL,
        BLACK,
    );
    b.block(
        [x, 0.98, z + 0.28],
        [0.66, 0.14, 1.056],
        0.03,
        stuff::ENAMEL,
        BLACK,
    );
    for dz in [-1.35, 1.35] {
        for side in [-1.0, 1.0] {
            let wheel = [x + side * 0.82, 0.32, z + dz];
            let out = [x + side * 0.96, 0.32, z + dz];
            b.rod(wheel, out, 0.31, stuff::PLAIN, BLACK);
            b.rod(
                out,
                [x + side * 0.975, 0.32, z + dz],
                0.17,
                stuff::METAL,
                CHROME,
            );
        }
    }
    for side in [-0.6, 0.6] {
        b.block(
            [x + side, 0.6, z - 2.045],
            [0.18, 0.06, 0.02],
            0.012,
            stuff::ENAMEL,
            [0.8, 0.82, 0.75],
        );
        b.block(
            [x + side, 0.6, z + 2.045],
            [0.18, 0.06, 0.02],
            0.012,
            stuff::ENAMEL,
            [0.4, 0.01, 0.01],
        );
    }
}

fn garage(b: &mut Builder, [left, right, back, _]: [f32; 4]) {
    car(b, [8.65, 1.2], [0.25, 0.015, 0.015]);
    // A bench across the back with shelves over it, and boxes beside the car.
    against(b, [(left + right) / 2.0, back], Faces::Front, |b| {
        legs(b, [0.0, 0.32], [1.5, 0.24], 0.86, DARK_OAK);
        b.block(
            [0.0, 0.89, 0.32],
            [1.6, 0.035, 0.32],
            0.01,
            stuff::WOOD,
            OAK,
        );
        for y in [1.45, 1.85] {
            b.block([0.0, y, 0.14], [1.6, 0.018, 0.14], 0.005, stuff::WOOD, OAK);
        }
        for (i, color) in [RUST, TEAL, MUSTARD, GREEN, NAVY, CREAM]
            .into_iter()
            .enumerate()
        {
            let x = -1.3 + 0.5 * i as f32;
            b.turned(
                [x, 1.468, 0.14],
                &[[0.0, 0.0], [0.08, 0.0], [0.085, 0.18], [0.0, 0.19]],
                stuff::SHINY,
                color,
            );
        }
        b.block(
            [-0.8, 1.06, 0.3],
            [0.3, 0.13, 0.17],
            0.025,
            stuff::ENAMEL,
            RUST,
        );
        b.rod(
            [-0.95, 1.25, 0.3],
            [-0.65, 1.25, 0.3],
            0.018,
            stuff::METAL,
            CHROME,
        );
    });
    for (x, y, z) in [
        (10.45, 0.25, -0.9),
        (10.45, 0.72, -0.95),
        (10.4, 0.25, -0.35),
    ] {
        b.block(
            [x, y + 0.03, z],
            [0.26, 0.23, 0.24],
            0.012,
            stuff::CLOTH,
            [0.35, 0.23, 0.11],
        );
    }
}

pub fn build(b: &mut Builder) {
    let floor = |name: &str| {
        ROOMS
            .iter()
            .find(|r| r.name == name)
            .map_or([0.0; 4], |r| r.floor)
    };
    raised(b, RISE, |b| {
        lounge(b, floor("lounge"));
        dining_room(b, floor("dining room"));
        kitchen(b, floor("kitchen"));
        washroom(b, floor("washroom"));
        bedrooms(b);
        halls(b);
    });
    garage(b, floor("garage"));
}

/// The larger furniture, as things in a walker's way.
pub fn solids() -> Vec<[f32; 4]> {
    vec![
        // The lounge: two sofas, the television's cupboard, the table and books.
        [-7.6, 3.3, 1.2, 0.45],
        [-9.15, 2.0, 0.45, 0.5],
        [-7.6, 0.8, 0.95, 0.24],
        [-7.6, 2.05, 0.56, 0.3],
        [-3.23, 2.65, 0.18, 0.66],
        // The dining table with its chairs, and the dresser.
        [3.6, 2.2, 1.1, 0.72],
        [6.5, 2.15, 0.3, 1.1],
        // The kitchen's sink, ovens, fridge, worktop and island.
        [3.65, -5.47, 0.62, 0.33],
        [6.47, -4.4, 0.33, 1.1],
        [6.47, -1.9, 0.33, 1.1],
        [2.58, -3.9, 0.33, 1.1],
        [4.6, -2.5, 0.65, 1.0],
        // The washroom's bath, basin and toilet.
        [-2.5, -5.33, 0.78, 0.4],
        [-3.12, -3.0, 0.22, 0.3],
        [-1.42, -3.6, 0.4, 0.22],
        // Beds and wardrobes.
        [-9.72, -3.4, 1.1, 0.9],
        [-7.55, -3.3, 0.31, 0.9],
        [-6.05, -3.7, 1.1, 0.7],
        [-3.76, -2.2, 0.31, 0.6],
        [-5.0, -5.5, 0.62, 0.3],
        [0.15, -4.0, 1.1, 0.52],
        [1.84, -4.5, 0.31, 0.55],
        [1.98, -2.5, 0.17, 0.45],
        // The hall's bench, and in the garage the car and the bench.
        [-2.72, 2.1, 0.22, 0.65],
        [8.65, 1.2, 0.98, 2.07],
        [9.0, -2.48, 1.6, 0.34],
    ]
}
