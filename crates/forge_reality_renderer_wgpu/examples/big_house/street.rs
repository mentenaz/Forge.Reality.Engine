// SPDX-License-Identifier: GPL-3.0-or-later
//! The street before the plot: a sidewalk each side of the road, their kerbs,
//! the markings, the drive's crossing and the street lamps.

use crate::house::slab;
use crate::plan::{ROAD, STREET_LAMPS};
use crate::shapes::{Builder, V, stuff};

/// How far the street runs each way.
const FAR: f32 = 60.0;
/// The near and far sidewalks, each from its back to its kerb.
const WALKS: [[f32; 2]; 2] = [[12.2, ROAD[0] - 0.2], [ROAD[1] + 0.2, 22.4]];
/// How high they stand over the road.
const RAISED: f32 = 0.11;
/// Where the drive crosses the near one, its kerb let down.
const CROSSING: [f32; 2] = [7.2, 10.8];

const CONCRETE: V = [0.36, 0.35, 0.32];
const KERB: V = [0.48, 0.47, 0.44];
const WHITE_LINE: V = [0.62, 0.62, 0.58];
const YELLOW: V = [0.6, 0.4, 0.04];
const POLE: V = [0.05, 0.07, 0.07];

/// Paving from one end to the other, in flags.
fn paved(b: &mut Builder, [from, to]: [f32; 2], [back, front]: [f32; 2], high: f32) {
    let count = ((to - from) / 1.0).round().max(1.0) as usize;
    let long = (to - from) / count as f32;
    let half = (front - back) / 2.0;
    for i in 0..count {
        let x = from + long * i as f32;
        for (j, z) in [back, back + half].into_iter().enumerate() {
            let tint = 0.9 + 0.18 * ((i * 7 + j * 5) % 6) as f32 / 6.0;
            slab(
                b,
                [x + 0.006, x + long - 0.006, z + 0.006, z + half - 0.006],
                [0.0, high],
                0.008,
                stuff::STONE,
                CONCRETE.map(|c| c * tint),
            );
        }
    }
}

/// A line of kerbstones.
fn kerb(b: &mut Builder, [from, to]: [f32; 2], z: f32, high: f32) {
    let count = ((to - from) / 1.2).round().max(1.0) as usize;
    let long = (to - from) / count as f32;
    for i in 0..count {
        let x = from + long * i as f32;
        slab(
            b,
            [x + 0.008, x + long - 0.008, z, z + 0.2],
            [0.0, high],
            0.025,
            stuff::STONE,
            KERB,
        );
    }
}

fn paint(b: &mut Builder, [x0, x1, z0, z1]: [f32; 4], color: V) {
    let corners = [
        [x0, 0.009, z1],
        [x1, 0.009, z1],
        [x1, 0.009, z0],
        [x0, 0.009, z0],
    ];
    b.quad(corners, [0.0, 1.0, 0.0], stuff::PLAIN, color);
}

fn road(b: &mut Builder) {
    let [back, front] = ROAD;
    // The shader paints what lies here as asphalt.
    let corners = [
        [-FAR, 0.005, front],
        [FAR, 0.005, front],
        [FAR, 0.005, back],
        [-FAR, 0.005, back],
    ];
    b.quad(corners, [0.0, 1.0, 0.0], stuff::GROUND, [0.05; 3]);
    let middle = (back + front) / 2.0;
    // Dashes down the middle, and a line along each gutter.
    let mut x = -FAR;
    while x < FAR - 2.0 {
        paint(b, [x, x + 2.0, middle - 0.06, middle + 0.06], WHITE_LINE);
        x += 4.0;
    }
    paint(b, [-FAR, FAR, back + 0.25, back + 0.33], YELLOW);
    paint(b, [-FAR, FAR, front - 0.33, front - 0.25], YELLOW);
    // Gratings in the near gutter.
    for x in [-11.0, 14.0] {
        for i in 0..6_u8 {
            let x = x + 0.09 * f32::from(i);
            slab(
                b,
                [x, x + 0.05, back + 0.02, back + 0.22],
                [0.0, 0.016],
                0.003,
                stuff::METAL,
                POLE,
            );
        }
    }
}

/// A tall lamp: a post by the kerb with an arm out over the road.
fn lamp(b: &mut Builder, [x, y, z]: V) {
    // The head hangs over the road; the post stands behind it.
    let post = z + if z < (ROAD[0] + ROAD[1]) / 2.0 {
        -LAMP_ARM
    } else {
        LAMP_ARM
    };
    b.turned(
        [x, RAISED, post],
        &[
            [0.0, 0.0],
            [0.17, 0.0],
            [0.15, 0.06],
            [0.1, 0.12],
            [0.085, 0.5],
            [0.065, 0.55],
            [0.0, 0.55],
        ],
        stuff::METAL,
        POLE,
    );
    b.rod(
        [x, 0.5, post],
        [x, y - 0.1, post],
        0.055,
        stuff::METAL,
        POLE,
    );
    let half_way = (post + z) / 2.0;
    b.rod(
        [x, y - 0.1, post],
        [x, y + 0.22, half_way],
        0.035,
        stuff::METAL,
        POLE,
    );
    b.rod(
        [x, y + 0.22, half_way],
        [x, y + 0.16, z],
        0.035,
        stuff::METAL,
        POLE,
    );
    b.turned(
        [x, y + 0.02, z],
        &[[0.24, 0.0], [0.2, 0.08], [0.08, 0.15], [0.0, 0.16]],
        stuff::METAL,
        POLE,
    );
    b.turned(
        [x, y - 0.08, z],
        &[[0.0, 0.0], [0.11, 0.02], [0.16, 0.1], [0.0, 0.11]],
        stuff::BULB,
        [1.0, 0.82, 0.5],
    );
}

/// How far a lamp's head reaches from its post.
const LAMP_ARM: f32 = 0.9;

pub fn build(b: &mut Builder) {
    road(b);
    let [near, far] = WALKS;
    let [left, right] = CROSSING;
    for run in [[-FAR, left], [right, FAR]] {
        paved(b, run, near, RAISED);
        kerb(b, run, near[1], RAISED + 0.01);
    }
    // The crossing, nearly level with the road.
    paved(b, CROSSING, near, 0.03);
    kerb(b, CROSSING, near[1], 0.025);
    paved(b, [-FAR, FAR], far, RAISED);
    kerb(b, [-FAR, FAR], ROAD[1], RAISED + 0.01);
    for at in STREET_LAMPS {
        lamp(b, at);
    }
}

/// The lamp posts, as things in a walker's way.
pub fn solids() -> Vec<[f32; 4]> {
    STREET_LAMPS
        .iter()
        .map(|&[x, _, z]| {
            let post = z + if z < (ROAD[0] + ROAD[1]) / 2.0 {
                -LAMP_ARM
            } else {
                LAMP_ARM
            };
            [x, post, 0.1, 0.1]
        })
        .collect()
}
