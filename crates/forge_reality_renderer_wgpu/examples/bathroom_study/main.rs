// SPDX-License-Identifier: GPL-3.0-or-later
//! A study of a bathroom built of triangles: a roll-top bath, a basin and
//! mirror, a toilet, a towel rail and what goes with them.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example bathroom_study`
//!
//! 1 shows the whole room, 2 the bath, 3 the basin and mirror, 4 the toilet
//! and towels. N changes day to lamplight. Drag to look round, right-drag to
//! move the sun, scroll to come nearer. H hides the list of keys, R starts
//! again.

mod bathroom;
#[allow(dead_code)]
#[path = "../building_triangles/legend.rs"]
mod legend;
#[allow(dead_code)]
#[path = "../kitchen_study/pieces.rs"]
mod pieces;
#[allow(dead_code)]
#[path = "../building_triangles/shapes.rs"]
mod shapes;
#[path = "../kitchen_study/viewer.rs"]
mod viewer;

use shapes::Vertex;
use viewer::{Subject, View};

/// What the keys from 1 to 4 show.
const VIEWS: &[View] = &[
    View {
        name: "bathroom",
        target: [0.1, 0.75, -1.4],
        distance: 6.2,
        eye: [0.25, 0.36],
    },
    View {
        name: "bath",
        target: [-0.95, 0.55, -1.4],
        distance: 3.0,
        eye: [0.4, 0.55],
    },
    View {
        name: "basin and mirror",
        target: [0.5, 1.1, -1.6],
        distance: 2.4,
        eye: [0.3, 0.3],
    },
    View {
        name: "toilet and towels",
        target: [1.65, 0.7, -1.5],
        distance: 3.0,
        eye: [-0.3, 0.42],
    },
];

const KEYS: &[[&str; 2]] = &[
    ["1", "whole room"],
    ["2", "bath"],
    ["3", "basin and mirror"],
    ["4", "toilet and towels"],
    ["N", "day or lamplight"],
    ["Drag", "look round"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["R", "start again"],
    ["H", "hide this"],
];

/// The room is the same in every view; only the eye moves.
fn scene(_: usize) -> Vec<Vertex> {
    bathroom::room()
}

fn main() -> anyhow::Result<()> {
    viewer::run(Subject {
        title: "Bathroom study",
        views: VIEWS,
        keys: KEYS,
        scene,
    })
}
