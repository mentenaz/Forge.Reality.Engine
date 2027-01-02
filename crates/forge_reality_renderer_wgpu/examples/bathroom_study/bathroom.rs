// SPDX-License-Identifier: GPL-3.0-or-later
//! Bathroom pieces built of triangles. Each is placed along a wall: x along
//! it, y up from the floor, and z out from its face into the room.

use crate::pieces::{ball, lathe, tube};
use crate::shapes::{Builder, Frame, V, Vertex, stuff};

pub const WHITE: V = [0.74, 0.74, 0.71];
const NAVY: V = [0.022, 0.06, 0.13];
pub const SAGE: V = [0.17, 0.27, 0.19];
const SILVER: V = [0.36, 0.44, 0.49];
const BRASS: V = [0.72, 0.5, 0.17];
const CHROME: V = [0.6, 0.62, 0.65];
const OAK: V = [0.26, 0.135, 0.052];
const BLACK: V = [0.025, 0.027, 0.03];
const ROSE: V = [0.55, 0.22, 0.17];
const LINEN: V = [0.68, 0.64, 0.54];
const WATER: V = [0.2, 0.36, 0.36];

/// The face of the wall the room is built along, and half its width.
const WALL: f32 = -1.883;
const HALF: f32 = 2.35;
const UP: V = [0.0, 1.0, 0.0];

/// How far round an oval is cut.
const SIDES: usize = 56;

/// A place on the rim of a rounded oval, and the way it looks there. `full`
/// is 2 for an ellipse, and more for one nearer a rectangle.
fn oval(half: [f32; 2], full: f32, i: usize) -> ([f32; 2], [f32; 2]) {
    let (sin, cos) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
    let bent = |v: f32, power: f32| v.signum() * v.abs().powf(power);
    let [a, c] = half.map(|h| h.max(0.001));
    let place = [a * bent(cos, 2.0 / full), c * bent(sin, 2.0 / full)];
    let way = [
        bent(cos, 2.0 - 2.0 / full) / a,
        bent(sin, 2.0 - 2.0 / full) / c,
    ];
    let long = way[0].hypot(way[1]).max(1.0e-6);
    (place, way.map(|v| v / long))
}

/// A hollow oval vessel from its outline: pairs of how far outside the oval
/// `half` and how high, going up the outside and back down the inside.
fn vessel(
    b: &mut Builder,
    middle: V,
    half: [f32; 2],
    full: f32,
    outline: &[[f32; 2]],
    stuff: u32,
    color: V,
) {
    for pair in outline.windows(2) {
        let [[o0, h0], [o1, h1]] = [pair[0], pair[1]];
        let (out, up) = (o1 - o0, h1 - h0);
        let long = out.hypot(up).max(1.0e-6);
        let point = |i: usize, o: f32, h: f32| -> (V, V) {
            let ([x, z], [nx, nz]) = oval([half[0] + o, half[1] + o], full, i);
            let normal = [nx * up / long, -out / long, nz * up / long];
            ([middle[0] + x, middle[1] + h, middle[2] + z], normal)
        };
        for i in 0..SIDES {
            let a = point(i, o0, h0);
            let c = point(i + 1, o1, h1);
            b.triangle([a, point(i + 1, o0, h0), c], stuff, color);
            b.triangle([a, c, point(i, o1, h1)], stuff, color);
        }
    }
}

/// A flat oval face looking up, such as water lies in.
fn pool(b: &mut Builder, middle: V, half: [f32; 2], full: f32, stuff: u32, color: V) {
    for i in 0..SIDES {
        let rim = |i: usize| {
            let ([x, z], _) = oval(half, full, i);
            ([middle[0] + x, middle[1], middle[2] + z], UP)
        };
        b.triangle([(middle, UP), rim(i), rim(i + 1)], stuff, color);
    }
}

