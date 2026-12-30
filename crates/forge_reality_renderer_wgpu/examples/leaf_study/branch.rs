// SPDX-License-Identifier: GPL-3.0-or-later
//! A forking limb, and where each twig hangs on it.

use crate::{
    leaf::{Vertex, unit},
    twig::{self, Curve, Placing, cross, heading, noise, point},
};

/// Where the limb joins the tree that is not there yet.
pub const BASE: [f32; 3] = [-11.0, -9.0, 0.0];

pub const MAIN: Curve = [BASE, [-7.0, -5.0, 0.5], [-2.0, 1.0, -0.5], [6.0, 7.0, 0.5]];

/// Where each fork leaves the main limb, and its other three points from
/// there.
const FORKS: [(f32, [[f32; 3]; 3]); 4] = [
    (0.30, [[-1.0, 2.5, 1.0], [-3.0, 4.5, 1.5], [-4.0, 8.0, 1.0]]),
    (0.45, [[2.5, 0.5, -1.0], [5.5, 0.5, -2.0], [9.0, 2.0, -1.5]]),
    (
        0.65,
        [[-1.0, 2.0, -1.5], [-2.0, 4.0, -2.0], [-2.0, 7.0, -1.5]],
    ),
    (0.74, [[2.0, 0.2, 1.0], [4.0, 0.0, 2.0], [7.0, 0.8, 2.5]]),
];

fn curves() -> Vec<(Curve, [f32; 2], &'static [f32])> {
    // Each curve, how thick it is at either end, and where its twigs are.
    let mut curves: Vec<(Curve, [f32; 2], &'static [f32])> =
        vec![(MAIN, [0.55, 0.09], &[0.2, 0.38, 0.55, 0.68, 0.82, 0.92])];
    for (from, steps) in FORKS {
        let start = point(&MAIN, from);
        let at = |step: [f32; 3]| [0, 1, 2].map(|i| start[i] + step[i]);
        curves.push((
            [start, at(steps[0]), at(steps[1]), at(steps[2])],
            [0.24, 0.06],
            &[0.3, 0.48, 0.64, 0.8, 0.93],
        ));
    }
    curves
}

/// Adds the limb's wood to a mesh.
pub fn wood(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>, detail: [u32; 2]) {
    for (curve, thickness, twigs) in curves() {
        // The bark's picture goes round more often than on a twig.
        twig::tube(vertices, indices, &curve, thickness, twigs, 4.0, detail);
    }
}

/// Where the twigs are drawn, and all of their leaves.
pub struct Foliage {
    pub leaves: Vec<Placing>,
    pub twigs: Vec<Placing>,
}

/// Hangs a copy of the twig at each place along the limb and at every tip,
/// and if `dense`, another between each two. `grow` makes the twigs, leaves
/// and all, larger or smaller against the limb.
pub fn foliage(dense: bool, grow: f32) -> Foliage {
    let one = twig::placings();
    let mut leaves = Vec::new();
    let mut twigs = Vec::new();
    let mut number = 0_u32;
    for (curve, _, places) in curves() {
        // The last is the tip.
        let mut along: Vec<f32> = places.iter().chain(&[1.0]).copied().collect();
        if dense {
            let between: Vec<f32> = along.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
            along.extend(between);
        }
        for (index, &t) in along.iter().enumerate() {
            number += 1;
            let tip = t >= 1.0;
            let base = point(&curve, t);
            let onward = heading(&curve, t);
            let out = unit(cross(onward, [0.0, 0.0, 1.0]));
            let side = if index % 2 == 0 { 1.0 } else { -1.0 };
            // Round the limb by the golden angle, so no two line up.
            let depth = (number as f32 * 2.4).sin();
            let direction = if tip {
                onward
            } else {
                unit([
                    onward[0] * 0.55 + out[0] * side * 0.85,
                    onward[1] * 0.55 + out[1] * side * 0.85 + 0.2,
                    onward[2] * 0.55 + depth * 0.8,
                ])
            };
            let jitter = |salt: u32| noise(number * 31 + salt) - 0.5;
            let wanted = [jitter(1) * 0.9, jitter(2) * 0.9 + 0.25, 1.0];
            let size = 0.55 + 0.25 * noise(number * 31 + 3);
            let tint = 0.85 + 0.3 * noise(number * 31 + 4);
            let size = size * grow;
            let hang = twig::Hang::twig(base, direction, wanted, size);
            let on_limb = |placing: Placing| placing.on_bough(BASE, 1.0);
            twigs.push(on_limb(hang.hang(&Placing::AS_MADE)));
            leaves.extend(one.iter().map(|leaf| on_limb(hang.hang(leaf)).tinted(tint)));
        }
    }
    Foliage { leaves, twigs }
}
