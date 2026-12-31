// SPDX-License-Identifier: GPL-3.0-or-later
//! Potted plants, bushes, shrubs and flowers, each built once at the middle of
//! the world, to be stood wherever wanted. Every leaf is a curved surface of triangles along its own
//! spine; what is painted on it is worked out as it is drawn.

use crate::shapes::{Builder, V, add, cross, scale, stuff, sub, unit};

/// What a surface is; the drawing program numbers them the same way.
pub mod kind {
    pub const FLOOR: u32 = 0;
    pub const POT: u32 = 1;
    pub const SOIL: u32 = 2;
    pub const STEM: u32 = 3;
    pub const MONSTERA: u32 = 4;
    pub const BLADE: u32 = 5;
    pub const LEAFLET: u32 = 6;
    pub const GLOSSY: u32 = 7;
    pub const SUCCULENT: u32 = 8;
    pub const ROUND: u32 = 9;
    pub const PETAL: u32 = 10;
    pub const BUSH: u32 = 11;
    pub const GRASS: u32 = 12;
    pub const CACTUS: u32 = 13;
    pub const LAWN: u32 = 14;
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    /// On a leaf, across it from -1 to 1 and along it from 0 to 1.
    pub uv: [f32; 2],
    pub kind: u32,
    /// How far the wind moves it.
    pub sway: f32,
}

/// One kind of plant: which corners are its own, how far out it reaches and how
/// high it stands.
pub struct Species {
    pub name: &'static str,
    pub corners: std::ops::Range<u32>,
    pub radius: f32,
    pub height: f32,
}

pub struct Plants {
    pub vertices: Vec<Vertex>,
    pub species: Vec<Species>,
    /// A floor for the study to stand them on.
    pub floor: std::ops::Range<u32>,
}

const UP: V = [0.0, 1.0, 0.0];
/// The angle that spreads things round a stem without their lining up.
const GOLDEN: f32 = 2.399_963;

/// A number from 0 to 1, the same every time for the same thing.
fn chance(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x8da6_b343) ^ 0x5bd1_e995;
    x = (x ^ (x >> 13)).wrapping_mul(0x5bd1_e995);
    ((x ^ (x >> 15)) & 0xffff) as f32 / 65_535.0
}

/// The level direction at an angle.
fn round(angle: f32) -> V {
    let (sin, cos) = angle.sin_cos();
    [cos, 0.0, sin]
}

/// The shape and set of one leaf.
#[derive(Clone, Copy)]
struct Leaf {
    base: V,
    /// Which way it sets out.
    way: V,
    length: f32,
    /// Half its width where widest.
    width: f32,
    /// Half the width at a way along it, as a share of the widest.
    outline: fn(f32) -> f32,
    /// How far its tip hangs below where it pointed, as a share of its length.
    droop: f32,
    /// How far its sides fold up from the middle.
    fold: f32,
    /// How thick it is at the middle; nothing for a thin leaf.
    thick: f32,
    kind: u32,
    color: V,
    /// How far the wind moves where it is joined, and how much more its tip.
    root: f32,
    sway: f32,
    /// Squares along and across.
    squares: [usize; 2],
}

/// An egg shape, widest below the middle and drawn to a point.
fn pointed(t: f32) -> f32 {
    2.6 * t.powf(0.7) * (1.0 - t).powf(0.9)
}

/// Broad, with two lobes behind where the stalk joins.
fn heart(t: f32) -> f32 {
    (std::f32::consts::PI * t.powf(0.62))
        .sin()
        .max(0.0)
        .powf(0.7)
        * (1.15 - 0.3 * t)
        + 0.3 * (1.0 - t * 6.0).max(0.0)
}

/// Long and narrow, nearly even, then a sharp tip.
fn sword(t: f32) -> f32 {
    (0.55 + 1.6 * t).min(1.0) * ((1.0 - t) * 4.0).min(1.0).powf(0.8)
}

fn oval(t: f32) -> f32 {
    (std::f32::consts::PI * t).sin().max(0.0).powf(0.65)
}

/// Fat at the middle and blunt, ending in a small point.
fn plump(t: f32) -> f32 {
    (0.45 + 1.7 * t).min(1.0) * (1.0 - t.powf(3.0)).max(0.0)
}

/// Round, for a leaf held flat on its stalk.
fn disc(t: f32) -> f32 {
    (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0).sqrt()
}

#[derive(Default)]
struct Garden {
    vertices: Vec<Vertex>,
}

impl Garden {
    fn leaf(&mut self, leaf: Leaf) {
        let way = unit(leaf.way);
        // Across the leaf, level unless it points straight up.
        let side = cross(way, UP);
        let side = if side.iter().map(|v| v * v).sum::<f32>() < 1.0e-4 {
            [1.0, 0.0, 0.0]
        } else {
            unit(side)
        };
        let [along, across] = leaf.squares;
        let place = |t: f32, u: f32, under: f32| -> V {
            let spine = add(
                add(leaf.base, scale(way, leaf.length * t)),
                [0.0, -leaf.droop * leaf.length * t * t, 0.0],
            );
            let ahead = unit(add(way, [0.0, -2.0 * leaf.droop * t, 0.0]));
            let face = unit(cross(side, ahead));
            let half = leaf.width * (leaf.outline)(t);
            let lift = leaf.fold * u.abs() * half - under * leaf.thick * (1.0 - u * u) * oval(t);
            add(spine, add(scale(side, u * half), scale(face, lift)))
        };
        let sheets: &[f32] = if leaf.thick > 0.0 {
            &[0.0, 1.0]
        } else {
            &[0.0]
        };
        for &under in sheets {
            let corner = |i: usize, j: usize| {
                let t = i as f32 / along as f32;
                let u = j as f32 / across as f32 * 2.0 - 1.0;
                let e = 0.004;
                let (a, b) = ((t - e).max(0.0), (t + e).min(0.999));
                let ahead = sub(place(b, u, under), place(a, u, under));
                let aside = sub(
                    place(t.clamp(0.02, 0.98), u + e, under),
                    place(t.clamp(0.02, 0.98), u - e, under),
                );
                let mut normal = unit(cross(aside, ahead));
                if under > 0.0 {
                    normal = scale(normal, -1.0);
                }
                Vertex {
                    position: place(t, u, under),
                    normal,
                    color: leaf.color,
                    uv: [u, t],
                    kind: leaf.kind,
                    sway: leaf.root + leaf.sway * t * t,
                }
            };
            for i in 0..along {
                for j in 0..across {
                    let [a, b, c, d] = [
                        corner(i, j),
                        corner(i + 1, j),
                        corner(i + 1, j + 1),
                        corner(i, j + 1),
                    ];
                    self.vertices.extend([a, b, c, a, c, d]);
                }
            }
        }
    }

