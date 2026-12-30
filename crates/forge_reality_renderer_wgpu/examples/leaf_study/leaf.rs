// SPDX-License-Identifier: GPL-3.0-or-later
//! One leaf: its curved surface and stalk, and the pictures painted on it.
//!
//! Everything is worked out here from numbers, so there are no image files to
//! license or to ship.
//!
//! The leaf lies along `y`, its base at -1 and its tip at 1, and faces `+z`.

/// Half the width of the picture, in leaf units. Its height is 2.
pub const HALF_PICTURE: f32 = 0.75;
/// The picture's size in pixels; the pixels are square.
pub const PICTURE: [u32; 2] = [1152, 1536];

/// The side veins: how high up the middle vein each one leaves, on the right
/// and, a little higher, on the left.
const VEINS: [f32; 8] = [-0.86, -0.67, -0.46, -0.25, -0.04, 0.17, 0.37, 0.55];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Which way is "right" across the picture, on the surface.
    pub tangent: [f32; 3],
    /// Where on the picture this corner is; for the stalk, `x` is below 0.
    pub uv: [f32; 2],
}

#[derive(Default)]
pub struct Model {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Half the width of the leaf at height `y`, teeth and all.
fn half_width(y: f32) -> f32 {
    let t = ((y + 1.0) / 2.0).clamp(0.0, 1.0);
    // Widest below the middle, drawn out into a point.
    let outline = 1.32 * t.powf(0.62) * (1.0 - t).powf(0.92) + 0.012 * (1.0 - t);
    // Saw teeth that lean toward the tip, with a small one between each.
    let fade = smooth(0.06, 0.22, t) * (1.0 - smooth(0.9, 0.99, t));
    let tooth = |rate: f32| {
        let along = (t * rate).fract();
        if along < 0.8 {
            along / 0.8
        } else {
            (1.0 - along) / 0.2
        }
    };
    outline * (1.0 + fade * (0.055 * tooth(17.0) + 0.022 * tooth(51.0) - 0.04))
}

/// Where the middle vein is at height `y`: not quite straight.
fn middle(y: f32) -> f32 {
    0.018 * (y * 2.3 + 0.4).sin()
}

/// The height of the surface out of its flat plane.
fn depth(x: f32, y: f32) -> f32 {
    let t = (y + 1.0) / 2.0;
    let out = (x - middle(y)).abs();
    // Folded up along the middle, the tip hanging back, the edge rippling.
    let fold = 0.2 * out.powf(1.3);
    let droop = -0.3 * t * t * t;
    let edge = (out / half_width(y).max(0.05)).min(1.0);
    let ripple = 0.022 * (y * 11.0 + x * 4.0).sin() * edge * edge;
    fold + droop + ripple
}

/// Adds one leaf to a mesh: the surface as a grid over the whole picture
/// (what is outside the outline is cut away when drawn), and the stalk. Many
/// small leaves need far fewer squares than one seen close.
pub fn add(model: &mut Model, [columns, rows]: [u32; 2], stalk_detail: [u32; 2]) {
    let Model { vertices, indices } = model;
    let first = vertices.len() as u32;
    for row in 0..=rows {
        for column in 0..=columns {
            let uv = [column as f32 / columns as f32, row as f32 / rows as f32];
            let x = (uv[0] * 2.0 - 1.0) * HALF_PICTURE;
            let y = 1.0 - uv[1] * 2.0;
            let step = 0.004;
            let dx = (depth(x + step, y) - depth(x - step, y)) / (2.0 * step);
            let dy = (depth(x, y + step) - depth(x, y - step)) / (2.0 * step);
            vertices.push(Vertex {
                position: [x, y, depth(x, y)],
                normal: unit([-dx, -dy, 1.0]),
                tangent: unit([1.0, 0.0, dx]),
                uv,
            });
        }
    }
    for row in 0..rows {
        for column in 0..columns {
            let a = first + row * (columns + 1) + column;
            let b = a + columns + 1;
            indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    stalk(vertices, indices, stalk_detail);
}

/// Where the stalk ends, away from the leaf: what joins it to a twig.
pub fn stalk_end() -> [f32; 3] {
    let (x, y) = (middle(-0.96), -0.96);
    [x + 0.14, y - 0.42, depth(x, y) - 0.106]
}

/// A thin tube from the base of the leaf, curving away.
fn stalk(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>, [sides, steps]: [u32; 2]) {
    let start = [middle(-0.96), -0.96, depth(middle(-0.96), -0.96) - 0.006];
    let first = vertices.len() as u32;
    for step in 0..=steps {
        let s = step as f32 / steps as f32;
        let centre = [
            start[0] + 0.14 * s * s,
            start[1] - 0.42 * s,
            start[2] - 0.1 * s * s,
        ];
        let radius = 0.013 + 0.008 * s + 0.01 * smooth(0.85, 1.0, s);
        for side in 0..sides {
            let (sin, cos) = (side as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            vertices.push(Vertex {
                position: [
                    centre[0] + cos * radius,
                    centre[1],
                    centre[2] + sin * radius,
                ],
                normal: [cos, 0.0, sin],
                tangent: [0.0, 1.0, 0.0],
                uv: [-1.0, s],
            });
        }
    }
    for step in 0..steps {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let a = first + step * sides + side;
            let b = first + step * sides + next;
            indices.extend([a, b, a + sides, b, b + sides, a + sides]);
        }
    }
}

/// The leaf's two pictures, four bytes a pixel.
pub struct Pictures {
    /// Colour (for an sRGB texture), and in the fourth byte how much of the
    /// pixel is leaf.
    pub color: Vec<u8>,
    /// Which way the surface leans (two bytes), how much of a vein is here,
    /// and how dead it is.
    pub detail: Vec<u8>,
}

struct Point {
    color: [f32; 3],
    cover: f32,
    height: f32,
    vein: f32,
    dead: f32,
}

/// What the leaf is like at one place on the picture, with or without brown
/// spots.
fn paint(x: f32, y: f32, spotted: bool) -> Point {
    let pixel = 2.0 / PICTURE[1] as f32;
    let width = half_width(y);
    let slope = (half_width(y + 0.002) - half_width(y - 0.002)) / 0.004;
    // How far inside the outline, measured across the edge.
    let inside = (width - x.abs()) / (1.0 + slope * slope).sqrt();
    let end = (1.0 - y).min(y + 0.985);
    let cover = smooth(-pixel, pixel, inside.min(end));

    let t = (y + 1.0) / 2.0;
    let out = (x - middle(y)).abs();
    // A wavering, so that no vein is a ruled line.
    let waver = noise(x * 14.0, y * 14.0) - 0.5;

    // The middle vein, then the side veins curving toward the tip.
    let mut vein = line(out + waver * 0.004, 0.021 * (1.0 - t) + 0.003);
    let side = if x >= middle(y) { 0.0 } else { 0.055 };
    for (number, start) in VEINS.into_iter().enumerate() {
        let bend = 0.5 + 0.03 * number as f32;
        let path = start + side + bend * out + 0.62 * out * out;
        let lean = bend + 1.24 * out;
        let distance = (y - path + waver * 0.014).abs() / (1.0 + lean * lean).sqrt();
        let reach = (out / width.max(0.02)).min(1.0);
        vein = vein.max(line(distance, 0.0085 * (1.0 - reach) + 0.0016) * 0.9);
    }
    // The net of fine veins between them, at two sizes.
    let (warp_x, warp_y) = (noise(x * 9.0, y * 9.0), noise(x * 9.0 + 31.0, y * 9.0));
    let (net, cell) = cells(x + warp_x * 0.03, y + warp_y * 0.03, 0.062);
    let (fine, _) = cells(x + warp_y * 0.012, y + warp_x * 0.012, 0.021);
    let net = line(net, 0.0022);
    let fine = line(fine, 0.0011);

    // Greens, patchy at several sizes, each little cell its own.
    let patch = fbm(x * 3.5, y * 3.5);
    let speckle = fbm(x * 40.0, y * 40.0);
    let mut color = mix([0.095, 0.23, 0.055], [0.17, 0.32, 0.07], patch);
    color = mix(
        color,
        [0.22, 0.36, 0.08],
        smooth(0.55, 0.85, fbm(x * 8.0 + 7.0, y * 8.0)) * 0.6,
    );
    color = scale(color, 0.88 + 0.16 * cell + 0.16 * (speckle - 0.5));
    color = mix(color, [0.25, 0.39, 0.11], fine * 0.2);
    color = mix(color, [0.29, 0.43, 0.13], net * 0.32);
    color = mix(color, [0.41, 0.52, 0.20], vein * 0.85);

    // The very edge dries to a yellow-brown.
    let rim = 1.0
        - smooth(
            0.004,
            0.035,
            inside + (fbm(x * 25.0, y * 25.0) - 0.5) * 0.05,
        );
    color = mix(color, [0.38, 0.33, 0.09], rim * 0.55);

    // A few blemishes: brown, with a ragged edge and a yellow ring.
    let mut dead = 0.0_f32;
    for [spot_x, spot_y, size] in [
        [0.27, -0.18, 0.045],
        [-0.22, 0.31, 0.026],
        [-0.34, -0.42, 0.018],
        [0.1, 0.52, 0.014],
        [0.33, -0.3, 0.012],
    ]
    .into_iter()
    .filter(|_| spotted)
    {
        let ragged = (fbm(x * 45.0, y * 45.0) - 0.5) * size * 1.6;
        let distance = ((x - spot_x).powi(2) + (y - spot_y).powi(2)).sqrt() + ragged;
        let halo = 1.0 - smooth(size, size * 2.4, distance);
        color = mix(color, [0.55, 0.52, 0.07], halo * 0.7);
        let brown = 1.0 - smooth(size * 0.75, size, distance);
        let shade = mix([0.14, 0.075, 0.025], [0.36, 0.21, 0.06], speckle);
        color = mix(color, shade, brown);
        dead = dead.max(brown);
    }

    // Seen from above the veins are grooves and the cells between them swell.
    let swell = smooth(
        0.0,
        0.02,
        cells(x + warp_x * 0.03, y + warp_y * 0.03, 0.062).0,
    );
    let height = 0.0028 * swell - 0.006 * vein - 0.0013 * net - 0.0005 * fine
        + 0.0009 * speckle
        + 0.004 * fbm(x * 12.0, y * 12.0);

    Point {
        color,
        cover,
        height,
        vein: vein.max(net * 0.55).max(fine * 0.25),
        dead,
    }
}

/// Paints both pictures.
pub fn pictures(spotted: bool) -> Pictures {
    let [across, down] = PICTURE;
    let count = (across * down) as usize;
    let mut points = Vec::with_capacity(count);
    for row in 0..down {
        for column in 0..across {
            let x = ((column as f32 + 0.5) / across as f32 * 2.0 - 1.0) * HALF_PICTURE;
            let y = 1.0 - (row as f32 + 0.5) / down as f32 * 2.0;
            points.push(paint(x, y, spotted));
        }
    }
    let pixel = 2.0 / down as f32;
    let mut color = Vec::with_capacity(count * 4);
    let mut detail = Vec::with_capacity(count * 4);
    let height = |column: u32, row: u32| points[(row * across + column) as usize].height;
    for row in 0..down {
        for column in 0..across {
            let point = &points[(row * across + column) as usize];
            color.extend(point.color.map(byte));
            color.push(byte(point.cover));
            let (left, right) = (column.saturating_sub(1), (column + 1).min(across - 1));
            let (above, below) = (row.saturating_sub(1), (row + 1).min(down - 1));
            let dx = (height(right, row) - height(left, row)) / (2.0 * pixel);
            // Rows run downward, the leaf's `y` upward.
            let dy = (height(column, above) - height(column, below)) / (2.0 * pixel);
            let lean = unit([-dx, -dy, 1.0]);
            detail.extend([
                byte(lean[0] * 0.5 + 0.5),
                byte(lean[1] * 0.5 + 0.5),
                byte(point.vein),
                byte(point.dead),
            ]);
        }
    }
    Pictures { color, detail }
}

/// The picture at half the size each way: what is drawn when it is small on
/// screen, so that it does not sparkle.
pub fn halve(pixels: &[u8], [across, down]: [u32; 2]) -> (Vec<u8>, [u32; 2]) {
    let size = [(across / 2).max(1), (down / 2).max(1)];
    let mut half = Vec::with_capacity((size[0] * size[1] * 4) as usize);
    for row in 0..size[1] {
        for column in 0..size[0] {
            for channel in 0..4 {
                let at = |x: u32, y: u32| {
                    let x = x.min(across - 1);
                    let y = y.min(down - 1);
                    u32::from(pixels[((y * across + x) * 4 + channel) as usize])
                };
                let (x, y) = (column * 2, row * 2);
                let sum = at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1);
                half.push(((sum + 2) / 4) as u8);
            }
        }
    }
    (half, size)
}

/// 1 on a line and 0 away from it, `width` being half its thickness.
fn line(distance: f32, width: f32) -> f32 {
    1.0 - smooth(width * 0.4, width * 1.5, distance.abs())
}

/// Splits the plane into uneven cells about `size` across. Gives how near the
/// border between two cells is, and a number of the cell's own.
fn cells(x: f32, y: f32, size: f32) -> (f32, f32) {
    let (px, py) = (x / size, y / size);
    let (cx, cy) = (px.floor() as i32, py.floor() as i32);
    let mut nearest = (f32::MAX, 0.0);
    let mut second = f32::MAX;
    for j in cy - 1..=cy + 1 {
        for i in cx - 1..=cx + 1 {
            let sx = i as f32 + 0.1 + 0.8 * hash(i, j);
            let sy = j as f32 + 0.1 + 0.8 * hash(j + 57, i - 91);
            let distance = ((px - sx).powi(2) + (py - sy).powi(2)).sqrt();
            if distance < nearest.0 {
                second = nearest.0;
                nearest = (distance, hash(i + 13, j + 29));
            } else {
                second = second.min(distance);
            }
        }
    }
    ((second - nearest.0) * size * 0.5, nearest.1)
}

/// A number from 0 to 1, the same every time for the same place.
fn hash(x: i32, y: i32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841));
    n = (n ^ (n >> 13)).wrapping_mul(0x5bd1_e995);
    ((n ^ (n >> 15)) & 0xffff) as f32 / 65_535.0
}

/// Smoothly changing random values from 0 to 1.
fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (u, v) = (
        smooth(0.0, 1.0, x - x.floor()),
        smooth(0.0, 1.0, y - y.floor()),
    );
    let low = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * u;
    let high = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * u;
    low + (high - low) * v
}

/// Noise with finer noise on top.
fn fbm(x: f32, y: f32) -> f32 {
    0.57 * noise(x, y) + 0.29 * noise(x * 2.13, y * 2.13) + 0.14 * noise(x * 4.41, y * 4.41)
}

/// 0 below `from`, 1 above `to`, and a soft step between.
fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn scale(a: [f32; 3], by: f32) -> [f32; 3] {
    a.map(|value| value * by)
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|value| value / length.max(1.0e-9))
}
