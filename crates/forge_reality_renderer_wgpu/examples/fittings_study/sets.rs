// SPDX-License-Identifier: GPL-3.0-or-later
//! Dining furniture, basins, ovens and electrical things, built of triangles.
//! Each set is built in a frame whose x runs along a wall, y up from the floor
//! and z out from the wall's face, and keeps within 1.1 either side.

use std::f32::consts::PI;

use crate::pieces::{
    self, BEECH, BLUE, BRASS, CHROME, CREAM, DEEP, IRON, OAK, PORCELAIN, SHADE, TOP, ball, front,
    knob, lathe, shade, tube, worktop,
};
use crate::shapes::{Builder, Frame, V, add, stuff};

const UP: V = [0.0, 1.0, 0.0];
const OUT: V = [0.0, 0.0, 1.0];
const STEEL: V = [0.48, 0.5, 0.53];
const WHITE: V = [0.68, 0.69, 0.7];
const BLACK: V = [0.012, 0.012, 0.015];
const LIT: V = [0.15, 0.85, 0.75];
const LINEN: V = [0.5, 0.06, 0.05];
const SEAT: V = [0.07, 0.16, 0.13];

/// Runs `build` in a frame standing at `at` in the present one, turned by
/// `angle` about the upright.
fn at(b: &mut Builder, at: V, angle: f32, build: impl FnOnce(&mut Builder)) {
    let before = b.frame;
    b.frame = Some(before.unwrap_or(Frame::WORLD).turned(at, angle));
    build(b);
    b.frame = before;
}

fn enamel(b: &mut Builder, middle: V, half: V, round: f32, color: V) {
    b.block(middle, half, round, stuff::ENAMEL, color);
}

fn steel(b: &mut Builder, middle: V, half: V, round: f32) {
    b.block(middle, half, round, stuff::STEEL, STEEL);
}

/// A flat mark on a face looking out of the frame, such as a light or a line of
/// a screen.
fn mark(b: &mut Builder, middle: V, half: [f32; 2], color: V) {
    b.block(middle, [half[0], half[1], 0.001], 0.0, stuff::PLAIN, color);
}

/// A bar handle standing off a face, between two places on it.
fn handle(b: &mut Builder, from: V, to: V) {
    let off = [0.0, 0.0, 0.035];
    tube(
        b,
        &[from, add(from, off), add(to, off), to],
        0.009,
        stuff::METAL,
        CHROME,
    );
}

fn dial(b: &mut Builder, at: V, radius: f32) {
    lathe(
        b,
        at,
        OUT,
        &[
            [radius, 0.0],
            [radius * 0.85, 0.022],
            [radius * 0.6, 0.027],
            [0.0, 0.027],
        ],
        stuff::METAL,
        CHROME,
    );
    b.block(
        add(at, [0.0, radius * 0.4, 0.028]),
        [0.0025, radius * 0.4, 0.0015],
        0.0,
        stuff::PLAIN,
        IRON,
    );
}

/// A turned wooden leg from the floor to `high`.
fn leg(b: &mut Builder, [x, z]: [f32; 2], high: f32, thick: f32) {
    let profile = [
        [0.6, 0.0],
        [0.75, 0.04],
        [0.55, 0.09],
        [1.0, 0.35],
        [0.7, 0.62],
        [0.95, 0.68],
        [0.7, 0.72],
        [1.0, 0.78],
        [1.0, 1.0],
    ]
    .map(|[r, h]| [r * thick, h * high]);
    lathe(b, [x, 0.0, z], UP, &profile, stuff::WOOD, OAK);
}

/// A spindle-backed chair facing +z, with a padded seat.
fn chair(b: &mut Builder) {
    for x in [-0.18, 0.18] {
        leg(b, [x, 0.17], 0.44, 0.024);
        // The back legs go on up to hold the top rail.
        tube(
            b,
            &[[x, 0.002, -0.2], [x, 0.44, -0.17], [x, 0.93, -0.24]],
            0.021,
            stuff::WOOD,
            OAK,
        );
        b.rod([x, 0.17, -0.18], [x, 0.17, 0.17], 0.01, stuff::WOOD, OAK);
    }
    b.rod(
        [-0.18, 0.17, 0.0],
        [0.18, 0.17, 0.0],
        0.01,
        stuff::WOOD,
        OAK,
    );
    b.block(
        [0.0, 0.45, 0.0],
        [0.22, 0.022, 0.21],
        0.012,
        stuff::WOOD,
        OAK,
    );
    b.block(
        [0.0, 0.485, 0.005],
        [0.185, 0.02, 0.17],
        0.02,
        stuff::CLOTH,
        SEAT,
    );
    b.block(
        [0.0, 0.9, -0.236],
        [0.21, 0.045, 0.018],
        0.015,
        stuff::WOOD,
        OAK,
    );
    for i in -2..=2_i8 {
        let x = f32::from(i) * 0.064;
        b.rod(
            [x, 0.46, -0.17],
            [x, 0.87, -0.232],
            0.008,
            stuff::WOOD,
            BEECH,
        );
    }
}

