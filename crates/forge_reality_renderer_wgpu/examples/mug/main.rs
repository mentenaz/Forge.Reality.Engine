// SPDX-License-Identifier: GPL-3.0-or-later
//! A mug made from a draft that `cup_auto` wrote from a photo, with
//! refinements of its own. No photo is needed to run it.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example mug`
//!
//! Drag to turn, scroll to come nearer, R to go back, Esc to close. Change
//! `mug.rs` to refine it. To make the draft again from a photo:
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example cup_auto -- <photo> --write crates/forge_reality_renderer_wgpu/examples/mug/mug_draft.rs`

mod mug;
mod mug_draft;
#[allow(dead_code)]
#[path = "../cup_photo/projection.rs"]
mod projection;
mod shape;
#[allow(dead_code)]
#[path = "../cup_photo/window.rs"]
mod window;

use projection::SIDE;
use window::{Scene, Stand};

fn main() -> anyhow::Result<()> {
    let mug = mug::mug();
    let size = mug.picture;
    window::show(Scene {
        title: "Mug - drag to turn, R to go back",
        stand: Stand {
            pivot: std::array::from_fn(|k| mug.mouth[k] + mug.axis[k] * mug.height / 2.0),
            upright: mug.axis.map(|v| -v),
            size,
        },
        material: Some(mug.material),
        columns: 1,
        mesh: mug.mesh(),
        // There is no photo and nothing painted from one.
        atlas: vec![0; SIDE * SIDE * 8],
        photo: vec![0; (size[0] * size[1] * 4) as usize],
        has_photo: false,
        painted: true,
        steam: None,
        shine: mug.shine,
    })
}

#[cfg(test)]
mod tests {
    use super::mug::mug;

    #[test]
    fn the_mug_is_whole_and_keeps_its_size() {
        let mug = mug();
        let mesh = mug.mesh();
        assert!(!mesh.is_empty() && mesh.len() % 3 == 0);
        for corner in &mesh {
            assert!(corner.position.iter().all(|p| p.is_finite()));
            let long: f32 = corner.normal[..3].iter().map(|n| n * n).sum();
            assert!((long - 1.0).abs() < 1.0e-3, "{:?}", corner.normal);
            // Nothing reaches below the base but the handle's thickness.
            let down: f32 = (0..3)
                .map(|k| (corner.position[k] - mug.mouth[k]) * mug.axis[k])
                .sum();
            assert!(down > -0.1 && down < mug.height + 0.01, "{down}");
        }
    }
}
