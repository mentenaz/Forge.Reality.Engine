// SPDX-License-Identifier: GPL-3.0-or-later
//! The mug the engine drafted from a photo (see the `mug` example), stood in
//! the cottage. The draft's shape is used as it is; its size, glaze, drink and
//! which way it is turned are chosen here.

use crate::mug::mug;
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

/// Stands a mug of `drink` with the middle of its base at `at` and its handle
/// toward +x turned by `turn`. Without a glaze it keeps the photo's colour.
pub fn stand(b: &mut Builder, at: V, turn: f32, glaze: Option<V>, drink: Drink) {
    let mug = mug();
    let size = MOUTH / mug.profile[0];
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
    for i in 0..ROUND {
        let [a, c] = [round(i, 0.78), round(i + 1, 0.78)];
        let [d, e] = [round(i, 1.0), round(i + 1, 1.0)];
        let tri = |b: &mut Builder, corners: [V; 3], color: V| {
            b.triangle(corners.map(|p| (p, flat)), stuff::SHINY, color);
        };
        tri(b, [placed(middle), a, c], drink.middle);
        tri(b, [a, d, e], drink.edge);
        tri(b, [a, e, c], drink.edge);
    }
    for triangle in mug.mesh().as_chunks::<3>().0 {
        let inside = usize::from(triangle[0].normal[3] > 0.5);
        let corners = std::array::from_fn(|i| {
            let [x, y, z, _] = triangle[i].normal;
            (placed(triangle[i].position), turned([x, y, z]))
        });
        b.triangle(corners, stuff::ENAMEL, colors[inside]);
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
        // The drink lies level, below the rim.
        let drink: Vec<_> = b.solid.iter().filter(|v| v.look == stuff::SHINY).collect();
        assert!(!drink.is_empty());
        let level = drink[0].position[1];
        assert!(drink.iter().all(|v| (v.position[1] - level).abs() < 1.0e-4));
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
