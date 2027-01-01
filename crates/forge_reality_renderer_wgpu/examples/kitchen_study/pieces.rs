// SPDX-License-Identifier: GPL-3.0-or-later
//! Kitchen furniture built of triangles, shared by the kitchen study and the
//! cottage. Each piece is built in a frame of its own: x along a wall, y up
//! from the floor, and z out from the wall's face into the room.

use crate::shapes::{Builder, Frame, V, add, cross, scale, stuff, sub, unit};

pub const CREAM: V = [0.56, 0.52, 0.38];
pub const SHADE: V = [0.17, 0.15, 0.1];
pub const OAK: V = [0.26, 0.135, 0.052];
pub const BEECH: V = [0.42, 0.25, 0.11];
pub const PORCELAIN: V = [0.74, 0.73, 0.68];
pub const STONEWARE: [V; 3] = [[0.5, 0.4, 0.22], [0.1, 0.22, 0.17], [0.6, 0.56, 0.46]];
pub const BLUE: V = [0.05, 0.11, 0.26];
pub const BRASS: V = [0.72, 0.5, 0.17];
pub const COPPER: V = [0.75, 0.3, 0.14];
pub const CHROME: V = [0.6, 0.62, 0.65];
pub const IRON: V = [0.018, 0.018, 0.02];

/// The height of the worktop.
pub const TOP: f32 = 0.9;
/// How deep the cupboards are, and half the width of the sink.
pub const DEEP: f32 = 0.58;
const SINK: f32 = 0.34;

/// A shape turned about a line from `base` along `axis`. The profile gives the
/// distance from the line and along it, going up the outside and back down any
/// inside.
pub fn lathe(b: &mut Builder, base: V, axis: V, profile: &[[f32; 2]], stuff: u32, color: V) {
    const SIDES: usize = 28;
    let axis = unit(axis);
    let beside = if axis[1].abs() > 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = unit(cross(axis, beside));
    let v = cross(axis, u);
    let round = |i: usize| {
        let (sin, cos) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
        add(scale(u, cos), scale(v, sin))
    };
    for pair in profile.windows(2) {
        let [[r0, h0], [r1, h1]] = [pair[0], pair[1]];
        let (dr, dh) = (r1 - r0, h1 - h0);
        let long = dr.hypot(dh).max(1.0e-6);
        let point = |i: usize, r: f32, h: f32| {
            let out = round(i);
            let normal = add(scale(out, dh / long), scale(axis, -dr / long));
            (add(base, add(scale(out, r), scale(axis, h))), normal)
        };
        for i in 0..SIDES {
            let a = point(i, r0, h0);
            let c = point(i + 1, r1, h1);
            b.triangle([a, point(i + 1, r0, h0), c], stuff, color);
            b.triangle([a, c, point(i, r1, h1)], stuff, color);
        }
    }
}

/// A bent bar or pipe through some points.
pub fn tube(b: &mut Builder, points: &[V], radius: f32, stuff: u32, color: V) {
    for pair in points.windows(2) {
        b.rod(pair[0], pair[1], radius, stuff, color);
    }
    // Too small a gap to see at a bend in thin wire.
    if radius > 0.004 {
        for &point in &points[1..points.len() - 1] {
            ball(b, point, radius, stuff, color);
        }
    }
}

pub fn ball(b: &mut Builder, middle: V, radius: f32, stuff: u32, color: V) {
    let profile: Vec<[f32; 2]> = (0..=8)
        .map(|i| {
            let angle = (i as f32 / 8.0 - 0.5) * std::f32::consts::PI;
            [radius * angle.cos(), radius * angle.sin()]
        })
        .collect();
    lathe(b, middle, [0.0, 1.0, 0.0], &profile, stuff, color);
}

/// A slightly different shade for the `n`th of a row of boards.
pub fn shade(color: V, n: usize) -> V {
    scale(color, [1.0, 0.86, 1.1, 0.93, 1.05, 0.82, 0.97][n % 7])
}