    /// Takes what a builder of solid shapes has made.
    fn take(&mut self, builder: Builder, kind: u32) {
        self.vertices
            .extend(builder.solid.into_iter().map(|v| Vertex {
                position: v.position,
                normal: v.normal,
                color: v.color,
                uv: [0.0; 2],
                kind,
                sway: 0.0,
            }));
    }

    /// A pot with soil in it, and the height of the soil.
    fn pot(&mut self, at: [f32; 2], radius: f32, height: f32, color: V) -> V {
        let middle = [at[0], 0.0, at[1]];
        let mut pot = Builder::default();
        pot.turned(
            middle,
            &[
                [0.0, 0.0],
                [radius * 0.72, 0.0],
                [radius * 0.98, height - 0.04],
                [radius * 1.09, height - 0.04],
                [radius * 1.1, height],
                [radius * 0.94, height],
                [radius * 0.9, height - 0.05],
            ],
            stuff::PLAIN,
            color,
        );
        self.take(pot, kind::POT);
        let mut soil = Builder::default();
        let top = height - 0.025;
        soil.turned(
            middle,
            &[[radius * 0.93, top], [0.0, top + 0.012]],
            stuff::PLAIN,
            [0.055, 0.032, 0.018],
        );
        self.take(soil, kind::SOIL);
        [at[0], top, at[1]]
    }

    /// A stem through several places, thinning as it goes. `sway` is how far
    /// the wind moves its two ends.
    fn stem(&mut self, places: &[V], radius: f32, color: V, sway: [f32; 2]) {
        let steps = (places.len() - 1) as f32;
        for (i, pair) in places.windows(2).enumerate() {
            let mut wood = Builder::default();
            wood.rod(
                pair[0],
                pair[1],
                radius * (1.0 - 0.45 * i as f32 / steps),
                stuff::PLAIN,
                color,
            );
            let before = self.vertices.len();
            self.take(wood, kind::STEM);
            // The further along, the more it moves.
            let length = sub(pair[1], pair[0]);
            let squared = length.iter().map(|v| v * v).sum::<f32>().max(1.0e-9);
            for vertex in &mut self.vertices[before..] {
                let part = sub(vertex.position, pair[0])
                    .iter()
                    .zip(length)
                    .map(|(a, b)| a * b)
                    .sum::<f32>()
                    / squared;
                let t = (i as f32 + part.clamp(0.0, 1.0)) / steps;
                vertex.sway = sway[0] + (sway[1] - sway[0]) * t * t;
            }
        }
    }
}

fn swiss_cheese(g: &mut Garden, soil: V) {
    for i in 0..11 {
        let n = chance(i);
        let out = round(i as f32 * GOLDEN);
        let high = 0.22 + 0.55 * chance(i + 20);
        let reach = 0.08 + 0.2 * chance(i + 40);
        let elbow = add(soil, add(scale(out, reach * 0.4), [0.0, high * 0.7, 0.0]));
        let end = add(soil, add(scale(out, reach), [0.0, high, 0.0]));
        g.stem(&[soil, elbow, end], 0.011, [0.09, 0.2, 0.05], [0.0, 0.5]);
        let length = 0.24 + 0.16 * n;
        g.leaf(Leaf {
            base: end,
            way: add(out, [0.0, 0.35 - 0.3 * n, 0.0]),
            length,
            width: length * 0.46,
            outline: heart,
            droop: 0.35,
            fold: 0.18,
            thick: 0.0,
            kind: kind::MONSTERA,
            color: [0.028 + 0.02 * n, 0.14 + 0.05 * n, 0.028],
            root: 0.5,
            sway: 0.6,
            squares: [18, 14],
        });
    }
}

fn snake_plant(g: &mut Garden, soil: V) {
    for i in 0..15 {
        let out = round(i as f32 * GOLDEN);
        let from = 0.015 + 0.075 * chance(i);
        let lean = 0.05 + 0.22 * chance(i + 7);
        g.leaf(Leaf {
            base: add(soil, scale(out, from)),
            way: add(UP, scale(out, lean)),
            length: 0.35 + 0.48 * chance(i + 13),
            width: 0.032 + 0.016 * chance(i + 19),
            outline: sword,
            droop: 0.02,
            fold: 0.45,
            thick: 0.006,
            kind: kind::BLADE,
            color: [0.035, 0.13, 0.055],
            root: 0.0,
            sway: 0.35,
            squares: [16, 4],
        });
    }
}

