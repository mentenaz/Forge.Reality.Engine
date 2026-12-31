// SPDX-License-Identifier: GPL-3.0-or-later
//! Paints one paving stone, the joints round it and the edges of its
//! neighbours: colour, height and how rough the surface is at every point.

/// Pixels along each side of the pictures.
pub const PICTURE: u32 = 2048;
/// How far the pictured square reaches from the middle of the stone, which is
/// itself one unit across.
pub const REACH: f32 = 0.68;
/// The lowest and highest the surface goes, as the pictures store it.
pub const LOWEST: f32 = -0.05;
pub const HIGHEST: f32 = 0.02;

/// Half the width of the gap between two stones.
const JOINT: f32 = 0.009;

/// A picture of the colour, with how rough it is alongside, and one of which
/// way the surface faces, with its height alongside.
pub struct Pictures {
    pub color: Vec<u8>,
    pub relief: Vec<u8>,
}

/// One point of the surface.
#[derive(Clone, Copy, Default)]
struct Point {
    height: f32,
    color: [f32; 3],
    rough: f32,
}

fn chance(x: i32, y: i32, salt: u32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add(salt.wrapping_mul(0xcb1a_b31f));
    n = (n ^ (n >> 13)).wrapping_mul(0x5bd1_e995);
    ((n ^ (n >> 15)) & 0xffff) as f32 / 65_535.0
}

/// Smooth noise from 0 to 1.
fn noise(x: f32, y: f32, salt: u32) -> f32 {
    let (left, low) = (x.floor(), y.floor());
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (smooth(x - left), smooth(y - low));
    let (i, j) = (left as i32, low as i32);
    let bottom = mix(chance(i, j, salt), chance(i + 1, j, salt), u);
    let top = mix(chance(i, j + 1, salt), chance(i + 1, j + 1, salt), u);
    mix(bottom, top, v)
}

/// Noise with finer noise on it, around 0.5.
fn rough_noise(x: f32, y: f32, salt: u32) -> f32 {
    let mut sum = 0.0;
    let mut share = 0.5;
    let mut scale = 1.0;
    for octave in 0..4 {
        sum += share * noise(x * scale, y * scale, salt + octave);
        share *= 0.5;
        scale *= 2.17;
    }
    sum / 0.9375
}

/// Scattered round spots: how far into the nearest one, from 0 at its rim to 1
/// at its middle, and a number of its own.
fn spots(x: f32, y: f32, share: f32, salt: u32) -> Option<(f32, f32)> {
    let (column, row) = (x.floor() as i32, y.floor() as i32);
    let mut best: Option<(f32, f32)> = None;
    for j in row - 1..=row + 1 {
        for i in column - 1..=column + 1 {
            if chance(i, j, salt) > share {
                continue;
            }
            let middle = [
                i as f32 + chance(i, j, salt + 1),
                j as f32 + chance(i, j, salt + 2),
            ];
            let radius = 0.2 + 0.45 * chance(i, j, salt + 3).powi(2);
            // Not quite round.
            let ragged = 1.0 + (noise(x * 3.0, y * 3.0, salt + 4) - 0.5) * 0.6;
            let into = 1.0 - (x - middle[0]).hypot(y - middle[1]) * ragged / radius;
            if into > 0.0 && best.is_none_or(|(most, _)| into > most) {
                best = Some((into, chance(i, j, salt + 5)));
            }
        }
    }
    best
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn blend(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| mix(a[i], b[i], t))
}

fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The surface at a place, as new or after years underfoot.
fn point(x: f32, y: f32, aged: bool) -> Point {
    let cell = [x.round() as i32, y.round() as i32];
    let local = [x - cell[0] as f32, y - cell[1] as f32];
    let own = |salt| chance(cell[0], cell[1], salt);

    // How far inside the stone's outline, a little wavy and with its corners
    // rounded and here and there a chip out of an edge.
    let half = 0.5 - JOINT;
    let corner = 0.022;
    let past = local.map(|value| value.abs() - (half - corner));
    let outside = past[0].max(0.0).hypot(past[1].max(0.0)) + past[0].max(past[1]).min(0.0);
    let mut inside = corner - outside;
    inside += (rough_noise(x * 23.0, y * 23.0, 10) - 0.5) * 0.007;
    let chip = step(0.62, 0.8, rough_noise(x * 9.0, y * 9.0, 11));
    inside -= chip * 0.02 * (1.0 - step(0.0, 0.07, inside));

    let grit = noise(x * 310.0, y * 310.0, 20);
    let fine = noise(x * 140.0, y * 140.0, 21);

    if inside <= 0.0 {
        // Sand in the joint, with moss where it has had years to take hold.
        let grain = noise(x * 190.0, y * 190.0, 30);
        let mut sand = Point {
            height: -0.03 + grain * 0.008 + (grit - 0.5) * 0.003,
            color: blend(
                [0.10, 0.075, 0.048],
                [0.33, 0.26, 0.17],
                grain * grain + grit * 0.2,
            ),
            rough: 0.98,
        };
        if aged {
            let moss = step(0.5, 0.66, rough_noise(x * 5.0, y * 5.0, 31));
            let tufts = noise(x * 120.0, y * 120.0, 32);
            sand.height += moss * (0.006 + tufts * 0.01);
            let green = blend([0.012, 0.022, 0.006], [0.058, 0.085, 0.022], tufts);
            sand.color = blend(sand.color, green, moss);
        }
        return sand;
    }

    // Cast concrete: cloudy, with a tone of its own for each stone.
    let cloud = rough_noise(x * 4.0, y * 4.0, 40);
    let tone = 0.88 + 0.24 * own(41);
    let mut color = blend(
        [0.23, 0.215, 0.195],
        [0.36, 0.345, 0.315],
        (cloud - 0.3) * 2.2,
    )
    .map(|value| value * tone);
    color = color.map(|value| value * (0.86 + 0.28 * fine) * (0.9 + 0.2 * grit));
    let tilt = (own(42) - 0.5) * 0.006 * local[0] + (own(43) - 0.5) * 0.006 * local[1];
    let mut height = tilt
        + (rough_noise(x * 3.0, y * 3.0, 44) - 0.5) * 0.006
        + (fine - 0.5) * 0.0014
        + (grit - 0.5) * 0.0008;
    let mut rough = 0.9;

    // The grit in the mix shows through: small stones of several colours.
    if let Some((into, pick)) = spots(x * 62.0, y * 62.0, 0.55, 50) {
        let pebble = match (pick * 4.0) as u32 {
            0 => [0.52, 0.49, 0.43],
            1 => [0.11, 0.105, 0.10],
            2 => [0.30, 0.19, 0.12],
            _ => [0.20, 0.21, 0.22],
        };
        // More of it where feet have worn the skin off.
        let bare = if aged {
            0.45 + 0.55 * step(0.4, 0.62, rough_noise(x * 2.5, y * 2.5, 51))
        } else {
            0.3
        };
        let edge = step(0.0, 0.25, into) * step(0.004, 0.018, inside) * 0.8;
        color = blend(color, pebble, edge * bare);
        height += edge * bare * 0.0016;
        rough = mix(rough, 0.62, edge * bare);
    }
    // Air holes left in the casting.
    if let Some((into, _)) = spots(x * 34.0, y * 34.0, 0.11, 60) {
        let hole = step(0.25, 0.75, into) * step(0.3, 0.6, rough_noise(x * 5.0, y * 5.0, 61));
        height -= hole * 0.006;
        color = color.map(|value| value * (1.0 - 0.45 * hole));
    }

    if aged {
        // Worn smooth along the way people walk.
        let worn = step(0.45, 0.7, rough_noise(x * 1.7 + 4.0, y * 1.7, 70));
        rough -= worn * 0.38;
        color = color.map(|value| value * (1.0 + 0.12 * worn));
        // Dirt: broad stains, and grime gathered by the edges.
        let stain = step(0.55, 0.75, rough_noise(x * 3.3, y * 3.3, 71));
        color = blend(color, [0.10, 0.082, 0.058], stain * 0.55);
        let grime = (1.0 - step(0.0, 0.07, inside)) * rough_noise(x * 30.0, y * 30.0, 72);
        color = blend(color, [0.055, 0.048, 0.032], grime * 1.1);
        // Specks of oil and whatever else has fallen.
        if let Some((into, pick)) = spots(x * 21.0, y * 21.0, 0.16, 73) {
            let speck = step(0.0, 0.6, into);
            color = blend(color, [0.04, 0.035, 0.03], speck * (0.35 + 0.5 * pick));
        }
        // Chewing gum, trodden flat.
        if let Some((into, pick)) = spots(x * 6.0 + 0.3, y * 6.0, 0.09, 80) {
            let gum = step(0.45, 0.55, into);
            let shade = blend([0.045, 0.043, 0.045], [0.38, 0.35, 0.34], pick * pick);
            color = blend(color, shade.map(|value| value * (0.8 + 0.4 * fine)), gum);
            height += gum * 0.0018;
            rough = mix(rough, 0.55, gum);
        }
        // A crack wandering across one corner of some stones, ours among them.
        if cell == [0, 0] || own(90) > 0.7 {
            let wander = (rough_noise(x * 7.0, y * 7.0, 91) - 0.5) * 0.12
                + (noise(x * 45.0, y * 45.0, 92) - 0.5) * 0.012;
            let line = (local[0] * 0.55 + local[1] * 0.84 - 0.27 + wander).abs();
            let reach = 1.0 - step(0.25, 0.44, local[0]);
            let crack = (1.0 - step(0.0006, 0.0032, line)) * reach;
            height -= crack * 0.009;
            color = color.map(|value| value * (1.0 - 0.7 * crack));
        }
    }

    // The chamfered edge: rounded down toward the joint.
    let bevel = 1.0 - (inside / 0.018).min(1.0);
    height -= bevel * bevel * 0.022;
    Point {
        height,
        color,
        rough,
    }
}