/// A framed door or drawer front, its panel set back, standing on the face at
/// `z`.
pub fn front(b: &mut Builder, [left, right]: [f32; 2], [low, high]: [f32; 2], z: f32) {
    let (x, y) = ((left + right) / 2.0, (low + high) / 2.0);
    let (w, h) = ((right - left) / 2.0 - 0.003, (high - low) / 2.0 - 0.003);
    let rim = 0.055_f32.min(h * 0.55);
    // The panel, then stiles and rails round it.
    b.block(
        [x, y, z + 0.004],
        [w - rim, h - rim, 0.004],
        0.0,
        stuff::SHINY,
        CREAM,
    );
    for side in [-1.0, 1.0] {
        b.block(
            [x + side * (w - rim / 2.0), y, z + 0.011],
            [rim / 2.0, h, 0.011],
            0.004,
            stuff::SHINY,
            CREAM,
        );
        b.block(
            [x, y + side * (h - rim / 2.0), z + 0.011],
            [w - rim, rim / 2.0, 0.011],
            0.004,
            stuff::SHINY,
            CREAM,
        );
    }
    // A bead round the panel.
    let (bw, bh) = (w - rim - 0.006, h - rim - 0.006);
    if bh > 0.01 {
        let at = |i: f32, j: f32| [x + i * bw, y + j * bh, z + 0.01];
        for [from, to] in [
            [at(-1.0, -1.0), at(1.0, -1.0)],
            [at(1.0, -1.0), at(1.0, 1.0)],
            [at(1.0, 1.0), at(-1.0, 1.0)],
            [at(-1.0, 1.0), at(-1.0, -1.0)],
        ] {
            b.rod(from, to, 0.005, stuff::SHINY, CREAM);
        }
    }
}

pub fn knob(b: &mut Builder, at: V) {
    lathe(
        b,
        at,
        [0.0, 0.0, 1.0],
        &[
            [0.011, 0.0],
            [0.007, 0.012],
            [0.017, 0.022],
            [0.017, 0.028],
            [0.01, 0.034],
            [0.0, 0.035],
        ],
        stuff::METAL,
        BRASS,
    );
}

/// A drawer pull shaped like half a cup.
pub fn cup_handle(b: &mut Builder, [x, y, z]: V) {
    let bend: Vec<V> = (0..=8)
        .map(|i| {
            let angle = i as f32 / 8.0 * std::f32::consts::PI;
            [x - 0.045 * angle.cos(), y, z + 0.024 * angle.sin()]
        })
        .collect();
    tube(b, &bend, 0.009, stuff::METAL, BRASS);
    b.block(
        [x, y + 0.012, z + 0.012],
        [0.038, 0.004, 0.012],
        0.003,
        stuff::METAL,
        BRASS,
    );
}

/// The worktop between two places along x, laid in narrow boards.
pub fn worktop(b: &mut Builder, left: f32, right: f32, [from, to]: [f32; 2]) {
    let boards = ((to - from) / 0.09).round().max(1.0) as usize;
    let each = (to - from) / boards as f32;
    for i in 0..boards {
        b.block(
            [
                (left + right) / 2.0,
                TOP - 0.022,
                from + each * (i as f32 + 0.5),
            ],
            [(right - left) / 2.0, 0.022, each / 2.0 - 0.0007],
            if i + 1 == boards { 0.014 } else { 0.002 },
            stuff::WOOD,
            shade(OAK, i),
        );
    }
}

/// Glazed tiles on the wall above the worktop.
pub fn tiles(b: &mut Builder, left: f32, right: f32) {
    const WIDE: f32 = 0.15;
    const HIGH: f32 = 0.075;
    for row in 0..4 {
        let y = TOP + HIGH * (row as f32 + 0.5);
        let mut x = left - if row % 2 == 1 { WIDE / 2.0 } else { 0.0 };
        while x < right - 0.01 {
            let (from, to) = (x.max(left), (x + WIDE).min(right));
            if to - from > 0.02 {
                b.block(
                    [(from + to) / 2.0, y, 0.004],
                    [(to - from) / 2.0 - 0.0018, HIGH / 2.0 - 0.0018, 0.006],
                    0.004,
                    stuff::ENAMEL,
                    PORCELAIN,
                );
            }
            x += WIDE;
        }
    }
}

