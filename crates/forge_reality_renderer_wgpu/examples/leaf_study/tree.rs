// SPDX-License-Identifier: GPL-3.0-or-later
//! The whole tree: a trunk, limbs spiralling up it, and the ground. Every
//! limb is sized to reach the same rounded outline, which is the crown.

use crate::{
    branch,
    leaf::{Vertex, unit},
    twig::{self, Curve, Hang, Placing, noise, point},
};

const TRUNK: Curve = [
    [0.0, -0.4, 0.0],
    [0.7, 7.0, 0.3],
    [-0.6, 14.0, -0.5],
    [0.2, 22.0, 0.0],
];

const LIMBS: u32 = 17;
/// The middle of the crown, and how far it goes out and up from there.
const CROWN: [f32; 3] = [0.0, 22.0, 0.0];
const WIDE: f32 = 17.0;
const TALL: f32 = 15.0;
/// How far a limb of size 1 reaches, twigs and all.
const LIMB_REACH: f32 = 25.0;

/// How far from `base`, going `direction`, the crown's outline is.
fn to_outline(base: [f32; 3], direction: [f32; 3]) -> f32 {
    let radii = [WIDE, TALL, WIDE];
    // In a world squeezed until the outline is a ball of radius 1.
    let from = [0, 1, 2].map(|i| (base[i] - CROWN[i]) / radii[i]);
    let way = [0, 1, 2].map(|i| direction[i] / radii[i]);
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (a, b, c) = (dot(way, way), dot(from, way), dot(from, from) - 1.0);
    (-b + (b * b - a * c).max(0.0).sqrt()) / a
}

/// Where the limbs, twigs and leaves of the whole tree are drawn.
pub struct Grown {
    pub leaves: Vec<Placing>,
    pub twigs: Vec<Placing>,
    pub limbs: Vec<Placing>,
}

pub fn grow() -> Grown {
    let mut grown = Grown {
        leaves: Vec::new(),
        twigs: Vec::new(),
        limbs: Vec::new(),
    };
    for number in 0..LIMBS {
        // From 0, the lowest, to 1 at the top.
        let height = number as f32 / (LIMBS - 1) as f32;
        let jitter = |salt: u32| noise(number * 17 + salt) - 0.5;
        let base = point(&TRUNK, 0.38 + 0.62 * height);
        // Each the golden angle round from the one below, so that they never
        // line up, and rising more steeply the higher it is.
        let round = number as f32 * 2.4 + 0.2;
        let rise = 0.1 + 1.3 * height.powf(1.6) + jitter(3) * 0.15;
        let (sin, cos) = round.sin_cos();
        let (up, out) = rise.sin_cos();
        let direction = [cos * out, up, sin * out];
        let size = (to_outline(base, direction) / LIMB_REACH).clamp(0.36, 0.86);
        // Turned a little, each its own way, so the sprays are not level.
        let roll = jitter(5) * 1.8;
        let wanted = unit([-sin * roll, 1.0, cos * roll + 0.2]);
        let hang = Hang::new(branch::BASE, branch::MAIN[3], base, direction, wanted, size);
        // Leaves are one size on long limbs and short, and a short one has
        // room for fewer twigs.
        let one = branch::foliage(size >= 0.56, 0.9 / size);
        let tint = 0.9 + 0.2 * noise(number * 23 + 7);
        grown
            .leaves
            .extend(one.leaves.iter().map(|leaf| hang.hang(leaf).tinted(tint)));
        grown
            .twigs
            .extend(one.twigs.iter().map(|wood| hang.hang(wood)));
        grown.limbs.push(hang.hang(&Placing::LIMB));
    }
    grown
}

/// The trunk, spreading into roots where it meets the ground.
pub fn trunk(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let first = vertices.len();
    // The bark's picture goes round many times on wood this thick.
    twig::tube(
        vertices,
        indices,
        &TRUNK,
        [1.35, 0.42],
        &[],
        10.0,
        [72, 160],
    );
    for vertex in &mut vertices[first..] {
        let [x, y, z] = vertex.position;
        let low = (-y.max(0.0) / 1.3).exp();
        let roots = (z.atan2(x) * 5.0).sin().max(0.0).powi(2);
        let out = 1.0 + low * (0.45 + 1.1 * roots);
        vertex.position = [x * out, y, z * out];
        // A spreading foot faces somewhat upward.
        let [nx, ny, nz] = vertex.normal;
        vertex.normal = unit([nx, ny + low * 0.8, nz]);
    }
}

/// A wide flat disc to stand on.
pub fn ground(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    const SIDES: u32 = 64;
    const RADIUS: f32 = 420.0;
    let first = vertices.len() as u32;
    let mut corner = |position: [f32; 3]| {
        vertices.push(Vertex {
            position,
            normal: [0.0, 1.0, 0.0],
            tangent: [1.0, 0.0, 0.0],
            // Far below any leaf's or bark's: how the ground is known.
            uv: [-100.0, 0.0],
        });
    };
    corner([0.0; 3]);
    for side in 0..SIDES {
        let (sin, cos) = (side as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
        corner([cos * RADIUS, 0.0, sin * RADIUS]);
    }
    for side in 0..SIDES {
        indices.extend([first, first + 1 + (side + 1) % SIDES, first + 1 + side]);
    }
}
