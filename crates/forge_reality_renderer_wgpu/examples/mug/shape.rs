// SPDX-License-Identifier: GPL-3.0-or-later
//! A mug as numbers, and the triangles made from them: the wall, lip, foot and
//! floor turned round the upright, and the handle as a bent bar.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::projection::{Material, RINGS, Vertex, handle_blend, handle_section};

type V = [f32; 3];

/// What `cup_auto` writes; see `mug_draft.rs`.
pub struct Draft {
    pub picture: [u32; 2],
    pub mouth: V,
    pub axis: V,
    pub height: f32,
    pub profile: [f32; RINGS],
    pub handle: &'static [V],
    pub outside: [V; 32],
    pub inside: [V; 32],
}

/// A mug that can be changed.
pub struct Mug {
    pub picture: [u32; 2],
    pub mouth: V,
    pub axis: V,
    /// The radius at even steps from the mouth to the base.
    pub profile: [f32; RINGS],
    pub height: f32,
    pub wall: f32,
    /// The radius of the rounding of the bottom edge.
    pub foot: f32,
    pub handle: Vec<V>,
    pub shine: f32,
    pub material: Material,
}

impl From<&Draft> for Mug {
    fn from(draft: &Draft) -> Self {
        let tones = |side: [V; 32]| side.map(|[r, g, b]| [r, g, b, 1.0]);
        Self {
            picture: draft.picture,
            mouth: draft.mouth,
            axis: draft.axis,
            profile: draft.profile,
            height: draft.height,
            wall: 0.008,
            foot: 0.0,
            handle: draft.handle.to_vec(),
            shine: 0.0,
            material: [tones(draft.outside), tones(draft.inside)],
        }
    }
}

fn add(a: V, b: V) -> V {
    std::array::from_fn(|k| a[k] + b[k])
}

fn scale(a: V, s: f32) -> V {
    a.map(|v| v * s)
}

fn dot(a: V, b: V) -> f32 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: V) -> V {
    scale(a, 1.0 / dot(a, a).sqrt().max(1.0e-9))
}

/// A point of the outline that is turned round the axis: how far out, how far
/// down, the way out of the surface there (out, down), and whether it is inside.
#[derive(Clone, Copy)]
struct Side {
    out: f32,
    down: f32,
    way: [f32; 2],
    inside: bool,
}

impl Mug {
    /// The outer radius at a depth.
    fn radius(&self, down: f32) -> f32 {
        let at = (down / self.height).clamp(0.0, 1.0) * (RINGS - 1) as f32;
        let k = (at as usize).min(RINGS - 2);
        self.profile[k] + (self.profile[k + 1] - self.profile[k]) * (at - k as f32)
    }

    /// The way out of the outer wall at a depth, as (out, down).
    fn way(&self, down: f32) -> [f32; 2] {
        let step = self.height / (RINGS - 1) as f32 / 2.0;
        let lean = (self.radius(down + step) - self.radius(down - step)) / (2.0 * step);
        let long = 1.0_f32.hypot(lean);
        [1.0 / long, -lean / long]
    }

    /// From the middle of the floor, up the inside, over the lip, down the
    /// outside and round the foot to the middle of the base.
    fn outline(&self) -> Vec<Side> {
        let side = |out, down, way: [f32; 2], inside| Side {
            out,
            down,
            way,
            inside,
        };
        let top = self.profile[0];
        let floor = self.height - self.wall;
        let lip = self.wall / 2.0;
        let mut outline = vec![
            side(0.0, floor, [0.0, -1.0], true),
            side(self.radius(floor) - self.wall, floor, [0.0, -1.0], true),
        ];
        for i in (0..=24).rev() {
            let down = lip + (floor - lip) * i as f32 / 24.0;
            let [out, along] = self.way(down);
            outline.push(side(
                self.radius(down) - self.wall,
                down,
                [-out, -along],
                true,
            ));
        }
        // The rounded lip, from facing in, over the top, to facing out.
        for i in 0..=12 {
            let angle = PI - i as f32 / 12.0 * PI;
            let (sin, cos) = angle.sin_cos();
            outline.push(side(
                top - lip + cos * lip,
                lip - sin * lip,
                [cos, -sin],
                i < 6,
            ));
        }
        let foot = self
            .foot
            .clamp(0.0, self.profile[RINGS - 1].min(self.height) / 2.0);
        let turn = self.height - foot;
        for i in 1..=24 {
            let down = lip + (turn - lip) * i as f32 / 24.0;
            outline.push(side(self.radius(down), down, self.way(down), false));
        }
        for i in 0..=8 {
            let (sin, cos) = (i as f32 / 8.0 * FRAC_PI_2).sin_cos();
            outline.push(side(
                self.radius(turn) - foot + cos * foot,
                turn + sin * foot,
                [cos, sin],
                false,
            ));
        }
        outline.push(side(0.0, self.height, [0.0, 1.0], false));
        outline
    }

