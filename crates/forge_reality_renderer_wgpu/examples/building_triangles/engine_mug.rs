// SPDX-License-Identifier: GPL-3.0-or-later
//! The mug the engine drafted from a photo (see the `mug` example), stood in
//! the cottage. The draft's shape is used as it is; its size, glaze, drink and
//! which way it is turned are chosen here.

use crate::mug::mug;
use crate::shape::Mug;
use crate::shapes::{Builder, V, add, cross, dot, scale, stuff, sub, unit};

/// The radius of its mouth in the cottage, in metres.
const MOUTH: f32 = 0.042;

/// What a mug holds: the colour in the middle, and the ring round it, as the
/// crema of a coffee or the light at the edge of tea.
#[derive(Clone, Copy)]
pub struct Drink {
    pub middle: V,
    pub edge: V,
}

pub const COFFEE: Drink = Drink {
    middle: [0.045, 0.018, 0.006],
    edge: [0.28, 0.14, 0.045],
};
pub const MILKY: Drink = Drink {
    middle: [0.62, 0.45, 0.25],
    edge: [0.28, 0.13, 0.045],
};
pub const TEA: Drink = Drink {
    middle: [0.23, 0.065, 0.008],
    edge: [0.4, 0.15, 0.02],
};
pub const CHOCOLATE: Drink = Drink {
    middle: [0.13, 0.05, 0.022],
    edge: [0.24, 0.12, 0.065],
};

/// How far down the drink stands, as a share of the mug's height: an eighth,
/// which is also the third of the draft's rings.
const FILL: usize = 2;

/// Where the bubbles are: turns round the mug, how far out, and how big, both
/// as shares of the drink's radius.
const BUBBLES: [(f32, f32, f32); 9] = [
    (0.02, 0.86, 0.083),
    (0.055, 0.9, 0.048),
    (0.09, 0.84, 0.036),
    (0.31, 0.89, 0.06),
    (0.345, 0.85, 0.033),
    (0.58, 0.91, 0.042),
    (0.74, 0.87, 0.068),
    (0.77, 0.91, 0.036),
    (0.8, 0.82, 0.027),
];

/// How much the draft is shrunk to stand in the cottage.
fn size(mug: &Mug) -> f32 {
    MOUTH / mug.profile[0]
}