/// A deep white sink let into the worktop at `x`, with a swan-neck tap.
fn sink(b: &mut Builder, x: f32) {
    let mut white = |middle: V, half: V, round: f32| {
        b.block(middle, half, round, stuff::ENAMEL, PORCELAIN);
    };
    let (low, high) = (0.64, TOP + 0.005);
    let (back, front) = (0.13, DEEP + 0.075);
    let middle = (low + high) / 2.0;
    let half = (high - low) / 2.0;
    // The apron, the back, the ends and the floor of the bowl.
    white([x, middle, front - 0.025], [SINK, half, 0.025], 0.02);
    white([x, middle, back + 0.018], [SINK, half, 0.018], 0.012);
    for side in [-1.0, 1.0] {
        white(
            [x + side * (SINK - 0.022), middle, (back + front) / 2.0],
            [0.022, half, (front - back) / 2.0],
            0.015,
        );
    }
    white(
        [x, low + 0.04, (back + front) / 2.0],
        [SINK - 0.03, 0.02, (front - back) / 2.0 - 0.03],
        0.0,
    );
    lathe(
        b,
        [x, low + 0.061, (back + front) / 2.0],
        [0.0, 1.0, 0.0],
        &[[0.04, 0.0], [0.03, 0.006], [0.012, 0.002], [0.0, 0.002]],
        stuff::METAL,
        CHROME,
    );
    // Two pillars, the bridge between them and the neck.
    let z = 0.07;
    for side in [-1.0, 1.0] {
        let at = x + side * 0.09;
        lathe(
            b,
            [at, TOP, z],
            [0.0, 1.0, 0.0],
            &[
                [0.028, 0.0],
                [0.017, 0.015],
                [0.014, 0.09],
                [0.019, 0.1],
                [0.0, 0.11],
            ],
            stuff::METAL,
            BRASS,
        );
        // A cross to turn it by.
        b.rod(
            [at - 0.028, TOP + 0.122, z],
            [at + 0.028, TOP + 0.122, z],
            0.006,
            stuff::METAL,
            BRASS,
        );
        b.rod(
            [at, TOP + 0.122, z - 0.028],
            [at, TOP + 0.122, z + 0.028],
            0.006,
            stuff::METAL,
            BRASS,
        );
        ball(b, [at, TOP + 0.122, z], 0.011, stuff::ENAMEL, PORCELAIN);
    }
    tube(
        b,
        &[[x - 0.09, TOP + 0.075, z], [x + 0.09, TOP + 0.075, z]],
        0.011,
        stuff::METAL,
        BRASS,
    );
    let mut neck = vec![[x, TOP + 0.075, z]];
    for i in 0..=8 {
        let angle = i as f32 / 8.0 * std::f32::consts::PI;
        neck.push([
            x,
            TOP + 0.19 + 0.075 * angle.sin(),
            z + 0.09 - 0.09 * angle.cos(),
        ]);
    }
    neck.push([x, TOP + 0.14, z + 0.18]);
    tube(b, &neck, 0.012, stuff::METAL, BRASS);
}

/// A run of cupboards with drawers and doors, an oak top, and a sink `sink_at`
/// from its middle.
pub fn sink_run(b: &mut Builder, width: f32, sink_at: f32) {
    let half = width / 2.0;
    let (left, right) = (-half, half);
    let face = DEEP - 0.025;
    let (gap_left, gap_right) = (sink_at - SINK, sink_at + SINK);
    // The plinth set back, and the dark carcases that show between the fronts.
    b.block(
        [0.0, 0.05, face / 2.0 - 0.03],
        [half - 0.02, 0.05, face / 2.0 - 0.03],
        0.0,
        stuff::PLAIN,
        SHADE,
    );
    for (from, to, high) in [
        (left, gap_left, TOP - 0.044),
        (gap_left, gap_right, 0.64),
        (gap_right, right, TOP - 0.044),
    ] {
        b.block(
            [(from + to) / 2.0, (0.1 + high) / 2.0, face / 2.0],
            [(to - from) / 2.0, (high - 0.1) / 2.0, face / 2.0],
            0.0,
            stuff::PLAIN,
            SHADE,
        );
    }
    // The finished ends.
    for x in [left + 0.012, right - 0.012] {
        b.block(
            [x, (0.1 + TOP - 0.044) / 2.0, face / 2.0 + 0.012],
            [0.012, (TOP - 0.144) / 2.0, face / 2.0 + 0.012],
            0.004,
            stuff::SHINY,
            CREAM,
        );
    }

    // Three drawers to the left.
    let across = [left + 0.028, gap_left - 0.006];
    let middle = (across[0] + across[1]) / 2.0;
    for [low, high] in [[0.115, 0.4], [0.4, 0.66], [0.66, 0.845]] {
        front(b, across, [low, high], face);
        cup_handle(b, [middle, (low + high) / 2.0 + 0.01, face + 0.022]);
    }
    // Two doors under the sink.
    for (from, to, way) in [(gap_left, sink_at, 1.0), (sink_at, gap_right, -1.0)] {
        front(b, [from, to], [0.115, 0.63], face);
        let x = if way > 0.0 { to - 0.035 } else { from + 0.035 };
        knob(b, [x, 0.5, face + 0.02]);
    }
    // A drawer over a door to the right.
    let across = [gap_right + 0.006, right - 0.028];
    front(b, across, [0.66, 0.845], face);
    front(b, across, [0.115, 0.66], face);
    cup_handle(b, [(across[0] + across[1]) / 2.0, 0.76, face + 0.022]);
    knob(b, [across[0] + 0.045, 0.54, face + 0.022]);

    let whole = [0.012, DEEP + 0.03];
    worktop(b, left - 0.02, gap_left, whole);
    worktop(b, gap_right, right + 0.01, whole);
    // Only a strip behind the sink, for the tap.
    worktop(b, gap_left, gap_right, [0.012, 0.135]);
    // Grooves to drain into the sink.
    if right - gap_right > 0.25 {
        for i in 0..5 {
            let z = 0.18 + 0.075 * i as f32;
            b.block(
                [gap_right + 0.13, TOP + 0.0004, z],
                [0.12, 0.0006, 0.006],
                0.0,
                stuff::PLAIN,
                scale(OAK, 0.3),
            );
        }
    }
    sink(b, sink_at);
    // Tiles either side of the window over the sink.
    tiles(b, left, sink_at - 0.52);
    tiles(b, sink_at + 0.52, right);
}

