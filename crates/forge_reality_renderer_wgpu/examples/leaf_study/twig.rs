// SPDX-License-Identifier: GPL-3.0-or-later
//! A twig with a side shoot, and where each leaf hangs on it.

use crate::leaf::{self, Vertex, unit};

/// One leaf in place. The first three hold which way the leaf's own `x`, `y`
/// and `z` point, with in the fourth number how wide it is, how big, and how
/// much it curls back.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Placing {
    across: [f32; 4],
    along: [f32; 4],
    face: [f32; 4],
    place: [f32; 4],
    /// How bright, how yellowed, how spotted.
    look: [f32; 4],
    /// Where the twig it is on joins the limb, which the wind swings it
    /// about, and how big the twig is: 0 for the limb itself.
    root: [f32; 4],
}

impl Placing {
    /// A leaf where it was made, as it was made: also how the twig is drawn.
    pub const AS_MADE: Self = Self {
        across: [1.0, 0.0, 0.0, 1.0],
        along: [0.0, 1.0, 0.0, 1.0],
        face: [0.0, 0.0, 1.0, 0.0],
        place: [0.0; 4],
        look: [1.0, 0.0, 1.0, 0.0],
        // The one twig on its own.
        root: [-2.7, -2.9, 0.0, 1.0],
    };

    /// The limb's wood, as it was made.
    pub const LIMB: Self = Self {
        root: [0.0; 4],
        ..Self::AS_MADE
    };
}

/// Where a whole twig hangs: turned from how it was made, moved and sized.
pub struct Hang {
    /// Where the twig's own `x`, `y` and `z` point.
    axes: [[f32; 3]; 3],
    base: [f32; 3],
    size: f32,
}

impl Hang {
    /// A twig joined at `base`, growing toward `direction`, its leaves facing
    /// `wanted` as nearly as that allows.
    pub fn new(base: [f32; 3], direction: [f32; 3], wanted: [f32; 3], size: f32) -> Self {
        let frame = |along: [f32; 3], face: [f32; 3]| {
            let along = unit(along);
            let lean: f32 = (0..3).map(|i| face[i] * along[i]).sum();
            let face = unit([0, 1, 2].map(|i| face[i] - along[i] * lean));
            [along, cross(along, face), face]
        };
        // How the twig lies as it was made, and how it should.
        let was = frame([0, 1, 2].map(|i| STEM[3][i] - STEM[0][i]), [0.0, 0.0, 1.0]);
        let now = frame(direction, wanted);
        let axes =
            [0, 1, 2].map(|axis| [0, 1, 2].map(|i| (0..3).map(|k| now[k][i] * was[k][axis]).sum()));
        Self { axes, base, size }
    }

    fn turned(&self, v: [f32; 3]) -> [f32; 3] {
        [0, 1, 2].map(|i| (0..3).map(|axis| self.axes[axis][i] * v[axis]).sum())
    }

    fn moved(&self, v: [f32; 3]) -> [f32; 3] {
        let from = [0, 1, 2].map(|i| (v[i] - STEM[0][i]) * self.size);
        let turned = self.turned(from);
        [0, 1, 2].map(|i| self.base[i] + turned[i])
    }

    fn with(&self, v: [f32; 3], w: f32) -> [f32; 4] {
        [v[0], v[1], v[2], w]
    }

    /// The twig's wood, hung here.
    pub fn wood(&self) -> Placing {
        Placing {
            across: self.with(self.axes[0], 1.0),
            along: self.with(self.axes[1], self.size),
            face: self.with(self.axes[2], 0.0),
            place: self.with(self.moved([0.0; 3]), 0.0),
            root: self.with(self.base, self.size),
            ..Placing::AS_MADE
        }
    }

    /// One of the twig's leaves, hung here and a little brighter or darker.
    pub fn leaf(&self, leaf: &Placing, tint: f32) -> Placing {
        let xyz = |v: [f32; 4]| [v[0], v[1], v[2]];
        let mut look = leaf.look;
        look[0] *= tint;
        Placing {
            across: self.with(self.turned(xyz(leaf.across)), leaf.across[3]),
            along: self.with(self.turned(xyz(leaf.along)), leaf.along[3] * self.size),
            face: self.with(self.turned(xyz(leaf.face)), leaf.face[3]),
            place: self.with(self.moved(xyz(leaf.place)), 0.0),
            look,
            root: self.with(self.base, self.size),
        }
    }
}

