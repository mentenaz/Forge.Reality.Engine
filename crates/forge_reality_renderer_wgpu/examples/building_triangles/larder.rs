// SPDX-License-Identifier: GPL-3.0-or-later
//! The things that make the cottage's kitchen lived in: a dresser of plates
//! and jars, a breakfast table and stools under the round window, vegetables
//! under the sash window, and what hangs on the walls and lies on the floor.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::pieces::{
    BEECH, BLUE, BRASS, COPPER, IRON, OAK, PORCELAIN, STONEWARE, ball, front, jar, knob, lathe,
    shade, tube,
};
use crate::shapes::{Builder, Frame, V, add, stuff};

const UP: V = [0.0, 1.0, 0.0];
const OUT: V = [0.0, 0.0, 1.0];
const WICKER: V = [0.4, 0.26, 0.11];
const STRAW: V = [0.55, 0.42, 0.14];
const ONION: V = [0.5, 0.22, 0.04];
const GARLIC: V = [0.62, 0.57, 0.46];
const LEAF: V = [0.07, 0.17, 0.035];
const RED: V = [0.38, 0.035, 0.025];
const APPLE: [V; 3] = [[0.45, 0.03, 0.02], [0.35, 0.45, 0.04], [0.55, 0.2, 0.02]];
const BREAD: V = [0.42, 0.2, 0.05];

/// A round basket standing at `at`.
fn basket(b: &mut Builder, at: V, radius: f32, high: f32) {
    lathe(
        b,
        at,
        UP,
        &[
            [radius * 0.75, 0.0],
            [radius, high],
            [radius * 1.07, high + 0.012],
            [radius * 0.92, high + 0.008],
            [radius * 0.7, 0.015],
            [0.0, 0.015],
        ],
        stuff::CLOTH,
        WICKER,
    );
}

/// A plate standing on its edge, leaning back.
fn plate(b: &mut Builder, at: V, radius: f32) {
    let axis = [0.0, 0.16, 1.0];
    lathe(
        b,
        at,
        axis,
        &[
            [radius * 0.6, 0.0],
            [radius, 0.014],
            [radius * 0.93, 0.018],
            [radius * 0.62, 0.008],
            [0.0, 0.008],
        ],
        stuff::ENAMEL,
        PORCELAIN,
    );
    lathe(
        b,
        at,
        axis,
        &[[radius * 0.96, 0.019], [radius * 0.82, 0.0165]],
        stuff::ENAMEL,
        BLUE,
    );
}

/// A cup or mug standing at `at`.
fn cup(b: &mut Builder, [x, y, z]: V, color: V) {
    lathe(
        b,
        [x, y, z],
        UP,
        &[
            [0.026, 0.0],
            [0.036, 0.07],
            [0.032, 0.07],
            [0.024, 0.01],
            [0.0, 0.01],
        ],
        stuff::ENAMEL,
        color,
    );
    tube(
        b,
        &[
            [x + 0.032, y + 0.056, z],
            [x + 0.058, y + 0.046, z],
            [x + 0.055, y + 0.022, z],
            [x + 0.029, y + 0.014, z],
        ],
        0.005,
        stuff::ENAMEL,
        color,
    );
}

