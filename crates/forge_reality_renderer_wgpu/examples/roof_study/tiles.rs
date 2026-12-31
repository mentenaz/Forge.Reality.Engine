// SPDX-License-Identifier: GPL-3.0-or-later
//! Roof tiles as solid shapes of triangles, and how they are laid: one alone,
//! a small patch on its battens, and a whole gabled roof on a little house.
//!
//! A tile lies with `x` across it, `y` up the slope from its lower edge, and
//! `z` out of the roof.

use std::f32::consts::PI;

use crate::shapes::{Builder, V, add, cross, scale, stuff, sub, unit};

/// What a surface is; the drawing program numbers them the same way.
pub mod material {
    pub const CLAY: u32 = 0;
    pub const SLATE: u32 = 1;
    pub const SHAKE: u32 = 2;
    pub const CONCRETE: u32 = 3;
    pub const GROUND: u32 = 4;
    pub const TIMBER: u32 = 5;
    pub const PLASTER: u32 = 6;
    pub const FELT: u32 = 7;
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Across and along the tile, in metres.
    pub uv: [f32; 2],
    pub color: [f32; 3],
    pub material: u32,
}

/// Where one copy of a shape lies: its three ways, where its own middle goes,
/// and a number that makes it unlike its neighbours.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Lie {
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub out: [f32; 3],
    pub origin: [f32; 3],
    pub seed: f32,
}

const UNTURNED: Lie = Lie {
    right: [1.0, 0.0, 0.0],
    up: [0.0, 1.0, 0.0],
    out: [0.0, 0.0, 1.0],
    origin: [0.0; 3],
    seed: 0.5,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Plain,
    FishScale,
    Slate,
    Shingle,
    Pantile,
    Barrel,
    Roman,
    Interlocking,
}

/// One sort of tile and how it is laid.
pub struct Sort {
    pub kind: Kind,
    pub name: &'static str,
    pub width: f32,
    pub length: f32,
    /// How far each course stands above the one below.
    pub gauge: f32,
    /// How far apart the tiles of a course are.
    pub cover: f32,
    pub thick: f32,
    /// How far the lower end rests above the roof, on the course below.
    pub lift: f32,
    /// Whether each course is moved half a tile along from the last.
    pub bonded: bool,
    /// The steepness of the roof, in degrees.
    pub pitch: f32,
    pub material: u32,
    pub color: V,
    /// The colour of the tiles along the ridge.
    pub ridge: V,
}

const CLAY_RED: V = [0.38, 0.105, 0.045];

pub const SORTS: [Sort; 8] = [
    Sort {
        kind: Kind::Plain,
        name: "plain clay tile",
        width: 0.165,
        length: 0.265,
        gauge: 0.1,
        cover: 0.168,
        thick: 0.012,
        lift: 0.024,
        bonded: true,
        pitch: 42.0,
        material: material::CLAY,
        color: CLAY_RED,
        ridge: CLAY_RED,
    },
    Sort {
        kind: Kind::FishScale,
        name: "fish-scale tile",
        width: 0.16,
        length: 0.3,
        gauge: 0.11,
        cover: 0.163,
        thick: 0.013,
        lift: 0.026,
        bonded: true,
        pitch: 45.0,
        material: material::CLAY,
        color: [0.27, 0.06, 0.045],
        ridge: [0.27, 0.06, 0.045],
    },
    Sort {
        kind: Kind::Slate,
        name: "slate",
        width: 0.25,
        length: 0.46,
        gauge: 0.18,
        cover: 0.254,
        thick: 0.008,
        lift: 0.017,
        bonded: true,
        pitch: 38.0,
        material: material::SLATE,
        color: [0.085, 0.1, 0.13],
        ridge: [0.3, 0.32, 0.35],
    },
    Sort {
        kind: Kind::Shingle,
        name: "cedar shingle",
        width: 0.14,
        length: 0.4,
        gauge: 0.14,
        cover: 0.145,
        thick: 0.014,
        lift: 0.024,
        bonded: true,
        pitch: 40.0,
        material: material::SHAKE,
        color: [0.24, 0.13, 0.065],
        ridge: [0.2, 0.11, 0.055],
    },
    Sort {
        kind: Kind::Pantile,
        name: "pantile",
        width: 0.25,
        length: 0.36,
        gauge: 0.29,
        cover: 0.205,
        thick: 0.014,
        lift: 0.022,
        bonded: false,
        pitch: 35.0,
        material: material::CLAY,
        color: [0.5, 0.15, 0.045],
        ridge: [0.5, 0.15, 0.045],
    },
    Sort {
        kind: Kind::Barrel,
        name: "barrel tile",
        width: 0.17,
        length: 0.42,
        gauge: 0.33,
        cover: 0.25,
        thick: 0.015,
        lift: 0.022,
        bonded: false,
        pitch: 27.0,
        material: material::CLAY,
        color: [0.52, 0.2, 0.07],
        ridge: [0.45, 0.16, 0.055],
    },
    Sort {
        kind: Kind::Roman,
        name: "Roman tile",
        width: 0.28,
        length: 0.42,
        gauge: 0.34,
        cover: 0.3,
        thick: 0.016,
        lift: 0.022,
        bonded: false,
        pitch: 28.0,
        material: material::CLAY,
        color: [0.43, 0.17, 0.075],
        ridge: [0.43, 0.17, 0.075],
    },
    Sort {
        kind: Kind::Interlocking,
        name: "interlocking concrete tile",
        width: 0.31,
        length: 0.4,
        gauge: 0.32,
        cover: 0.302,
        thick: 0.022,
        lift: 0.028,
        bonded: true,
        pitch: 35.0,
        material: material::CONCRETE,
        color: [0.12, 0.115, 0.11],
        ridge: [0.1, 0.095, 0.09],
    },
];