/// A number from 0 to 1 that looks random and is always the same for `n`.
pub fn noise(n: u32) -> f32 {
    (n.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_535.0
}

/// A curve from the first point to the last, pulled toward the middle two.
pub type Curve = [[f32; 3]; 4];

const STEM: Curve = [
    [-2.7, -2.9, 0.0],
    [-1.5, -1.7, 0.25],
    [-0.2, 0.0, -0.25],
    [1.5, 2.1, 0.0],
];
/// The side shoot leaves the stem a little below half way.
const SHOOT_FROM: f32 = 0.4;

/// A leaf to hang: where on which curve, which side, and what it is like.
struct Hung {
    on_shoot: bool,
    at: f32,
    /// -1 left, 1 right, 0 straight on from the end.
    side: f32,
    size: f32,
    width: f32,
    curl: f32,
    /// How far the face is turned: sideways, and up or down.
    tip: [f32; 2],
    look: [f32; 3],
}

#[rustfmt::skip]
const LEAVES: [Hung; 12] = [
    hung(false, 0.14, -1.0, 0.92, 1.05, -0.10, [-0.30, 0.25], [0.86, 0.10, 1.0]),
    hung(false, 0.25,  1.0, 0.98, 0.95, -0.22, [ 0.45, 0.10], [0.95, 0.00, 0.0]),
    hung(false, 0.48, -1.0, 1.00, 1.00, -0.14, [-0.15, 0.55], [1.02, 0.00, 0.3]),
    hung(false, 0.60,  1.0, 0.90, 1.08,  0.10, [ 0.20, 0.45], [1.08, 0.05, 0.0]),
    hung(false, 0.73, -1.0, 0.80, 0.92, -0.18, [-0.55, 0.05], [1.14, 0.00, 0.0]),
    hung(false, 0.85,  1.0, 0.68, 0.95,  0.06, [ 0.35, 0.30], [1.24, 0.10, 0.0]),
    hung(false, 1.00,  0.0, 0.60, 0.90, -0.08, [ 0.10, 0.20], [1.34, 0.15, 0.0]),
    hung(false, 0.36, -1.0, 0.74, 0.90,  0.14, [-0.70, -0.20], [0.78, 0.45, 1.0]),
    hung(true,  0.45,  1.0, 0.78, 1.00, -0.16, [ 0.30, 0.50], [1.00, 0.00, 0.4]),
    hung(true,  0.65, -1.0, 0.70, 1.05, -0.05, [-0.25, -0.15], [1.10, 0.00, 0.0]),
    hung(true,  0.85,  1.0, 0.62, 0.95, -0.20, [ 0.50, 0.35], [1.20, 0.05, 0.0]),
    hung(true,  1.00,  0.0, 0.55, 0.90,  0.08, [-0.10, 0.30], [1.32, 0.12, 0.0]),
];

#[allow(clippy::too_many_arguments)]
const fn hung(
    on_shoot: bool,
    at: f32,
    side: f32,
    size: f32,
    width: f32,
    curl: f32,
    tip: [f32; 2],
    look: [f32; 3],
) -> Hung {
    Hung {
        on_shoot,
        at,
        side,
        size,
        width,
        curl,
        tip,
        look,
    }
}

fn shoot() -> Curve {
    let from = point(&STEM, SHOOT_FROM);
    let step = |x: f32, y: f32, z: f32| [from[0] + x, from[1] + y, from[2] + z];
    [
        from,
        step(0.55, 0.25, 0.3),
        step(1.4, 0.3, 0.45),
        step(2.3, 0.75, 0.3),
    ]
}

pub fn point(curve: &Curve, t: f32) -> [f32; 3] {
    let u = 1.0 - t;
    let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [0, 1, 2].map(|axis| (0..4).map(|i| curve[i][axis] * weights[i]).sum())
}

pub fn heading(curve: &Curve, t: f32) -> [f32; 3] {
    let (a, b) = (
        point(curve, (t - 0.01).max(0.0)),
        point(curve, (t + 0.01).min(1.0)),
    );
    unit([0, 1, 2].map(|i| b[i] - a[i]))
}

pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// How far the bark stands out or sinks in, about -1 to 1, at a turn about
/// the wood (0 to 1) and a way along it: broken, lengthwise ridges.
fn ridge(turn: f32, length: f32) -> f32 {
    let round = turn * std::f32::consts::TAU;
    let wander = (length * 2.3).sin() * 1.9;
    0.55 * (round * 7.0 + wander).sin()
        + 0.3 * (round * 11.0 - length * 5.1).sin()
        + 0.25 * (round * 5.0 + length * 11.0).sin()
}

/// Where every leaf hangs, its stalk ending on the wood.
pub fn placings() -> Vec<Placing> {
    let shoot = shoot();
    let end = leaf::stalk_end();
    LEAVES
        .iter()
        .map(|leaf| {
            let curve = if leaf.on_shoot { &shoot } else { &STEM };
            let node = point(curve, leaf.at);
            let forward = heading(curve, leaf.at);
            let out = unit(cross(forward, [0.0, 0.0, 1.0]));
            // Out to its side and somewhat onward, as leaves grow.
            // Some also reach forward or back, so the spray has depth.
            let reach = [0.0, 0.0, leaf.tip[0] * 1.4 + leaf.tip[1] - 0.2];
            let direction = unit([0, 1, 2].map(|i| {
                let onward = if leaf.side == 0.0 { 1.0 } else { 0.55 };
                forward[i] * onward + out[i] * leaf.side * 0.85 + reach[i]
            }));
            let wanted = [leaf.tip[0], leaf.tip[1], 1.0];
            let lean: f32 = (0..3).map(|i| wanted[i] * direction[i]).sum();
            let face = unit([0, 1, 2].map(|i| wanted[i] - direction[i] * lean));
            let across = cross(direction, face);
            let wide = leaf.size * leaf.width;
            let place = [0, 1, 2].map(|i| {
                node[i]
                    - across[i] * end[0] * wide
                    - direction[i] * end[1] * leaf.size
                    - face[i] * end[2] * leaf.size
            });
            let with = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
            Placing {
                across: with(across, leaf.width),
                along: with(direction, leaf.size),
                face: with(face, leaf.curl),
                place: with(place, 0.0),
                look: with(leaf.look, 0.0),
                root: Placing::AS_MADE.root,
            }
        })
        .collect()
}

/// Adds the wood to a mesh: the stem and its side shoot.
pub fn wood(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let shoot = shoot();
    let nodes = |on_shoot: bool| {
        LEAVES
            .iter()
            .filter(move |leaf| leaf.on_shoot == on_shoot)
            .map(|leaf| leaf.at)
    };
    let mut stem_nodes: Vec<f32> = nodes(false).collect();
    stem_nodes.push(SHOOT_FROM);
    tube(vertices, indices, &STEM, [0.11, 0.028], &stem_nodes, 1.0);
    let shoot_nodes: Vec<f32> = nodes(true).collect();
    tube(vertices, indices, &shoot, [0.055, 0.02], &shoot_nodes, 1.0);
}

/// A tapering tube along a curve, knuckled where the leaves join.
pub fn tube(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    curve: &Curve,
    [thick, thin]: [f32; 2],
    nodes: &[f32],
    // How many times the bark's picture goes round.
    repeat: f32,
) {
    // Enough corners for the ridges of the bark to show in the outline.
    const SIDES: u32 = 40;
    const STEPS: u32 = 200;
    let first = vertices.len() as u32;
    let mut length = 0.0;
    let mut before = point(curve, 0.0);
    for step in 0..=STEPS {
        let t = step as f32 / STEPS as f32;
        let centre = point(curve, t);
        length += (0..3)
            .map(|i| (centre[i] - before[i]).powi(2))
            .sum::<f32>()
            .sqrt();
        before = centre;
        let forward = heading(curve, t);
        let right = unit(cross(forward, [0.0, 0.0, 1.0]));
        let up = cross(right, forward);
        let knuckle: f32 = nodes
            .iter()
            .map(|node| (-((t - node) / 0.014).powi(2)).exp())
            .sum();
        // The very end closes to a point.
        let end = ((1.0 - t) / 0.02).clamp(0.15, 1.0);
        let radius = (thick + (thin - thick) * t) * (1.0 + 0.4 * knuckle.min(1.0)) * end;
        // One more than round, so that the bark's picture can meet itself.
        for side in 0..=SIDES {
            let turn = side as f32 / SIDES as f32;
            let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
            let normal = [0, 1, 2].map(|i| right[i] * cos + up[i] * sin);
            vertices.push(Vertex {
                position: {
                    let out = radius * (1.0 + 0.17 * ridge(turn, length));
                    [0, 1, 2].map(|i| centre[i] + normal[i] * out)
                },
                normal,
                tangent: forward,
                uv: [-2.0 - turn * repeat, length],
            });
        }
    }
    // Which way the ridged surface faces, from the corners round each one.
    let at = |step: u32, side: u32| (first + step * (SIDES + 1) + side) as usize;
    let between = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| b[i] - a[i]);
    for step in 0..=STEPS {
        for side in 0..=SIDES {
            // The first and last corner round are the same place.
            let around = side % SIDES;
            let round = between(
                vertices[at(step, (around + SIDES - 1) % SIDES)].position,
                vertices[at(step, around + 1)].position,
            );
            let along = between(
                vertices[at(step.saturating_sub(1), side)].position,
                vertices[at((step + 1).min(STEPS), side)].position,
            );
            vertices[at(step, side)].normal = unit(cross(along, round));
        }
    }
    for step in 0..STEPS {
        for side in 0..SIDES {
            let a = first + step * (SIDES + 1) + side;
            let b = a + SIDES + 1;
            indices.extend([a, a + 1, b, a + 1, b + 1, b]);
        }
    }
}