fn rubber_plant(g: &mut Garden, soil: V) {
    let at = |t: f32| {
        add(
            soil,
            [0.035 * (t * 4.0).sin(), 1.05 * t, 0.025 * (t * 3.0).cos()],
        )
    };
    let trunk: Vec<V> = (0..=6).map(|i| at(i as f32 / 6.0)).collect();
    g.stem(&trunk, 0.02, [0.11, 0.075, 0.035], [0.0, 0.6]);
    for i in 0..18 {
        let t = 0.18 + 0.8 * i as f32 / 18.0;
        let out = round(i as f32 * GOLDEN);
        let base = add(at(t), scale(out, 0.05));
        g.stem(&[at(t), base], 0.006, [0.2, 0.09, 0.05], [0.6 * t * t; 2]);
        let young = i as f32 / 18.0;
        g.leaf(Leaf {
            base,
            way: add(out, [0.0, 0.15 + 0.7 * young, 0.0]),
            length: 0.27 - 0.08 * young,
            width: 0.078 - 0.022 * young,
            outline: pointed,
            droop: 0.28 - 0.15 * young,
            fold: 0.14,
            thick: 0.0,
            kind: kind::GLOSSY,
            color: [0.022 + 0.04 * young, 0.085 + 0.08 * young, 0.032],
            root: 0.6 * t * t,
            sway: 0.4,
            squares: [14, 8],
        });
    }
    // The new leaf, still rolled, in its red sheath.
    g.leaf(Leaf {
        // Sunk a little into the stem, as it narrows to nothing below.
        base: at(0.975),
        way: add(UP, [0.12, 0.0, 0.0]),
        length: 0.18,
        width: 0.016,
        outline: pointed,
        droop: 0.0,
        fold: 1.2,
        thick: 0.008,
        kind: kind::STEM,
        color: [0.33, 0.035, 0.03],
        root: 0.6,
        sway: 0.3,
        squares: [8, 4],
    });
}

fn fern(g: &mut Garden, soil: V) {
    for i in 0..30 {
        let out = round(i as f32 * GOLDEN);
        let lift = 0.5 + 1.7 * chance(i + 3);
        let length = 0.34 + 0.24 * chance(i + 11);
        let way = unit(add(out, [0.0, lift, 0.0]));
        let droop = 0.55 + 0.35 * chance(i + 5);
        let at = |t: f32| {
            add(
                add(soil, scale(way, length * t)),
                [0.0, -droop * length * t * t, 0.0],
            )
        };
        let rib: Vec<V> = (0..=6).map(|k| at(k as f32 / 6.0)).collect();
        g.stem(&rib, 0.0045, [0.14, 0.23, 0.05], [0.0, 0.9]);
        let side = unit(cross(way, UP));
        let green = 0.85 + 0.35 * chance(i + 17);
        for k in 1..19 {
            let t = k as f32 / 19.0;
            let ahead = unit(add(way, [0.0, -2.0 * droop * t, 0.0]));
            let size = 0.075 * (1.0 - t).powf(0.45) * (0.45 + (t * 4.0).min(0.55));
            for hand in [-1.0, 1.0] {
                g.leaf(Leaf {
                    base: at(t),
                    way: add(scale(side, hand), scale(ahead, 0.55)),
                    length: size,
                    width: size * 0.2,
                    outline: pointed,
                    droop: 0.25,
                    fold: 0.2,
                    thick: 0.0,
                    kind: kind::LEAFLET,
                    color: scale([0.075, 0.23, 0.035], green),
                    root: 0.9 * t * t,
                    sway: 0.15,
                    squares: [4, 2],
                });
            }
        }
    }
}

fn succulent(g: &mut Garden, soil: V) {
    const LEAVES: u32 = 46;
    for i in 0..LEAVES {
        // The outer leaves lie low and long; the inner ones stand, small.
        let inward = i as f32 / LEAVES as f32;
        let out = round(i as f32 * GOLDEN);
        let lift = 0.08 + 2.6 * inward * inward;
        let length = 0.17 - 0.12 * inward;
        g.leaf(Leaf {
            base: add(
                soil,
                add(scale(out, 0.012), [0.0, 0.01 + 0.045 * inward, 0.0]),
            ),
            way: add(out, [0.0, lift, 0.0]),
            length,
            width: length * 0.27,
            outline: plump,
            droop: -0.18,
            fold: 0.35,
            thick: length * 0.11,
            kind: kind::SUCCULENT,
            color: [0.13 + 0.08 * inward, 0.27 + 0.1 * inward, 0.22],
            root: 0.0,
            sway: 0.02,
            squares: [9, 6],
        });
    }
}

