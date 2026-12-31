// SPDX-License-Identifier: GPL-3.0-or-later
//! Paints paving stones and the joints between them: colour, height and how
//! rough the surface is at every point. Stones are one unit across, and each
//! differs from the next by where it lies.
use super::{park, street};

/// What a picture is of.
#[derive(Clone, Copy, PartialEq)]
pub enum Ground {
    Paving,
    /// Paving at the back, then a kerb and road.
    Street,
    Park,
}

impl Ground {
    /// The lowest and highest it goes, as the pictures store it.
    pub fn heights(self) -> [f32; 2] {
        match self {
            Self::Paving => [-0.05, 0.02],
            Self::Street => [-0.31, 0.02],
            Self::Park => [-0.05, 0.05],
        }
    }
}

/// Half the width of the gap between two stones.
pub const JOINT: f32 = 0.009;

/// A picture of the colour, with how rough it is alongside, and one of which
/// way the surface faces, with its height alongside.
pub struct Pictures {
    pub color: Vec<u8>,
    pub relief: Vec<u8>,
}

/// One point of the surface.
#[derive(Clone, Copy, Default)]
pub struct Point {
    pub height: f32,
    pub color: [f32; 3],
    pub rough: f32,
}

pub fn chance(x: i32, y: i32, salt: u32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add(salt.wrapping_mul(0xcb1a_b31f));
    n = (n ^ (n >> 13)).wrapping_mul(0x5bd1_e995);
    ((n ^ (n >> 15)) & 0xffff) as f32 / 65_535.0
}

/// Smooth noise from 0 to 1.
pub fn noise(x: f32, y: f32, salt: u32) -> f32 {
    let (left, low) = (x.floor(), y.floor());
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (smooth(x - left), smooth(y - low));
    let (i, j) = (left as i32, low as i32);
    let bottom = mix(chance(i, j, salt), chance(i + 1, j, salt), u);
    let top = mix(chance(i, j + 1, salt), chance(i + 1, j + 1, salt), u);
    mix(bottom, top, v)
}

