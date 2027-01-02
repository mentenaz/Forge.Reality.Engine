// SPDX-License-Identifier: GPL-3.0-or-later
//! One photo of two copper tumblers painted onto 3D cups, to look round.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example cup_photo -- <cups.png>`
//!
//! The photo is not part of this repository, and the places of the cups were
//! solved for that one photo, 1500 by 1471. `cup_auto` finds a single cup by
//! itself. It opens as the camera saw it. Drag to turn, scroll to come nearer,
//! R to go back, Esc to close.

#[allow(dead_code)]
mod projection;
mod window;

use anyhow::Context as _;
use projection::Cup;

const PHOTO: [u32; 2] = [1500, 1471];

/// The standing cup, then the one on its side, as solved from the photo.
pub fn cups() -> [Cup; 2] {
    [
        Cup::new(
            [-0.2209, 0.503, -3.4063],
            [-0.02587, -0.95224, -0.30426],
            1.0,
            0.2342,
            0.9992,
        ),
        // A photo cannot tell size from distance, so this one is brought near
        // enough to stand in front without passing through the other.
        Cup::new(
            [-0.1492, -0.1869, -2.9993],
            [0.77678, -0.05705, -0.62718],
            0.78,
            0.2352,
            0.9754,
        ),
    ]
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .context("give the photo: -- <cups.png>")?;
    let mut photo = window::photo(&path)?;
    anyhow::ensure!(
        photo.size == PHOTO,
        "the cups were placed for a {}x{} photo, and this is {}x{}; try cup_auto",
        PHOTO[0],
        PHOTO[1],
        photo.size[0],
        photo.size[1]
    );
    // The white behind the cups is nothing to paint with.
    for pixel in photo.rgba.as_chunks_mut::<4>().0 {
        if pixel[2] >= 232 {
            pixel[3] = 0;
        }
    }
    window::run(&photo, cups().to_vec(), Vec::new(), None)
}

#[cfg(test)]
mod tests {
    use super::{PHOTO, cups};
    use crate::projection::{Photo, atlas, mesh, project};

    #[test]
    fn the_standing_rim_falls_where_the_photo_has_it() {
        let cup = cups()[0];
        let rim: Vec<[f32; 2]> = (0..360)
            .map(|i| project(cup.point((i as f32).to_radians(), 0.0, 0.0).0, PHOTO))
            .collect();
        let least = |k: usize| rim.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
        let most = |k: usize| rim.iter().map(|p| p[k]).fold(f32::MIN, f32::max);
        for (found, marked) in [
            (least(0), 5.0),
            (most(0), 908.0),
            (least(1), 3.0),
            (most(1), 153.0),
        ] {
            assert!((found - marked).abs() < 10.0, "{found} for {marked}");
        }
    }

    #[test]
    fn a_cup_hides_what_is_behind_it() {
        let [standing, lying] = cups();
        let (front, _) = lying.point(0.0, 0.5, 0.0);
        assert!(lying.hides(front.map(|v| v * 1.8)));
        assert!(!standing.hides(standing.mouth.map(|v| v * 0.5)));
    }

    #[test]
    fn the_mesh_is_whole() {
        let corners = mesh(&cups());
        assert!(!corners.is_empty() && corners.len() % 3 == 0);
        assert!(corners.iter().all(|v| {
            v.position.iter().all(|p| p.is_finite()) && v.uv.iter().all(|t| (0.0..=1.0).contains(t))
        }));
    }

    #[test]
    fn a_plain_cup_has_a_material_and_a_grained_one_has_none() {
        let one = [cups()[0]];
        let photo = |colour: fn(usize) -> u8| Photo {
            size: PHOTO,
            rgba: (0..(PHOTO[0] * PHOTO[1]) as usize)
                .flat_map(|i| [colour(i), colour(i), colour(i), 255])
                .collect(),
        };
        let (_, plain) = atlas(&photo(|_| 188), &one);
        let Some([outside, inside]) = plain else {
            panic!("no material");
        };
        // 188 on the screen is about half the light.
        for shade in outside.iter().chain(&inside) {
            assert!((shade[1] - 0.5).abs() < 0.01, "{shade:?}");
        }
        let checked = |i: usize| {
            let (x, y) = (i % PHOTO[0] as usize, i / PHOTO[0] as usize);
            if (x / 6 + y / 6) % 2 == 0 { 40 } else { 220 }
        };
        assert!(atlas(&photo(checked), &one).1.is_none());
    }
}