/// A plate, a knife, a fork, a napkin and a cup, before a diner sitting at +z.
fn setting(b: &mut Builder, high: f32, dressed: bool) {
    lathe(
        b,
        [0.0, high, 0.0],
        UP,
        &[
            [0.08, 0.0],
            [0.125, 0.016],
            [0.115, 0.017],
            [0.078, 0.007],
            [0.0, 0.006],
        ],
        stuff::ENAMEL,
        PORCELAIN,
    );
    lathe(
        b,
        [0.0, high, 0.0],
        UP,
        &[[0.119, 0.0175], [0.105, 0.015]],
        stuff::ENAMEL,
        BLUE,
    );
    for (x, blade) in [(0.15, 0.009), (-0.15, 0.004)] {
        steel(b, [x, high + 0.003, -0.045], [blade, 0.0025, 0.045], 0.002);
        steel(b, [x, high + 0.004, 0.045], [0.006, 0.004, 0.055], 0.004);
    }
    // The fork's tines.
    for i in -1..=1_i8 {
        let x = -0.15 + f32::from(i) * 0.008;
        steel(b, [x, high + 0.003, -0.11], [0.002, 0.002, 0.025], 0.0);
    }
    b.block(
        [-0.2, high + 0.006, 0.0],
        [0.035, 0.006, 0.09],
        0.005,
        stuff::CLOTH,
        LINEN,
    );
    if dressed {
        wine_glass(b, [0.16, high, -0.15]);
        tumbler(b, [0.06, high, -0.175]);
    } else {
        lathe(
            b,
            [0.16, high, -0.15],
            UP,
            &[
                [0.028, 0.0],
                [0.036, 0.012],
                [0.038, 0.085],
                [0.033, 0.085],
                [0.031, 0.012],
                [0.0, 0.01],
            ],
            stuff::ENAMEL,
            BLUE,
        );
    }
}

/// A stemmed glass of red wine.
fn wine_glass(b: &mut Builder, at: V) {
    let [x, y, z] = at;
    // Out over the foot, up the stem and the bowl, over the rim and down
    // inside.
    lathe(
        b,
        at,
        UP,
        &[
            [0.0, 0.0015],
            [0.034, 0.0],
            [0.033, 0.003],
            [0.008, 0.007],
            [0.0035, 0.02],
            [0.0035, 0.083],
            [0.012, 0.09],
            [0.032, 0.106],
            [0.039, 0.128],
            [0.037, 0.153],
            [0.031, 0.175],
            [0.0295, 0.175],
            [0.0355, 0.152],
            [0.0375, 0.128],
            [0.0305, 0.108],
            [0.012, 0.094],
            [0.0, 0.093],
        ],
        stuff::CRYSTAL,
        [0.85, 0.92, 0.95],
    );
    lathe(
        b,
        [x, y, z],
        UP,
        &[
            [0.0, 0.095],
            [0.011, 0.096],
            [0.029, 0.109],
            [0.036, 0.127],
            [0.0358, 0.132],
            [0.0, 0.132],
        ],
        stuff::ENAMEL,
        [0.16, 0.004, 0.015],
    );
}

/// A plain glass of water.
fn tumbler(b: &mut Builder, at: V) {
    lathe(
        b,
        at,
        UP,
        &[
            [0.0, 0.001],
            [0.027, 0.0],
            [0.029, 0.004],
            [0.034, 0.105],
            [0.0325, 0.105],
            [0.0275, 0.012],
            [0.0, 0.011],
        ],
        stuff::CRYSTAL,
        [0.85, 0.92, 0.95],
    );
    lathe(
        b,
        at,
        UP,
        &[[0.0, 0.012], [0.027, 0.013], [0.031, 0.07], [0.0, 0.07]],
        stuff::CRYSTAL,
        [0.6, 0.8, 0.9],
    );
}

/// A laid table with six chairs, under a lamp hung from above. Its middle is
/// `out` from the wall.
pub fn dining(b: &mut Builder, out: f32) {
    laid(b, out, false);
}

