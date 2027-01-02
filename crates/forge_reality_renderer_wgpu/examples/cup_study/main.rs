// SPDX-License-Identifier: GPL-3.0-or-later
//! A study of two hammered copper tumblers, one standing and one on its side,
//! built of triangles.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example cup_study`
//!
//! The keys 1 to 3 change where they are seen from. N changes day to
//! lamplight. Drag to look round, right-drag to move the sun, scroll to come
//! nearer. H hides the list of keys, R starts again.

#[allow(dead_code)]
#[path = "../building_triangles/legend.rs"]
mod legend;
#[allow(dead_code)]
#[path = "../building_triangles/shapes.rs"]
mod shapes;
mod tumbler;
#[allow(dead_code)]
#[path = "../kitchen_study/viewer.rs"]
mod viewer;

use shapes::{Builder, Vertex, stuff};
use viewer::{Subject, View};

// A white corner where the shader knows it is indoors: the back wall's face,
// and from one end to the other.
const WALL: f32 = -1.5;
const LEFT: f32 = 2.844;
const END: f32 = 5.194;
const MIDDLE: f32 = (LEFT + END) / 2.0;

const VIEWS: &[View] = &[
    View {
        name: "both cups",
        target: [MIDDLE + 0.12, 0.6, -0.3],
        distance: 3.2,
        eye: [0.0, 0.22],
    },
    View {
        name: "the hammering",
        target: [MIDDLE + 0.25, 0.4, -0.15],
        distance: 1.2,
        eye: [0.15, 0.25],
    },
    View {
        name: "from above",
        target: [MIDDLE + 0.12, 0.35, -0.3],
        distance: 3.0,
        eye: [-0.3, 0.95],
    },
];

const KEYS: &[[&str; 2]] = &[
    ["1", "both cups"],
    ["2", "the hammering"],
    ["3", "from above"],
    ["N", "day or lamplight"],
    ["Drag", "look round"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["R", "start again"],
    ["H", "hide this"],
];

/// A white wall and table, and the two tumblers.
fn scene(_view: usize) -> Vec<Vertex> {
    let mut b = Builder::default();
    let white = [0.78, 0.77, 0.76];
    b.block(
        [MIDDLE, 2.5, WALL - 0.125],
        [4.0, 2.5, 0.125],
        0.0,
        stuff::PLAIN,
        white,
    );
    b.block(
        [MIDDLE, 0.015, 0.0],
        [4.0, 0.015, 4.0],
        0.0,
        stuff::PLAIN,
        white,
    );
    tumbler::pair(&mut b, [MIDDLE, 0.03, 0.0]);
    b.solid
}

fn main() -> anyhow::Result<()> {
    viewer::run(Subject {
        title: "Copper tumblers",
        views: VIEWS,
        keys: KEYS,
        scene,
    })
}