/// A cupboard below and open shelves above, facing +z.
fn dresser(b: &mut Builder) {
    b.block(
        [0.0, 0.04, 0.16],
        [0.38, 0.04, 0.15],
        0.0,
        stuff::PLAIN,
        IRON,
    );
    b.block(
        [0.0, 0.46, 0.17],
        [0.4, 0.38, 0.165],
        0.006,
        stuff::WOOD,
        OAK,
    );
    for side in [-1.0_f32, 1.0] {
        let across = [(side * 0.39).min(0.0), (side * 0.39).max(0.0)];
        front(b, across, [0.11, 0.62], 0.335);
        front(b, across, [0.63, 0.82], 0.335);
        knob(b, [side * 0.06, 0.4, 0.357]);
        knob(b, [side * 0.195, 0.725, 0.357]);
    }
    b.block(
        [0.0, 0.862, 0.19],
        [0.42, 0.022, 0.185],
        0.006,
        stuff::WOOD,
        BEECH,
    );
    // The back, the sides, the shelves and the cornice.
    for i in 0..6_u8 {
        let x = -0.3125 + 0.125 * f32::from(i);
        b.block(
            [x, 1.42, 0.018],
            [0.0615, 0.54, 0.008],
            0.002,
            stuff::WOOD,
            shade(OAK, usize::from(i)),
        );
    }
    for x in [-0.39, 0.39] {
        b.block(
            [x, 1.42, 0.115],
            [0.016, 0.54, 0.105],
            0.005,
            stuff::WOOD,
            OAK,
        );
    }
    for y in [1.22, 1.57] {
        b.block(
            [0.0, y, 0.115],
            [0.38, 0.012, 0.095],
            0.003,
            stuff::WOOD,
            BEECH,
        );
        b.rod(
            [-0.38, y + 0.04, 0.2],
            [0.38, y + 0.04, 0.2],
            0.007,
            stuff::WOOD,
            OAK,
        );
    }
    b.block(
        [0.0, 1.975, 0.13],
        [0.43, 0.022, 0.13],
        0.008,
        stuff::WOOD,
        OAK,
    );
    // Plates on the two shelves, and cups under them.
    for x in [-0.25, 0.0, 0.25] {
        plate(b, [x, 1.34, 0.08], 0.105);
    }
    for x in [-0.27, -0.09, 0.09, 0.27] {
        plate(b, [x, 1.665, 0.07], 0.082);
    }
    for (i, x) in [-0.28, -0.14, 0.14, 0.28].into_iter().enumerate() {
        cup(b, [x, 0.884, 0.12], STONEWARE[i % 3]);
    }
    for (x, tall, color) in [(-0.29, 0.2, 0), (-0.16, 0.16, 1), (0.28, 0.23, 2)] {
        jar(b, [x, 0.884, 0.27], tall, STONEWARE[color]);
    }
    // A teapot.
    let (y, z) = (0.884, 0.24);
    lathe(
        b,
        [0.04, y, z],
        UP,
        &[
            [0.055, 0.0],
            [0.095, 0.05],
            [0.092, 0.1],
            [0.05, 0.145],
            [0.0, 0.15],
        ],
        stuff::ENAMEL,
        BLUE,
    );
    ball(b, [0.04, y + 0.165, z], 0.018, stuff::ENAMEL, BLUE);
    tube(
        b,
        &[
            [0.12, y + 0.05, z],
            [0.165, y + 0.08, z],
            [0.185, y + 0.135, z],
        ],
        0.014,
        stuff::ENAMEL,
        BLUE,
    );
    tube(
        b,
        &[
            [-0.04, y + 0.11, z],
            [-0.095, y + 0.105, z],
            [-0.095, y + 0.05, z],
            [-0.04, y + 0.035, z],
        ],
        0.01,
        stuff::ENAMEL,
        BLUE,
    );
}

/// A stool on three legs.
fn stool(b: &mut Builder, [x, z]: [f32; 2]) {
    for i in 0..3_u8 {
        let (sin, cos) = (f32::from(i) / 3.0 * std::f32::consts::TAU).sin_cos();
        b.rod(
            [x + 0.13 * sin, 0.012, z + 0.13 * cos],
            [x + 0.07 * sin, 0.45, z + 0.07 * cos],
            0.018,
            stuff::WOOD,
            OAK,
        );
    }
    lathe(
        b,
        [x, 0.44, z],
        UP,
        &[[0.0, 0.0], [0.14, 0.005], [0.14, 0.035], [0.0, 0.045]],
        stuff::WOOD,
        BEECH,
    );
}