/// A number from 0 to 1, the same every time for the same thing.
pub fn chance(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x8da6_b343) ^ 0x5bd1_e995;
    x = (x ^ (x >> 13)).wrapping_mul(0x5bd1_e995);
    ((x ^ (x >> 15)) & 0xffff) as f32 / 65_535.0
}

/// A sheet of `thick` over a grid, closed round its edges. `top` gives the
/// place of its upper face at `u` across and `v` along, each from 0 to 1.
fn slab(
    squares: [usize; 2],
    thick: impl Fn(f32) -> f32,
    top: impl Fn(f32, f32) -> V,
    color: V,
    material: u32,
) -> Vec<Vertex> {
    let [across, along] = squares;
    let at = |i: usize, j: usize| (i as f32 / across as f32, j as f32 / along as f32);
    let under = |u: f32, v: f32| sub(top(u, v), [0.0, 0.0, thick(v)]);
    let normal = |u: f32, v: f32| {
        // Taken from the neighbouring corners: a stepped face measured any
        // finer tips wildly at its steps.
        let (e, f) = (1.0 / across as f32, 1.0 / along as f32);
        let (a, b) = ((u - e).max(0.0), (u + e).min(1.0));
        let (c, d) = ((v - f).max(0.0), (v + f).min(1.0));
        unit(cross(sub(top(b, v), top(a, v)), sub(top(u, d), top(u, c))))
    };
    let corner = |position: V, normal: V| Vertex {
        position,
        normal,
        uv: [position[0], position[1]],
        color,
        material,
    };
    let mut out = Vec::new();
    let mut quad = |q: [Vertex; 4]| out.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
    for i in 0..across {
        for j in 0..along {
            let ring = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            quad(ring.map(|(u, v)| corner(top(u, v), normal(u, v))));
            quad(ring.map(|(u, v)| corner(under(u, v), scale(normal(u, v), -1.0))));
        }
    }
    // The four edges, each facing away from the middle.
    let mut edge = |a: (f32, f32), b: (f32, f32), away: V| {
        let flat = unit(cross(sub(top(b.0, b.1), top(a.0, a.1)), [0.0, 0.0, 1.0]));
        let facing = flat[0] * away[0] + flat[1] * away[1];
        let normal = if facing < 0.0 {
            scale(flat, -1.0)
        } else {
            flat
        };
        quad([
            corner(top(a.0, a.1), normal),
            corner(top(b.0, b.1), normal),
            corner(under(b.0, b.1), normal),
            corner(under(a.0, a.1), normal),
        ]);
    };
    for i in 0..across {
        let (a, b) = (at(i, 0).0, at(i + 1, 0).0);
        edge((a, 0.0), (b, 0.0), [0.0, -1.0, 0.0]);
        edge((a, 1.0), (b, 1.0), [0.0, 1.0, 0.0]);
    }
    for j in 0..along {
        let (a, b) = (at(0, j).1, at(0, j + 1).1);
        edge((0.0, a), (0.0, b), [-1.0, 0.0, 0.0]);
        edge((1.0, a), (1.0, b), [1.0, 0.0, 0.0]);
    }
    out
}

