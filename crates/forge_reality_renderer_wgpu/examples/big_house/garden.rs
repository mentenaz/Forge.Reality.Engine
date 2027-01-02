// SPDX-License-Identifier: GPL-3.0-or-later
//! Which of the plant study's plants stand where about the grounds. The walks,
//! the drive, the porch and the pool's deck are kept clear.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::plan::RISE;
use crate::planting::{Batch, Stand};
use crate::plants::Plants;

/// A number from 0 to 1, the same every time for the same thing.
fn chance(n: usize) -> f32 {
    let x = (n as u32)
        .wrapping_mul(0x9e37_79b9)
        .rotate_left(13)
        .wrapping_mul(0x5bd1_e995);
    (x >> 16) as f32 / 65_535.0
}

/// Each plant: its kind, where as x and z, how it is turned and how large.
fn layout() -> Vec<(&'static str, [f32; 2], f32, f32)> {
    let mut all = Vec::new();
    // Hedges inside the fence down the sides and along the back.
    for i in 0..24 {
        let z = -13.8 + 1.05 * i as f32;
        all.push(("hedge", [-14.45, z], FRAC_PI_2, 1.0));
        all.push(("hedge", [14.45, z], FRAC_PI_2, 1.0));
    }
    for i in 0..27 {
        all.push(("hedge", [-13.7 + 1.05 * i as f32, -14.45], PI, 1.0));
    }
    let mut put = |name, at: [f32; 2]| {
        let n = all.len();
        all.push((name, at, chance(n) * 2.0 * PI, 0.9 + 0.3 * chance(n + 500)));
    };
    // Borders either side of the walk to the front door.
    let border = [
        "tulips", "daisies", "lavender", "tulips", "daisies", "lavender", "azalea",
    ];
    for (i, name) in border.into_iter().enumerate() {
        let z = 7.9 + 0.55 * i as f32;
        put(name, [-2.7, z]);
        put(border[6 - i], [-0.3, z]);
    }
    // Before the windows.
    for x in [-10.3, -9.4, -8.5, -6.3, -5.6] {
        put("box ball", [x, 4.55]);
    }
    for x in [2.6, 3.4, 4.4, 5.4, 6.3] {
        put("lavender", [x, 4.5]);
    }
    for (name, at) in [
        // The front lawns.
        ("red maple", [-9.0, 9.6]),
        ("conifer", [-13.0, 10.3]),
        ("hydrangea", [-5.0, 10.4]),
        ("rose bush", [-6.4, 8.6]),
        ("golden shrub", [-11.6, 8.7]),
        ("ornamental grass", [-4.0, 9.0]),
        ("red maple", [4.0, 8.8]),
        ("sunflowers", [2.0, 10.8]),
        ("rose bush", [2.6, 8.3]),
        ("hydrangea", [5.6, 10.6]),
        ("golden shrub", [12.4, 9.4]),
        ("conifer", [13.3, 5.0]),
        // The sides.
        ("conifer", [13.0, -1.0]),
        ("berry bush", [12.6, -4.2]),
        ("holly", [-13.6, 4.5]),
        ("foxgloves", [-13.5, -4.8]),
        // Beyond the pool.
        ("red maple", [-10.5, -12.2]),
        ("red maple", [11.0, -11.0]),
        ("conifer", [-13.0, -13.0]),
        ("conifer", [13.0, -13.0]),
        ("hydrangea", [-8.4, -11.0]),
        ("hydrangea", [8.4, -9.4]),
        ("ornamental grass", [-7.6, -13.4]),
        ("ornamental grass", [7.6, -13.4]),
        ("rose bush", [10.0, -7.0]),
        ("azalea", [-9.6, -9.4]),
    ] {
        put(name, at);
    }
    for i in 0..7 {
        let name = ["foxgloves", "sunflowers", "berry bush"][i % 3];
        put(name, [-4.5 + 1.5 * i as f32, -13.9]);
    }
    // Pots on the porch and by the back door.
    for (name, at) in [
        ("geranium", [-2.75, 4.35]),
        ("geranium", [-0.25, 4.35]),
        ("aloe", [4.35, -6.3]),
    ] {
        put(name, at);
    }
    all
}

const LAWN: &str = "lawn grass";

/// Where no grass grows: the house, garage and porch, the walks, the drive and
/// the pool with its deck.
const BARE: [[f32; 4]; 11] = [
    [-0.9, 7.3, 6.45, 7.55],
    [-11.1, 11.1, -6.1, 4.1],
    [-5.1, 2.1, 4.0, 6.6],
    [-2.15, -0.85, 6.5, 12.0],
    [-12.0, -2.1, 6.45, 7.55],
    [-12.95, -11.85, -7.5, 7.55],
    [-12.95, -6.5, -8.35, -7.25],
    [4.7, 6.5, -7.3, -6.0],
    [7.25, 10.75, 4.0, 12.0],
    [-6.65, 6.65, -13.9, -6.9],
    [13.9, 15.0, -15.0, -14.9],
];

/// Tufts of grass all over the plot, inside its fence.
fn lawn() -> Vec<Stand> {
    const APART: f32 = 0.19;
    let (across, along) = ((30.0 / APART) as usize, (27.0 / APART) as usize);
    (0..across * along)
        .filter_map(|i| {
            // Shaken off the lines of the grid.
            let x = -15.0 + ((i % across) as f32 + chance(i)) * APART;
            let z = -15.0 + ((i / across) as f32 + chance(i + 77_777)) * APART;
            let bare = BARE
                .iter()
                .any(|&[l, r, back, front]| (l..r).contains(&x) && (back..front).contains(&z));
            (!bare).then(|| Stand {
                place: [x, 0.0, z],
                turn: chance(i + 31) * 2.0 * PI,
                size: 1.1 + 0.5 * chance(i + 99),
            })
        })
        .collect()
}

/// Which of the batches is the lawn.
pub fn lawn_batch(grown: &Plants) -> Option<usize> {
    grown.species.iter().position(|s| s.name == LAWN)
}

/// What the plants put in a walker's way, each as its middle and half its size.
pub fn solids(grown: &Plants) -> Vec<[f32; 4]> {
    layout()
        .iter()
        .filter_map(|&(name, [x, z], turn, size)| {
            if name == "hedge" {
                let across = turn.sin().abs() > 0.5;
                let [w, d] = if across { [0.2, 0.55] } else { [0.55, 0.2] };
                return Some([x, z, w, d]);
            }
            let species = grown.species.iter().find(|s| s.name == name)?;
            // Leaves give way; only the middle of a plant stops one.
            let half = (species.radius * size * 0.55).min(0.3);
            Some([x, z, half, half])
        })
        .collect()
}

/// What to draw, kind by kind: the corners of each and where its copies stand.
pub fn batches(grown: &Plants) -> Vec<Batch> {
    let layout = layout();
    grown
        .species
        .iter()
        .map(|species| {
            if species.name == LAWN {
                return (species.corners.clone(), lawn());
            }
            let stands = layout
                .iter()
                .filter(|p| p.0 == species.name)
                .map(|&(_, [x, z], turn, size)| Stand {
                    // The porch's pots stand on its floor.
                    place: [x, if z == 4.35 { RISE + 0.07 } else { 0.0 }, z],
                    turn,
                    size,
                })
                .collect();
            (species.corners.clone(), stands)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::layout;
    use crate::plants;

    #[test]
    fn every_plant_named_is_grown() {
        let grown = plants::build();
        for (name, ..) in layout() {
            assert!(grown.species.iter().any(|s| s.name == name), "no {name}");
        }
    }
}
