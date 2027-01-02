// SPDX-License-Identifier: GPL-3.0-or-later
//! The garden round the cottage, and a few pot plants indoors: which of the
//! plant study's plants stand where. The path to the front door is kept clear.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::planting::{Batch, Stand};
use crate::plants::Plants;

/// The top of the floorboards, which the pots indoors stand on.
const BOARDS: f32 = 0.03;

/// One plant in its place: its kind, where as x and z, how it is turned and how
/// large it is.
struct Planted {
    name: &'static str,
    at: [f32; 2],
    turn: f32,
    size: f32,
}

/// A number from 0 to 1, the same every time for the same thing.
fn chance(n: usize) -> f32 {
    let x = (n as u32)
        .wrapping_mul(0x9e37_79b9)
        .rotate_left(13)
        .wrapping_mul(0x5bd1_e995);
    (x >> 16) as f32 / 65_535.0
}

fn layout() -> Vec<Planted> {
    let mut all: Vec<Planted> = Vec::new();
    // The hedge round it all, open where the path leaves. Its pieces are kept
    // square to the boundary.
    let mut edge = |at: [f32; 2], turn: f32| {
        let n = all.len();
        all.push(Planted {
            name: "hedge",
            at,
            turn,
            size: 0.96 + 0.1 * chance(n),
        });
    };
    for i in 0..5 {
        let x = 1.9 + 1.05 * i as f32;
        edge([-x, 6.3], 0.0);
        edge([x, 6.3], 0.0);
    }
    for i in 0..12 {
        let z = -5.6 + 1.05 * i as f32;
        edge([-6.5, z], FRAC_PI_2);
        edge([6.5, z], FRAC_PI_2);
    }
    for i in 0..12 {
        edge([-5.8 + 1.05 * i as f32, -5.9], PI);
    }

    // Turned and sized a little differently each time, so that no two look
    // alike.
    let mut put = |name, at: [f32; 2]| {
        let n = all.len();
        all.push(Planted {
            name,
            at,
            turn: chance(n) * 2.0 * PI,
            size: 0.88 + 0.26 * chance(n + 500),
        });
    };

    // Under the front windows and beside the door.
    for side in [-1.0, 1.0] {
        put("box ball", [side * 1.02, 2.55]);
        put("lavender", [side * 1.7, 2.6]);
        put("lavender", [side * 2.25, 2.62]);
        put("azalea", [side * 2.95, 2.65]);
    }
    // Borders along the path.
    let border = ["tulips", "daisies", "lavender", "daisies", "tulips"];
    for (i, name) in border.into_iter().enumerate() {
        let z = 3.3 + 0.6 * i as f32;
        put(name, [-1.12, z]);
        put(border[4 - i], [1.12, z]);
    }
    // The front lawns.
    for (name, at) in [
        ("red maple", [-4.2, 4.1]),
        ("hydrangea", [-2.9, 5.0]),
        ("golden shrub", [-5.1, 2.3]),
        ("tulips", [-3.3, 3.6]),
        ("daisies", [-2.4, 4.0]),
        ("rose bush", [3.1, 4.4]),
        ("rose bush", [4.3, 5.1]),
        ("sunflowers", [4.9, 3.1]),
        ("daisies", [2.5, 5.2]),
        ("ornamental grass", [5.9, 2.2]),
    ] {
        put(name, at);
    }
    // Down the sides.
    for (name, at) in [
        ("conifer", [-6.05, -0.6]),
        ("berry bush", [-6.0, 0.9]),
        ("holly", [-4.8, -2.6]),
        ("foxgloves", [-4.1, -2.35]),
        ("hydrangea", [6.05, 0.5]),
        ("conifer", [5.9, -2.6]),
        ("golden shrub", [4.3, -3.1]),
        ("ornamental grass", [-3.9, -3.5]),
    ] {
        put(name, at);
    }
    // The back border.
    let back = [
        "foxgloves",
        "hydrangea",
        "sunflowers",
        "rose bush",
        "foxgloves",
        "berry bush",
        "azalea",
        "foxgloves",
        "holly",
    ];
    for (i, name) in back.into_iter().enumerate() {
        put(name, [-4.4 + 1.1 * i as f32, -4.9]);
    }
    // Pots outside the back doors.
    for (name, at) in [
        ("geranium", [-1.1, -2.55]),
        ("aloe", [-1.55, -2.6]),
        ("succulent", [-1.3, -3.0]),
        ("geranium", [1.1, -2.55]),
        ("cactus", [1.55, -2.6]),
        ("spider plant", [1.3, -3.0]),
    ] {
        put(name, at);
    }

    // Indoors, in the corners left free.
    for (name, at) in [
        ("Swiss cheese plant", [2.12, 1.42]),
        ("fern", [-2.18, 1.45]),
        ("rubber plant", [0.95, 1.55]),
        ("snake plant", [0.95, -1.62]),
    ] {
        put(name, at);
    }
    all
}