/// A half round running up the slope, hollow below, or above for a gutter
/// tile. `radius` is at the lower and upper ends.
fn arch(sort: &Sort, length: f32, radius: [f32; 2], hollow_up: bool, color: V) -> Vec<Vertex> {
    let top = |u: f32, v: f32| {
        let r = radius[0] + (radius[1] - radius[0]) * v;
        let (sin, cos) = (PI * (1.0 - u)).sin_cos();
        let height = if hollow_up { r - r * sin } else { r * sin };
        [cos * r, v * length, height + sort.thick]
    };
    slab([12, 3], |_| sort.thick, top, color, sort.material)
}

/// The shape, or shapes, one tile of a sort is made of. The second, where there
/// is one, lies over the joints between the first.
pub fn shapes(sort: &Sort) -> Vec<Vec<Vertex>> {
    let (w, l, t) = (sort.width, sort.length, sort.thick);
    let flat = |squares: [usize; 2], foot: &dyn Fn(f32) -> f32, high: &dyn Fn(f32, f32) -> f32| {
        let top = |u: f32, v: f32| {
            let foot = foot(u);
            [(u - 0.5) * w, foot + v * (l - foot), t + high(u, v)]
        };
        slab(squares, |_| t, top, sort.color, sort.material)
    };
    let level = |_: f32| 0.0;
    let camber = |u: f32, _: f32| 0.005 * (PI * u).sin();
    match sort.kind {
        Kind::Plain => vec![flat([8, 4], &level, &camber)],
        // A half circle for the lower edge.
        Kind::FishScale => {
            let round = |u: f32| w / 2.0 * (1.0 - (1.0 - (2.0 * u - 1.0).powi(2)).max(0.0).sqrt());
            vec![flat([16, 4], &round, &camber)]
        }
        // Split by hand: a ragged foot and a face in shallow steps.
        Kind::Slate => {
            let ragged = |u: f32| 0.012 * chance((u * 14.0).round() as u32 + 40);
            let cleft = |u: f32, v: f32| {
                let n = (u * 7.0).round() as u32 * 31 + (v * 9.0).round() as u32;
                0.0022 * chance(n + 900)
            };
            vec![flat([14, 9], &ragged, &cleft)]
        }
        // Thick at the butt and thin where it is nailed, grooved along.
        Kind::Shingle => {
            let top = |u: f32, v: f32| {
                let foot = 0.008 * chance((u * 6.0).round() as u32 + 7);
                let groove = 0.0018 * chance((u * 12.0).round() as u32 + 90);
                let thin = t * (1.0 - 0.75 * v);
                [(u - 0.5) * w, foot + v * (l - foot), thin + groove]
            };
            let thick = |v: f32| t * (1.0 - 0.75 * v);
            vec![slab([12, 5], thick, top, sort.color, sort.material)]
        }
        // A wide shallow trough and a narrow roll, in one piece.
        Kind::Pantile => {
            let wave = |u: f32, _: f32| {
                if u < 0.68 {
                    0.022 * (1.0 - (PI * u / 0.68).sin())
                } else {
                    0.022 + 0.042 * (PI * (u - 0.68) / 0.32).sin()
                }
            };
            vec![flat([24, 4], &level, &wave)]
        }
        Kind::Barrel => vec![
            arch(
                sort,
                l,
                [w / 2.0, w / 2.0 * 0.82],
                true,
                scale(sort.color, 0.78),
            ),
            arch(sort, l, [w / 2.0, w / 2.0 * 0.82], false, sort.color),
        ],
        // A flat pan with its sides turned up, and a half round over each pair
        // of sides.
        Kind::Roman => {
            let flanged = |u: f32, _: f32| {
                let edge = (u.min(1.0 - u) / 0.09).min(1.0);
                0.032 * (1.0 - edge * edge)
            };
            vec![
                flat([24, 3], &level, &flanged),
                arch(sort, l, [0.052, 0.04], false, scale(sort.color, 1.12)),
            ]
        }
        // Two broad troughs, a rib between, and a lapping side.
        Kind::Interlocking => {
            let ribbed = |u: f32, v: f32| {
                let rib = |at: f32, wide: f32| (1.0 - ((u - at) / wide).abs()).max(0.0);
                let ribs =
                    0.018 * rib(0.5, 0.09) + 0.018 * rib(0.02, 0.1) + 0.024 * rib(0.97, 0.08);
                // A step moulded across the head, under the next course.
                ribs + if v > 0.86 { 0.006 } else { 0.0 }
            };
            vec![flat([32, 7], &level, &ribbed)]
        }
    }
}