/// The same; `dressed` with glasses, and its candles left unlit for whoever
/// draws their flames.
pub fn laid(b: &mut Builder, out: f32, dressed: bool) {
    const HIGH: f32 = 0.76;
    at(b, [0.0, 0.0, out], 0.0, |b| {
        // A plank top on turned legs.
        for i in 0..8_u8 {
            let z = -0.42 + 0.105 * (f32::from(i) + 0.5);
            b.block(
                [0.0, HIGH - 0.022, z],
                [0.7, 0.022, 0.0518],
                0.006,
                stuff::WOOD,
                shade(OAK, usize::from(i)),
            );
        }
        for z in [-0.33, 0.33] {
            b.block(
                [0.0, HIGH - 0.085, z],
                [0.6, 0.04, 0.012],
                0.004,
                stuff::WOOD,
                OAK,
            );
        }
        for x in [-0.6, 0.6] {
            b.block(
                [x, HIGH - 0.085, 0.0],
                [0.012, 0.04, 0.33],
                0.004,
                stuff::WOOD,
                OAK,
            );
            for z in [-0.33, 0.33] {
                leg(b, [x, z], HIGH - 0.044, 0.045);
            }
        }
        for x in [-0.32, 0.32] {
            at(b, [x, 0.0, -0.52], 0.0, chair);
            at(b, [x, 0.0, 0.52], PI, chair);
            at(b, [x, 0.0, -0.23], PI, |b| setting(b, HIGH, dressed));
            at(b, [x, 0.0, 0.23], 0.0, |b| setting(b, HIGH, dressed));
        }
        at(b, [-0.87, 0.0, 0.0], -PI / 2.0, chair);
        at(b, [0.87, 0.0, 0.0], PI / 2.0, chair);
        // A runner, a bowl of fruit and two candles.
        b.block(
            [0.0, HIGH + 0.002, 0.0],
            [0.6, 0.002, 0.08],
            0.0,
            stuff::CLOTH,
            LINEN,
        );
        lathe(
            b,
            [0.0, HIGH + 0.004, 0.0],
            UP,
            &[
                [0.05, 0.0],
                [0.04, 0.02],
                [0.12, 0.07],
                [0.11, 0.072],
                [0.03, 0.035],
                [0.0, 0.035],
            ],
            stuff::ENAMEL,
            PORCELAIN,
        );
        for (x, z, color) in [
            (-0.045, 0.01, [0.5, 0.16, 0.01]),
            (0.045, -0.02, [0.45, 0.02, 0.015]),
            (0.01, 0.045, [0.35, 0.45, 0.03]),
        ] {
            ball(b, [x, HIGH + 0.085, z], 0.042, stuff::ENAMEL, color);
        }
        for x in [-0.3, 0.3] {
            lathe(
                b,
                [x, HIGH + 0.004, 0.0],
                UP,
                &[
                    [0.05, 0.0],
                    [0.015, 0.015],
                    [0.01, 0.12],
                    [0.022, 0.135],
                    [0.0, 0.14],
                ],
                stuff::METAL,
                BRASS,
            );
            b.rod(
                [x, HIGH + 0.14, 0.0],
                [x, HIGH + 0.29, 0.0],
                0.011,
                stuff::ENAMEL,
                PORCELAIN,
            );
            if dressed {
                // A wick.
                b.rod(
                    [x, HIGH + 0.29, 0.0],
                    [x, HIGH + 0.297, 0.0],
                    0.0015,
                    stuff::PLAIN,
                    IRON,
                );
            } else {
                lathe(
                    b,
                    [x, HIGH + 0.29, 0.0],
                    UP,
                    &[[0.0, 0.0], [0.009, 0.012], [0.005, 0.028], [0.0, 0.042]],
                    stuff::BULB,
                    [1.0, 0.5, 0.1],
                );
            }
        }
        // The lamp.
        b.rod([0.0, 1.95, 0.0], [0.0, 2.5, 0.0], 0.004, stuff::PLAIN, IRON);
        lathe(
            b,
            [0.0, 1.72, 0.0],
            UP,
            &[
                [0.22, 0.0],
                [0.2, 0.08],
                [0.12, 0.17],
                [0.03, 0.22],
                [0.0, 0.23],
            ],
            stuff::ENAMEL,
            [0.04, 0.13, 0.1],
        );
        ball(b, [0.0, 1.74, 0.0], 0.05, stuff::BULB, [1.0, 0.85, 0.55]);
    });
}

/// A cupboard carcase on a plinth from `left` to `right`, up to `high`.
fn carcase(b: &mut Builder, [left, right]: [f32; 2], high: f32) {
    let (x, half) = ((left + right) / 2.0, (right - left) / 2.0);
    b.block(
        [x, 0.05, DEEP / 2.0 - 0.04],
        [half - 0.02, 0.05, DEEP / 2.0 - 0.04],
        0.0,
        stuff::PLAIN,
        SHADE,
    );
    b.block(
        [x, (0.1 + high) / 2.0, DEEP / 2.0 - 0.012],
        [half, (high - 0.1) / 2.0, DEEP / 2.0 - 0.012],
        0.006,
        stuff::SHINY,
        CREAM,
    );
}

/// A run of drawer over door, each about `each` wide, with an oak top unless
/// something else is to go on it.
fn cupboards(b: &mut Builder, [left, right]: [f32; 2], topped: bool) {
    carcase(b, [left, right], TOP - 0.044);
    let count = ((right - left) / 0.5).round().max(1.0);
    let each = (right - left - 0.03) / count;
    for i in 0..count as u8 {
        let from = left + 0.015 + each * f32::from(i);
        let across = [from, from + each];
        front(b, across, [0.66, 0.845], DEEP - 0.025);
        front(b, across, [0.115, 0.655], DEEP - 0.025);
        let middle = from + each / 2.0;
        pieces::cup_handle(b, [middle, 0.755, DEEP - 0.003]);
        knob(b, [middle, 0.57, DEEP - 0.005]);
    }
    if topped {
        worktop(b, left - 0.01, right + 0.01, [0.012, DEEP + 0.03]);
    }
}

