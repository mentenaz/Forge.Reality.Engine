// SPDX-License-Identifier: GPL-3.0-or-later
//! A big house on its plot, built of triangles: three bedrooms, a washroom, a
//! kitchen with its appliances, a lounge, a dining room and a garage, with a
//! porch, a walk through the garden to a pool, lamps out of doors, and a fence
//! with gates round it all.
//!
//! ```text
//! cargo run --release -p forge-reality-renderer-wgpu --example big_house
//! ```
//!
//! Drag looks round and `WASD` moves what is looked at; `Tab` walks. `H` lists
//! the other keys.

#[allow(dead_code)]
#[path = "../bathroom_study/bathroom.rs"]
mod bathroom;
mod flames;
mod furniture;
mod garden;
mod house;
mod keys;
#[allow(dead_code)]
#[path = "../building_triangles/legend.rs"]
mod legend;
mod outdoors;
#[allow(dead_code)]
#[path = "../kitchen_study/pieces.rs"]
mod pieces;
mod plan;
#[allow(dead_code)]
#[path = "../plant_study/planting.rs"]
mod planting;
#[allow(dead_code)]
#[path = "../plant_study/plants.rs"]
mod plants;
#[allow(dead_code)]
#[path = "../fittings_study/sets.rs"]
mod sets;
mod shader;
#[allow(dead_code)]
#[path = "../building_triangles/shapes.rs"]
mod shapes;
mod street;
#[allow(dead_code)]
#[path = "../roof_study/tiles.rs"]
mod tiles;
#[allow(dead_code)]
#[path = "../roof_study/tiling.rs"]
mod tiling;
mod view;
#[path = "../building_triangles/walk.rs"]
mod walk;
mod water;

use winit::event_loop::{ControlFlow, EventLoop};

fn main() -> anyhow::Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = view::App::default();
    event_loop.run_app(&mut app)?;
    app.failed.map_or(Ok(()), Err)
}