/// A shape, and where copies of it lie.
pub type Batch = (Vec<Vertex>, Vec<Lie>);

/// What to draw: shapes, and where copies of each lie.
#[derive(Default)]
pub struct Scene {
    pub batches: Vec<Batch>,
    /// The point looked at, how far round it matters, and a good distance to
    /// see it from.
    pub middle: V,
    pub reach: f32,
    pub distance: f32,
}

impl Scene {
    #[cfg(test)]
    fn tiles(&self) -> usize {
        self.batches.iter().map(|(_, lies)| lies.len()).sum()
    }

    pub fn triangles(&self) -> usize {
        self.batches
            .iter()
            .map(|(shape, lies)| shape.len() / 3 * lies.len())
            .sum()
    }

    /// Takes solid shapes built in world places.
    fn built(&mut self, builder: Builder, material: u32) {
        let shape = builder
            .solid
            .into_iter()
            .map(|v| Vertex {
                position: v.position,
                normal: v.normal,
                uv: [v.position[0], v.position[2]],
                color: v.color,
                material,
            })
            .collect();
        self.batches.push((shape, vec![UNTURNED]));
    }
}

/// A flat slope: where its lower left corner is, and its ways across, up and
/// out.
#[derive(Clone, Copy)]
struct Slope {
    corner: V,
    right: V,
    up: V,
    out: V,
    width: f32,
    length: f32,
}

impl Slope {
    fn place(&self, x: f32, y: f32, z: f32) -> V {
        add(
            add(self.corner, scale(self.right, x)),
            add(scale(self.up, y), scale(self.out, z)),
        )
    }

    /// A tile with its lower middle at `x`, `y`, tipped up at the foot by
    /// `lift` over its `length`, squeezed across by `squeeze`.
    fn lie(&self, at: [f32; 2], lift: f32, length: f32, squeeze: f32, seed: u32) -> Lie {
        let lean = (lift / length).atan() + 0.012 * (chance(seed + 1) - 0.5);
        let twist = 0.014 * (chance(seed + 2) - 0.5);
        let (sin, cos) = lean.sin_cos();
        let up = sub(scale(self.up, cos), scale(self.out, sin));
        let out = add(scale(self.out, cos), scale(self.up, sin));
        let (s, c) = twist.sin_cos();
        let right = add(scale(self.right, c), scale(up, s));
        let up = sub(scale(up, c), scale(self.right, s));
        let slip = 0.008 * (chance(seed + 3) - 0.5);
        Lie {
            right: scale(right, squeeze),
            up,
            out,
            origin: self.place(at[0], at[1] + slip, lift + 0.002 * chance(seed + 4)),
            seed: chance(seed),
        }
    }
}

