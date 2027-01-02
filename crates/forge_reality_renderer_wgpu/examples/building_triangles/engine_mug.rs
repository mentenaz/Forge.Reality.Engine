// SPDX-License-Identifier: GPL-3.0-or-later
//! The mug the engine drafted from a photo (see the `mug` example), stood in
//! the cottage. The draft is used as it is; only its size is chosen here.

use crate::mug::mug;
use crate::shapes::{Builder, V, add, cross, dot, scale, stuff, sub, unit};

/// The radius of its mouth in the cottage, in metres.
const MOUTH: f32 = 0.042;

/// Stands it with the middle of its base at `at`, the handle toward +x.
pub fn stand(b: &mut Builder, at: V) {
    let mug = mug();
    let size = MOUTH / mug.profile[0];
    // The draft is as the photo's camera saw it: its own right, up and front.
    let right = unit(sub([1.0, 0.0, 0.0], scale(mug.axis, mug.axis[0])));
    let up = scale(mug.axis, -1.0);
    let front = cross(mug.axis, right);
    let base = add(mug.mouth, scale(mug.axis, mug.height));
    let turned = |v: V| [dot(v, right), dot(v, up), dot(v, front)];
    // The photo's colour, without its light: the cottage has its own.
    let colors: [V; 2] = std::array::from_fn(|side| {
        let shades = &mug.material[side];
        std::array::from_fn(|k| {
            shades.iter().map(|shade| shade[k]).sum::<f32>() / shades.len() as f32
        })
    });
    for triangle in mug.mesh().as_chunks::<3>().0 {
        let inside = usize::from(triangle[0].normal[3] > 0.5);
        let corners = std::array::from_fn(|i| {
            let [x, y, z, _] = triangle[i].normal;
            (
                add(at, scale(turned(sub(triangle[i].position, base)), size)),
                turned([x, y, z]),
            )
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
        stand(&mut b, [1.0, 2.0, 3.0]);
        assert!(!b.solid.is_empty());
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
