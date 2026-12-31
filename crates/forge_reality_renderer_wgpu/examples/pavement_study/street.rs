// SPDX-License-Identifier: GPL-3.0-or-later
//! Paints the street beside the pavement: a row of kerbstones, the gutter with
//! its drain, and the road with a painted line and a manhole cover.

use super::stone::{JOINT, Point, blend, chance, mix, noise, rough_noise, spots, step};

/// Where the pavement ends and the kerbstones begin.
pub const KERB: f32 = 0.5;
/// Where the kerb's upright face begins and ends, seen from above. The shader
/// has the same, to give the face its own colours.
pub const FACE: [f32; 2] = [0.8, 0.84];
/// How far the road lies below the pavement.
pub const DROP: f32 = 0.2;
/// Where the gutter ends and the road proper begins.
pub const GUTTER: f32 = 1.16;

/// The road's height at a distance from the pavement: it rises a little toward
/// the middle of the street.
pub fn level(y: f32) -> f32 {
    -DROP + (y - FACE[1]).max(0.0) * 0.018
}

/// A kerbstone, its rounded edge and its face.
pub fn kerb(x: f32, y: f32, aged: bool) -> Point {
    const LONG: f32 = 2.0;
    let shifted = (x - 0.7) / LONG;
    let number = shifted.floor() as i32;
    let along = (shifted - shifted.floor()) * LONG;
    let gap = along.min(LONG - along) + (rough_noise(x * 25.0, y * 25.0, 210) - 0.5) * 0.008;

    let fine = noise(x * 140.0, y * 140.0, 211);
    let grit = noise(x * 310.0, y * 310.0, 212);
    let cloud = rough_noise(x * 4.0, y * 4.0, 213);
    let tone = 0.9 + 0.22 * chance(number, 0, 214);
    let mut color = blend([0.27, 0.26, 0.245], [0.43, 0.42, 0.39], (cloud - 0.3) * 2.0)
        .map(|value| value * tone * (0.85 + 0.3 * fine) * (0.9 + 0.2 * grit));
    let mut rough = 0.82;
    let mut height = (fine - 0.5) * 0.0016 + (rough_noise(x * 5.0, y * 5.0, 215) - 0.5) * 0.004;
    if let Some((into, pick)) = spots(x * 55.0, y * 55.0, 0.5, 216) {
        let pebble = blend([0.10, 0.10, 0.11], [0.55, 0.52, 0.47], pick);
        let edge = step(0.0, 0.25, into) * 0.7;
        color = blend(color, pebble, edge);
        height += edge * 0.001;
    }

    // The edge by the pavement, then the rounded edge and the face down to the
    // gutter.
    let back = 1.0 - ((y - KERB) / 0.014).min(1.0);
    height -= back * back * 0.015;
    let round = ((y - (FACE[0] - 0.035)) / 0.035).clamp(0.0, 1.0);
    height -= round * round * 0.02;
    let knocked = step(0.6, 0.76, rough_noise(x * 11.0, y * 11.0, 217));
    height -= knocked * round * 0.018;
    if y > FACE[0] {
        let down = (y - FACE[0]) / (FACE[1] - FACE[0]);
        height = mix(height, -DROP + (fine - 0.5) * 0.003, down.min(1.0));
    }

    if aged {
        let stain = step(0.52, 0.75, rough_noise(x * 2.6, y * 2.6, 218));
        color = blend(color, [0.11, 0.095, 0.07], stain * 0.5);
        // Black rubber left by tyres along the edge.
        let scuff = step(0.55, 0.75, rough_noise(x * 2.2, y * 30.0, 219))
            * step(FACE[0] - 0.1, FACE[0] - 0.02, y);
        color = blend(color, [0.025, 0.024, 0.024], scuff * 0.75);
        rough = mix(rough, 0.55, scuff);
    }

    if gap < JOINT && y < FACE[0] + 0.02 {
        height -= 0.02;
        color = [0.09, 0.075, 0.055].map(|value| value * (0.6 + 0.8 * grit));
        rough = 0.98;
    }
    Point {
        height,
        color,
        rough,
    }
}

/// Asphalt: small stones of many greys held in tar.
pub fn asphalt(x: f32, y: f32) -> Point {
    let grit = noise(x * 260.0, y * 260.0, 230);
    let mut color = [0.032, 0.032, 0.034].map(|value| value * (0.7 + 0.6 * grit));
    let mut height = (grit - 0.5) * 0.0016;
    let mut rough = 0.82;
    for (scale, share, salt) in [(34.0, 0.75, 231), (90.0, 0.6, 240)] {
        if let Some((into, pick)) = spots(x * scale, y * scale, share, salt) {
            let stone = match (pick * 4.0) as u32 {
                0 => [0.17, 0.16, 0.15],
                1 => [0.085, 0.083, 0.082],
                2 => [0.21, 0.17, 0.13],
                _ => [0.055, 0.058, 0.066],
            };
            let edge = step(0.0, 0.3, into);
            color = blend(color, stone, edge * 0.85);
            height += edge * into.min(0.6) * 0.006;
        }
    }
    let cloud = rough_noise(x * 2.0, y * 2.0, 232);
    color = color.map(|value| value * (0.8 + 0.4 * cloud));
    rough += (cloud - 0.5) * 0.1;
    Point {
        height,
        color,
        rough,
    }
}