fn indoors([x, z]: [f32; 2]) -> bool {
    x.abs() < 2.6 && z.abs() < 1.9
}

/// Whether the kitchen or the bathroom is built over a place.
fn built_on_wing([x, z]: [f32; 2]) -> bool {
    x.abs() < 5.53 && z.abs() < 1.84
}

const LAWN: &str = "lawn grass";

/// Tufts of grass thickly inside the hedge and more thinly beyond it, none on
/// the path or under the house.
fn lawn() -> Vec<Stand> {
    let mut all = Vec::new();
    let inside = |x: f32, z: f32| x.abs() < 6.5 && (-5.9..6.3).contains(&z);
    for (apart, size, near) in [(0.13_f32, 1.0, true), (0.24, 1.5, false)] {
        let steps = (20.0 / apart) as usize;
        for i in 0..steps * steps {
            // Shaken off the lines of the grid.
            let x = -10.0 + ((i % steps) as f32 + chance(i)) * apart;
            let z = -10.0 + ((i / steps) as f32 + chance(i + 77_777)) * apart;
            let built_on = (x.abs() < 2.93 && z.abs() < 2.22) || built_on_wing([x, z]);
            let path = x.abs() < 0.8 && z > 0.0;
            if inside(x, z) != near || built_on || path {
                continue;
            }
            all.push(Stand {
                place: [x, 0.0, z],
                turn: chance(i + 31) * 2.0 * PI,
                size: size * (0.8 + 0.4 * chance(i + 99)),
            });
        }
    }
    all
}

/// Which of the batches is the lawn.
pub fn lawn_batch(plants: &Plants) -> Option<usize> {
    plants.species.iter().position(|s| s.name == LAWN)
}

/// Every plant of the garden, gathered by kind.
pub fn batches(plants: &Plants) -> Vec<Batch> {
    let layout = layout();
    plants
        .species
        .iter()
        .map(|species| {
            if species.name == LAWN {
                return (species.corners.clone(), lawn());
            }
            let stands = layout
                .iter()
                .filter(|p| p.name == species.name)
                .map(|p| Stand {
                    place: [p.at[0], if indoors(p.at) { BOARDS } else { 0.0 }, p.at[1]],
                    turn: p.turn,
                    size: p.size,
                })
                .collect();
            (species.corners.clone(), stands)
        })
        .collect()
}

/// What the plants put in a walker's way, each as its middle and half its size.
pub fn solids(plants: &Plants) -> Vec<[f32; 4]> {
    layout()
        .iter()
        .filter_map(|p| {
            if p.name == "hedge" {
                let across = p.turn.sin().abs() > 0.5;
                let [w, d] = if across { [0.2, 0.55] } else { [0.55, 0.2] };
                return Some([p.at[0], p.at[1], w, d]);
            }
            let species = plants.species.iter().find(|s| s.name == p.name)?;
            // Leaves give way; only the middle of a plant stops one.
            let half = (species.radius * p.size * 0.55).min(0.3);
            Some([p.at[0], p.at[1], half, half])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{batches, lawn, layout, solids};
    use crate::plants;

    #[test]
    fn every_plant_named_is_grown_and_stood() {
        let grown = plants::build();
        let stood: usize = batches(&grown).iter().map(|(_, stands)| stands.len()).sum();
        assert_eq!(stood, layout().len() + lawn().len());
    }

    #[test]
    fn no_grass_grows_on_the_path_or_indoors() {
        for stand in lawn() {
            let [x, _, z] = stand.place;
            assert!(x.abs() >= 0.8 || z <= 0.0);
            assert!(x.abs() >= 2.9 || z.abs() >= 2.2);
        }
    }

    #[test]
    fn the_path_to_the_front_door_is_clear() {
        for [x, z, w, _] in solids(&plants::build()) {
            assert!(z < 2.2 || x.abs() - w > 0.6, "something at {x}, {z}");
        }
    }
}