/// A small table against the wall, laid for breakfast, with two stools.
fn breakfast(b: &mut Builder) {
    const HIGH: f32 = 0.74;
    for i in 0..5_u8 {
        let z = 0.03 + 0.11 * (f32::from(i) + 0.5);
        b.block(
            [0.0, HIGH - 0.02, z],
            [0.48, 0.02, 0.0543],
            0.006,
            stuff::WOOD,
            shade(BEECH, usize::from(i)),
        );
    }
    for x in [-0.42, 0.42] {
        for z in [0.08, 0.52] {
            b.rod([x, 0.002, z], [x, HIGH - 0.04, z], 0.026, stuff::WOOD, OAK);
        }
        b.block(
            [x, HIGH - 0.075, 0.3],
            [0.014, 0.035, 0.22],
            0.004,
            stuff::WOOD,
            OAK,
        );
    }
    b.block(
        [0.0, HIGH - 0.075, 0.52],
        [0.42, 0.035, 0.012],
        0.004,
        stuff::WOOD,
        OAK,
    );
    // A loaf on its board, and the knife.
    b.block(
        [-0.26, HIGH + 0.012, 0.22],
        [0.15, 0.012, 0.11],
        0.008,
        stuff::WOOD,
        OAK,
    );
    b.block(
        [-0.28, HIGH + 0.07, 0.215],
        [0.1, 0.048, 0.065],
        0.046,
        stuff::CLOTH,
        BREAD,
    );
    b.block(
        [-0.14, HIGH + 0.027, 0.22],
        [0.008, 0.002, 0.06],
        0.0,
        stuff::METAL,
        [0.6, 0.62, 0.65],
    );
    b.rod(
        [-0.14, HIGH + 0.031, 0.27],
        [-0.14, HIGH + 0.031, 0.34],
        0.009,
        stuff::WOOD,
        OAK,
    );
    // A jug of flowers at the back.
    let jug = [0.02, HIGH, 0.14];
    lathe(
        b,
        jug,
        UP,
        &[
            [0.045, 0.0],
            [0.068, 0.05],
            [0.04, 0.13],
            [0.05, 0.17],
            [0.042, 0.17],
            [0.03, 0.12],
            [0.0, 0.1],
        ],
        stuff::ENAMEL,
        PORCELAIN,
    );
    for i in 0..9_u8 {
        let (sin, cos) = (f32::from(i) * 2.4).sin_cos();
        let spread = 0.025 + 0.007 * f32::from(i);
        let high = 0.34 - 0.012 * f32::from(i);
        let head = add(jug, [spread * cos, high, spread * sin * 0.7]);
        b.rod(add(jug, [0.0, 0.11, 0.0]), head, 0.003, stuff::CLOTH, LEAF);
        let color = [[0.75, 0.55, 0.03], [0.65, 0.65, 0.6], [0.3, 0.08, 0.4]];
        ball(b, head, 0.017, stuff::CLOTH, color[usize::from(i) % 3]);
    }
    // Two places.
    for x in [-0.2, 0.26] {
        let z = 0.46;
        lathe(
            b,
            [x, HIGH, z],
            UP,
            &[[0.05, 0.0], [0.082, 0.012], [0.052, 0.006], [0.0, 0.006]],
            stuff::ENAMEL,
            PORCELAIN,
        );
        cup(b, [x + 0.12, HIGH, z - 0.09], BLUE);
    }
    // A bowl of eggs.
    let bowl = [0.3, HIGH, 0.22];
    lathe(
        b,
        bowl,
        UP,
        &[
            [0.04, 0.0],
            [0.095, 0.06],
            [0.085, 0.062],
            [0.035, 0.015],
            [0.0, 0.015],
        ],
        stuff::ENAMEL,
        STONEWARE[1],
    );
    for [dx, dy, dz] in [
        [-0.035, 0.045, 0.0],
        [0.03, 0.045, 0.02],
        [0.005, 0.045, -0.035],
        [0.0, 0.075, 0.0],
    ] {
        ball(
            b,
            add(bowl, [dx, dy, dz]),
            0.027,
            stuff::ENAMEL,
            [0.55, 0.3, 0.15],
        );
    }
    for x in [-0.22, 0.24] {
        stool(b, [x, 0.66]);
    }
}