/// A dresser with plates on its open shelves, and a narrow sideboard with a
/// radio and a lamp.
pub fn dressers(b: &mut Builder) {
    cupboards(b, [-1.08, 0.12], true);
    // The dresser's upper part.
    for x in [-1.06, 0.1] {
        b.block(
            [x, 1.5, 0.13],
            [0.02, 0.6, 0.13],
            0.006,
            stuff::SHINY,
            CREAM,
        );
    }
    b.block(
        [-0.48, 1.5, 0.012],
        [0.56, 0.6, 0.012],
        0.0,
        stuff::WOOD,
        OAK,
    );
    b.block(
        [-0.48, 2.12, 0.165],
        [0.62, 0.035, 0.16],
        0.02,
        stuff::SHINY,
        CREAM,
    );
    for (y, size) in [(1.3, 1.0), (1.72, 0.85)] {
        b.block(
            [-0.48, y, 0.13],
            [0.56, 0.015, 0.12],
            0.004,
            stuff::WOOD,
            OAK,
        );
        // A lip to keep the plates from sliding.
        b.rod(
            [-1.04, y + 0.03, 0.22],
            [0.08, y + 0.03, 0.22],
            0.008,
            stuff::WOOD,
            OAK,
        );
        for i in 0..4_u8 {
            let at = [-0.9 + 0.28 * f32::from(i), y + 0.015 + 0.115 * size, 0.055];
            let plate = [
                [0.0, 0.0],
                [0.07, 0.002],
                [0.115, 0.022],
                [0.105, 0.024],
                [0.068, 0.009],
                [0.0, 0.008],
            ]
            .map(|[r, h]| [r * size, h]);
            lathe(b, at, [0.0, 0.15, 1.0], &plate, stuff::ENAMEL, PORCELAIN);
            lathe(
                b,
                at,
                [0.0, 0.15, 1.0],
                &[[0.102 * size, 0.0245], [0.088 * size, 0.0195]],
                stuff::ENAMEL,
                BLUE,
            );
        }
    }
    for (x, tall, color) in [
        (-0.85, 0.2, pieces::STONEWARE[0]),
        (-0.66, 0.15, pieces::STONEWARE[1]),
        (-0.48, 0.17, pieces::STONEWARE[2]),
    ] {
        pieces::jar(b, [x, TOP, 0.16], tall, color);
    }

    cupboards(b, [0.24, 1.08], true);
    // A radio: a rounded case, a cloth grille, a dial and a scale.
    let (x, y) = (0.48, TOP + 0.13);
    b.block(
        [x, y, 0.16],
        [0.2, 0.125, 0.09],
        0.045,
        stuff::WOOD,
        shade(OAK, 1),
    );
    b.block(
        [x - 0.07, y, 0.251],
        [0.09, 0.08, 0.002],
        0.0,
        stuff::CLOTH,
        [0.42, 0.33, 0.18],
    );
    for i in 0..6_u8 {
        let y = y - 0.06 + 0.024 * f32::from(i);
        mark(b, [x - 0.07, y, 0.255], [0.09, 0.0025], SHADE);
    }
    mark(b, [x + 0.1, y + 0.05, 0.252], [0.065, 0.02], PORCELAIN);
    mark(b, [x + 0.12, y + 0.05, 0.254], [0.002, 0.018], LINEN);
    dial(b, [x + 0.065, y - 0.045, 0.25], 0.025);
    dial(b, [x + 0.135, y - 0.045, 0.25], 0.025);
    // A table lamp.
    lathe(
        b,
        [0.9, TOP, 0.22],
        UP,
        &[
            [0.07, 0.0],
            [0.09, 0.06],
            [0.075, 0.14],
            [0.02, 0.2],
            [0.012, 0.3],
        ],
        stuff::ENAMEL,
        BLUE,
    );
    lathe(
        b,
        [0.9, TOP + 0.27, 0.22],
        UP,
        &[[0.15, 0.0], [0.09, 0.19], [0.084, 0.19], [0.144, 0.0]],
        stuff::CLOTH,
        [0.68, 0.6, 0.42],
    );
    ball(
        b,
        [0.9, TOP + 0.33, 0.22],
        0.035,
        stuff::BULB,
        [1.0, 0.85, 0.55],
    );
}

/// A tap rising from `base` and reaching `reach` toward +z.
fn mixer(b: &mut Builder, [x, y, z]: V, reach: f32, high: f32) {
    lathe(
        b,
        [x, y, z],
        UP,
        &[[0.028, 0.0], [0.022, 0.012], [0.016, 0.07], [0.0, 0.075]],
        stuff::METAL,
        CHROME,
    );
    let mut spout = vec![[x, y + 0.06, z]];
    for i in 0..=8_u8 {
        let angle = f32::from(i) / 8.0 * PI;
        spout.push([
            x,
            y + high + reach / 2.0 * angle.sin(),
            z + reach / 2.0 * (1.0 - angle.cos()),
        ]);
    }
    spout.push([x, y + high - 0.03, z + reach]);
    tube(b, &spout, 0.012, stuff::METAL, CHROME);
    b.rod(
        [x + 0.015, y + 0.05, z],
        [x + 0.075, y + 0.085, z],
        0.007,
        stuff::METAL,
        CHROME,
    );
}

/// The kitchen sink: two bowls and a draining board on their cupboard.
pub fn sink(b: &mut Builder) {
    // The kitchen sink, its top made round the two bowls.
    let (left, right) = (-1.08, 0.14);
    carcase(b, [left, right], 0.66);
    for (from, to) in [(left + 0.015, -0.47), (-0.47, right - 0.015)] {
        front(b, [from, to], [0.115, 0.645], DEEP - 0.025);
        knob(b, [(from + to) / 2.0, 0.56, DEEP - 0.005]);
    }
    let high = TOP;
    let bowls = [[-1.02, -0.69], [-0.65, -0.32]];
    let (back, fore) = (0.14, 0.52);
    // Strips behind, before and between the bowls.
    let mut top = |[x0, x1]: [f32; 2], [z0, z1]: [f32; 2]| {
        steel(
            b,
            [(x0 + x1) / 2.0, high - 0.012, (z0 + z1) / 2.0],
            [(x1 - x0) / 2.0, 0.012, (z1 - z0) / 2.0],
            0.005,
        );
    };
    top([left, right], [0.012, back]);
    top([left, right], [fore, DEEP + 0.02]);
    top([left, bowls[0][0]], [back, fore]);
    top([bowls[0][1], bowls[1][0]], [back, fore]);
    top([bowls[1][1], right], [back, fore]);
    // The skirt under the top, hiding the bowls.
    steel(
        b,
        [(left + right) / 2.0, 0.77, DEEP - 0.012],
        [(right - left) / 2.0, 0.11, 0.012],
        0.004,
    );
    for x in [left + 0.012, right - 0.012] {
        steel(b, [x, 0.77, DEEP / 2.0], [0.012, 0.11, DEEP / 2.0], 0.004);
    }
    for [x0, x1] in bowls {
        let (x, half) = ((x0 + x1) / 2.0, (x1 - x0) / 2.0);
        let z = (back + fore) / 2.0;
        let deep = (fore - back) / 2.0;
        steel(b, [x, 0.72, z], [half, 0.008, deep], 0.0);
        for side in [-1.0, 1.0] {
            let end = x + side * (half - 0.004);
            steel(b, [end, 0.8, z], [0.004, 0.085, deep], 0.002);
            let wall = z + side * (deep - 0.004);
            steel(b, [x, 0.8, wall], [half, 0.085, 0.004], 0.002);
        }
        lathe(
            b,
            [x, 0.728, z],
            UP,
            &[[0.035, 0.0], [0.028, 0.006], [0.0, 0.002]],
            stuff::METAL,
            CHROME,
        );
    }
    for i in 0..6_u8 {
        let x = -0.25 + 0.065 * f32::from(i);
        steel(b, [x, high + 0.002, 0.33], [0.009, 0.004, 0.17], 0.004);
    }
    mixer(b, [-0.67, high, 0.075], 0.2, 0.26);
}