/// A spout on a short pillar with a cross on top, reaching along `way`.
fn tap(b: &mut Builder, [x, y, z]: V, way: [f32; 2], color: V) {
    let along = |far: f32, high: f32| [x + way[0] * far, y + high, z + way[1] * far];
    lathe(
        b,
        [x, y, z],
        UP,
        &[[0.025, 0.0], [0.014, 0.012], [0.013, 0.09], [0.0, 0.092]],
        stuff::METAL,
        color,
    );
    let spout = [along(0.0, 0.06), along(0.045, 0.085), along(0.09, 0.075)];
    tube(b, &spout, 0.009, stuff::METAL, color);
    for arm in [[0.024, 0.0], [0.0, 0.024]] {
        b.rod(
            [x - arm[0], y + 0.1, z - arm[1]],
            [x + arm[0], y + 0.1, z + arm[1]],
            0.005,
            stuff::METAL,
            color,
        );
    }
    ball(b, [x, y + 0.102, z], 0.01, stuff::SHINY, WHITE);
}

/// A bottle with a stopper.
fn bottle(b: &mut Builder, at: V, radius: f32, tall: f32, color: V) {
    let neck = radius * 0.4;
    lathe(
        b,
        at,
        UP,
        &[
            [0.0, 0.0],
            [radius, 0.004],
            [radius, tall * 0.68],
            [neck, tall * 0.82],
            [neck, tall],
            [0.0, tall],
        ],
        stuff::SHINY,
        color,
    );
    ball(
        b,
        [at[0], at[1] + tall + neck, at[2]],
        neck * 1.25,
        stuff::WOOD,
        OAK,
    );
}

fn candle(b: &mut Builder, [x, y, z]: V, tall: f32) {
    lathe(
        b,
        [x, y, z],
        UP,
        &[[0.0, 0.0], [0.027, 0.003], [0.027, tall], [0.0, tall]],
        stuff::SHINY,
        LINEN,
    );
    let flame = [x, y + tall, z];
    lathe(
        b,
        flame,
        UP,
        &[[0.0, 0.004], [0.007, 0.016], [0.0, 0.038]],
        stuff::BULB,
        [0.9, 0.5, 0.1],
    );
}

/// A towel folded over a bar running along x, hanging to each side of it.
fn towel(b: &mut Builder, [x, y, z]: V, half: f32, [front, back]: [f32; 2], color: V) {
    for (side, long) in [(1.0, front), (-1.0, back)] {
        b.block(
            [x, y - long / 2.0, z + side * 0.019],
            [half, long / 2.0, 0.008],
            0.006,
            stuff::CLOTH,
            color,
        );
        // A woven band near the hem.
        b.block(
            [x, y - long + 0.06, z + side * 0.019],
            [half + 0.001, 0.012, 0.0095],
            0.002,
            stuff::CLOTH,
            LINEN,
        );
    }
    b.rod(
        [x - half, y, z],
        [x + half, y, z],
        0.027,
        stuff::CLOTH,
        color,
    );
}

/// A number from 0 to 1 that is always the same for the same two.
fn chance(i: u32, salt: u32) -> f32 {
    let mixed = (i * 8 + salt).wrapping_mul(0x9e37_79b9);
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x85eb_ca6b);
    (mixed ^ (mixed >> 13)) as f32 / u32::MAX as f32
}

/// The great mounds of foam: where from the bath's middle, how wide and high.
const MOUNDS: [[f32; 4]; 10] = [
    [0.12, 0.02, 0.13, 0.08],
    [0.2, -0.1, 0.13, 0.11],
    [0.24, 0.1, 0.15, 0.15],
    [0.36, -0.05, 0.17, 0.24],
    [0.4, 0.14, 0.12, 0.13],
    [0.47, 0.02, 0.17, 0.18],
    [0.46, -0.15, 0.12, 0.12],
    [0.56, 0.08, 0.14, 0.17],
    [0.6, -0.05, 0.13, 0.21],
    [0.14, 0.17, 0.1, 0.07],
];

