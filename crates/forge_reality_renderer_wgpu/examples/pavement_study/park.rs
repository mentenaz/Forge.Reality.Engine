// SPDX-License-Identifier: GPL-3.0-or-later
//! Paints a path through a park: compacted gravel with a puddle, a row of
//! bricks along each side and the earth under the grass. The grass itself is
//! drawn blade by blade by the shader.

use super::stone::{Point, blend, chance, mix, noise, rough_noise, spots, step};

/// Half the width of the gravel, and the width of the bricks beside it. The
/// shader has the same, to keep the grass off them.
pub const HALF: f32 = 0.78;
pub const BRICK: f32 = 0.17;

/// Where the middle of the path is, across, at a distance along it. The shader
/// has the same.
pub fn middle(y: f32) -> f32 {
    0.34 * (y * 0.95 + 0.4).sin()
}

pub fn path(x: f32, y: f32, aged: bool) -> Point {
    let across = x - middle(y);
    let from_middle = across.abs();
    let mut out = if from_middle < HALF {
        gravel(x, y, from_middle, aged)
    } else if from_middle < HALF + BRICK {
        brick(x, y, across, aged)
    } else {
        earth(x, y)
    };
    // Loose grit kicked over the edge of the bricks.
    if aged
        && (HALF..HALF + 0.07).contains(&from_middle)
        && let Some((into, pick)) = spots(x * 48.0, y * 48.0, 0.18, 330)
    {
        let edge = step(0.0, 0.35, into);
        out.color = blend(out.color, pebble(pick), edge);
        out.height += edge * into.min(0.6) * 0.01;
    }
    out
}

fn pebble(pick: f32) -> [f32; 3] {
    match (pick * 5.0) as u32 {
        0 => [0.46, 0.40, 0.30],
        1 => [0.20, 0.18, 0.16],
        2 => [0.34, 0.22, 0.12],
        3 => [0.55, 0.52, 0.45],
        _ => [0.12, 0.11, 0.11],
    }
}

/// Sand and small stones trodden hard.
pub fn gravel(x: f32, y: f32, from_middle: f32, aged: bool) -> Point {
    let grit = noise(x * 260.0, y * 260.0, 300);
    let cloud = rough_noise(x * 2.6, y * 2.6, 301);
    let mut color = blend(
        [0.19, 0.135, 0.075],
        [0.34, 0.26, 0.155],
        (cloud - 0.3) * 2.0,
    )
    .map(|value| value * (0.75 + 0.5 * grit));
    // A little higher in the middle, so that rain runs off.
    let across = from_middle / HALF;
    let mut height = -0.006 - 0.012 * across * across
        + (rough_noise(x * 5.0, y * 5.0, 302) - 0.5) * 0.012
        + (grit - 0.5) * 0.0018;
    let mut rough = 0.96;

    // Where people walk the stones are trodden in; the rest collect at the
    // sides.
    let worn = if aged {
        1.0 - step(0.18, 0.62, from_middle + (cloud - 0.5) * 0.3)
    } else {
        0.0
    };
    for (scale, share, lift, salt) in [(30.0, 0.5, 0.012, 303), (75.0, 0.65, 0.005, 310)] {
        if let Some((into, pick)) = spots(x * scale, y * scale, share * (1.0 - 0.6 * worn), salt) {
            let edge = step(0.0, 0.3, into);
            color = blend(color, pebble(pick), edge * 0.9);
            height += edge * into.min(0.7) * lift * (1.0 - 0.7 * worn);
            rough = mix(rough, 0.72, edge);
        }
    }

    if aged {
        color = color.map(|value| value * (1.0 - 0.14 * worn));
        // Water standing in a hollow, darkening the ground round it.
        let off = ((x - middle(y) - 0.22) / 0.34).hypot((y - 0.55) / 0.52);
        let shore = off + (rough_noise(x * 5.0, y * 5.0, 320) - 0.5) * 0.9;
        let damp = 1.0 - step(0.9, 1.35, shore);
        color = color.map(|value| value * (1.0 - 0.55 * damp));
        rough = mix(rough, 0.45, damp);
        // The hollow itself, with the larger stones standing out of the water.
        height -= 0.022 * (1.0 - step(0.25, 1.05, shore));
        const WATER: f32 = -0.021;
        if shore < 1.05 && height < WATER {
            height = WATER;
            color = [0.045, 0.033, 0.02];
            rough = 0.02;
        }
    }
    Point {
        height,
        color,
        rough,
    }
}

/// A clay brick set along the edge.
fn brick(x: f32, y: f32, across: f32, aged: bool) -> Point {
    const LONG: f32 = 0.4;
    let side = if across < 0.0 { 0 } else { 1 };
    let shifted = y / LONG + side as f32 * 0.5;
    let number = shifted.floor() as i32;
    let along = (shifted - shifted.floor()) * LONG;
    let wave = (rough_noise(x * 30.0, y * 30.0, 340) - 0.5) * 0.012;
    let inside = along
        .min(LONG - along)
        .min(across.abs() - HALF)
        .min(HALF + BRICK - across.abs())
        - 0.006
        + wave;

    let grit = noise(x * 250.0, y * 250.0, 341);
    let own = chance(number, side, 342);
    let cloud = rough_noise(x * 11.0, y * 11.0, 343);
    let mut color = blend([0.24, 0.07, 0.033], [0.42, 0.17, 0.08], own)
        .map(|value| value * (0.7 + 0.6 * cloud) * (0.85 + 0.3 * grit));
    let tilt = (chance(number, side, 344) - 0.5) * 0.05 * (along - LONG / 2.0);
    let mut height = 0.018
        + (chance(number, side, 345) - 0.5) * 0.008
        + tilt
        + (grit - 0.5) * 0.0016
        + (cloud - 0.5) * 0.004;
    let mut rough = 0.85;
    if let Some((into, _)) = spots(x * 45.0, y * 45.0, 0.2, 346) {
        let hole = step(0.2, 0.7, into);
        height -= hole * 0.005;
        color = color.map(|value| value * (1.0 - 0.4 * hole));
    }
    let edge = 1.0 - (inside / 0.02).clamp(0.0, 1.0);
    height -= edge * edge * 0.018;
    if inside <= 0.0 {
        color = [0.07, 0.052, 0.033].map(|value| value * (0.6 + 0.8 * grit));
        height = -0.008;
        rough = 0.98;
    }
    if aged {
        let moss = step(0.55, 0.72, rough_noise(x * 6.0, y * 6.0, 347))
            * (0.35 + 0.65 * (1.0 - step(0.0, 0.04, inside)));
        let tufts = noise(x * 130.0, y * 130.0, 348);
        color = blend(
            color,
            blend([0.018, 0.033, 0.006], [0.075, 0.11, 0.022], tufts),
            moss,
        );
        height += moss * tufts * 0.005;
    }
    Point {
        height,
        color,
        rough,
    }
}

/// What shows between the blades of grass.
fn earth(x: f32, y: f32) -> Point {
    let grit = noise(x * 170.0, y * 170.0, 350);
    let green = step(0.3, 0.6, rough_noise(x * 2.2, y * 2.2, 351));
    let soil = blend([0.035, 0.024, 0.012], [0.11, 0.08, 0.042], grit);
    let turf = blend([0.012, 0.026, 0.004], [0.05, 0.095, 0.016], grit);
    Point {
        height: (rough_noise(x * 7.0, y * 7.0, 352) - 0.5) * 0.02 + (grit - 0.5) * 0.004,
        color: blend(soil, turf, 0.35 + 0.65 * green),
        rough: 0.98,
    }
}