/// Crates of vegetables and fruit on a low rack, and a crock beside them.
fn vegetable_rack(b: &mut Builder) {
    for x in [-0.36, 0.14] {
        for z in [0.04, 0.34] {
            b.rod([x, 0.002, z], [x, 0.5, z], 0.018, stuff::WOOD, OAK);
        }
    }
    for (level, y) in [0.1, 0.4].into_iter().enumerate() {
        b.block(
            [-0.11, y, 0.19],
            [0.27, 0.01, 0.16],
            0.002,
            stuff::WOOD,
            BEECH,
        );
        for z in [0.035, 0.345] {
            b.block(
                [-0.11, y + 0.05, z],
                [0.27, 0.022, 0.008],
                0.003,
                stuff::WOOD,
                shade(BEECH, level + 1),
            );
        }
        for i in 0..18_u8 {
            let (column, row) = (i % 6, i / 6);
            let at = [
                -0.33 + 0.088 * f32::from(column) + 0.012 * f32::from(row % 2),
                y + 0.05 + 0.006 * f32::from((i * 5) % 3),
                0.095 + 0.095 * f32::from(row),
            ];
            let color = match (level, column / 2) {
                (0, 0 | 1) => [0.3, 0.17, 0.07],
                (0, _) => ONION,
                (_, which) => APPLE[usize::from(which)],
            };
            ball(b, at, 0.041, stuff::ENAMEL, color);
        }
    }
    // A stoneware crock with a wooden lid.
    lathe(
        b,
        [0.3, 0.0, 0.17],
        UP,
        &[[0.1, 0.0], [0.125, 0.1], [0.12, 0.27], [0.105, 0.3]],
        stuff::ENAMEL,
        STONEWARE[2],
    );
    lathe(
        b,
        [0.3, 0.3, 0.17],
        UP,
        &[[0.115, 0.0], [0.115, 0.025], [0.0, 0.035]],
        stuff::WOOD,
        BEECH,
    );
    ball(b, [0.3, 0.345, 0.17], 0.022, stuff::WOOD, OAK);
}

/// A clock with its pendulum, facing +z.
fn clock(b: &mut Builder, [x, y]: [f32; 2]) {
    lathe(
        b,
        [x, y, 0.0],
        OUT,
        &[[0.13, 0.0], [0.13, 0.045], [0.11, 0.055], [0.105, 0.04]],
        stuff::WOOD,
        OAK,
    );
    lathe(
        b,
        [x, y, 0.0],
        OUT,
        &[[0.106, 0.041], [0.0, 0.042]],
        stuff::ENAMEL,
        PORCELAIN,
    );
    for i in 0..12_u8 {
        let (sin, cos) = (f32::from(i) / 12.0 * std::f32::consts::TAU).sin_cos();
        ball(
            b,
            [x + 0.085 * sin, y + 0.085 * cos, 0.046],
            0.006,
            stuff::PLAIN,
            IRON,
        );
    }
    for [dx, dy, thick] in [[0.045, 0.03, 0.005], [-0.02, 0.075, 0.003]] {
        b.rod(
            [x, y, 0.052],
            [x + dx, y + dy, 0.052],
            thick,
            stuff::PLAIN,
            IRON,
        );
    }
    b.rod(
        [x, y - 0.12, 0.02],
        [x, y - 0.3, 0.02],
        0.004,
        stuff::METAL,
        BRASS,
    );
    lathe(
        b,
        [x, y - 0.31, 0.012],
        OUT,
        &[[0.035, 0.0], [0.03, 0.012], [0.0, 0.016]],
        stuff::METAL,
        BRASS,
    );
}

/// A rail with strings of onions and garlic and bunches of herbs drying.
fn drying(b: &mut Builder, x: f32) {
    let y = 2.08;
    b.rod(
        [x - 0.16, y, 0.07],
        [x + 0.16, y, 0.07],
        0.012,
        stuff::METAL,
        IRON,
    );
    for side in [-1.0, 1.0] {
        let end = x + side * 0.15;
        b.rod([end, y, 0.0], [end, y, 0.07], 0.01, stuff::METAL, IRON);
    }
    for (dx, count, radius, color) in [(-0.1, 6_u8, 0.038, ONION), (0.02, 7, 0.028, GARLIC)] {
        let top = [x + dx, y, 0.07];
        b.rod(top, add(top, [0.0, -0.55, 0.0]), 0.005, stuff::CLOTH, STRAW);
        for i in 0..count {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let at = add(
                top,
                [side * radius * 0.7, -0.16 - 0.065 * f32::from(i), 0.012],
            );
            ball(b, at, radius, stuff::ENAMEL, color);
        }
    }
    let tie = [x + 0.12, y - 0.13, 0.07];
    b.rod([x + 0.12, y, 0.07], tie, 0.004, stuff::CLOTH, STRAW);
    for i in 0..14_u8 {
        let (sin, cos) = (f32::from(i) * 2.4).sin_cos();
        let spread = 0.02 + 0.004 * f32::from(i);
        let tip = add(
            tie,
            [
                spread * cos,
                -0.3 + 0.006 * f32::from(i),
                spread * sin * 0.5,
            ],
        );
        b.rod(tie, tip, 0.004, stuff::CLOTH, shade(LEAF, usize::from(i)));
        ball(b, tip, 0.018, stuff::CLOTH, shade(LEAF, usize::from(i)));
    }
}