/// Three basins: a steel kitchen sink with two bowls and a drainer, a bowl
/// standing on a wooden stand, and a basin on a pedestal.
pub fn basins(b: &mut Builder) {
    sink(b);

    // A bowl on an open wooden stand.
    let x = 0.43;
    for (dx, z) in [(-0.2, 0.05), (0.2, 0.05), (-0.2, 0.45), (0.2, 0.45)] {
        b.block(
            [x + dx, 0.39, z],
            [0.022, 0.39, 0.022],
            0.006,
            stuff::WOOD,
            OAK,
        );
    }
    for (y, thick) in [(0.22, 0.012), (0.765, 0.025)] {
        b.block([x, y, 0.25], [0.24, thick, 0.24], 0.006, stuff::WOOD, OAK);
    }
    for i in 0..3_u8 {
        b.block(
            [x - 0.08, 0.26 + 0.05 * f32::from(i), 0.25],
            [0.11, 0.022, 0.15],
            0.015,
            stuff::CLOTH,
            if i == 1 { BLUE } else { PORCELAIN },
        );
    }
    lathe(
        b,
        [x, 0.79, 0.28],
        UP,
        &[
            [0.08, 0.0],
            [0.15, 0.045],
            [0.19, 0.13],
            [0.178, 0.132],
            [0.135, 0.055],
            [0.03, 0.025],
            [0.0, 0.025],
        ],
        stuff::ENAMEL,
        PORCELAIN,
    );
    mixer(b, [x, 0.79, 0.055], 0.17, 0.27);

    // A basin on a pedestal, with a mirror over it.
    let x = 0.88;
    lathe(
        b,
        [x, 0.0, 0.2],
        UP,
        &[[0.11, 0.0], [0.07, 0.08], [0.055, 0.5], [0.09, 0.7]],
        stuff::ENAMEL,
        PORCELAIN,
    );
    lathe(
        b,
        [x, 0.68, 0.24],
        UP,
        &[
            [0.09, 0.0],
            [0.19, 0.08],
            [0.215, 0.17],
            [0.2, 0.182],
            [0.17, 0.17],
            [0.13, 0.09],
            [0.025, 0.06],
            [0.0, 0.06],
        ],
        stuff::ENAMEL,
        PORCELAIN,
    );
    enamel(b, [x, 0.83, 0.04], [0.15, 0.025, 0.04], 0.012, PORCELAIN);
    for side in [-1.0, 1.0] {
        mixer(b, [x + side * 0.09, 0.85, 0.045], 0.09, 0.08);
    }
    lathe(
        b,
        [x, 1.4, 0.015],
        OUT,
        &[[0.21, 0.0], [0.21, 0.025], [0.185, 0.03], [0.185, 0.012]],
        stuff::WOOD,
        OAK,
    );
    lathe(
        b,
        [x, 1.4, 0.015],
        OUT,
        &[[0.186, 0.013], [0.0, 0.013]],
        stuff::METAL,
        [0.75, 0.78, 0.8],
    );
}

/// An oven's door and controls, its middle at `x` and `y` on the face at `z`.
fn oven(b: &mut Builder, [x, y, z]: V) {
    steel(b, [x, y, z], [0.28, 0.29, 0.012], 0.006);
    // The dark glass with the shelves faintly behind it.
    enamel(
        b,
        [x, y - 0.06, z + 0.014],
        [0.235, 0.17, 0.004],
        0.003,
        BLACK,
    );
    for shelf in [-0.12, -0.04, 0.04] {
        mark(
            b,
            [x, y - 0.06 + shelf, z + 0.019],
            [0.2, 0.0025],
            [0.09, 0.09, 0.1],
        );
    }
    handle(
        b,
        [x - 0.2, y + 0.14, z + 0.01],
        [x + 0.2, y + 0.14, z + 0.01],
    );
    enamel(
        b,
        [x, y + 0.225, z + 0.013],
        [0.255, 0.045, 0.003],
        0.002,
        BLACK,
    );
    for side in [-1.0, 1.0] {
        dial(b, [x + side * 0.17, y + 0.225, z + 0.015], 0.026);
    }
    // The clock.
    for (i, high) in [(-1.5_f32, 0.018), (-0.5, 0.012), (0.7, 0.018), (1.7, 0.018)] {
        mark(b, [x + i * 0.022, y + 0.225, z + 0.018], [0.006, high], LIT);
    }
}