/// A bubble bath's foam: soft billows heaped over the far half of the water,
/// within an oval of this half length and width, dusted with bubbles. The tap
/// end is left clear, for the water to be seen.
fn foam(b: &mut Builder, [x, water, z]: V, half: [f32; 2]) {
    // Small lumps over the great mounds, to make them billow.
    let lumps: Vec<[f32; 3]> = (0..220)
        .map(|i| {
            [
                (chance(i, 1) * 2.0 - 1.0) * half[0],
                (chance(i, 2) * 2.0 - 1.0) * half[1],
                0.025 + 0.04 * chance(i, 3),
            ]
        })
        .collect();
    let dome = |u: f32, v: f32, [at_u, at_v, wide]: [f32; 3]| {
        let far = ((u - at_u).powi(2) + (v - at_v).powi(2)) / (wide * wide);
        (1.0 - far).max(0.0).sqrt()
    };
    // How high the foam stands over the water, at a place from the middle.
    let height = |u: f32, v: f32| {
        let out = (u / half[0]).abs().powf(2.7) + (v / half[1]).abs().powf(2.7);
        let heaped: f32 = MOUNDS
            .iter()
            .map(|&[at_u, at_v, wide, high]| (high * dome(u, v, [at_u, at_v, wide])).powi(3))
            .sum::<f32>()
            .cbrt();
        let lumpy = lumps
            .iter()
            .map(|&lump| lump[2] * dome(u, v, lump))
            .fold(0.0_f32, f32::max);
        // Down to the water at the sides of the bath.
        let sides = (1.0 - out * out * out).max(0.0);
        // Its edge wanders across the middle of the bath.
        let edge = 0.03 + 0.035 * (v * 23.0).sin() + 0.02 * (v * 57.0).sin();
        let within = ((u - edge) / 0.12).clamp(0.0, 1.0);
        (0.012 + heaped + lumpy * 0.45) * sides * within - 0.003
    };
    const APART: f32 = 0.007;
    let across = (2.0 * half[0] / APART).ceil() as usize;
    let along = (2.0 * half[1] / APART).ceil() as usize;
    let point = |i: usize, j: usize| -> (V, V) {
        let u = -half[0] + 2.0 * half[0] * i as f32 / across as f32;
        let v = -half[1] + 2.0 * half[1] * j as f32 / along as f32;
        let step = APART / 2.0;
        let slope_u = (height(u + step, v) - height(u - step, v)) / APART;
        let slope_v = (height(u, v + step) - height(u, v - step)) / APART;
        let long = (slope_u * slope_u + slope_v * slope_v + 1.0).sqrt();
        (
            [x + u, water + height(u, v), z + v],
            [-slope_u / long, 1.0 / long, -slope_v / long],
        )
    };
    let grid: Vec<(V, V)> = (0..=along)
        .flat_map(|j| (0..=across).map(move |i| (i, j)))
        .map(|(i, j)| point(i, j))
        .collect();
    let row = across + 1;
    for j in 0..along {
        for i in 0..across {
            let corner = [
                grid[j * row + i],
                grid[j * row + i + 1],
                grid[(j + 1) * row + i + 1],
                grid[(j + 1) * row + i],
            ];
            // Nothing where it lies under the water.
            if corner.iter().all(|(at, _)| at[1] <= water) {
                continue;
            }
            b.triangle([corner[0], corner[1], corner[2]], stuff::FOAM, WHITE);
            b.triangle([corner[0], corner[2], corner[3]], stuff::FOAM, WHITE);
        }
    }
    // Loose bubbles over it all, for a fizzy edge.
    for i in 0..5000_u32 {
        let (u, v) = (
            (chance(i, 4) * 2.0 - 1.0) * half[0],
            (chance(i, 5) * 2.0 - 1.0) * half[1],
        );
        if (u / half[0]).abs().powf(2.7) + (v / half[1]).abs().powf(2.7) > 0.97 {
            continue;
        }
        // A few have drifted off into the clear water.
        if height(u, v) <= 0.0 && (u < -0.12 || chance(i, 7) > 0.08) {
            continue;
        }
        let radius = 0.0015 + 0.0045 * chance(i, 6).powi(3);
        let at = [x + u, water + height(u, v).max(0.0) + radius * 0.3, z + v];
        bubble(b, at, radius);
    }
}

/// A bubble too small to need more than eight faces, shaded as a ball.
fn bubble(b: &mut Builder, middle: V, radius: f32) {
    for (x, y, z) in (0..8).map(|i| {
        let side = |bit: u32| if i >> bit & 1 == 0 { 1.0 } else { -1.0 };
        (side(0), side(1), side(2))
    }) {
        let corners = [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]];
        let placed = corners.map(|n| {
            let at = std::array::from_fn(|a| middle[a] + n[a] * radius);
            (at, n)
        });
        b.triangle(placed, stuff::FOAM, WHITE);
    }
}