/// A peg rail with an apron hung from it, facing +z.
fn apron(b: &mut Builder) {
    const CREAM: V = [0.62, 0.6, 0.52];
    b.block(
        [0.0, 1.72, 0.012],
        [0.13, 0.035, 0.012],
        0.004,
        stuff::WOOD,
        OAK,
    );
    for x in [-0.08, 0.08] {
        b.rod([x, 1.72, 0.02], [x, 1.735, 0.075], 0.01, stuff::WOOD, BEECH);
    }
    // The loop for the neck, the bib and the flaring skirt.
    tube(
        b,
        &[[-0.05, 1.44, 0.04], [-0.08, 1.74, 0.06], [0.05, 1.44, 0.04]],
        0.005,
        stuff::CLOTH,
        RED,
    );
    let cloth = |b: &mut Builder, [top, bottom]: [f32; 2], [narrow, wide]: [f32; 2]| {
        b.quad(
            [
                [-wide, bottom, 0.04],
                [wide, bottom, 0.04],
                [narrow, top, 0.04],
                [-narrow, top, 0.04],
            ],
            OUT,
            stuff::CLOTH,
            RED,
        );
    };
    cloth(b, [1.45, 1.22], [0.06, 0.075]);
    cloth(b, [1.22, 0.76], [0.085, 0.14]);
    b.block(
        [0.0, 1.22, 0.043],
        [0.09, 0.016, 0.005],
        0.003,
        stuff::CLOTH,
        CREAM,
    );
    b.block(
        [0.0, 1.03, 0.043],
        [0.065, 0.055, 0.003],
        0.002,
        stuff::CLOTH,
        CREAM,
    );
    for side in [-1.0, 1.0] {
        tube(
            b,
            &[
                [side * 0.088, 1.22, 0.043],
                [side * 0.125, 1.08, 0.048],
                [side * 0.115, 0.9, 0.05],
            ],
            0.004,
            stuff::CLOTH,
            CREAM,
        );
    }
}

/// A broom leaning on the wall.
fn broom(b: &mut Builder) {
    b.rod(
        [0.0, 0.24, 0.13],
        [0.04, 1.28, 0.02],
        0.013,
        stuff::WOOD,
        BEECH,
    );
    for i in 0..27_u8 {
        let across = f32::from(i % 9) * 0.02 - 0.08;
        let deep = f32::from(i / 9) * 0.018 - 0.018;
        b.rod(
            [across * 0.25, 0.25, 0.13 + deep * 0.3],
            [across, 0.006, 0.17 + deep],
            0.006,
            stuff::CLOTH,
            STRAW,
        );
    }
    b.rod(
        [-0.03, 0.22, 0.132],
        [0.03, 0.22, 0.132],
        0.02,
        stuff::CLOTH,
        RED,
    );
}

/// A basket of split logs for the range.
fn logs(b: &mut Builder) {
    basket(b, [0.0, 0.0, 0.0], 0.13, 0.22);
    for i in 0..7_u8 {
        let (sin, cos) = (f32::from(i) * 2.4).sin_cos();
        let out = if i == 0 { 0.0 } else { 0.07 };
        let from = [out * cos, 0.03, out * sin];
        let to = [
            out * cos * 1.2,
            0.34 + 0.018 * f32::from(i % 3),
            out * sin * 1.2,
        ];
        b.rod(from, to, 0.032, stuff::WOOD, shade(OAK, usize::from(i)));
        ball(b, to, 0.031, stuff::WOOD, BEECH);
    }
}