/// Lays a slope with a sort, course by course from the eaves to the ridge.
fn lay(sort: &Sort, slope: Slope, seed: u32, lies: &mut [Vec<Lie>]) {
    // The courses are spaced so that the last one ends at the top.
    let spare = (slope.length - sort.length).max(0.0);
    let courses = (spare / sort.gauge).ceil() as usize + 1;
    let gauge = if courses > 1 {
        spare / (courses - 1) as f32
    } else {
        0.0
    };
    let columns = (slope.width / sort.cover).round().max(1.0) as usize;
    let cover = slope.width / columns as f32;
    let squeeze = cover / sort.cover;
    for course in 0..courses {
        let y = course as f32 * gauge;
        let odd = sort.bonded && course % 2 == 1;
        let n = |i: usize| seed + (course * 211 + i) as u32 * 7;
        for i in 0..columns + usize::from(odd) {
            // A moved course begins and ends with half a tile.
            let (x, part) = match odd {
                false => ((i as f32 + 0.5) * cover, 1.0),
                true if i == 0 => (cover / 4.0, 0.5),
                true if i == columns => (slope.width - cover / 4.0, 0.5),
                true => (i as f32 * cover, 1.0),
            };
            let lift = if course == 0 { sort.thick } else { sort.lift };
            match sort.kind {
                // Gutter tiles side by side, and cover tiles over the gaps.
                Kind::Barrel => {
                    lies[0].push(slope.lie([x, y], lift, sort.length, squeeze, n(i)));
                    for x in [x - cover / 2.0, x + cover / 2.0] {
                        if x > 0.0 && (x < slope.width - 0.01 || i + 1 == columns) {
                            let mut over = slope.lie([x, y], lift, sort.length, squeeze, n(i) + 3);
                            over.origin = add(over.origin, scale(slope.out, sort.width * 0.36));
                            if x < slope.width - cover / 4.0 || i + 1 == columns {
                                lies[1].push(over);
                            }
                        }
                    }
                }
                Kind::Roman => {
                    lies[0].push(slope.lie([x, y], lift, sort.length, squeeze, n(i)));
                    for x in [x - cover / 2.0, x + cover / 2.0] {
                        if x < 0.01 || i + 1 == columns || x < slope.width - cover * 0.75 {
                            let mut over = slope.lie([x, y], lift, sort.length, 1.0, n(i) + 3);
                            over.origin = add(over.origin, scale(slope.out, 0.02));
                            lies[1].push(over);
                        }
                    }
                }
                _ => lies[0].push(slope.lie([x, y], lift, sort.length, part * squeeze, n(i))),
            }
        }
    }
}

const TIMBER: V = [0.16, 0.085, 0.035];

/// A slope's boards: the felt beneath, and the battens the tiles hang on.
fn boards(scene: &mut Scene, sort: &Sort, slope: Slope, gaps: bool) {
    let mut felt = Builder::default();
    let edge = |x: f32, y: f32| slope.place(x, y, -0.035);
    felt.quad(
        [
            edge(0.0, 0.0),
            edge(slope.width, 0.0),
            edge(slope.width, slope.length),
            edge(0.0, slope.length),
        ],
        slope.out,
        stuff::PLAIN,
        [0.035, 0.035, 0.04],
    );
    scene.built(felt, material::FELT);
    let mut battens = Builder::default();
    let mut y = if gaps { sort.gauge * 0.8 } else { 0.02 };
    while y < slope.length {
        battens.rod(
            slope.place(0.0, y, -0.02),
            slope.place(slope.width, y, -0.02),
            0.014,
            stuff::PLAIN,
            TIMBER,
        );
        y += if gaps { sort.gauge } else { sort.gauge * 4.0 };
    }
    scene.built(battens, material::TIMBER);
}

fn ground(scene: &mut Scene, at: f32) {
    let far = 30.0;
    let mut floor = Builder::default();
    floor.quad(
        [
            [-far, at, -far],
            [far, at, -far],
            [far, at, far],
            [-far, at, far],
        ],
        [0.0, 1.0, 0.0],
        stuff::PLAIN,
        [1.0; 3],
    );
    scene.built(floor, material::GROUND);
}

/// A slope rising toward the back from `foot`, `width` across.
fn rising(sort: &Sort, foot: V, width: f32, length: f32) -> Slope {
    let (sin, cos) = sort.pitch.to_radians().sin_cos();
    Slope {
        corner: [foot[0] - width / 2.0, foot[1], foot[2]],
        right: [1.0, 0.0, 0.0],
        up: [0.0, sin, -cos],
        out: [0.0, cos, sin],
        width,
        length,
    }
}

fn hung(scene: &mut Scene, sort: &Sort, slopes: &[Slope], seed: u32) {
    // Laid on a roof a tile's underside is never seen, so it is left out.
    let mut shapes = shapes(sort);
    for shape in &mut shapes {
        *shape = shape
            .chunks(3)
            .filter(|face| !face.iter().all(|v| v.normal[2] < -0.6))
            .flatten()
            .copied()
            .collect();
    }
    let mut lies = vec![Vec::new(); shapes.len()];
    for (i, slope) in slopes.iter().enumerate() {
        lay(sort, *slope, seed + i as u32 * 50_000, &mut lies);
    }
    scene.batches.extend(shapes.into_iter().zip(lies));
}