/// A roll-top bath on four feet, filled, with its taps at the left end.
pub fn bath(b: &mut Builder, at: [f32; 2]) {
    filled(b, at, true);
}

/// The bath, and its water unless that is drawn another way.
pub fn filled(b: &mut Builder, [x, z]: [f32; 2], water_drawn: bool) {
    let half = [0.78, 0.36];
    let full = 2.7;
    // Painted outside, up to the roll of the rim.
    vessel(
        b,
        [x, 0.0, z],
        half,
        full,
        &[
            [-0.36, 0.15],
            [-0.16, 0.16],
            [-0.07, 0.21],
            [-0.025, 0.33],
            [0.0, 0.52],
            [0.005, 0.61],
        ],
        stuff::SHINY,
        NAVY,
    );
    // The rim and the white inside.
    vessel(
        b,
        [x, 0.0, z],
        half,
        full,
        &[
            [0.005, 0.61],
            [0.035, 0.625],
            [0.04, 0.648],
            [0.022, 0.668],
            [-0.012, 0.67],
            [-0.042, 0.652],
            [-0.05, 0.6],
            [-0.075, 0.4],
            [-0.11, 0.27],
            [-0.18, 0.225],
            [-0.36, 0.22],
        ],
        stuff::SHINY,
        WHITE,
    );
    let water = 0.5;
    if water_drawn {
        pool(
            b,
            [x, water, z],
            [half[0] - 0.061, half[1] - 0.061],
            full,
            stuff::LIQUID,
            WATER,
        );
    }
    foam(b, [x, water, z], [half[0] - 0.066, half[1] - 0.066]);
    for end in [-1.0, 1.0] {
        for side in [-1.0, 1.0] {
            // From under the curve of the tub, out and down to a ball.
            let hip = [x + end * 0.5, 0.22, z + side * 0.17];
            let knee = [x + end * 0.57, 0.11, z + side * 0.23];
            let toe = [x + end * 0.59, 0.035, z + side * 0.245];
            tube(b, &[hip, knee, toe], 0.026, stuff::METAL, BRASS);
            ball(b, hip, 0.045, stuff::METAL, BRASS);
            ball(b, toe, 0.035, stuff::METAL, BRASS);
        }
    }
    for side in [-0.08, 0.08] {
        tap(b, [x - half[0] - 0.005, 0.665, z + side], [1.0, 0.0], BRASS);
    }
}

/// A basin on a pedestal with two taps, its back to the wall.
pub fn basin(b: &mut Builder, x: f32) {
    lathe(
        b,
        [x, 0.0, 0.2],
        UP,
        &[
            [0.0, 0.0],
            [0.15, 0.0],
            [0.15, 0.03],
            [0.09, 0.08],
            [0.072, 0.4],
            [0.09, 0.68],
            [0.13, 0.74],
        ],
        stuff::SHINY,
        WHITE,
    );
    vessel(
        b,
        [x, 0.0, 0.25],
        [0.3, 0.23],
        2.8,
        &[
            [-0.16, 0.72],
            [-0.07, 0.74],
            [-0.012, 0.79],
            [0.0, 0.85],
            [-0.008, 0.866],
            [-0.03, 0.87],
            [-0.048, 0.858],
            [-0.07, 0.8],
            [-0.12, 0.765],
            [-0.225, 0.756],
        ],
        stuff::SHINY,
        WHITE,
    );
    // The ledge at the back, which the taps stand on.
    b.block(
        [x, 0.84, 0.062],
        [0.27, 0.035, 0.055],
        0.016,
        stuff::SHINY,
        WHITE,
    );
    for side in [-0.13, 0.13] {
        tap(b, [x + side, 0.87, 0.06], [0.0, 1.0], CHROME);
    }
    ball(b, [x, 0.757, 0.25], 0.022, stuff::METAL, CHROME);
    // Soap, and a cup with two brushes.
    b.block(
        [x - 0.22, 0.887, 0.065],
        [0.035, 0.012, 0.022],
        0.012,
        stuff::SHINY,
        ROSE,
    );
    let cup = [x + 0.22, 0.875, 0.065];
    lathe(
        b,
        cup,
        UP,
        &[
            [0.0, 0.0],
            [0.028, 0.002],
            [0.034, 0.085],
            [0.03, 0.085],
            [0.026, 0.01],
            [0.0, 0.01],
        ],
        stuff::SHINY,
        SAGE,
    );
    for (lean, color) in [(-0.035, ROSE), (0.04, NAVY)] {
        let tip = [cup[0] + lean, cup[1] + 0.165, cup[2] + 0.012];
        b.rod(
            [cup[0], cup[1] + 0.015, cup[2]],
            tip,
            0.0055,
            stuff::SHINY,
            color,
        );
        b.block(tip, [0.007, 0.016, 0.009], 0.004, stuff::CLOTH, LINEN);
    }
}