/// Gamma for the colour picture, which is read back as light.
fn shown(light: f32) -> u8 {
    let light = light.clamp(0.0, 1.0);
    let value = if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    };
    (value * 255.0 + 0.5) as u8
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Both pictures, painted across all processors.
pub fn pictures(aged: bool) -> Pictures {
    let size = PICTURE as usize;
    let texel = 2.0 * REACH / PICTURE as f32;
    let place = |i: usize| (i as f32 + 0.5) * texel - REACH;
    let mut points = vec![Point::default(); size * size];
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let rows = size.div_ceil(workers);
    std::thread::scope(|scope| {
        for (band, part) in points.chunks_mut(rows * size).enumerate() {
            scope.spawn(move || {
                for (i, out) in part.iter_mut().enumerate() {
                    let row = band * rows + i / size;
                    *out = point(place(i % size), place(row), aged);
                }
            });
        }
    });
    let mut color = Vec::with_capacity(size * size * 4);
    let mut relief = Vec::with_capacity(size * size * 4);
    for row in 0..size {
        for column in 0..size {
            let at = |c: usize, r: usize| points[r * size + c].height;
            let here = points[row * size + column];
            color.extend(here.color.map(shown));
            color.push(byte(here.rough));
            // Which way it faces, from the heights on either side.
            let across = at((column + 1).min(size - 1), row) - at(column.saturating_sub(1), row);
            let along = at(column, (row + 1).min(size - 1)) - at(column, row.saturating_sub(1));
            let normal = [-across, 2.0 * texel, -along];
            let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            relief.push(byte(normal[0] / length * 0.5 + 0.5));
            relief.push(byte(normal[2] / length * 0.5 + 0.5));
            relief.push(byte(normal[1] / length * 0.5 + 0.5));
            relief.push(byte((here.height - LOWEST) / (HIGHEST - LOWEST)));
        }
    }
    Pictures { color, relief }
}

/// A picture half as wide and high, each pixel the average of four. The colour
/// picture is averaged as stored, which is near enough.
pub fn halve(pixels: &[u8], size: u32) -> (Vec<u8>, u32) {
    let half = (size / 2).max(1);
    let mut out = Vec::with_capacity((half * half * 4) as usize);
    let at = |x: u32, y: u32, c: u32| {
        u32::from(pixels[((y.min(size - 1) * size + x.min(size - 1)) * 4 + c) as usize])
    };
    for y in 0..half {
        for x in 0..half {
            for c in 0..4 {
                let sum = at(2 * x, 2 * y, c)
                    + at(2 * x + 1, 2 * y, c)
                    + at(2 * x, 2 * y + 1, c)
                    + at(2 * x + 1, 2 * y + 1, c);
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    (out, half)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_joint_lies_below_the_stone() {
        for aged in [false, true] {
            let stone = point(0.1, -0.2, aged).height;
            let joint = point(0.5, -0.2, aged).height;
            assert!(joint < stone - 0.01, "{joint} {stone}");
        }
    }

    #[test]
    fn heights_fit_the_picture() {
        for i in 0..200 {
            for j in 0..200 {
                let at = |n: i32| (n as f32 / 199.0 * 2.0 - 1.0) * REACH;
                let height = point(at(i), at(j), true).height;
                assert!((LOWEST..=HIGHEST).contains(&height), "{height}");
            }
        }
    }
}