fn geranium(g: &mut Garden, soil: V) {
    for i in 0..34 {
        let out = round(i as f32 * GOLDEN);
        let reach = 0.04 + 0.19 * chance(i).sqrt();
        let high = 0.07 + 0.24 * chance(i + 50) * (1.0 - reach * 2.0);
        let end = add(soil, add(scale(out, reach), [0.0, high, 0.0]));
        g.stem(&[soil, end], 0.005, [0.13, 0.22, 0.07], [0.0, 0.5]);
        let length = 0.09 + 0.045 * chance(i + 80);
        g.leaf(Leaf {
            base: sub(end, scale(out, length * 0.5)),
            way: add(out, [0.0, 0.1, 0.0]),
            length,
            width: length * 0.55,
            outline: disc,
            droop: 0.08,
            fold: 0.22,
            thick: 0.0,
            kind: kind::ROUND,
            color: [0.06, 0.19, 0.04],
            root: 0.5,
            sway: 0.15,
            squares: [8, 8],
        });
    }
    // Heads of flowers held clear of the leaves.
    for head in 0..6 {
        let out = round(head as f32 * GOLDEN + 1.0);
        let reach = 0.03 + 0.14 * chance(head + 100);
        let high = 0.38 + 0.2 * chance(head + 110);
        let end = add(soil, add(scale(out, reach), [0.0, high, 0.0]));
        let elbow = add(soil, add(scale(out, reach * 0.4), [0.0, high * 0.55, 0.0]));
        g.stem(&[soil, elbow, end], 0.0055, [0.17, 0.24, 0.08], [0.0, 0.9]);
        let pink = head % 3 == 0;
        for flower in 0..11 {
            let spread = round(flower as f32 * GOLDEN);
            let far = 0.052 * (flower as f32 / 11.0).sqrt();
            let middle = add(end, add(scale(spread, far), [0.0, 0.045 - far * 0.6, 0.0]));
            g.stem(&[end, middle], 0.0018, [0.17, 0.24, 0.08], [0.9; 2]);
            let color = if pink {
                [0.75, 0.16, 0.3]
            } else {
                [0.62, 0.012, 0.012]
            };
            for petal in 0..5 {
                let turn = round(petal as f32 * std::f32::consts::TAU / 5.0 + flower as f32);
                g.leaf(Leaf {
                    base: middle,
                    way: add(turn, [0.0, 0.3, 0.0]),
                    length: 0.026,
                    width: 0.012,
                    outline: oval,
                    droop: 0.2,
                    fold: 0.15,
                    thick: 0.0,
                    kind: kind::PETAL,
                    color,
                    root: 0.9,
                    sway: 0.1,
                    squares: [3, 2],
                });
            }
        }
    }
}

/// The leaves of a bush: how many, their size and colour.
#[derive(Clone, Copy)]
struct Foliage {
    leaves: u32,
    length: f32,
    width: f32,
    outline: fn(f32) -> f32,
    color: V,
    kind: u32,
}

impl Garden {
    /// A rounded mass of leaves about `middle`, with a few branches up to it.
    fn mass(&mut self, middle: V, radii: V, foliage: Foliage, seed: u32) {
        for i in 0..5 {
            let out = round(i as f32 * GOLDEN + seed as f32);
            let end = add(
                middle,
                scale([out[0] * radii[0], 0.0, out[2] * radii[2]], 0.5),
            );
            let elbow = [end[0] * 0.5, middle[1] * 0.55, end[2] * 0.5];
            self.stem(
                &[[0.0, 0.0, 0.0], elbow, end],
                0.016,
                [0.085, 0.052, 0.028],
                [0.0, 0.25],
            );
        }
        for i in 0..foliage.leaves * 8 / 5 {
            let n = seed * 1000 + i * 7;
            // Spread evenly round a ball, most of them near its outside.
            let high = 1.0 - 2.0 * (i as f32 + 0.5) / (foliage.leaves * 8 / 5) as f32;
            let ring = (1.0 - high * high).max(0.0).sqrt();
            let turn = round(i as f32 * GOLDEN);
            let out = [turn[0] * ring, high, turn[2] * ring];
            let deep = 0.4 + 0.65 * chance(n).sqrt();
            let at: V = std::array::from_fn(|k| middle[k] + out[k] * radii[k] * deep);
            if at[1] < 0.03 {
                continue;
            }
            let stray: V = std::array::from_fn(|k| chance(n + 1 + k as u32) - 0.5);
            let shade = (0.55 + 0.45 * deep) * (0.82 + 0.36 * chance(n + 5));
            self.leaf(Leaf {
                base: at,
                way: add(add(out, scale(stray, 1.1)), [0.0, 0.25, 0.0]),
                length: foliage.length * (0.85 + 0.55 * chance(n + 6)),
                width: foliage.width * 1.18,
                outline: foliage.outline,
                droop: 0.3,
                fold: 0.2,
                thick: 0.0,
                kind: foliage.kind,
                color: scale(foliage.color, shade),
                root: 0.25 * (at[1] / (middle[1] + radii[1])).min(1.0),
                sway: 0.35,
                squares: [3, 2],
            });
        }
    }

    /// A ring of petals about `middle`, lifted by `cup`.
    fn bloom(&mut self, middle: V, petals: u32, size: [f32; 2], cup: f32, color: V, root: f32) {
        for i in 0..petals {
            let turn = round(i as f32 * std::f32::consts::TAU / petals as f32 + middle[0] * 40.0);
            self.leaf(Leaf {
                base: middle,
                way: add(turn, [0.0, cup, 0.0]),
                length: size[0],
                width: size[1],
                outline: oval,
                droop: 0.15,
                fold: 0.2,
                thick: 0.0,
                kind: kind::PETAL,
                color,
                root,
                sway: 0.08,
                squares: [3, 2],
            });
        }
    }

    /// Flowers dotted over the top and sides of a mass.
    fn flowering(
        &mut self,
        middle: V,
        radii: V,
        count: u32,
        petals: u32,
        size: [f32; 2],
        color: V,
    ) {
        for i in 0..count {
            let high = 0.95 - 1.25 * (i as f32 + 0.5) / count as f32;
            let ring = (1.0 - high * high).max(0.0).sqrt();
            let turn = round(i as f32 * GOLDEN + 2.0);
            let at: V = [
                middle[0] + turn[0] * ring * radii[0] * 1.08,
                middle[1] + high * radii[1] * 1.08,
                middle[2] + turn[2] * ring * radii[2] * 1.08,
            ];
            self.bloom(at, petals, size, 0.35, color, 0.25);
            self.bloom(
                add(at, [0.0, 0.006, 0.0]),
                4,
                [size[0] * 0.55, size[1] * 0.6],
                1.4,
                scale(color, 1.25),
                0.25,
            );
        }
    }