/// Things left out on the worktop of a run `width` wide.
pub fn worktop_things(b: &mut Builder, width: f32) {
    let (left, right) = (-width / 2.0, width / 2.0);
    // A board with a loaf, some cut off it, and a knife.
    let x = left + 0.42;
    b.block(
        [x, TOP + 0.012, 0.36],
        [0.22, 0.012, 0.13],
        0.008,
        stuff::WOOD,
        BEECH,
    );
    let crust = [0.38, 0.17, 0.045];
    lathe(
        b,
        [x - 0.17, TOP + 0.075, 0.34],
        [1.0, 0.0, 0.0],
        &[
            [0.0, 0.0],
            [0.022, 0.003],
            [0.038, 0.012],
            [0.05, 0.028],
            [0.059, 0.052],
            [0.064, 0.085],
            [0.065, 0.13],
            [0.062, 0.17],
            [0.056, 0.2],
        ],
        stuff::PLAIN,
        crust,
    );
    let crumb = [0.72, 0.56, 0.3];
    for at in [0.031, 0.075] {
        lathe(
            b,
            [x + at, TOP + 0.075, 0.34],
            [1.0, -0.12, 0.0],
            &[[0.0, 0.0], [0.055, 0.0], [0.058, 0.014], [0.0, 0.014]],
            stuff::PLAIN,
            crumb,
        );
    }
    for at in [0.031, 0.075] {
        lathe(
            b,
            [x + at, TOP + 0.075, 0.34],
            [1.0, -0.12, 0.0],
            &[[0.062, 0.001], [0.062, 0.013]],
            stuff::PLAIN,
            crust,
        );
    }
    b.block(
        [x + 0.07, TOP + 0.027, 0.45],
        [0.08, 0.002, 0.016],
        0.002,
        stuff::METAL,
        CHROME,
    );
    b.block(
        [x - 0.055, TOP + 0.032, 0.45],
        [0.05, 0.009, 0.013],
        0.007,
        stuff::WOOD,
        scale(OAK, 0.5),
    );

    // A crock of wooden spoons.
    let x = left + 0.14;
    lathe(
        b,
        [x, TOP, 0.15],
        [0.0, 1.0, 0.0],
        &[
            [0.06, 0.0],
            [0.075, 0.03],
            [0.072, 0.13],
            [0.062, 0.15],
            [0.068, 0.165],
            [0.056, 0.165],
            [0.052, 0.03],
            [0.0, 0.03],
        ],
        stuff::ENAMEL,
        STONEWARE[0],
    );
    for (lean, back, long) in [(-0.07, 0.02, 0.22), (0.01, -0.05, 0.25), (0.08, 0.03, 0.2)] {
        let end = [x + lean, TOP + long, 0.15 + back];
        b.rod([x, TOP + 0.04, 0.15], end, 0.007, stuff::WOOD, BEECH);
        lathe(
            b,
            end,
            [lean, long, back],
            &[
                [0.007, -0.01],
                [0.028, 0.02],
                [0.026, 0.05],
                [0.01, 0.07],
                [0.0, 0.07],
            ],
            stuff::WOOD,
            BEECH,
        );
    }

    // A blue and white bowl of apples and a jug.
    let x = right - 0.34;
    lathe(
        b,
        [x, TOP, 0.27],
        [0.0, 1.0, 0.0],
        &[
            [0.06, 0.0],
            [0.075, 0.015],
            [0.14, 0.085],
            [0.15, 0.095],
            [0.138, 0.095],
            [0.07, 0.03],
            [0.0, 0.028],
        ],
        stuff::ENAMEL,
        BLUE,
    );
    for (dx, dy, dz, red) in [
        (-0.055, 0.075, 0.0, true),
        (0.055, 0.075, 0.02, false),
        (0.0, 0.08, -0.055, true),
        (0.005, 0.125, 0.01, false),
    ] {
        let color = if red {
            [0.45, 0.02, 0.015]
        } else {
            [0.35, 0.45, 0.03]
        };
        let at = [x + dx, TOP + dy, 0.27 + dz];
        ball(b, at, 0.045, stuff::ENAMEL, color);
        b.rod(
            add(at, [0.0, 0.04, 0.0]),
            add(at, [0.008, 0.065, 0.0]),
            0.003,
            stuff::WOOD,
            OAK,
        );
    }
    let x = right - 0.11;
    lathe(
        b,
        [x, TOP, 0.14],
        [0.0, 1.0, 0.0],
        &[
            [0.055, 0.0],
            [0.085, 0.06],
            [0.075, 0.12],
            [0.045, 0.18],
            [0.06, 0.235],
            [0.05, 0.235],
            [0.035, 0.18],
            [0.0, 0.17],
        ],
        stuff::ENAMEL,
        BLUE,
    );
    tube(
        b,
        &[
            [x - 0.05, TOP + 0.21, 0.14],
            [x - 0.11, TOP + 0.19, 0.14],
            [x - 0.115, TOP + 0.12, 0.14],
            [x - 0.07, TOP + 0.07, 0.14],
        ],
        0.011,
        stuff::ENAMEL,
        BLUE,
    );
}