    /// Two ways square to the axis: to the right, and toward or from the eye.
    fn sides(&self) -> [V; 2] {
        let right = unit(add([1.0, 0.0, 0.0], scale(self.axis, -self.axis[0])));
        [right, unit(cross(self.axis, right))]
    }

    pub fn mesh(&self) -> Vec<Vertex> {
        const ROUND: usize = 180;
        let [right, forward] = self.sides();
        let corner = |at: V, way: V, inside: bool| Vertex {
            position: at,
            uv: [0.0, 0.0],
            seen: 0.0,
            normal: [way[0], way[1], way[2], f32::from(u8::from(inside))],
        };
        let mut mesh = Vec::new();
        let mut quad = |[a, b, c, d]: [Vertex; 4]| mesh.extend([a, b, c, a, c, d]);
        let turned = |side: Side, i: usize| {
            let (sin, cos) = (i as f32 / ROUND as f32 * TAU).sin_cos();
            let out = add(scale(right, cos), scale(forward, sin));
            let at = add(
                self.mouth,
                add(scale(self.axis, side.down), scale(out, side.out)),
            );
            let way = add(scale(out, side.way[0]), scale(self.axis, side.way[1]));
            corner(at, way, side.inside)
        };
        for pair in self.outline().windows(2) {
            for i in 0..ROUND {
                quad([
                    turned(pair[0], i),
                    turned(pair[0], i + 1),
                    turned(pair[1], i + 1),
                    turned(pair[1], i),
                ]);
            }
        }
        self.bar(right, &mut quad);
        mesh
    }

    /// The handle: rings round its middle line.
    fn bar(&self, right: V, quad: &mut impl FnMut([Vertex; 4])) {
        const ROUND: usize = 48;
        let count = self.handle.len();
        if count < 2 {
            return;
        }
        // The plane the line lies in.
        let flat = unit(cross(self.axis, right));
        let middle =
            |[out, down, _]: V| add(self.mouth, add(scale(self.axis, down), scale(right, out)));
        let gap = |i: usize| self.handle[i][0].abs() - self.radius(self.handle[i][1]);
        let room = (0..count).map(gap).fold(0.0, f32::max);
        let section = |i: usize| handle_section(self.handle[i][2], gap(i), room);
        let ring = |i: usize, j: usize| {
            let [before, after] = [i.saturating_sub(1), (i + 1).min(count - 1)];
            let from = middle(self.handle[before]);
            let to = middle(self.handle[after]);
            let step = add(to, scale(from, -1.0));
            let along = unit(step);
            let across = unit(cross(flat, along));
            let (sin, cos) = (j as f32 / ROUND as f32 * TAU).sin_cos();
            let [thick, broad] = section(i);
            let out = add(scale(across, cos * thick), scale(flat, sin * broad));
            let mut at = add(middle(self.handle[i]), out);
            // The way out of an oval bar, leaning where it swells.
            let slope =
                (section(after)[0] - section(before)[0]) / dot(step, step).sqrt().max(1.0e-6);
            let way = unit(add(scale(across, cos / thick), scale(flat, sin / broad)));
            let way = unit(add(way, scale(along, -slope * cos.abs())));
            // The ends are stopped in the wall, not let through it.
            let from = add(at, scale(self.mouth, -1.0));
            let down = dot(from, self.axis);
            let out = add(from, scale(self.axis, -down));
            let far = dot(out, out).sqrt();
            let wall = self.radius(down) - self.wall / 2.0;
            let blend = handle_blend(far - self.radius(down), self.handle[i][2]);
            let radial = scale(out, 1.0 / far.max(1.0e-6));
            let way = unit(add(scale(way, 1.0 - blend), scale(radial, blend)));
            if (0.0..=self.height).contains(&down) && far < wall && far > 1.0e-6 {
                at = add(at, scale(out, wall / far - 1.0));
            }
            Vertex {
                position: at,
                uv: [0.0, 0.0],
                seen: 0.0,
                normal: [way[0], way[1], way[2], 0.0],
            }
        };
        for i in 0..count - 1 {
            for j in 0..ROUND {
                quad([
                    ring(i, j),
                    ring(i, j + 1),
                    ring(i + 1, j + 1),
                    ring(i + 1, j),
                ]);
            }
        }
    }
}