/// A round glass in an oak frame, with a lamp to each side.
pub fn mirror(b: &mut Builder, [x, y]: [f32; 2]) {
    mirror_frame(b, [x, y]);
    b.ring([x, y, 0.012], [0.0, 0.292], 0.006, stuff::METAL, SILVER);
    // Two slants of light across the glass.
    for (from, wide) in [(-0.1, 0.035), (0.02, 0.012)] {
        let at = |along: f32, off: f32| [x + off + along * 0.6, y + along, 0.0195];
        let face = [
            at(-0.16, from),
            at(-0.16, from + wide),
            at(0.16, from + wide),
            at(0.16, from),
        ];
        b.quad(face, [0.0, 0.0, 1.0], stuff::PLAIN, WHITE);
    }
}

/// The mirror's frame and its two lamps, without the glass.
pub fn mirror_frame(b: &mut Builder, [x, y]: [f32; 2]) {
    b.ring([x, y, 0.022], [0.29, 0.335], 0.022, stuff::WOOD, OAK);
    for side in [-0.43, 0.43] {
        b.ring(
            [x + side, y, 0.008],
            [0.0, 0.035],
            0.008,
            stuff::METAL,
            BRASS,
        );
        tube(
            b,
            &[
                [x + side, y, 0.01],
                [x + side, y, 0.08],
                [x + side, y + 0.04, 0.085],
            ],
            0.007,
            stuff::METAL,
            BRASS,
        );
        ball(
            b,
            [x + side, y + 0.08, 0.085],
            0.04,
            stuff::BULB,
            [0.85, 0.8, 0.65],
        );
    }
}

/// A toilet with its cistern against the wall, the lid shut.
pub fn toilet(b: &mut Builder, x: f32) {
    let z = 0.43;
    vessel(
        b,
        [x, 0.0, z],
        [0.19, 0.24],
        2.3,
        &[
            [-0.17, 0.0],
            [-0.08, 0.001],
            [-0.085, 0.04],
            [-0.09, 0.2],
            [-0.03, 0.31],
            [0.0, 0.39],
            [0.002, 0.41],
            [-0.01, 0.418],
            [-0.045, 0.414],
            [-0.06, 0.38],
            [-0.1, 0.3],
            [-0.17, 0.27],
        ],
        stuff::SHINY,
        WHITE,
    );
    pool(b, [x, 0.3, z], [0.08, 0.13], 2.3, stuff::LIQUID, WATER);
    // The wooden seat, and the back of the pan under the cistern.
    vessel(
        b,
        [x, 0.0, z],
        [0.19, 0.24],
        2.3,
        &[
            [0.006, 0.42],
            [0.008, 0.436],
            [-0.004, 0.446],
            [-0.05, 0.444],
            [-0.064, 0.428],
            [-0.05, 0.419],
            [0.006, 0.42],
        ],
        stuff::WOOD,
        OAK,
    );
    b.block(
        [x, 0.21, 0.13],
        [0.1, 0.205, 0.11],
        0.04,
        stuff::SHINY,
        WHITE,
    );
    // The lid, shut.
    let lid = [[0.004, 0.446], [0.0, 0.46], [-0.02, 0.468], [-0.06, 0.472]];
    vessel(b, [x, 0.0, z], [0.19, 0.24], 2.3, &lid, stuff::WOOD, OAK);
    pool(b, [x, 0.472, z], [0.13, 0.18], 2.3, stuff::WOOD, OAK);
    b.block(
        [x, 0.65, 0.092],
        [0.22, 0.2, 0.082],
        0.025,
        stuff::SHINY,
        WHITE,
    );
    b.block(
        [x, 0.867, 0.095],
        [0.235, 0.022, 0.092],
        0.012,
        stuff::SHINY,
        WHITE,
    );
    tube(
        b,
        &[
            [x - 0.16, 0.78, 0.17],
            [x - 0.16, 0.78, 0.2],
            [x - 0.24, 0.76, 0.2],
        ],
        0.008,
        stuff::METAL,
        CHROME,
    );
    ball(b, [x - 0.245, 0.758, 0.2], 0.013, stuff::METAL, CHROME);
    // Paper on its holder, beside.
    let roll = [x + 0.34, 0.68, 0.07];
    b.rod(
        [roll[0] - 0.085, roll[1], 0.07],
        [roll[0] + 0.07, roll[1], 0.07],
        0.007,
        stuff::METAL,
        CHROME,
    );
    b.rod(
        [roll[0] - 0.085, roll[1], 0.0],
        [roll[0] - 0.085, roll[1], 0.07],
        0.007,
        stuff::METAL,
        CHROME,
    );
    lathe(
        b,
        [roll[0] - 0.055, roll[1], roll[2]],
        [1.0, 0.0, 0.0],
        &[
            [0.012, 0.0],
            [0.055, 0.0],
            [0.055, 0.11],
            [0.012, 0.11],
            [0.012, 0.0],
        ],
        stuff::CLOTH,
        WHITE,
    );
}