/// A stoneware jar with its label and wooden lid.
pub fn jar(b: &mut Builder, at: V, tall: f32, color: V) {
    let up = [0.0, 1.0, 0.0];
    lathe(
        b,
        at,
        up,
        &[
            [0.0, 0.0],
            [0.052, 0.004],
            [0.06, 0.02],
            [0.06, tall - 0.035],
            [0.042, tall - 0.012],
            [0.046, tall],
        ],
        stuff::ENAMEL,
        color,
    );
    lathe(
        b,
        at,
        up,
        &[[0.0605, tall * 0.3], [0.0605, tall * 0.62]],
        stuff::PLAIN,
        [0.72, 0.66, 0.5],
    );
    lathe(
        b,
        add(at, [0.0, tall, 0.0]),
        up,
        &[[0.049, 0.0], [0.049, 0.018], [0.02, 0.024], [0.0, 0.024]],
        stuff::WOOD,
        BEECH,
    );
}

/// Two shelves on iron brackets: plates standing above, jars below, and mugs
/// hung under them.
pub fn shelves(b: &mut Builder, width: f32) {
    let half = width / 2.0;
    for y in [1.45, 1.86] {
        b.block([0.0, y, 0.11], [half, 0.016, 0.11], 0.004, stuff::WOOD, OAK);
        for x in [-half + 0.07, half - 0.07] {
            tube(
                b,
                &[
                    [x, y - 0.17, 0.008],
                    [x, y - 0.02, 0.008],
                    [x, y - 0.02, 0.18],
                ],
                0.007,
                stuff::METAL,
                IRON,
            );
            tube(
                b,
                &[
                    [x, y - 0.15, 0.012],
                    [x, y - 0.1, 0.08],
                    [x, y - 0.025, 0.14],
                ],
                0.005,
                stuff::METAL,
                IRON,
            );
        }
    }
    // Jars along the lower shelf.
    let count = ((width - 0.06) / 0.14).floor().max(1.0) as usize;
    let apart = width / count as f32;
    for i in 0..count {
        let tall = [0.17, 0.13, 0.2, 0.15][i % 4];
        let x = -half + apart * (i as f32 + 0.5);
        jar(b, [x, 1.466, 0.11], tall, STONEWARE[i % 3]);
    }
    // Plates leaning against the wall above.
    let count = (width / 0.25).floor().max(1.0) as usize;
    let apart = width / count as f32;
    for i in 0..count {
        let x = -half + apart * (i as f32 + 0.5);
        let at = [x, 1.876 + 0.11, 0.035];
        let lean = [0.0, 0.18, 1.0];
        lathe(
            b,
            at,
            lean,
            &[
                [0.0, 0.0],
                [0.07, 0.002],
                [0.112, 0.022],
                [0.104, 0.024],
                [0.068, 0.009],
                [0.0, 0.008],
            ],
            stuff::ENAMEL,
            PORCELAIN,
        );
        lathe(
            b,
            at,
            lean,
            &[[0.103, 0.0245], [0.089, 0.0195]],
            stuff::ENAMEL,
            BLUE,
        );
    }
    // Mugs on hooks under the lower shelf.
    let count = ((width - 0.08) / 0.16).floor().max(1.0) as usize;
    let apart = width / count as f32;
    for i in 0..count {
        let x = -half + apart * (i as f32 + 0.5);
        let color = if i % 2 == 0 { BLUE } else { PORCELAIN };
        // No two hang quite alike.
        let swing = [0.35, 0.22, 0.45][i % 3];
        hung_mug(b, [x, 1.434, 0.16], swing, color);
    }
}