    /// Thin blades from a tuft: grass, or a long-leaved pot plant. `shape` is
    /// how long, how wide and how bent they are.
    fn tuft(&mut self, soil: V, blades: u32, shape: [f32; 3], color: V, kind: u32) {
        let [length, width, droop] = shape;
        for i in 0..blades {
            let out = round(i as f32 * GOLDEN);
            let lean = 0.1 + 0.9 * chance(i + 31);
            self.leaf(Leaf {
                base: add(soil, scale(out, 0.05 * chance(i + 3))),
                way: add(UP, scale(out, lean)),
                length: length * (0.6 + 0.6 * chance(i + 9)),
                width,
                outline: sword,
                droop: droop * (0.5 + lean),
                fold: 0.3,
                thick: 0.0,
                kind,
                color: scale(color, 0.8 + 0.4 * chance(i + 15)),
                root: 0.0,
                sway: 0.8,
                squares: [7, 1],
            });
        }
    }

    /// An upright flower stalk, and where its top is.
    fn stalk_up(&mut self, seed: u32, spread: f32, height: f32) -> V {
        let out = round(seed as f32 * GOLDEN);
        let reach = spread * chance(seed + 1).sqrt();
        let top = add(
            scale(out, reach),
            [0.0, height * (0.75 + 0.35 * chance(seed + 2)), 0.0],
        );
        let elbow = [top[0] * 0.4, top[1] * 0.55, top[2] * 0.4];
        self.stem(
            &[scale(out, reach * 0.3), elbow, top],
            0.006,
            [0.1, 0.2, 0.05],
            [0.0, 0.6],
        );
        top
    }

    fn solid(&mut self, kind: u32, build: impl FnOnce(&mut Builder)) {
        let mut builder = Builder::default();
        build(&mut builder);
        self.take(builder, kind);
    }
}

fn box_ball(g: &mut Garden) {
    let green = Foliage {
        leaves: 1500,
        length: 0.035,
        width: 0.014,
        outline: oval,
        color: [0.04, 0.15, 0.03],
        kind: kind::BUSH,
    };
    g.mass([0.0, 0.27, 0.0], [0.26, 0.26, 0.26], green, 1);
}

fn hedge(g: &mut Garden) {
    let green = Foliage {
        leaves: 420,
        length: 0.085,
        width: 0.035,
        outline: oval,
        color: [0.035, 0.125, 0.028],
        kind: kind::BUSH,
    };
    for (i, x) in [-0.34, 0.0, 0.34].into_iter().enumerate() {
        g.mass([x, 0.46, 0.0], [0.27, 0.46, 0.24], green, i as u32 + 2);
    }
}

fn rose_bush(g: &mut Garden) {
    let green = Foliage {
        leaves: 520,
        length: 0.07,
        width: 0.026,
        outline: pointed,
        color: [0.035, 0.13, 0.035],
        kind: kind::BUSH,
    };
    g.mass([0.0, 0.48, 0.0], [0.34, 0.38, 0.34], green, 7);
    g.flowering(
        [0.0, 0.48, 0.0],
        [0.34, 0.38, 0.34],
        22,
        8,
        [0.045, 0.024],
        [0.55, 0.008, 0.02],
    );
}

fn azalea(g: &mut Garden) {
    let green = Foliage {
        leaves: 480,
        length: 0.055,
        width: 0.022,
        outline: oval,
        color: [0.04, 0.14, 0.03],
        kind: kind::BUSH,
    };
    g.mass([0.0, 0.3, 0.0], [0.4, 0.28, 0.4], green, 8);
    g.flowering(
        [0.0, 0.3, 0.0],
        [0.4, 0.28, 0.4],
        70,
        5,
        [0.035, 0.017],
        [0.72, 0.07, 0.3],
    );
}

fn hydrangea(g: &mut Garden) {
    let green = Foliage {
        leaves: 260,
        length: 0.13,
        width: 0.055,
        outline: pointed,
        color: [0.05, 0.17, 0.035],
        kind: kind::BUSH,
    };
    g.mass([0.0, 0.36, 0.0], [0.38, 0.3, 0.38], green, 9);
    for i in 0..11 {
        let turn = round(i as f32 * GOLDEN);
        let far = 0.33 * ((i as f32 + 0.5) / 11.0).sqrt();
        let head = add(scale(turn, far), [0.0, 0.72 - far * 0.45, 0.0]);
        let color = if i % 4 == 0 {
            [0.34, 0.16, 0.55]
        } else {
            [0.12, 0.22, 0.62]
        };
        // A head is a dome of little four-petalled flowers.
        for k in 0..26 {
            let spread = round(k as f32 * GOLDEN);
            let out = 0.085 * (k as f32 / 26.0).sqrt();
            let at = add(
                head,
                add(
                    scale(spread, out),
                    [0.0, 0.055 * (1.0 - (out / 0.09).powi(2)), 0.0],
                ),
            );
            g.bloom(
                at,
                4,
                [0.022, 0.012],
                0.25,
                scale(color, 0.85 + 0.4 * chance(i * 40 + k)),
                0.25,
            );
        }
    }
}

