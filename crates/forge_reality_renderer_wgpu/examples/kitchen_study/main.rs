// SPDX-License-Identifier: GPL-3.0-or-later
//! A study of kitchen furniture, built of triangles: the cupboards and sink,
//! the range, and the shelves, as the cottage has them, seen close to.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example kitchen_study`
//!
//! 1 shows the cupboards and sink, 2 the range, 3 the worktop close to and 4
//! the shelves. N changes day to lamplight. Drag to look round, right-drag to
//! move the sun, scroll to come nearer. H hides the list of keys, R starts
//! again.

#[allow(dead_code)]
#[path = "../building_triangles/legend.rs"]
mod legend;
mod pieces;
#[allow(dead_code)]
#[path = "../building_triangles/shapes.rs"]
mod shapes;
mod viewer;

use shapes::{Builder, Frame, Vertex, stuff};
use viewer::{Subject, View};

// The corner of the cottage's kitchen the pieces stand in, which the shader
// knows as indoors: the back wall's face, and from one end to the other.
const WALL: f32 = -1.5;
const LEFT: f32 = 2.844;
const END: f32 = 5.194;
const WINDOW: f32 = 4.144;

/// What the keys from 1 to 4 show.
const VIEWS: &[View] = &[
    View {
        name: "cupboards and sink",
        target: [4.05, 0.92, -1.25],
        distance: 4.7,
        eye: [0.3, 0.3],
    },
    View {
        name: "range",
        target: [4.05, 1.05, -1.2],
        distance: 4.4,
        eye: [0.35, 0.26],
    },
    View {
        name: "worktop",
        target: [3.5, 0.98, -1.2],
        distance: 2.1,
        eye: [0.4, 0.45],
    },
    View {
        name: "shelves",
        target: [3.35, 1.62, -1.38],
        distance: 2.3,
        eye: [0.3, 0.12],
    },
];

const KEYS: &[[&str; 2]] = &[
    ["1", "cupboards and sink"],
    ["2", "range"],
    ["3", "worktop close"],
    ["4", "shelves close"],
    ["N", "day or lamplight"],
    ["Drag", "look round"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["R", "start again"],
    ["H", "hide this"],
];

/// The wall, the floor and what is shown before them.
fn scene(view: usize) -> Vec<Vertex> {
    let mut b = Builder::default();
    b.block(
        [(LEFT + END) / 2.0, 1.3, WALL - 0.125],
        [(END - LEFT) / 2.0, 1.3, 0.125],
        0.0,
        stuff::WALL,
        [1.0; 3],
    );
    b.block(
        [(LEFT + END) / 2.0, 0.015, 0.0],
        [(END - LEFT) / 2.0, 0.015, -WALL],
        0.0,
        stuff::BOARDS,
        [1.0; 3],
    );
    let stood = |x: f32| Some(Frame::WORLD.turned([x, 0.03, WALL], 0.0));
    if view == 1 {
        b.frame = stood(4.05);
        pieces::range(&mut b);
    } else {
        let (from, to) = (LEFT + 0.07, END - 0.012);
        let (middle, width) = ((from + to) / 2.0, to - from);
        b.frame = stood(middle);
        pieces::sink_run(&mut b, width, WINDOW - middle);
        pieces::worktop_things(&mut b, width);
        for (from, to) in [(LEFT + 0.09, WINDOW - 0.5), (WINDOW + 0.5, END - 0.03)] {
            b.frame = stood((from + to) / 2.0);
            pieces::shelves(&mut b, to - from);
        }
    }
    b.solid
}

fn main() -> anyhow::Result<()> {
    viewer::run(Subject {
        title: "Kitchen study",
        views: VIEWS,
        keys: KEYS,
        scene,
    })
}