/// A cup hook screwed in at `screw`, and a mug hung from it by its handle, its
/// mouth tipped down and `swing` of the way round toward the room.
fn hung_mug(b: &mut Builder, screw: V, swing: f32, color: V) {
    const WIRE: f32 = 0.003;
    const CURL: f32 = 0.014;
    // How far the handle's inside is from the middle of the mug.
    const REACH: f32 = 0.067;
    let axis = unit([0.86, -0.37, swing]);
    // Toward the handle, and square through its loop.
    let up = unit(sub([0.0, 1.0, 0.0], scale(axis, axis[1])));
    let through = unit(cross(axis, up));
    // Where the handle rests, and the middle of the mug straight below it.
    let rest = sub(screw, [0.0, 0.04, 0.0]);
    let middle = sub(rest, [0.0, REACH / up[1], 0.0]);

    // The hook: a collar against the shelf, a short shank and an open curl.
    lathe(
        b,
        screw,
        [0.0, -1.0, 0.0],
        &[[0.009, 0.0], [0.008, 0.004], [WIRE, 0.006]],
        stuff::METAL,
        BRASS,
    );
    let bend = add(rest, [0.0, CURL - WIRE, 0.0]);
    let curled = |angle: f32| {
        let (sin, cos) = angle.sin_cos();
        add(
            bend,
            add(scale(through, CURL * cos), [0.0, CURL * sin, 0.0]),
        )
    };
    let mut wire = vec![add(screw, scale(through, -CURL))];
    wire.extend((0..=9).map(|i| curled(std::f32::consts::PI * (1.0 + i as f32 / 8.0))));
    // The shank comes down beside the screw.
    wire.insert(0, screw);
    tube(b, &wire, WIRE, stuff::METAL, BRASS);

    let base = sub(middle, scale(axis, 0.045));
    lathe(
        b,
        base,
        axis,
        &[
            [0.0, 0.0],
            [0.035, 0.002],
            [0.042, 0.015],
            [0.043, 0.09],
            [0.037, 0.09],
            [0.035, 0.012],
            [0.0, 0.01],
        ],
        stuff::ENAMEL,
        color,
    );
    let on_handle = |along: f32, out: f32| add(middle, add(scale(axis, along), scale(up, out)));
    tube(
        b,
        &[
            on_handle(-0.03, 0.04),
            on_handle(-0.03, 0.062),
            on_handle(-0.017, 0.0735),
            on_handle(0.01, 0.0735),
            on_handle(0.026, 0.062),
            on_handle(0.03, 0.04),
        ],
        0.0065,
        stuff::ENAMEL,
        color,
    );
}

/// A copper kettle standing at `at`.
pub fn kettle(b: &mut Builder, at: V) {
    let [x, y, z] = at;
    let up = [0.0, 1.0, 0.0];
    lathe(
        b,
        at,
        up,
        &[
            [0.0, 0.0],
            [0.105, 0.002],
            [0.125, 0.025],
            [0.12, 0.08],
            [0.09, 0.13],
            [0.05, 0.148],
            [0.052, 0.158],
            [0.03, 0.17],
            [0.0, 0.174],
        ],
        stuff::METAL,
        COPPER,
    );
    ball(b, [x, y + 0.19, z], 0.017, stuff::PLAIN, IRON);
    // The spout, thinner toward its end.
    b.rod(
        [x - 0.09, y + 0.06, z],
        [x - 0.16, y + 0.11, z],
        0.022,
        stuff::METAL,
        COPPER,
    );
    b.rod(
        [x - 0.155, y + 0.108, z],
        [x - 0.195, y + 0.165, z],
        0.014,
        stuff::METAL,
        COPPER,
    );
    let handle: Vec<V> = (0..=10)
        .map(|i| {
            let angle = i as f32 / 10.0 * std::f32::consts::PI;
            [x - 0.085 * angle.cos(), y + 0.12 + 0.14 * angle.sin(), z]
        })
        .collect();
    tube(b, &handle, 0.008, stuff::METAL, BRASS);
    tube(b, &handle[3..8], 0.015, stuff::WOOD, scale(OAK, 0.35));
}