/// A ladder of warm bars on the wall, with towels over two of them.
pub fn towel_rail(b: &mut Builder, x: f32) {
    for side in [-0.24, 0.24] {
        b.rod(
            [x + side, 0.35, 0.07],
            [x + side, 1.45, 0.07],
            0.016,
            stuff::METAL,
            CHROME,
        );
        for y in [0.4, 1.4] {
            b.rod(
                [x + side, y, 0.0],
                [x + side, y, 0.07],
                0.012,
                stuff::METAL,
                CHROME,
            );
        }
    }
    for i in 0..7 {
        let y = 0.44 + i as f32 * 0.16;
        b.rod(
            [x - 0.24, y, 0.07],
            [x + 0.24, y, 0.07],
            0.011,
            stuff::METAL,
            CHROME,
        );
    }
    towel(b, [x, 1.4, 0.07], 0.17, [0.42, 0.3], SAGE);
    towel(b, [x + 0.01, 0.92, 0.07], 0.19, [0.34, 0.22], ROSE);
}

/// A shelf on two brackets with bottles, rolled towels and a candle.
pub fn shelf(b: &mut Builder, [x, y]: [f32; 2], half: f32) {
    b.block([x, y, 0.09], [half, 0.016, 0.09], 0.006, stuff::WOOD, OAK);
    for side in [-1.0, 1.0] {
        let at = x + side * (half - 0.08);
        tube(
            b,
            &[[at, y - 0.14, 0.004], [at, y - 0.02, 0.13]],
            0.007,
            stuff::METAL,
            BRASS,
        );
        b.rod(
            [at, y - 0.16, 0.006],
            [at, y - 0.01, 0.006],
            0.006,
            stuff::METAL,
            BRASS,
        );
    }
    let top = y + 0.016;
    bottle(b, [x - half + 0.08, top, 0.09], 0.04, 0.2, SAGE);
    bottle(b, [x - half + 0.19, top, 0.1], 0.032, 0.15, ROSE);
    bottle(b, [x - half + 0.29, top, 0.085], 0.036, 0.17, NAVY);
    for (along, high, color) in [
        (0.0, 0.05, LINEN),
        (0.105, 0.05, SAGE),
        (0.052, 0.135, ROSE),
    ] {
        let at = x + along;
        b.rod(
            [at, top + high, 0.02],
            [at, top + high, 0.17],
            0.048,
            stuff::CLOTH,
            color,
        );
    }
    candle(b, [x + half - 0.18, top, 0.09], 0.11);
    candle(b, [x + half - 0.09, top, 0.11], 0.07);
}