fn holly(g: &mut Garden) {
    let green = Foliage {
        leaves: 700,
        length: 0.06,
        width: 0.028,
        outline: holly_edge,
        color: [0.012, 0.085, 0.028],
        kind: kind::GLOSSY,
    };
    g.mass([0.0, 0.62, 0.0], [0.34, 0.55, 0.34], green, 11);
    for i in 0..34 {
        let turn = round(i as f32 * GOLDEN);
        let high = 0.25 + 0.8 * chance(i + 200);
        let at = add(scale(turn, 0.34), [0.0, high, 0.0]);
        for k in 0..3 {
            let spot = add(at, scale(round(k as f32 * 2.1), 0.014));
            g.solid(kind::SOIL, |b| {
                b.block(spot, [0.012; 3], 0.012, stuff::PLAIN, [0.6, 0.012, 0.008])
            });
        }
    }
}

fn red_maple(g: &mut Garden) {
    for (i, (middle, radii)) in [
        ([0.0, 0.95, 0.0], [0.42, 0.22, 0.42]),
        ([-0.3, 0.68, 0.12], [0.3, 0.16, 0.3]),
        ([0.32, 0.72, -0.1], [0.32, 0.17, 0.32]),
    ]
    .into_iter()
    .enumerate()
    {
        let red = Foliage {
            leaves: 700,
            length: 0.085,
            width: 0.02,
            outline: pointed,
            color: [0.36, 0.035, 0.018],
            kind: kind::BUSH,
        };
        g.mass(middle, radii, red, i as u32 + 12);
    }
}

fn golden_shrub(g: &mut Garden) {
    let gold = Foliage {
        leaves: 620,
        length: 0.065,
        width: 0.024,
        outline: oval,
        color: [0.34, 0.33, 0.03],
        kind: kind::BUSH,
    };
    g.mass([0.0, 0.42, 0.0], [0.42, 0.4, 0.42], gold, 15);
}

fn berry_bush(g: &mut Garden) {
    let green = Foliage {
        leaves: 420,
        length: 0.075,
        width: 0.03,
        outline: pointed,
        color: [0.06, 0.18, 0.04],
        kind: kind::BUSH,
    };
    g.mass([0.0, 0.45, 0.0], [0.4, 0.4, 0.4], green, 16);
    for i in 0..40 {
        let turn = round(i as f32 * GOLDEN);
        let high = 0.18 + 0.55 * chance(i + 300);
        let at = add(scale(turn, 0.39), [0.0, high, 0.0]);
        for k in 0..4 {
            let spot = add(
                at,
                [0.012 * (k % 2) as f32, -0.017 * k as f32, 0.006 * k as f32],
            );
            g.solid(kind::SOIL, |b| {
                b.block(spot, [0.011; 3], 0.011, stuff::PLAIN, [0.09, 0.015, 0.16])
            });
        }
    }
}

fn conifer(g: &mut Garden) {
    g.stem(
        &[[0.0; 3], [0.0, 0.7, 0.0], [0.0, 1.45, 0.0]],
        0.05,
        [0.09, 0.05, 0.025],
        [0.0, 0.2],
    );
    for i in 0..4200 {
        let t = (i as f32 + 0.5) / 4200.0;
        let high = 0.14 + 1.4 * t;
        let turn = round(i as f32 * GOLDEN);
        let reach = 0.36 * (1.0 - t).powf(0.8) * (0.6 + 0.45 * chance(i));
        g.leaf(Leaf {
            base: add(scale(turn, reach), [0.0, high, 0.0]),
            way: add(turn, [0.0, 0.55, 0.0]),
            length: 0.085 * (1.0 - 0.4 * t),
            width: 0.017,
            outline: pointed,
            droop: 0.2,
            fold: 0.4,
            thick: 0.0,
            kind: kind::GRASS,
            color: scale([0.022, 0.11, 0.07], 0.65 + 0.7 * chance(i + 1)),
            root: 0.2 * t,
            sway: 0.15,
            squares: [2, 2],
        });
    }
}

fn ornamental_grass(g: &mut Garden) {
    g.tuft(
        [0.0; 3],
        260,
        [0.7, 0.008, 0.35],
        [0.22, 0.3, 0.07],
        kind::GRASS,
    );
    for i in 0..26 {
        let top = g.stalk_up(i + 400, 0.2, 0.9);
        for k in 0..14 {
            g.bloom(
                add(top, [0.0, k as f32 * 0.011, 0.0]),
                3,
                [0.026, 0.005],
                1.2,
                [0.55, 0.42, 0.24],
                0.6,
            );
        }
    }
}

fn lavender(g: &mut Garden) {
    let grey = Foliage {
        leaves: 420,
        length: 0.07,
        width: 0.006,
        outline: sword,
        color: [0.16, 0.24, 0.15],
        kind: kind::GRASS,
    };
    g.mass([0.0, 0.15, 0.0], [0.24, 0.14, 0.24], grey, 17);
    for i in 0..70 {
        let top = g.stalk_up(i + 500, 0.28, 0.46);
        for k in 0..9 {
            let at = add(top, [0.0, k as f32 * 0.011 - 0.03, 0.0]);
            g.bloom(at, 3, [0.014, 0.006], 0.6, [0.19, 0.08, 0.5], 0.6);
        }
    }
}

fn tulips(g: &mut Garden) {
    let colors = [
        [0.7, 0.03, 0.02],
        [0.8, 0.45, 0.02],
        [0.75, 0.12, 0.35],
        [0.8, 0.75, 0.6],
    ];
    g.tuft(
        [0.0; 3],
        40,
        [0.24, 0.028, 0.25],
        [0.09, 0.24, 0.08],
        kind::GRASS,
    );
    for i in 0..15 {
        let top = g.stalk_up(i + 600, 0.24, 0.34);
        // Six petals cupped into a bell.
        g.bloom(top, 6, [0.062, 0.022], 2.6, colors[i as usize % 4], 0.6);
    }
}