/// A striped rag rug, its length along x.
fn rug(b: &mut Builder) {
    let stripes = [RED, STRAW, BLUE, [0.5, 0.47, 0.38], LEAF];
    for i in 0..24_u8 {
        let x = -0.5175 + 0.045 * f32::from(i);
        b.block(
            [x, 0.006, 0.0],
            [0.0225, 0.005, 0.36],
            0.004,
            stuff::CLOTH,
            stripes[usize::from(i * 7 % 5)],
        );
    }
    for end in [-1.0, 1.0] {
        for i in 0..19_u8 {
            let z = -0.34 + 0.0378 * f32::from(i);
            b.rod(
                [end * 0.54, 0.006, z],
                [end * 0.59, 0.004, z],
                0.003,
                stuff::CLOTH,
                STRAW,
            );
        }
    }
}

/// A copper jam pan and a colander's worth of potatoes beside the dresser.
fn preserving_pan(b: &mut Builder, [x, y, z]: V) {
    lathe(
        b,
        [x, y, z],
        UP,
        &[
            [0.09, 0.0],
            [0.15, 0.11],
            [0.165, 0.12],
            [0.14, 0.115],
            [0.085, 0.012],
            [0.0, 0.012],
        ],
        stuff::METAL,
        COPPER,
    );
}

/// Places it all in a kitchen whose inner walls run from `left` to `end` along
/// x and `deep` either side of the middle.
pub fn fill(b: &mut Builder, left: f32, end: f32, deep: f32) {
    let stood = |x: f32, z: f32, angle: f32| Some(Frame::WORLD.turned([x, 0.03, z], angle));
    b.frame = stood(left, 1.06, -FRAC_PI_2);
    dresser(b);
    preserving_pan(b, [0.0, 1.997, 0.16]);
    b.frame = stood(end, 0.0, FRAC_PI_2);
    breakfast(b);
    clock(b, [-0.76, 1.8]);
    drying(b, 0.76);
    b.frame = stood(end, -0.72, FRAC_PI_2);
    broom(b);
    b.frame = stood(left + 0.85, deep, PI);
    vegetable_rack(b);
    b.frame = stood(left, -0.76, -FRAC_PI_2);
    apron(b);
    b.frame = stood(end - 0.17, 0.68, 0.0);
    logs(b);
    b.frame = stood(left + 1.05, 0.0, 0.0);
    rug(b);
    b.frame = None;
}

/// What of it is in a walker's way, each as its middle and half its size.
pub fn solids(left: f32, end: f32, deep: f32) -> [[f32; 4]; 4] {
    [
        // The dresser, the table with its stools, the rack and the logs.
        [left + 0.19, 1.06, 0.19, 0.42],
        [end - 0.4, 0.0, 0.4, 0.5],
        [left + 0.85, deep - 0.18, 0.43, 0.18],
        [end - 0.17, 0.68, 0.14, 0.14],
    ]
}

#[cfg(test)]
mod tests {
    use super::fill;
    use crate::shapes::Builder;

    #[test]
    fn it_all_stays_in_the_room_and_clear_of_the_doorway() {
        let (left, end, deep) = (2.844, 5.194, 1.5);
        let mut b = Builder::default();
        fill(&mut b, left, end, deep);
        assert!(!b.solid.is_empty() && b.glass.is_empty());
        for vertex in &b.solid {
            let [x, y, z] = vertex.position;
            assert!(vertex.position.iter().all(|v| v.is_finite()));
            assert!(
                x > left - 0.012
                    && x < end + 0.012
                    && z.abs() < deep + 0.012
                    && y > 0.02
                    && y < 2.6,
                "out of the room at {x}, {y}, {z}"
            );
            // Only the rug lies in the way through.
            assert!(
                x > left + 0.4 || z.abs() > 0.55 || y < 0.05,
                "in the doorway at {x}, {y}, {z}"
            );
        }
    }
}