/// A chequered floor over a stretch of x and of z.
pub fn floor(b: &mut Builder, [left, right]: [f32; 2], [back, front]: [f32; 2]) {
    const TILE: f32 = 0.24;
    for i in 0..((right - left) / TILE).ceil() as usize {
        for j in 0..((front - back) / TILE).ceil() as usize {
            let from = [left + i as f32 * TILE, back + j as f32 * TILE];
            let to = [(from[0] + TILE).min(right), (from[1] + TILE).min(front)];
            b.block(
                [(from[0] + to[0]) / 2.0, 0.015, (from[1] + to[1]) / 2.0],
                [
                    (to[0] - from[0]) / 2.0 - 0.002,
                    0.015,
                    (to[1] - from[1]) / 2.0 - 0.002,
                ],
                0.0,
                stuff::SHINY,
                if (i + j) % 2 == 0 { WHITE } else { BLACK },
            );
        }
    }
}

/// White tiles laid brick-fashion on the face at `wall`, between two places
/// along x and this many courses high, capped with a dark one.
pub fn dado(b: &mut Builder, [left, right]: [f32; 2], wall: f32, courses: usize) {
    tiles(b, [left, right], wall, courses);
    b.block(
        [
            (left + right) / 2.0,
            0.055 + 0.1 * courses as f32,
            wall + 0.012,
        ],
        [(right - left) / 2.0, 0.025, 0.014],
        0.01,
        stuff::SHINY,
        NAVY,
    );
}

/// The same tiles with no dark course over them.
pub fn tiles(b: &mut Builder, [left, right]: [f32; 2], wall: f32, courses: usize) {
    let (wide, high) = (0.2, 0.1);
    for row in 0..courses {
        let mut x = left - if row % 2 == 1 { wide / 2.0 } else { 0.0 };
        while x < right - 0.01 {
            let (from, to) = (x.max(left), (x + wide).min(right));
            if to - from > 0.02 {
                b.block(
                    [
                        (from + to) / 2.0,
                        0.03 + high * (row as f32 + 0.5),
                        wall + 0.004,
                    ],
                    [(to - from) / 2.0 - 0.0015, high / 2.0 - 0.0015, 0.005],
                    0.003,
                    stuff::SHINY,
                    WHITE,
                );
            }
            x += wide;
        }
    }
}

/// The wall and its tiles, and a chequered floor before it.
fn shell(b: &mut Builder) {
    b.block(
        [0.0, 1.25, WALL - 0.125],
        [HALF, 1.25, 0.125],
        0.0,
        stuff::WALL,
        [1.0; 3],
    );
    floor(b, [-HALF, HALF], [WALL, 0.25]);
    dado(b, [-HALF, HALF], WALL, 12);
}

/// Everything that stands in the room, in a frame against its wall.
fn fittings(b: &mut Builder) {
    bath(b, [-1.28, 0.47]);
    basin(b, 0.22);
    mirror(b, [0.22, 1.55]);
    toilet(b, 1.15);
    towel_rail(b, 1.95);
    shelf(b, [-1.28, 1.52], 0.55);
    // The bath mat.
    b.block(
        [-1.15, 0.008, 1.08],
        [0.38, 0.008, 0.19],
        0.007,
        stuff::CLOTH,
        SAGE,
    );
}

/// The whole room.
pub fn room() -> Vec<Vertex> {
    let mut b = Builder::default();
    shell(&mut b);
    // The floor's tiles stand this high, and the wall's this far out.
    b.frame = Some(Frame::WORLD.turned([0.0, 0.03, WALL + 0.01], 0.0));
    fittings(&mut b);
    b.solid
}

#[cfg(test)]
mod tests {
    use super::{HALF, fittings, room};
    use crate::shapes::{Builder, cross, dot, sub};

    #[test]
    fn the_fittings_stand_on_the_floor_and_clear_of_the_wall() {
        let mut b = Builder::default();
        fittings(&mut b);
        assert!(!b.solid.is_empty());
        for vertex in &b.solid {
            let [x, y, z] = vertex.position;
            assert!(x.abs() <= HALF, "{x} {y} {z}");
            assert!(y >= -0.001, "{x} {y} {z}");
            assert!(z >= -0.012, "{x} {y} {z}");
        }
    }

    #[test]
    fn every_face_looks_the_way_it_is_shaded() {
        for corners in room().chunks(3) {
            let face = cross(
                sub(corners[1].position, corners[0].position),
                sub(corners[2].position, corners[0].position),
            );
            let way = corners.iter().fold([0.0; 3], |sum, v| {
                std::array::from_fn(|i| sum[i] + v.normal[i])
            });
            assert!(dot(face, way) >= 0.0);
        }
    }
}