/// Two ovens built into a tall cupboard, a hob with a hood over it, and a
/// freestanding cooker.
pub fn ovens(b: &mut Builder) {
    // The tall cupboard.
    carcase(b, [-1.08, -0.44], 2.2);
    front(b, [-1.065, -0.455], [0.115, 0.5], DEEP - 0.025);
    knob(b, [-0.76, 0.43, DEEP - 0.005]);
    front(b, [-1.065, -0.455], [1.73, 2.185], DEEP - 0.025);
    knob(b, [-0.76, 1.8, DEEP - 0.005]);
    for y in [0.81, 1.41] {
        oven(b, [-0.76, y, DEEP - 0.012]);
    }

    // A glass hob on its cupboards, and the hood.
    cupboards(b, [-0.42, 0.4], true);
    enamel(
        b,
        [-0.01, TOP + 0.006, 0.31],
        [0.31, 0.006, 0.25],
        0.004,
        BLACK,
    );
    for (x, z, radius) in [
        (-0.16, 0.2, 0.085),
        (0.15, 0.2, 0.065),
        (-0.16, 0.42, 0.065),
        (0.15, 0.42, 0.085),
    ] {
        lathe(
            b,
            [x, TOP + 0.0125, z],
            UP,
            &[[radius, 0.0], [radius - 0.007, 0.0004]],
            stuff::PLAIN,
            [0.25, 0.25, 0.27],
        );
    }
    // A pan with its lid on.
    lathe(
        b,
        [0.15, TOP + 0.013, 0.42],
        UP,
        &[
            [0.085, 0.0],
            [0.09, 0.01],
            [0.09, 0.11],
            [0.095, 0.115],
            [0.06, 0.135],
            [0.0, 0.142],
        ],
        stuff::STEEL,
        STEEL,
    );
    ball(b, [0.15, TOP + 0.165, 0.42], 0.018, stuff::PLAIN, IRON);
    b.rod(
        [0.23, TOP + 0.1, 0.42],
        [0.36, TOP + 0.11, 0.42],
        0.012,
        stuff::PLAIN,
        IRON,
    );
    pieces::tiles(b, -0.42, 0.4);
    steel(b, [-0.01, 1.68, 0.25], [0.39, 0.035, 0.25], 0.01);
    steel(b, [-0.01, 1.8, 0.18], [0.24, 0.085, 0.18], 0.05);
    steel(b, [-0.01, 2.17, 0.11], [0.11, 0.33, 0.11], 0.006);
    for x in [-0.09, -0.03, 0.03, 0.09] {
        ball(b, [x, 1.68, 0.505], 0.011, stuff::METAL, CHROME);
    }

    // A cooker standing by itself.
    let x = 0.76;
    enamel(b, [x, 0.47, 0.3], [0.31, 0.41, 0.29], 0.02, WHITE);
    for dx in [-0.27, 0.27] {
        b.block(
            [x + dx, 0.03, 0.3],
            [0.025, 0.03, 0.25],
            0.008,
            stuff::PLAIN,
            IRON,
        );
    }
    oven(b, [x, 0.52, 0.595]);
    enamel(b, [x, 0.897, 0.31], [0.32, 0.018, 0.31], 0.008, BLACK);
    enamel(b, [x, 0.99, 0.025], [0.31, 0.075, 0.018], 0.008, WHITE);
    // Gas rings under their bars.
    for (dx, z) in [(-0.15, 0.18), (0.15, 0.18), (-0.15, 0.44), (0.15, 0.44)] {
        lathe(
            b,
            [x + dx, 0.915, z],
            UP,
            &[[0.055, 0.0], [0.045, 0.018], [0.02, 0.022], [0.0, 0.022]],
            stuff::METAL,
            [0.12, 0.12, 0.13],
        );
        for turn in 0..4_u8 {
            let (sin, cos) = (f32::from(turn) * PI / 2.0).sin_cos();
            tube(
                b,
                &[
                    [x + dx + 0.11 * cos, 0.915, z + 0.11 * sin],
                    [x + dx + 0.11 * cos, 0.95, z + 0.11 * sin],
                    [x + dx + 0.025 * cos, 0.95, z + 0.025 * sin],
                ],
                0.007,
                stuff::PLAIN,
                IRON,
            );
        }
    }
}