/// The gutter and the road.
pub fn road(x: f32, y: f32, aged: bool) -> Point {
    let base = level(y);
    let mut out = asphalt(x, y);
    out.height += base + (rough_noise(x * 2.5, y * 2.5, 250) - 0.5) * 0.008;
    let grit = noise(x * 260.0, y * 260.0, 251);

    if aged {
        // Where wheels run the stones are polished and flattened.
        let track = 1.0 - step(0.12, 0.42, (y - 2.05).abs());
        out.color = out.color.map(|value| value * (1.0 + 0.35 * track));
        out.rough -= 0.2 * track;
        // Oil dripped from standing cars.
        let oil = step(0.55, 0.72, rough_noise(x * 3.0, y * 5.0, 252))
            * (1.0 - step(0.08, 0.3, (y - 1.62).abs()));
        out.color = blend(out.color, [0.008, 0.008, 0.01], oil * 0.8);
        out.rough = mix(out.rough, 0.25, oil);
        // A newer patch where the road was once dug up.
        let dug = (x + 1.6).abs() - 0.5;
        let patch =
            dug.max((y - 1.98).abs() - 0.38) + (rough_noise(x * 9.0, y * 9.0, 253) - 0.5) * 0.07;
        if patch < 0.0 {
            out.color = out.color.map(|value| value * 0.62);
            out.height += 0.0022;
        }
        // Cracks run over with hot tar.
        let wander = (rough_noise(x * 3.5, y * 3.5, 254) - 0.5) * 0.22;
        let seam = (y - 1.78 - x * 0.17 - wander).abs();
        let tar = (1.0 - step(0.008, 0.016, seam)) * (1.0 - step(0.3, 0.6, x));
        let joint = (1.0 - step(0.003, 0.012, patch.abs()))
            * step(0.3, 0.65, rough_noise(x * 6.0, y * 6.0, 256));
        let seam = tar.max(joint * 0.8);
        out.color = blend(out.color, [0.006, 0.006, 0.007], seam);
        out.height += seam * 0.0016;
        out.rough = mix(out.rough, 0.3, seam);
        // Silt and dust washed into the gutter.
        let silt = (1.0 - step(FACE[1] + 0.05, GUTTER, y))
            * step(0.3, 0.7, rough_noise(x * 4.0, y * 9.0, 255));
        out.color = blend(
            out.color,
            [0.15, 0.115, 0.072].map(|value| value * (0.5 + grit)),
            silt,
        );
        out.height = mix(out.height, base + 0.002 + grit * 0.003, silt * 0.8);
        out.rough = mix(out.rough, 0.98, silt);
    }

    // The yellow line along the edge.
    let edge = (rough_noise(x * 30.0, y * 30.0, 260) - 0.5) * 0.012;
    if (y - 1.36).abs() + edge < 0.042 {
        let worn = if aged {
            step(0.48, 0.66, rough_noise(x * 9.0, y * 14.0, 261))
                + (1.0 - step(0.0, 0.004, out.height - base)) * 0.35
        } else {
            0.0
        };
        let paint = 1.0 - worn.min(1.0);
        out.color = blend(
            out.color,
            [0.62, 0.40, 0.025].map(|value| value * (0.85 + 0.3 * grit)),
            paint,
        );
        out.height += paint * 0.0016;
        out.rough = mix(out.rough, 0.55, paint);
    }

    drain(x, y, aged, &mut out);
    manhole(x, y, aged, &mut out);
    out
}

/// Cast iron, rusting where nothing has worn it.
fn iron(x: f32, y: f32, aged: bool) -> [f32; 3] {
    let grain = noise(x * 190.0, y * 190.0, 270);
    let color = [0.085, 0.082, 0.082].map(|value| value * (0.75 + 0.5 * grain));
    if aged {
        let rust = step(0.45, 0.72, rough_noise(x * 14.0, y * 14.0, 271));
        blend(color, [0.12, 0.062, 0.032], rust * 0.6)
    } else {
        color
    }
}

/// The grate over the drain in the gutter.
fn drain(x: f32, y: f32, aged: bool, out: &mut Point) {
    let across = (x + 0.75).abs() - 0.34;
    let deep = (y - 0.995).abs() - 0.14;
    let inside = across.max(deep);
    if inside > 0.0 {
        return;
    }
    let base = level(y);
    out.color = iron(x, y, aged);
    out.height = base + 0.006;
    out.rough = 0.45;
    let bar = ((x + 0.75) / 0.085 + 0.5).rem_euclid(1.0);
    if inside < -0.035 && (0.22..0.72).contains(&bar) {
        out.height = base - 0.09;
        out.color = [0.003, 0.003, 0.003];
        out.rough = 1.0;
    }
}

/// A manhole cover, studded so that wheels and feet can grip it.
fn manhole(x: f32, y: f32, aged: bool, out: &mut Point) {
    const RADIUS: f32 = 0.4;
    let (dx, dy) = (x - 1.1, y - 1.88);
    let out_from = dx.hypot(dy);
    if out_from > RADIUS + 0.045 {
        return;
    }
    let base = level(1.88);
    out.color = iron(x, y, aged);
    out.height = base + 0.004;
    out.rough = 0.5;
    if (out_from - RADIUS).abs() < 0.008 {
        out.height = base - 0.014;
        out.color = [0.006, 0.005, 0.004];
        out.rough = 1.0;
    } else if out_from < RADIUS - 0.055 {
        let turned = [(dx + dy) * 0.707, (dy - dx) * 0.707];
        let stud = turned.map(|value| 0.5 - (value * 13.0).rem_euclid(1.0).clamp(0.0, 1.0));
        let raised = 1.0 - step(0.24, 0.34, stud[0].abs().max(stud[1].abs()));
        out.height += raised * 0.005;
        if aged {
            // The tops of the studs are rubbed bright.
            out.color = blend(out.color, [0.20, 0.19, 0.18], raised * 0.6);
            out.rough = mix(0.6, 0.32, raised);
        }
    }
}