/// A copper pan hung by its handle, facing the room.
fn pan(b: &mut Builder, x: f32, radius: f32) {
    let y = 1.76 - 0.15 - radius;
    let z = 0.035;
    lathe(
        b,
        [x, y, z],
        [0.0, 0.0, 1.0],
        &[
            [0.0, 0.0],
            [radius - 0.008, 0.0],
            [radius, 0.01],
            [radius, 0.06],
            [radius + 0.006, 0.065],
            [radius - 0.008, 0.062],
            [radius - 0.012, 0.012],
            [0.0, 0.012],
        ],
        stuff::METAL,
        COPPER,
    );
    b.block(
        [x, y + radius + 0.065, z + 0.05],
        [0.012, 0.07, 0.006],
        0.005,
        stuff::METAL,
        BRASS,
    );
    tube(
        b,
        &[
            [x, y + radius + 0.13, z + 0.05],
            [x, 1.775, z + 0.045],
            [x, 1.76, z + 0.02],
        ],
        0.005,
        stuff::METAL,
        IRON,
    );
}

/// A cream range with two hotplates, its pipe and kettle, a towel on its rail
/// and copper pans above.
pub fn range(b: &mut Builder) {
    let enamel = |b: &mut Builder, middle: V, half: V, round: f32| {
        b.block(middle, half, round, stuff::ENAMEL, CREAM);
    };
    b.block(
        [0.0, 0.04, 0.29],
        [0.47, 0.04, 0.26],
        0.004,
        stuff::PLAIN,
        IRON,
    );
    enamel(b, [0.0, 0.47, 0.3], [0.5, 0.39, 0.29], 0.035);
    // Two doors each side, with their hinges and handles.
    for side in [-1.0, 1.0] {
        for (y, half) in [(0.63, 0.14), (0.28, 0.17)] {
            let x = side * 0.245;
            enamel(b, [x, y, 0.597], [0.215, half, 0.016], 0.014);
            for at in [-0.6, 0.6] {
                let hinge = [x + side * 0.215, y + at * half, 0.605];
                b.rod(
                    add(hinge, [0.0, -0.025, 0.0]),
                    add(hinge, [0.0, 0.025, 0.0]),
                    0.01,
                    stuff::METAL,
                    CHROME,
                );
            }
            let from = [x - side * 0.17, y + half * 0.55, 0.65];
            let to = [x - side * 0.04, y + half * 0.55, 0.65];
            tube(
                b,
                &[
                    sub(from, [0.0, 0.0, 0.035]),
                    from,
                    to,
                    sub(to, [0.0, 0.0, 0.035]),
                ],
                0.009,
                stuff::METAL,
                CHROME,
            );
        }
    }
    // A dial between the top doors.
    lathe(
        b,
        [0.0, 0.79, 0.59],
        [0.0, 0.0, 1.0],
        &[[0.035, 0.0], [0.035, 0.012], [0.027, 0.016], [0.0, 0.016]],
        stuff::METAL,
        CHROME,
    );
    b.block(
        [0.0, 0.8, 0.608],
        [0.0025, 0.017, 0.002],
        0.0,
        stuff::PLAIN,
        IRON,
    );
    // The top, and the upstand behind it.
    b.block(
        [0.0, 0.882, 0.31],
        [0.52, 0.022, 0.32],
        0.012,
        stuff::METAL,
        [0.09, 0.09, 0.1],
    );
    enamel(b, [0.0, 1.0, 0.025], [0.5, 0.1, 0.02], 0.012);
    // A domed lid over one hotplate; the kettle stands on the other.
    let up = [0.0, 1.0, 0.0];
    for x in [-0.25, 0.22] {
        lathe(
            b,
            [x, 0.904, 0.31],
            up,
            &[[0.175, 0.0], [0.17, 0.014], [0.14, 0.018], [0.0, 0.018]],
            stuff::METAL,
            CHROME,
        );
    }
    lathe(
        b,
        [-0.25, 0.922, 0.31],
        up,
        &[
            [0.165, 0.0],
            [0.162, 0.018],
            [0.135, 0.046],
            [0.08, 0.066],
            [0.0, 0.073],
        ],
        stuff::METAL,
        CHROME,
    );
    tube(
        b,
        &[
            [-0.31, 0.975, 0.4],
            [-0.31, 1.015, 0.42],
            [-0.19, 1.015, 0.42],
            [-0.19, 0.975, 0.4],
        ],
        0.01,
        stuff::PLAIN,
        IRON,
    );
    kettle(b, [0.22, 0.922, 0.31]);

    // The rail, and a striped towel over it.
    let rail = [0.0, 0.8, 0.69];
    b.rod(
        add(rail, [-0.46, 0.0, 0.0]),
        add(rail, [0.46, 0.0, 0.0]),
        0.014,
        stuff::METAL,
        BRASS,
    );
    for x in [-0.46, 0.0, 0.46] {
        b.rod([x, 0.8, 0.59], [x, 0.8, 0.69], 0.012, stuff::METAL, BRASS);
        ball(b, [x, 0.8, 0.69], 0.02, stuff::METAL, BRASS);
    }
    for i in 0..9_u8 {
        let x = 0.13 + f32::from(i) * 0.024;
        let color = if matches!(i, 1 | 4 | 7) {
            [0.38, 0.05, 0.04]
        } else {
            [0.62, 0.6, 0.52]
        };
        b.block(
            [x, 0.6, 0.71],
            [0.012, 0.2, 0.004],
            0.003,
            stuff::CLOTH,
            color,
        );
        b.block(
            [x, 0.817, 0.693],
            [0.012, 0.004, 0.02],
            0.003,
            stuff::CLOTH,
            color,
        );
        b.block(
            [x, 0.7, 0.672],
            [0.012, 0.11, 0.004],
            0.003,
            stuff::CLOTH,
            color,
        );
    }

    // The flue, with its collars.
    b.rod(
        [0.36, 0.9, 0.11],
        [0.36, 2.54, 0.11],
        0.065,
        stuff::METAL,
        [0.035, 0.035, 0.04],
    );
    for y in [0.93, 1.55, 2.5] {
        lathe(
            b,
            [0.36, y, 0.11],
            up,
            &[[0.08, 0.0], [0.08, 0.04], [0.065, 0.045]],
            stuff::METAL,
            [0.05, 0.05, 0.055],
        );
    }

    // Pans on a rail above.
    b.rod(
        [-0.48, 1.76, 0.055],
        [0.22, 1.76, 0.055],
        0.011,
        stuff::METAL,
        BRASS,
    );
    for x in [-0.46, 0.2] {
        b.rod([x, 1.76, 0.0], [x, 1.76, 0.055], 0.009, stuff::METAL, BRASS);
    }
    pan(b, -0.34, 0.115);
    pan(b, -0.08, 0.09);
    pan(b, 0.12, 0.07);
}