fn daisies(g: &mut Garden) {
    let green = Foliage {
        leaves: 220,
        length: 0.07,
        width: 0.016,
        outline: oval,
        color: [0.06, 0.18, 0.04],
        kind: kind::BUSH,
    };
    g.mass([0.0, 0.1, 0.0], [0.28, 0.1, 0.28], green, 18);
    for i in 0..38 {
        let top = g.stalk_up(i + 700, 0.3, 0.3);
        g.bloom(top, 13, [0.036, 0.0075], 0.12, [0.82, 0.82, 0.76], 0.6);
        g.bloom(
            add(top, [0.0, 0.005, 0.0]),
            7,
            [0.012, 0.007],
            0.5,
            [0.8, 0.48, 0.01],
            0.6,
        );
    }
}

fn foxgloves(g: &mut Garden) {
    g.tuft(
        [0.0; 3],
        34,
        [0.26, 0.04, 0.5],
        [0.07, 0.18, 0.05],
        kind::GRASS,
    );
    for i in 0..7 {
        let top = g.stalk_up(i + 800, 0.18, 0.95);
        let color = if i % 3 == 0 {
            [0.75, 0.7, 0.66]
        } else {
            [0.52, 0.07, 0.36]
        };
        for k in 0..22 {
            let turn = round(k as f32 * GOLDEN);
            let down = k as f32 * 0.018;
            let at = add(
                [
                    top[0] * (1.0 - down * 0.5),
                    top[1] - down,
                    top[2] * (1.0 - down * 0.5),
                ],
                scale(turn, 0.022),
            );
            // Bells that hang, larger toward the bottom.
            let size = 0.022 + 0.0009 * k as f32;
            g.bloom(at, 5, [size, size * 0.45], -2.2, color, 0.6);
        }
    }
}

fn sunflowers(g: &mut Garden) {
    for i in 0..3 {
        let top = g.stalk_up(i + 900, 0.22, 1.35);
        for k in 0..9 {
            let t = 0.15 + 0.07 * k as f32;
            let turn = round(k as f32 * GOLDEN);
            g.leaf(Leaf {
                base: [top[0] * t, top[1] * t, top[2] * t],
                way: add(turn, [0.0, 0.3, 0.0]),
                length: 0.17,
                width: 0.07,
                outline: heart,
                droop: 0.6,
                fold: 0.2,
                thick: 0.0,
                kind: kind::BUSH,
                color: [0.07, 0.2, 0.035],
                root: 0.6 * t * t,
                sway: 0.2,
                squares: [8, 6],
            });
        }
        // The face looks to the front.
        let facing = |turn: f32, reach: f32, out: f32| {
            let (sin, cos) = turn.sin_cos();
            add(top, [cos * reach, sin * reach, 0.03 + out])
        };
        for k in 0..22 {
            let turn = k as f32 * std::f32::consts::TAU / 22.0;
            let (sin, cos) = turn.sin_cos();
            g.leaf(Leaf {
                base: facing(turn, 0.055, 0.0),
                way: [cos, sin, 0.12],
                length: 0.1,
                width: 0.022,
                outline: pointed,
                droop: 0.05,
                fold: 0.3,
                thick: 0.0,
                kind: kind::PETAL,
                color: [0.85, 0.5, 0.008],
                root: 0.6,
                sway: 0.03,
                squares: [5, 2],
            });
        }
        for k in 0..90 {
            let at = facing(k as f32 * GOLDEN, 0.068 * (k as f32 / 90.0).sqrt(), 0.012);
            g.solid(kind::SOIL, |b| {
                b.block(at, [0.009; 3], 0.009, stuff::PLAIN, [0.09, 0.04, 0.012])
            });
        }
    }
}

fn spider_plant(g: &mut Garden) {
    let soil = g.pot([0.0, 0.0], 0.14, 0.22, [0.68, 0.66, 0.6]);
    g.tuft(
        soil,
        110,
        [0.34, 0.012, 0.9],
        [0.22, 0.38, 0.09],
        kind::BLADE,
    );
}

fn aloe(g: &mut Garden) {
    let soil = g.pot([0.0, 0.0], 0.15, 0.2, [0.42, 0.15, 0.065]);
    for i in 0..16 {
        let out = round(i as f32 * GOLDEN);
        let inward = i as f32 / 16.0;
        let length = 0.34 - 0.14 * inward;
        g.leaf(Leaf {
            base: add(soil, scale(out, 0.02)),
            way: add(out, [0.0, 0.5 + 2.5 * inward, 0.0]),
            length,
            width: 0.035,
            outline: plump,
            droop: -0.12,
            fold: 0.6,
            thick: 0.018,
            kind: kind::SUCCULENT,
            color: [0.09, 0.24, 0.11],
            root: 0.0,
            sway: 0.03,
            squares: [12, 4],
        });
    }
}

fn cactus(g: &mut Garden) {
    let soil = g.pot([0.0, 0.0], 0.15, 0.2, [0.05, 0.11, 0.24]);
    let green = [0.05, 0.19, 0.07];
    let column = |g: &mut Garden, at: V, radius: f32, height: f32| {
        g.solid(kind::CACTUS, |b| {
            b.turned(
                at,
                &[
                    [radius * 0.8, 0.0],
                    [radius, height * 0.3],
                    [radius, height - radius],
                    [radius * 0.82, height - radius * 0.4],
                    [radius * 0.45, height - radius * 0.08],
                    [0.0, height],
                ],
                stuff::PLAIN,
                green,
            );
        });
    };
    column(g, soil, 0.055, 0.5);
    for (side, high, tall) in [(1.0, 0.18, 0.2), (-1.0, 0.27, 0.15)] {
        let elbow = add(soil, [side * 0.105, high, 0.0]);
        g.solid(kind::CACTUS, |b| {
            b.rod(
                add(soil, [0.0, high, 0.0]),
                elbow,
                0.033,
                stuff::PLAIN,
                green,
            )
        });
        column(g, add(elbow, [0.0, -0.03, 0.0]), 0.033, tall);
    }
    g.bloom(
        add(soil, [0.0, 0.505, 0.0]),
        9,
        [0.04, 0.015],
        0.8,
        [0.8, 0.1, 0.32],
        0.0,
    );
}