/// Stands a mug of `drink` with the middle of its base at `at` and its handle
/// toward +x turned by `turn`. Without a glaze it keeps the photo's colour.
pub fn stand(b: &mut Builder, at: V, turn: f32, glaze: Option<V>, drink: Drink) {
    let mug = mug();
    let size = size(&mug);
    // The draft is as the photo's camera saw it: its own right, up and front.
    let right = unit(sub([1.0, 0.0, 0.0], scale(mug.axis, mug.axis[0])));
    let up = scale(mug.axis, -1.0);
    let front = cross(mug.axis, right);
    let base = add(mug.mouth, scale(mug.axis, mug.height));
    let (sin, cos) = turn.sin_cos();
    let turned = |v: V| {
        let [x, y, z] = [dot(v, right), dot(v, up), dot(v, front)];
        [x * cos - z * sin, y, x * sin + z * cos]
    };
    let placed = |p: V| add(at, scale(turned(sub(p, base)), size));
    // The photo's colour, without its light: the cottage has its own.
    let colors: [V; 2] = std::array::from_fn(|side| {
        let shades = &mug.material[side];
        glaze.unwrap_or_else(|| {
            std::array::from_fn(|k| {
                shades.iter().map(|shade| shade[k]).sum::<f32>() / shades.len() as f32
            })
        })
    });
    // The drink: a disc reaching just into the wall, ringed by its edge.
    const ROUND: usize = 48;
    let down = mug.height * FILL as f32 / (mug.profile.len() - 1) as f32;
    let middle = add(mug.mouth, scale(mug.axis, down));
    let radius = mug.profile[FILL] - mug.wall * 0.7;
    let round = |i: usize, share: f32| {
        let (sin, cos) = (i as f32 / ROUND as f32 * std::f32::consts::TAU).sin_cos();
        let out = add(scale(right, cos), scale(front, sin));
        placed(add(middle, scale(out, radius * share)))
    };
    let flat = turned(up);
    // Out from the middle, the colour passing softly into the edge's, and a
    // dark line where it wets the wall.
    let mixed = |share: f32| -> V {
        std::array::from_fn(|k| drink.middle[k] + (drink.edge[k] - drink.middle[k]) * share)
    };
    let rings = [
        (0.0, mixed(0.0)),
        (0.45, mixed(0.04)),
        (0.68, mixed(0.22)),
        (0.84, mixed(0.65)),
        (0.94, mixed(1.0)),
        (1.0, mixed(1.0).map(|v| v * 0.55)),
    ];
    for pair in rings.windows(2) {
        let [(near, inner), (far, outer)] = [pair[0], pair[1]];
        for i in 0..ROUND {
            let [a, c] = [round(i, near), round(i + 1, near)];
            let [d, e] = [round(i, far), round(i + 1, far)];
            let mut tri = |corners: [(V, V); 3]| {
                let [p, q, r] = corners;
                b.shaded([p, q, r], flat, stuff::LIQUID);
            };
            if near > 0.0 {
                tri([(a, inner), (d, outer), (e, outer)]);
                tri([(a, inner), (e, outer), (c, inner)]);
            } else {
                tri([(a, inner), (d, outer), (e, outer)]);
            }
        }
    }
    // Small bubbles gathered by the wall, each a low dome.
    let froth = mixed(1.0).map(|v| (v * 1.7 + 0.04).min(0.85));
    for (turn, share, bubble) in BUBBLES {
        let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
        let out = add(scale(right, cos), scale(front, sin));
        let centre = placed(add(middle, scale(out, radius * share)));
        let wide = radius * bubble * size;
        const SIDES: usize = 20;
        let dome = |i: usize| {
            let (sin, cos) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            let way = [cos, 0.0, sin];
            (
                add(centre, scale(way, wide)),
                unit(add(way, [0.0, 0.5, 0.0])),
            )
        };
        let top = (add(centre, [0.0, wide * 0.6, 0.0]), flat);
        for i in 0..SIDES {
            b.triangle([top, dome(i), dome(i + 1)], stuff::LIQUID, froth);
        }
    }
    for triangle in mug.mesh().as_chunks::<3>().0 {
        let inside = usize::from(triangle[0].normal[3] > 0.5);
        let corners = std::array::from_fn(|i| {
            let [x, y, z, _] = triangle[i].normal;
            (placed(triangle[i].position), turned([x, y, z]))
        });
        // The mesh is wound rightly; round the handle's joins its shading leans
        // too far to show which side of a face is the front.
        b.wound(corners, stuff::ENAMEL, colors[inside]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drafted_mug_stands_where_it_is_put() {
        let mut b = Builder {
            solid: Vec::new(),
            glass: Vec::new(),
            frame: None,
            part: 0,
        };
        stand(&mut b, [1.0, 2.0, 3.0], 0.0, None, COFFEE);
        assert!(!b.solid.is_empty());
        // Every face of the mug is left wound as its mesh has it. The builder
        // leaves out faces of no size, so they are left out here too.
        let mug = mug();
        let mesh = mug.mesh();
        let turned = |p: [V; 3]| cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let least = 1.0e-14 / size(&mug).powi(4);
        let faces = mesh.as_chunks::<3>().0.iter().filter(|face| {
            let across = turned(std::array::from_fn(|i| face[i].position));
            dot(across, across) >= least
        });
        let enamel: Vec<_> = b.solid.iter().filter(|v| v.look == stuff::ENAMEL).collect();
        assert_eq!(enamel.len(), faces.clone().count() * 3);
        for (face, built) in faces.zip(enamel.as_chunks::<3>().0) {
            let leaning = |across: V, n: V| dot(unit(across), n);
            let [x, y, z, _] = face[0].normal;
            let before = leaning(turned(std::array::from_fn(|i| face[i].position)), [x, y, z]);
            let after = leaning(
                turned(std::array::from_fn(|i| built[i].position)),
                built[0].normal,
            );
            assert!((before - after).abs() < 0.05, "{before} {after}");
        }
        // The drink lies level, below the rim.
        let drink: Vec<_> = b.solid.iter().filter(|v| v.look == stuff::LIQUID).collect();
        assert!(!drink.is_empty());
        let level = drink[0].position[1];
        // Level but for the bubbles, which stand barely proud of it.
        assert!(drink.iter().all(|v| (v.position[1] - level).abs() < 2.0e-3));
        assert!(level > 2.05 && level < 2.1, "{level}");
        let ends = |k: usize| {
            let values = b.solid.iter().map(|v| v.position[k]);
            [
                values.clone().fold(f32::MAX, f32::min),
                values.fold(f32::MIN, f32::max),
            ]
        };
        let [low, high] = ends(1);
        assert!((low - 2.0).abs() < 0.01, "{low}");
        assert!(high - low > 0.07 && high - low < 0.13, "{high}");
        // The handle reaches further to the right than the mug to the left.
        let [left, right] = ends(0);
        assert!(right - 1.0 > 1.0 - left);
    }
}
