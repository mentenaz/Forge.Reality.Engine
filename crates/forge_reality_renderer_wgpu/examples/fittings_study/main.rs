// SPDX-License-Identifier: GPL-3.0-or-later
//! A study of what else a kitchen and dining room hold: table and chairs,
//! dressers, basins, ovens and electrical things, built of triangles.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example fittings_study`
//!
//! The keys 1 to 6 show a set each. N changes day to lamplight. Drag to look
//! round, right-drag to move the sun, scroll to come nearer. H hides the list
//! of keys, R starts again.

#[allow(dead_code)]
#[path = "../building_triangles/legend.rs"]
mod legend;
#[allow(dead_code)]
#[path = "../kitchen_study/pieces.rs"]
mod pieces;
mod sets;
#[allow(dead_code)]
#[path = "../building_triangles/shapes.rs"]
mod shapes;
#[path = "../kitchen_study/viewer.rs"]
mod viewer;

use shapes::{Builder, Frame, Vertex, stuff};
use viewer::{Subject, View};

// The corner of the cottage's kitchen, which the shader knows as indoors: the
// back wall's face, and from one end to the other.
const WALL: f32 = -1.5;
const LEFT: f32 = 2.844;
const END: f32 = 5.194;
const MIDDLE: f32 = (LEFT + END) / 2.0;

const VIEWS: &[View] = &[
    View {
        name: "table and chairs",
        target: [MIDDLE, 0.75, -0.2],
        distance: 4.6,
        eye: [0.5, 0.5],
    },
    View {
        name: "dresser and sideboard",
        target: [MIDDLE, 1.15, -1.3],
        distance: 4.6,
        eye: [0.25, 0.2],
    },
    View {
        name: "basins",
        target: [MIDDLE, 0.9, -1.25],
        distance: 4.4,
        eye: [0.3, 0.4],
    },
    View {
        name: "ovens and hobs",
        target: [MIDDLE, 1.1, -1.2],
        distance: 4.8,
        eye: [0.3, 0.25],
    },
    View {
        name: "fridge and washing",
        target: [MIDDLE, 1.0, -1.1],
        distance: 4.6,
        eye: [0.35, 0.22],
    },
    View {
        name: "small electrics",
        target: [MIDDLE, 1.25, -1.3],
        distance: 4.4,
        eye: [0.22, 0.2],
    },
];

const KEYS: &[[&str; 2]] = &[
    ["1", "table and chairs"],
    ["2", "dresser, sideboard"],
    ["3", "basins"],
    ["4", "ovens and hobs"],
    ["5", "fridge and washing"],
    ["6", "small electrics"],
    ["N", "day or lamplight"],
    ["Drag", "look round"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["R", "start again"],
    ["H", "hide this"],
];

/// The wall, the floor and the set before them.
fn scene(view: usize) -> Vec<Vertex> {
    let mut b = Builder::default();
    b.block(
        [MIDDLE, 1.3, WALL - 0.125],
        [(END - LEFT) / 2.0, 1.3, 0.125],
        0.0,
        stuff::WALL,
        [1.0; 3],
    );
    b.block(
        [MIDDLE, 0.015, 0.0],
        [(END - LEFT) / 2.0, 0.015, -WALL],
        0.0,
        stuff::BOARDS,
        [1.0; 3],
    );
    b.frame = Some(Frame::WORLD.turned([MIDDLE, 0.03, WALL], 0.0));
    match view {
        0 => sets::dining(&mut b, 1.3),
        1 => sets::dressers(&mut b),
        2 => sets::basins(&mut b),
        3 => sets::ovens(&mut b),
        4 => sets::machines(&mut b),
        _ => sets::electrics(&mut b),
    }
    b.solid
}

fn main() -> anyhow::Result<()> {
    viewer::run(Subject {
        title: "Fittings study",
        views: VIEWS,
        keys: KEYS,
        scene,
    })
}