/// A tall fridge and freezer, a dishwasher and a washing machine.
pub fn machines(b: &mut Builder) {
    // The fridge, freezer drawers below.
    let x = -0.72;
    enamel(
        b,
        [x, 1.0, 0.31],
        [0.34, 0.98, 0.29],
        0.02,
        [0.3, 0.32, 0.35],
    );
    for (low, high) in [(0.06, 0.74), (0.76, 1.97)] {
        let (y, half) = ((low + high) / 2.0, (high - low) / 2.0);
        steel(b, [x, y, 0.625], [0.338, half, 0.03], 0.025);
        handle(
            b,
            [x + 0.26, y - half * 0.6, 0.65],
            [x + 0.26, y + half * 0.6, 0.65],
        );
    }
    // Water and ice let into the door.
    enamel(
        b,
        [x - 0.06, 1.35, 0.657],
        [0.11, 0.17, 0.003],
        0.002,
        BLACK,
    );
    mark(b, [x - 0.06, 1.48, 0.662], [0.05, 0.012], LIT);
    steel(b, [x - 0.06, 1.2, 0.672], [0.08, 0.008, 0.02], 0.004);

    // The dishwasher, under the worktop.
    let x = -0.03;
    enamel(b, [x, 0.46, 0.28], [0.3, 0.4, 0.27], 0.01, WHITE);
    steel(b, [x, 0.42, 0.565], [0.298, 0.33, 0.018], 0.01);
    enamel(b, [x, 0.8, 0.565], [0.298, 0.047, 0.018], 0.008, BLACK);
    for i in 0..4_u8 {
        let at = x - 0.2 + 0.04 * f32::from(i);
        ball(b, [at, 0.8, 0.585], 0.009, stuff::METAL, CHROME);
    }
    mark(b, [x + 0.17, 0.8, 0.585], [0.045, 0.012], LIT);
    handle(b, [x - 0.2, 0.69, 0.58], [x + 0.2, 0.69, 0.58]);
    b.block([x, 0.03, 0.27], [0.28, 0.03, 0.24], 0.0, stuff::PLAIN, IRON);

    // The washing machine.
    let x = 0.62;
    enamel(b, [x, 0.435, 0.29], [0.3, 0.425, 0.28], 0.025, WHITE);
    let door = [x, 0.4, 0.565];
    lathe(
        b,
        door,
        OUT,
        &[[0.2, 0.0], [0.195, 0.035], [0.16, 0.05], [0.135, 0.03]],
        stuff::METAL,
        CHROME,
    );
    lathe(
        b,
        door,
        OUT,
        &[[0.136, 0.031], [0.09, 0.055], [0.0, 0.065]],
        stuff::ENAMEL,
        [0.02, 0.04, 0.07],
    );
    // The drawer for powder, the dial and the window of the programme.
    enamel(
        b,
        [x - 0.18, 0.76, 0.572],
        [0.085, 0.055, 0.006],
        0.004,
        WHITE,
    );
    dial(b, [x + 0.02, 0.76, 0.565], 0.045);
    enamel(b, [x + 0.18, 0.76, 0.57], [0.08, 0.04, 0.004], 0.003, BLACK);
    mark(b, [x + 0.18, 0.765, 0.576], [0.045, 0.012], LIT);
    worktop(b, -0.34, 1.08, [0.012, DEEP + 0.06]);
    // A basket of washing on top.
    lathe(
        b,
        [x + 0.15, TOP, 0.3],
        UP,
        &[
            [0.14, 0.0],
            [0.19, 0.2],
            [0.205, 0.21],
            [0.18, 0.21],
            [0.135, 0.015],
            [0.0, 0.015],
        ],
        stuff::CLOTH,
        [0.4, 0.26, 0.11],
    );
    for (dx, dz, color) in [
        (-0.07, 0.0, BLUE),
        (0.06, 0.04, LINEN),
        (0.02, -0.07, WHITE),
    ] {
        b.block(
            [x + 0.15 + dx, TOP + 0.18, 0.3 + dz],
            [0.08, 0.04, 0.07],
            0.04,
            stuff::CLOTH,
            color,
        );
    }
}