/// Noise with finer noise on it, around 0.5.
pub fn rough_noise(x: f32, y: f32, salt: u32) -> f32 {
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
pub fn spots(x: f32, y: f32, share: f32, salt: u32) -> Option<(f32, f32)> {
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

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn blend(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| mix(a[i], b[i], t))
}

pub fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A leaf that has fallen and lies flat: what it covers of the surface there.
fn fallen(x: f32, y: f32, under: Point, by_road: bool) -> Point {
    // At most one to a square of this size.
    const APART: f32 = 0.27;
    let (column, row) = ((x / APART).floor() as i32, (y / APART).floor() as i32);
    let mut out = under;
    for j in row - 1..=row + 1 {
        for i in column - 1..=column + 1 {
            // The wind gathers them: many in places and none in others.
            let drift = noise(i as f32 * APART * 0.9, j as f32 * APART * 0.9, 107);
            let row_at = (j as f32 + 0.5) * APART;
            // The gutter catches them.
            let caught = by_road && (street::FACE[1]..street::GUTTER + 0.15).contains(&row_at);
            let share = 0.22 * step(0.45, 0.8, drift) + if caught { 0.4 } else { 0.008 };
            if chance(i, j, 100) > share {
                continue;
            }
            let middle = [
                (i as f32 + chance(i, j, 101)) * APART,
                (j as f32 + chance(i, j, 102)) * APART,
            ];
            // The stone first looked at is left clear.
            if middle[0].abs().max(middle[1].abs()) < 0.75 {
                continue;
            }
            // Flat leaves cannot hang over the kerb's edge.
            if by_road && (street::FACE[0] - 0.14..street::FACE[1] + 0.11).contains(&middle[1]) {
                continue;
            }
            let half = 0.07 + 0.045 * chance(i, j, 103);
            let (sin, cos) = (chance(i, j, 104) * std::f32::consts::TAU).sin_cos();
            let (dx, dy) = (x - middle[0], y - middle[1]);
            // Along and across it, in halves of its length.
            let u = (dx * cos + dy * sin) / half;
            let v = (dy * cos - dx * sin) / half;
            let stalk = (-1.35..-0.9).contains(&u) && v.abs() < 0.025;
            let teeth = 1.0 + 0.07 * ((u * 26.0).sin().abs() - 0.5);
            let wide = 0.58 * (1.0 - u * u).max(0.0).powf(0.8) * (1.0 - 0.25 * u) * teeth;
            if v.abs() >= wide && !stalk {
                continue;
            }
            let kinds = [
                [0.36, 0.25, 0.05],
                [0.22, 0.11, 0.035],
                [0.13, 0.075, 0.035],
                [0.15, 0.17, 0.045],
            ];
            let base = kinds[(chance(i, j, 105) * 3.999) as usize];
            let blotch = rough_noise(x * 40.0, y * 40.0, 106);
            let mut color = blend(base, [0.07, 0.035, 0.012], (blotch - 0.5) * 3.5);
            // The midrib, and veins running from it.
            let midrib = 1.0 - step(0.01, 0.035, v.abs());
            let side = ((u - v.abs() * 0.9) * 5.0).fract().abs();
            let vein = (1.0 - step(0.03, 0.12, side.min(1.0 - side))) * 0.5;
            color = blend(color, [0.42, 0.33, 0.14], midrib.max(vein) * 0.55);
            if stalk {
                color = [0.16, 0.09, 0.03];
            }
            // It lies across the joints rather than down into them, its edges
            // curled up a little.
            let ground = if by_road && y > street::FACE[0] {
                street::level(y)
            } else {
                0.0
            };
            out = Point {
                height: under.height.max(ground - 0.006) + 0.0028 + v * v * 0.012,
                color,
                rough: 0.7,
            };
        }
    }
    out
}

/// The surface at a place, as new or after years underfoot.
fn point(x: f32, y: f32, aged: bool, ground: Ground) -> Point {
    let by_road = ground == Ground::Street;
    let under = match ground {
        Ground::Park => park::path(x, y, aged),
        Ground::Street if y >= street::FACE[1] => street::road(x, y, aged),
        Ground::Street if y >= street::KERB => street::kerb(x, y, aged),
        Ground::Paving | Ground::Street => paving(x, y, aged),
    };
    if aged {
        fallen(x, y, under, by_road)
    } else {
        under
    }
}

/// The stones and joints themselves.
fn paving(x: f32, y: f32, aged: bool) -> Point {
    let cell = [x.round() as i32, y.round() as i32];
    let local = [x - cell[0] as f32, y - cell[1] as f32];
    let own = |salt| chance(cell[0], cell[1], salt);
    let first = cell == [0, 0];
    // Some stones have been replaced since the rest were laid.
    let newer = !first && own(93) > 0.84;
    // No stone is laid quite true: each is shifted and turned a little.
    let turn = (own(94) - 0.5) * 0.008;
    let laid = [
        local[0] - local[1] * turn + (own(95) - 0.5) * 0.007,
        local[1] + local[0] * turn + (own(96) - 0.5) * 0.007,
    ];

    // How far inside the stone's outline, a little wavy and with its corners
    // rounded and here and there a chip out of an edge.
    let half = 0.5 - JOINT;
    let corner = 0.022;
    let past = laid.map(|value| value.abs() - (half - corner));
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
    let tone = if newer { 1.18 } else { 0.8 + 0.36 * own(41) };
    // Some are warmer and some cooler.
    let warmth = (own(45) - 0.5) * 0.16;
    let mut color = blend(
        [0.23, 0.215, 0.195],
        [0.36, 0.345, 0.315],
        (cloud - 0.3) * 2.2,
    )
    .map(|value| value * tone);
    color = [
        color[0] * (1.0 + warmth),
        color[1],
        color[2] * (1.0 - warmth),
    ];
    color = color.map(|value| value * (0.86 + 0.28 * fine) * (0.9 + 0.2 * grit));
    let tilt = (own(42) - 0.5) * 0.01 * local[0] + (own(43) - 0.5) * 0.01 * local[1];
    // Some have settled and some have been pushed up.
    let settled = if first { 0.0 } else { (own(46) - 0.5) * 0.009 };
    let mut height = tilt
        + settled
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
        // Damp and dirt that lie across several stones at once.
        let shadowed = step(0.45, 0.72, rough_noise(x * 0.8, y * 0.8, 69));
        color = blend(color, [0.09, 0.082, 0.065], shadowed * 0.3);
        // A newer stone has had less time to gather any of this.
        let years = if newer { 0.25 } else { 1.0 };
        // Worn smooth along the way people walk.
        let worn = step(0.45, 0.7, rough_noise(x * 1.7 + 4.0, y * 1.7, 70));
        rough -= worn * 0.38;
        color = color.map(|value| value * (1.0 + 0.12 * worn));
        // Dirt: broad stains, and grime gathered by the edges.
        let stain = step(0.55, 0.75, rough_noise(x * 3.3, y * 3.3, 71));
        color = blend(color, [0.10, 0.082, 0.058], stain * 0.55 * years);
        let grime = (1.0 - step(0.0, 0.07, inside)) * rough_noise(x * 30.0, y * 30.0, 72);
        color = blend(color, [0.055, 0.048, 0.032], grime * 1.1 * years);
        // Specks of oil and whatever else has fallen.
        if let Some((into, pick)) = spots(x * 21.0, y * 21.0, 0.16, 73) {
            let speck = step(0.0, 0.6, into);
            color = blend(color, [0.04, 0.035, 0.03], speck * (0.35 + 0.5 * pick));
        }
        // Chewing gum, trodden flat.
        if let Some((into, pick)) = spots(x * 6.0 + 0.3, y * 6.0, 0.03, 80) {
            let gum = step(0.45, 0.55, into);
            let shade = blend([0.045, 0.043, 0.045], [0.38, 0.35, 0.34], pick * pick);
            color = blend(color, shade.map(|value| value * (0.8 + 0.4 * fine)), gum);
            height += gum * 0.0018;
            rough = mix(rough, 0.55, gum);
        }
        // A crack wandering across one corner of some stones, ours among them.
        if first || (!newer && own(90) > 0.72) {
            // Each in its own direction.
            let quarter = if first { 0 } else { (own(97) * 3.999) as u32 };
            let [along, over] = match quarter {
                0 => local,
                1 => [local[1], -local[0]],
                2 => [-local[0], -local[1]],
                _ => [-local[1], local[0]],
            };
            let offset = if first { 0.27 } else { 0.08 + 0.26 * own(98) };
            let wander = (rough_noise(x * 7.0, y * 7.0, 91) - 0.5) * 0.12
                + (noise(x * 45.0, y * 45.0, 92) - 0.5) * 0.012;
            let line = (along * 0.55 + over * 0.84 - offset + wander).abs();
            let reach = if first || own(99) < 0.5 {
                1.0 - step(0.25, 0.44, along)
            } else {
                1.0
            };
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
pub fn shown(light: f32) -> u8 {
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

/// Both pictures of a square reaching `reach` from the middle of the first
/// stone, `pixels` along each side, painted across all processors.
pub fn pictures(aged: bool, pixels: u32, reach: f32, ground: Ground) -> Pictures {
    let [lowest, highest] = ground.heights();
    let size = pixels as usize;
    let texel = 2.0 * reach / pixels as f32;
    let place = |i: usize| (i as f32 + 0.5) * texel - reach;
    let mut points = vec![Point::default(); size * size];
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let rows = size.div_ceil(workers);
    std::thread::scope(|scope| {
        for (band, part) in points.chunks_mut(rows * size).enumerate() {
            scope.spawn(move || {
                for (i, out) in part.iter_mut().enumerate() {
                    let row = band * rows + i / size;
                    *out = point(place(i % size), place(row), aged, ground);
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
            relief.push(byte((here.height - lowest) / (highest - lowest)));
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
            let stone = point(0.1, -0.2, aged, Ground::Paving).height;
            let joint = point(0.5, -0.2, aged, Ground::Paving).height;
            assert!(joint < stone - 0.01, "{joint} {stone}");
        }
    }

    #[test]
    fn the_road_lies_below_the_kerb() {
        for aged in [false, true] {
            let kerb = point(0.0, 0.65, aged, Ground::Street).height;
            let road = point(0.0, 1.6, aged, Ground::Street).height;
            assert!(road < kerb - 0.15, "{road} {kerb}");
        }
    }

    #[test]
    fn stones_differ() {
        let tones: Vec<f32> = (-2..=2)
            .map(|cell| point(cell as f32 + 0.1, 0.1, false, Ground::Paving).color[1])
            .collect();
        assert!(tones.windows(2).all(|pair| pair[0] != pair[1]), "{tones:?}");
    }

    #[test]
    fn heights_fit_the_picture() {
        for ground in [Ground::Paving, Ground::Street, Ground::Park] {
            let [lowest, highest] = ground.heights();
            for i in 0..600 {
                for j in 0..600 {
                    let at = |n: i32| (n as f32 / 599.0 * 2.0 - 1.0) * 2.5;
                    let height = point(at(i), at(j), true, ground).height;
                    assert!((lowest..=highest).contains(&height), "{height}");
                }
            }
        }
    }
}
