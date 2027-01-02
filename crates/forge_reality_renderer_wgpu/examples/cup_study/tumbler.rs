// SPDX-License-Identifier: GPL-3.0-or-later
//! A hammered copper tumbler: a tapered wall, outside and in, a rounded lip
//! and a flat base. The hammer marks are six-sided dishes, each turning the
//! light its own way.

use std::f32::consts::TAU;

use crate::shapes::{Builder, V, add, scale, stuff};

/// The radius at the base and at the lip, the height and the wall's thickness.
const BASE: f32 = 0.23;
const LIP: f32 = 0.34;
pub const TALL: f32 = 1.0;
const THICK: f32 = 0.009;

/// Hammer marks round the cup, and rows of them up it.
const MARKS: i32 = 56;
const ROWS: i32 = 32;
/// Steps round the lip and the base.
const AROUND: usize = 224;
/// The corners of a mark about its middle, in marks round and rows up.
const SIDES: [[f32; 2]; 6] = [
    [0.5, 0.335],
    [0.0, 0.665],
    [-0.5, 0.335],
    [-0.5, -0.335],
    [0.0, -0.665],
    [0.5, -0.335],
];

const OUTSIDE: V = [0.85, 0.32, 0.12];
/// The inside only sees more copper, so it is a deeper colour.
const INSIDE: V = [0.62, 0.15, 0.02];

/// Where a tumbler stands: the middle of its base, and the ways of its own
/// x, up and z.
#[derive(Clone, Copy)]
pub struct Place {
    pub base: V,
    pub x: V,
    pub up: V,
    pub z: V,
}

impl Place {
    fn way(&self, [x, y, z]: V) -> V {
        add(add(scale(self.x, x), scale(self.up, y)), scale(self.z, z))
    }

    fn at(&self, local: V) -> V {
        add(self.base, self.way(local))
    }
}

/// A number from 0 to 1 that is always the same for a mark.
fn chance(column: i32, row: i32) -> f32 {
    let mixed = (column.wrapping_mul(73_856_093) ^ row.wrapping_mul(19_349_663)) as u32;
    (mixed.wrapping_mul(2_654_435_761) >> 16) as f32 / 65535.0
}

/// The wall, seen from outside with `facing` 1 and from inside with -1. Each
/// mark is a six-sided facet of its own, so the edges between them are crisp.
fn wall(b: &mut Builder, place: &Place, facing: f32, color: V) {
    let inset = if facing > 0.0 { 0.0 } else { THICK };
    let floor = if facing > 0.0 { 0.0 } else { THICK };
    let lean = (LIP - BASE) / TALL;
    // A row past each end, so that the ends are filled out.
    for row in -1..=ROWS {
        // Every other row is set across by half a mark.
        let shift = if row % 2 == 0 { 0.0 } else { 0.5 };
        for column in 0..MARKS {
            let middle = [column as f32 + shift, row as f32 + 0.5];
            let chances = [chance(column, row), chance(row, column + 7)];
            let corner = |[du, dv]: [f32; 2]| {
                let up = (middle[1] + dv).clamp(0.0, ROWS as f32);
                let (sin, cos) = ((middle[0] + du) / MARKS as f32 * TAU).sin_cos();
                let height = floor + (TALL - floor) * up / ROWS as f32;
                let r = BASE + lean * height - inset;
                // A dish leans toward its middle, and no two blows fall quite
                // alike.
                let tilt = [
                    -du * 0.22 + (chances[0] - 0.5) * 0.16,
                    -(up - middle[1]) * 0.22 + (chances[1] - 0.5) * 0.16,
                ];
                let normal = add(
                    add(
                        scale([cos, -lean, sin], facing),
                        scale([-sin, 0.0, cos], tilt[0]),
                    ),
                    [0.0, tilt[1], 0.0],
                );
                (place.at([r * cos, height, r * sin]), place.way(normal))
            };
            for i in 0..SIDES.len() {
                let [from, to] = [SIDES[i], SIDES[(i + 1) % SIDES.len()]];
                let half = |p: [f32; 2]| p.map(|v| v / 2.0);
                let between = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
                // Each sector in four, to follow the curve of the cup.
                for triangle in [
                    [[0.0, 0.0], half(from), half(to)],
                    [half(from), from, between],
                    [half(to), between, to],
                    [half(from), between, half(to)],
                ] {
                    b.triangle(triangle.map(corner), stuff::COPPER, color);
                }
            }
        }
    }
}