/// All of it in the cottage's kitchen, whose inner walls run from `left` to
/// `end` along x and `deep` either side of the middle, with the window over the
/// sink at `window`.
#[allow(dead_code)] // The study shows the pieces one at a time.
pub fn kitchen(b: &mut Builder, left: f32, end: f32, deep: f32, window: f32) {
    let stood = |x: f32, z: f32, angle: f32| Some(Frame::WORLD.turned([x, 0.03, z], angle));
    let (from, to) = (left + 0.07, end - 0.012);
    let (middle, width) = ((from + to) / 2.0, to - from);
    b.frame = stood(middle, -deep, 0.0);
    sink_run(b, width, window - middle);
    worktop_things(b, width);
    for (from, to) in [(left + 0.09, window - 0.5), (window + 0.5, end - 0.03)] {
        b.frame = stood((from + to) / 2.0, -deep, 0.0);
        shelves(b, to - from);
    }
    b.frame = stood(end - 0.53, deep, std::f32::consts::PI);
    range(b);
    b.frame = None;
}

#[cfg(test)]
mod tests {
    use super::{range, shelves, sink_run, worktop_things};
    use crate::shapes::{Builder, Vertex};

    fn stays_out_of_the_wall(corners: &[Vertex], half: f32) {
        assert!(!corners.is_empty());
        for vertex in corners {
            let [x, y, z] = vertex.position;
            assert!(vertex.position.iter().all(|v| v.is_finite()));
            assert!(z > -0.012, "into the wall at {x}, {y}, {z}");
            assert!(x.abs() < half && y > -0.001 && y < 2.6, "{x}, {y}, {z}");
        }
    }

    #[test]
    fn each_piece_stands_clear_of_the_wall() {
        let mut b = Builder::default();
        sink_run(&mut b, 2.2, 0.1);
        worktop_things(&mut b, 2.2);
        stays_out_of_the_wall(&b.solid, 1.2);
        let mut b = Builder::default();
        range(&mut b);
        stays_out_of_the_wall(&b.solid, 0.6);
        let mut b = Builder::default();
        shelves(&mut b, 0.6);
        stays_out_of_the_wall(&b.solid, 0.35);
    }
}