/// A counter of small appliances, with a screen on the wall above.
pub fn electrics(b: &mut Builder) {
    cupboards(b, [-1.08, 1.08], true);

    // A microwave.
    let (x, y) = (-0.76, TOP + 0.16);
    steel(b, [x, y, 0.22], [0.27, 0.15, 0.19], 0.015);
    enamel(b, [x - 0.06, y, 0.413], [0.185, 0.12, 0.004], 0.003, BLACK);
    handle(b, [x + 0.14, y - 0.09, 0.41], [x + 0.14, y + 0.09, 0.41]);
    enamel(b, [x + 0.21, y, 0.412], [0.048, 0.125, 0.003], 0.002, BLACK);
    mark(b, [x + 0.21, y + 0.09, 0.417], [0.032, 0.012], LIT);
    for row in 0..4_u8 {
        for column in -1..=1_i8 {
            let at = [
                x + 0.21 + 0.026 * f32::from(column),
                y + 0.04 - 0.03 * f32::from(row),
                0.417,
            ];
            mark(b, at, [0.008, 0.008], [0.3, 0.31, 0.33]);
        }
    }

    // A toaster with two slices standing in it.
    let x = -0.3;
    let red = [0.42, 0.025, 0.02];
    enamel(b, [x, TOP + 0.11, 0.28], [0.15, 0.1, 0.095], 0.055, red);
    for z in [0.25, 0.31] {
        b.block(
            [x, TOP + 0.211, z],
            [0.105, 0.002, 0.016],
            0.0,
            stuff::PLAIN,
            BLACK,
        );
        b.block(
            [x, TOP + 0.23, z],
            [0.085, 0.045, 0.009],
            0.008,
            stuff::PLAIN,
            [0.55, 0.28, 0.07],
        );
    }
    steel(
        b,
        [x + 0.162, TOP + 0.14, 0.28],
        [0.012, 0.008, 0.028],
        0.004,
    );
    dial(b, [x + 0.07, TOP + 0.08, 0.372], 0.02);

    // A kettle on its base.
    let x = 0.03;
    lathe(
        b,
        [x, TOP, 0.24],
        UP,
        &[[0.09, 0.0], [0.09, 0.025], [0.0, 0.025]],
        stuff::PLAIN,
        IRON,
    );
    lathe(
        b,
        [x, TOP + 0.025, 0.24],
        UP,
        &[
            [0.082, 0.0],
            [0.085, 0.03],
            [0.065, 0.2],
            [0.055, 0.215],
            [0.0, 0.228],
        ],
        stuff::STEEL,
        STEEL,
    );
    ball(b, [x, TOP + 0.26, 0.24], 0.015, stuff::PLAIN, IRON);
    tube(
        b,
        &[
            [x + 0.055, TOP + 0.22, 0.24],
            [x + 0.135, TOP + 0.21, 0.24],
            [x + 0.14, TOP + 0.08, 0.24],
            [x + 0.08, TOP + 0.055, 0.24],
        ],
        0.014,
        stuff::PLAIN,
        IRON,
    );
    b.rod(
        [x - 0.06, TOP + 0.18, 0.24],
        [x - 0.11, TOP + 0.225, 0.24],
        0.018,
        stuff::STEEL,
        STEEL,
    );

    // A coffee machine filling a cup.
    let x = 0.43;
    enamel(b, [x, TOP + 0.18, 0.12], [0.14, 0.17, 0.08], 0.03, BLACK);
    enamel(b, [x, TOP + 0.02, 0.27], [0.14, 0.02, 0.12], 0.012, BLACK);
    enamel(b, [x, TOP + 0.32, 0.25], [0.14, 0.05, 0.13], 0.03, BLACK);
    steel(b, [x, TOP + 0.043, 0.29], [0.11, 0.004, 0.08], 0.002);
    for dx in [-0.035, 0.035] {
        b.rod(
            [x + dx, TOP + 0.27, 0.3],
            [x + dx, TOP + 0.22, 0.3],
            0.012,
            stuff::METAL,
            CHROME,
        );
    }
    lathe(
        b,
        [x, TOP + 0.047, 0.3],
        UP,
        &[
            [0.03, 0.0],
            [0.045, 0.08],
            [0.04, 0.08],
            [0.028, 0.012],
            [0.0, 0.012],
        ],
        stuff::ENAMEL,
        PORCELAIN,
    );
    mark(b, [x - 0.06, TOP + 0.33, 0.381], [0.04, 0.014], LIT);
    for i in 0..3_u8 {
        let at = [x + 0.025 + 0.035 * f32::from(i), TOP + 0.33, 0.38];
        ball(b, at, 0.01, stuff::METAL, CHROME);
    }

    // A food mixer.
    let x = 0.82;
    let green = [0.16, 0.36, 0.28];
    enamel(b, [x, TOP + 0.03, 0.26], [0.16, 0.03, 0.11], 0.025, green);
    enamel(
        b,
        [x + 0.1, TOP + 0.16, 0.26],
        [0.045, 0.13, 0.06],
        0.035,
        green,
    );
    enamel(b, [x, TOP + 0.31, 0.26], [0.16, 0.06, 0.075], 0.06, green);
    lathe(
        b,
        [x - 0.06, TOP + 0.06, 0.26],
        UP,
        &[
            [0.04, 0.0],
            [0.085, 0.04],
            [0.1, 0.13],
            [0.092, 0.132],
            [0.075, 0.045],
            [0.0, 0.025],
        ],
        stuff::STEEL,
        STEEL,
    );
    b.rod(
        [x - 0.06, TOP + 0.25, 0.26],
        [x - 0.06, TOP + 0.13, 0.26],
        0.008,
        stuff::METAL,
        CHROME,
    );

    // The screen, showing a plain picture of hills.
    let y = 1.72;
    enamel(b, [0.0, y, 0.03], [0.52, 0.3, 0.018], 0.01, BLACK);
    mark(b, [0.0, y + 0.08, 0.05], [0.495, 0.205], [0.16, 0.38, 0.7]);
    mark(b, [0.0, y - 0.2, 0.05], [0.495, 0.075], [0.05, 0.22, 0.06]);
    for (x, high) in [(-0.3, 0.09), (-0.08, 0.14), (0.16, 0.07), (0.34, 0.11)] {
        let low = y - 0.126;
        b.quad(
            [
                [x - 0.15, low, 0.0525],
                [x + 0.15, low, 0.0525],
                [x + 0.02, low + high, 0.0525],
                [x - 0.02, low + high, 0.0525],
            ],
            OUT,
            stuff::PLAIN,
            [0.08, 0.3, 0.09],
        );
    }
    lathe(
        b,
        [0.3, y + 0.17, 0.052],
        OUT,
        &[[0.05, 0.0], [0.0, 0.001]],
        stuff::PLAIN,
        [0.9, 0.65, 0.1],
    );
    mark(b, [0.46, y - 0.285, 0.05], [0.006, 0.004], LIT);
}

#[cfg(test)]
mod tests {
    use super::{basins, dining, dressers, electrics, machines, ovens};
    use crate::shapes::Builder;

    #[test]
    fn each_set_keeps_within_its_room() {
        let sets: [fn(&mut Builder); 6] = [
            |b| dining(b, 1.3),
            dressers,
            basins,
            ovens,
            machines,
            electrics,
        ];
        for (i, set) in sets.iter().enumerate() {
            let mut b = Builder::default();
            set(&mut b);
            assert!(!b.solid.is_empty() && b.glass.is_empty());
            for vertex in &b.solid {
                let [x, y, z] = vertex.position;
                assert!(vertex.position.iter().all(|v| v.is_finite()));
                assert!(
                    x.abs() < 1.17 && y > -0.001 && y < 2.55 && z > -0.012 && z < 2.6,
                    "set {i} reaches {x}, {y}, {z}"
                );
            }
        }
    }
}