/// One tile, or its two parts, standing up to be looked at.
pub fn single(sort: &Sort) -> Scene {
    let mut scene = Scene {
        middle: [0.0, sort.length / 2.0 + 0.05, 0.0],
        reach: 0.5,
        distance: sort.length * 3.2,
        ..Scene::default()
    };
    let shapes = shapes(sort);
    let pieces = shapes.len();
    for (i, shape) in shapes.into_iter().enumerate() {
        let x = (i as f32 - (pieces - 1) as f32 / 2.0) * (sort.width + 0.08);
        let lie = Lie {
            origin: [x, 0.05, 0.0],
            seed: 0.4,
            ..UNTURNED
        };
        scene.batches.push((shape, vec![lie]));
    }
    ground(&mut scene, 0.0);
    scene
}

/// A few courses on their battens, the upper part left bare.
pub fn patch(sort: &Sort) -> Scene {
    let width = sort.cover * 6.0;
    let length = sort.length + sort.gauge * 4.0;
    let (sin, cos) = sort.pitch.to_radians().sin_cos();
    let foot = [0.0, 0.25, length * cos / 2.0];
    let slope = rising(sort, foot, width, length);
    let mut scene = Scene {
        middle: [0.0, 0.25 + length * sin / 2.0, 0.0],
        reach: width.max(length),
        distance: width.max(length) * 2.3,
        ..Scene::default()
    };
    hung(&mut scene, sort, &[slope], 1000);
    let above = Slope {
        length: length + sort.gauge * 2.5,
        ..slope
    };
    boards(&mut scene, sort, above, true);
    ground(&mut scene, 0.0);
    scene
}

/// The two slopes of a gable, their lower edges at `eaves`.
fn gable(sort: &Sort, half_wide: f32, half_deep: f32, eaves: f32) -> [Slope; 2] {
    let length = half_deep / sort.pitch.to_radians().cos();
    let front = rising(sort, [0.0, eaves, half_deep], 2.0 * half_wide, length);
    let back = Slope {
        corner: [half_wide, eaves, -half_deep],
        right: [-1.0, 0.0, 0.0],
        up: [front.up[0], front.up[1], -front.up[2]],
        out: [front.out[0], front.out[1], -front.out[2]],
        ..front
    };
    [front, back]
}

/// Half rounds along the ridge, each lapping the next.
fn capping(sort: &Sort, half_wide: f32, height: f32) -> Batch {
    let long = 0.36;
    let count = (2.0 * half_wide / (long - 0.04)).ceil() as usize;
    let step = (2.0 * half_wide - long) / (count - 1) as f32;
    let cap = arch(sort, long, [0.14, 0.125], false, sort.ridge);
    let top = height + 0.6 * sort.lift - 0.055;
    let lies = (0..count)
        .map(|i| Lie {
            // The arch runs along the ridge, its hollow downward.
            right: [0.0, 0.0, 1.0],
            up: [1.0, -0.02, 0.0],
            out: [0.02, 1.0, 0.0],
            origin: [-half_wide + i as f32 * step, top + 0.008, 0.0],
            seed: chance(i as u32 + 5),
        })
        .collect();
    (cap, lies)
}

/// A gabled roof on its own: the front slope, the back one, and the ridge.
pub fn covering(sort: &Sort, half_wide: f32, half_deep: f32, eaves: f32) -> [Vec<Batch>; 3] {
    let [front, back] = gable(sort, half_wide, half_deep, eaves);
    let laid = |slope: Slope, seed: u32| {
        let mut scene = Scene::default();
        hung(&mut scene, sort, &[slope], seed);
        boards(&mut scene, sort, slope, false);
        scene.batches
    };
    let height = eaves + half_deep * sort.pitch.to_radians().tan();
    [
        laid(front, 1000),
        laid(back, 51_000),
        vec![capping(sort, half_wide, height)],
    ]
}

const HALF_WIDE: f32 = 2.95;
const HALF_DEEP: f32 = 2.4;
const EAVES: f32 = 2.2;