/// A smooth band turned about the cup: from one radius and height to another,
/// with the way each end faces.
fn band(b: &mut Builder, place: &Place, ends: [([f32; 2], [f32; 2]); 2], color: V) {
    let point = |i: usize, ([r, h], [out, up]): ([f32; 2], [f32; 2])| {
        let (sin, cos) = (i as f32 / AROUND as f32 * TAU).sin_cos();
        (
            place.at([r * cos, h, r * sin]),
            place.way([out * cos, up, out * sin]),
        )
    };
    for i in 0..AROUND {
        let (a, c) = (point(i, ends[0]), point(i + 1, ends[1]));
        b.triangle([a, point(i + 1, ends[0]), c], stuff::COPPER, color);
        b.triangle([a, c, point(i, ends[1])], stuff::COPPER, color);
    }
}

/// One tumbler.
pub fn tumbler(b: &mut Builder, place: &Place) {
    wall(b, place, 1.0, OUTSIDE);
    wall(b, place, -1.0, INSIDE);
    // The rounded lip, over from outside to in.
    let (middle, half) = (LIP - THICK / 2.0, THICK / 2.0);
    let lip = |i: usize| {
        let (sin, cos) = (i as f32 / 6.0 * TAU / 2.0).sin_cos();
        ([middle + half * cos, TALL + half * sin], [cos, sin])
    };
    for i in 0..6 {
        band(b, place, [lip(i), lip(i + 1)], OUTSIDE);
    }
    // The base, under and in.
    for (r, h, up, color) in [(BASE, 0.0, -1.0, OUTSIDE), (BASE, THICK, 1.0, INSIDE)] {
        band(
            b,
            place,
            [([0.0, h], [0.0, up]), ([r, h], [0.0, up])],
            color,
        );
    }
}

/// Where the two stand on a table whose top is at `table`: one upright behind,
/// and one on its side in front with its mouth toward the front and left.
pub fn places(table: V) -> [Place; 2] {
    let standing = Place {
        base: add(table, [-0.22, 0.0, -0.6]),
        x: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        z: [0.0, 0.0, 1.0],
    };
    // It rests on its side, so the narrow end dips until it too touches.
    let (sin, cos) = {
        let slope = (LIP - BASE) / TALL;
        let sin = slope / slope.hypot(1.0);
        (sin, (1.0 - sin * sin).sqrt())
    };
    let [east, south] = [-0.85_f32, 0.53].map(|v| v / 0.85_f32.hypot(0.53));
    let up = [east * cos, sin, south * cos];
    let x = [-south, 0.0, east];
    let z = [east * -sin, cos, south * -sin];
    let mouth = add(table, [-0.05, LIP * cos, 0.12]);
    let lying = Place {
        base: add(mouth, scale(up, -TALL)),
        x,
        up,
        z,
    };
    [standing, lying]
}

pub fn pair(b: &mut Builder, table: V) {
    for place in places(table) {
        tumbler(b, &place);
    }
}

#[cfg(test)]
mod tests {
    use super::{TALL, pair, places};
    use crate::shapes::{Builder, dot, sub};

    #[test]
    fn the_cups_rest_on_the_table() {
        let mut b = Builder::default();
        pair(&mut b, [0.0; 3]);
        assert!(!b.solid.is_empty() && b.glass.is_empty());
        let lowest = b
            .solid
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MAX, f32::min);
        assert!(lowest.abs() < 0.01, "{lowest}");
    }

    #[test]
    fn no_mark_reaches_past_the_ends() {
        let [standing, _] = places([0.0; 3]);
        let mut b = Builder::default();
        super::tumbler(&mut b, &standing);
        for vertex in &b.solid {
            let height = sub(vertex.position, standing.base)[1];
            assert!(height > -0.001 && height < TALL + 0.01, "{height}");
        }
    }

    #[test]
    fn each_place_is_square() {
        for place in places([0.0; 3]) {
            for (a, b) in [(place.x, place.up), (place.up, place.z), (place.z, place.x)] {
                assert!(dot(a, b).abs() < 1.0e-5);
            }
            for way in [place.x, place.up, place.z] {
                assert!((dot(way, way) - 1.0).abs() < 1.0e-5);
            }
        }
    }
}