fn holly_edge(t: f32) -> f32 {
    // An oval with points along it.
    oval(t) * (0.72 + 0.28 * ((t * 4.0).fract() * 2.0 - 1.0).abs())
}

/// A few short blades, to be stood thickly together as a lawn.
fn lawn_tuft(g: &mut Garden) {
    for i in 0..14 {
        let out = round(i as f32 * GOLDEN);
        g.leaf(Leaf {
            base: scale(out, 0.085 * chance(i + 3).sqrt()),
            way: add(UP, scale(out, 0.15 + 0.6 * chance(i + 31))),
            length: 0.055 + 0.05 * chance(i + 9),
            width: 0.007,
            outline: sword,
            droop: 0.25,
            fold: 0.0,
            thick: 0.0,
            kind: kind::LAWN,
            color: scale([0.1, 0.21, 0.035], 0.75 + 0.5 * chance(i + 15)),
            root: 0.0,
            sway: 0.3,
            squares: [2, 1],
        });
    }
}

/// Builds every kind of plant, and a floor.
pub fn build() -> Plants {
    let mut g = Garden::default();
    let mut species = Vec::new();
    let terracotta = [0.42, 0.15, 0.065];
    let white = [0.68, 0.66, 0.6];
    let slate = [0.055, 0.07, 0.085];
    let blue = [0.05, 0.11, 0.24];
    let mut grown = |g: &mut Garden, name: &'static str, plant: &dyn Fn(&mut Garden)| {
        let first = g.vertices.len();
        plant(g);
        let own = &g.vertices[first..];
        species.push(Species {
            name,
            corners: first as u32..g.vertices.len() as u32,
            radius: own
                .iter()
                .map(|v| v.position[0].hypot(v.position[2]))
                .fold(0.0, f32::max),
            height: own.iter().map(|v| v.position[1]).fold(0.0, f32::max),
        });
    };
    let potted = |g: &mut Garden, radius, height, color, plant: fn(&mut Garden, V)| {
        let soil = g.pot([0.0, 0.0], radius, height, color);
        plant(g, soil);
    };
    grown(&mut g, "Swiss cheese plant", &|g| {
        potted(g, 0.18, 0.3, terracotta, swiss_cheese)
    });
    grown(&mut g, "snake plant", &|g| {
        potted(g, 0.14, 0.28, slate, snake_plant)
    });
    grown(&mut g, "rubber plant", &|g| {
        potted(g, 0.17, 0.32, white, rubber_plant)
    });
    grown(&mut g, "fern", &|g| potted(g, 0.15, 0.24, blue, fern));
    grown(&mut g, "succulent", &|g| {
        potted(g, 0.2, 0.1, white, succulent)
    });
    grown(&mut g, "geranium", &|g| {
        potted(g, 0.15, 0.22, terracotta, geranium)
    });
    grown(&mut g, "spider plant", &spider_plant);
    grown(&mut g, "aloe", &aloe);
    grown(&mut g, "cactus", &cactus);
    grown(&mut g, "box ball", &box_ball);
    grown(&mut g, "hedge", &hedge);
    grown(&mut g, "rose bush", &rose_bush);
    grown(&mut g, "azalea", &azalea);
    grown(&mut g, "hydrangea", &hydrangea);
    grown(&mut g, "holly", &holly);
    grown(&mut g, "red maple", &red_maple);
    grown(&mut g, "golden shrub", &golden_shrub);
    grown(&mut g, "berry bush", &berry_bush);
    grown(&mut g, "conifer", &conifer);
    grown(&mut g, "ornamental grass", &ornamental_grass);
    grown(&mut g, "lavender", &lavender);
    grown(&mut g, "tulips", &tulips);
    grown(&mut g, "daisies", &daisies);
    grown(&mut g, "foxgloves", &foxgloves);
    grown(&mut g, "sunflowers", &sunflowers);
    grown(&mut g, "lawn grass", &lawn_tuft);

    let first = g.vertices.len() as u32;
    let far = 14.0;
    g.solid(kind::FLOOR, |floor| {
        floor.quad(
            [
                [-far, 0.0, -far],
                [far, 0.0, -far],
                [far, 0.0, far],
                [-far, 0.0, far],
            ],
            UP,
            stuff::PLAIN,
            [1.0; 3],
        );
    });
    Plants {
        floor: first..g.vertices.len() as u32,
        vertices: g.vertices,
        species,
    }
}

#[cfg(test)]
mod tests {
    use super::{build, kind};

    #[test]
    fn every_plant_is_sound() {
        let plants = build();
        assert_eq!(plants.vertices.len() % 3, 0);
        for vertex in &plants.vertices {
            assert!(vertex.position.iter().all(|v| v.is_finite()));
            assert!(vertex.normal.iter().all(|v| v.is_finite()));
            assert!(vertex.kind <= kind::LAWN);
        }
        for species in &plants.species {
            assert!(!species.corners.is_empty(), "{}", species.name);
            assert!(
                species.height > 0.05 && species.radius < 1.0,
                "{}",
                species.name
            );
        }
    }
}