/// A gabled roof on a little house, both slopes laid and the ridge capped.
pub fn roof(sort: &Sort) -> Scene {
    let pitch = sort.pitch.to_radians();
    let rise = HALF_DEEP * pitch.tan();
    let mut scene = Scene {
        middle: [0.0, EAVES * 0.7 + rise / 2.0, 0.0],
        reach: 4.8,
        distance: 14.0,
        ..Scene::default()
    };
    scene.batches = covering(sort, HALF_WIDE, HALF_DEEP, EAVES)
        .into_iter()
        .flatten()
        .collect();

    // The house under it: walls, the two gables, and boards at the edges.
    let mut walls = Builder::default();
    let inset = 0.22;
    let (w, d) = (HALF_WIDE - inset, HALF_DEEP - inset);
    let high = EAVES + inset * pitch.tan() - 0.06;
    let plaster = [0.66, 0.62, 0.53];
    walls.block(
        [0.0, high / 2.0, 0.0],
        [w, high / 2.0, d],
        0.0,
        stuff::PLAIN,
        plaster,
    );
    for x in [-w, w] {
        let way = [x.signum(), 0.0, 0.0];
        let corners = [[x, high, d], [x, high, -d], [x, EAVES + rise - 0.08, 0.0]];
        walls.triangle(corners.map(|c| (c, way)), stuff::PLAIN, plaster);
    }
    scene.built(walls, material::PLASTER);
    let mut trim = Builder::default();
    for x in [-HALF_WIDE, HALF_WIDE] {
        for z in [-HALF_DEEP, HALF_DEEP] {
            trim.rod(
                [x, EAVES - 0.05, z],
                [x, EAVES + rise - 0.05, 0.0],
                0.05,
                stuff::PLAIN,
                TIMBER,
            );
        }
    }
    for z in [-HALF_DEEP, HALF_DEEP] {
        trim.rod(
            [-HALF_WIDE, EAVES - 0.06, z],
            [HALF_WIDE, EAVES - 0.06, z],
            0.045,
            stuff::PLAIN,
            TIMBER,
        );
    }
    // A door and two windows, to give the roof its size.
    trim.block(
        [0.0, 0.95, d],
        [0.45, 0.95, 0.04],
        0.01,
        stuff::PLAIN,
        [0.2, 0.025, 0.02],
    );
    for x in [-1.7, 1.7] {
        trim.block([x, 1.3, d], [0.5, 0.5, 0.03], 0.01, stuff::PLAIN, TIMBER);
        for (dx, dy) in [(-0.23, -0.23), (0.23, -0.23), (-0.23, 0.23), (0.23, 0.23)] {
            trim.block(
                [x + dx, 1.3 + dy, d + 0.025],
                [0.2, 0.2, 0.015],
                0.0,
                stuff::PLAIN,
                [0.04, 0.07, 0.12],
            );
        }
    }
    scene.built(trim, material::TIMBER);
    ground(&mut scene, 0.0);
    scene
}

/// A patch of every sort, in two rows.
pub fn all() -> Scene {
    let mut scene = Scene {
        middle: [0.0, 0.5, 0.0],
        reach: 4.6,
        distance: 11.0,
        ..Scene::default()
    };
    for (i, sort) in SORTS.iter().enumerate() {
        let x = ((i % 4) as f32 - 1.5) * 1.75;
        let z = if i < 4 { -0.45 } else { 1.45 };
        let slope = rising(sort, [x, 0.12, z], 1.4, 1.2);
        hung(&mut scene, sort, &[slope], 1000);
        boards(&mut scene, sort, slope, false);
    }
    ground(&mut scene, 0.0);
    scene
}

#[cfg(test)]
mod tests {
    use super::{HALF_WIDE, SORTS, all, patch, roof, single};

    #[test]
    fn every_scene_is_sound() {
        for sort in &SORTS {
            for scene in [single(sort), patch(sort), roof(sort)] {
                assert!(scene.tiles() > 0, "{}", sort.name);
                for (shape, lies) in &scene.batches {
                    assert_eq!(shape.len() % 3, 0);
                    let finite = |v: &[f32; 3]| v.iter().all(|x| x.is_finite());
                    assert!(
                        shape
                            .iter()
                            .all(|v| finite(&v.position) && finite(&v.normal))
                    );
                    assert!(lies.iter().all(|l| finite(&l.origin) && finite(&l.up)));
                }
            }
        }
        assert!(all().tiles() > SORTS.len());
    }

    #[test]
    fn tiles_keep_to_the_width_of_the_roof() {
        for sort in &SORTS {
            let scene = roof(sort);
            // The first batch is the tiles themselves.
            let (_, lies) = &scene.batches[0];
            assert!(
                lies.iter().all(|l| l.origin[0].abs() <= HALF_WIDE + 0.01),
                "{}",
                sort.name
            );
        }
    }
}
