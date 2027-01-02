// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the two cups of one particular photo stand, and how its pixels are
//! painted onto them.
//!
//! Everything is in the photo's camera: the eye at the origin looking along
//! -z, x right and y up. The places were solved from points marked on the rims
//! and sides in the photo, so they suit that photo alone.

use std::f32::consts::{PI, TAU};

/// The focal length in pixels taken for a photo of this size: a long lens, as
/// pictures of goods are taken with.
pub fn focal(size: [u32; 2]) -> f32 {
    3.0 * size[0].max(size[1]) as f32
}

/// The radius at the mouth before a cup is scaled.
pub const MOUTH: f32 = 0.34;
pub const THICK: f32 = 0.008;
/// Texels round and along each surface; two cups, outside and in, fill the
/// square atlas.
pub const SIDE: usize = 1024;

type V = [f32; 3];

fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn scale(a: V, by: f32) -> V {
    a.map(|v| v * by)
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V) -> V {
    scale(a, 1.0 / dot(a, a).sqrt().max(1.0e-9))
}

/// A tapered cup: the middle of its mouth, the way from there to its base, and
/// its radii and length.
#[derive(Clone, Copy, Debug)]
pub struct Cup {
    pub mouth: V,
    pub axis: V,
    pub wide: f32,
    pub narrow: f32,
    pub long: f32,
    /// The radius at even steps from the mouth to the base.
    pub profile: [f32; RINGS],
    /// How much of the length, at the bottom, curves in to the base, and how
    /// far in it comes, as a radius. No length is a sharp edge.
    pub foot: [f32; 2],
}

/// Steps in a cup's profile.
pub const RINGS: usize = 17;

impl Cup {
    pub fn new(mouth: V, axis: V, size: f32, narrow: f32, long: f32) -> Self {
        Self {
            mouth,
            axis: unit(axis),
            wide: MOUTH * size,
            narrow: narrow * size,
            long: long * size,
            foot: [0.0; 2],
            profile: std::array::from_fn(|k| {
                let share = k as f32 / (RINGS - 1) as f32;
                (MOUTH + (narrow - MOUTH) * share) * size
            }),
        }
    }

    /// The radius a share of the way from mouth to base.
    pub fn radius(&self, along: f32) -> f32 {
        let at = along.clamp(0.0, 1.0) * (RINGS - 1) as f32;
        let k = (at as usize).min(RINGS - 2);
        let side = self.profile[k] + (self.profile[k + 1] - self.profile[k]) * (at - k as f32);
        let [length, inward] = self.foot;
        if length <= 0.0 {
            return side;
        }
        // A quarter of an ellipse, from the side round to under the base.
        let down = ((along - (1.0 - length)) / length).clamp(0.0, 1.0);
        side - inward * (1.0 - (1.0 - down * down).sqrt())
    }

    /// Two ways square to the axis and to each other.
    pub fn sides(&self) -> [V; 2] {
        let u = unit(cross(self.axis, [0.0, 0.0, 1.0]));
        [u, cross(self.axis, u)]
    }

    /// The place at an angle round and a share of the way from mouth to base,
    /// `inset` inside the outer face, and the way out from there.
    pub fn point(&self, angle: f32, along: f32, inset: f32) -> (V, V) {
        let [u, v] = self.sides();
        let (sin, cos) = angle.sin_cos();
        let out = add(scale(u, cos), scale(v, sin));
        let radius = self.radius(along) - inset;
        let at = add(
            add(self.mouth, scale(self.axis, along * self.long)),
            scale(out, radius),
        );
        let step = 1.0 / 80.0;
        let (above, below) = ((along - step).max(0.0), (along + step).min(1.0));
        let lean = (self.radius(below) - self.radius(above)) / ((below - above) * self.long);
        (at, unit(sub(out, scale(self.axis, lean))))
    }

    /// Whether the wall or the base comes between the eye and a place.
    pub fn hides(&self, place: V) -> bool {
        const NEAR: f32 = 0.995;
        let from = scale(self.mouth, -1.0);
        let (h0, hd) = (dot(from, self.axis), dot(place, self.axis));
        // The base.
        if hd.abs() > 1.0e-6 {
            let t = (self.long - h0) / hd;
            if t > 0.0 && t < NEAR {
                let off = sub(add(from, scale(place, t)), scale(self.axis, self.long));
                if dot(off, off) < self.narrow * self.narrow {
                    return true;
                }
            }
        }
        // The wall, where the distance from the axis is the radius there.
        let w0 = sub(from, scale(self.axis, h0));
        let wd = sub(place, scale(self.axis, hd));
        // Each step of the profile is a cone of its own.
        let high = self.long / (RINGS - 1) as f32;
        (0..RINGS - 1).any(|k| {
            let top = k as f32 * high;
            let lean = (self.profile[k + 1] - self.profile[k]) / high;
            let r0 = self.profile[k] + lean * (h0 - top);
            let a = dot(wd, wd) - lean * lean * hd * hd;
            let b = 2.0 * (dot(w0, wd) - lean * hd * r0);
            let c = dot(w0, w0) - r0 * r0;
            let under = b * b - 4.0 * a * c;
            if a.abs() < 1.0e-9 || under < 0.0 {
                return false;
            }
            [-1.0, 1.0].iter().any(|sign| {
                let t = (-b + sign * under.sqrt()) / (2.0 * a);
                let h = h0 + t * hd;
                t > 0.0 && t < NEAR && h > top && h <= top + high
            })
        })
    }
}

/// Where a place falls in the photo, in pixels from its top left.
pub fn project([x, y, z]: V, size: [u32; 2]) -> [f32; 2] {
    let focal = focal(size);
    [
        size[0] as f32 / 2.0 - focal * x / z,
        size[1] as f32 / 2.0 + focal * y / z,
    ]
}

/// A photo, four bytes a pixel, top row first.
pub struct Photo {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

/// The photo's colour there, unless that is off it or on what is behind, which
/// is marked as clear.
pub fn colour(photo: &Photo, [x, y]: [f32; 2]) -> Option<[u8; 4]> {
    let [width, height] = photo.size.map(|side| side as usize);
    let (x, y) = (x - 0.5, y - 0.5);
    if !(0.0..(width - 1) as f32).contains(&x) || !(0.0..(height - 1) as f32).contains(&y) {
        return None;
    }
    let (left, top) = (x as usize, y as usize);
    let (fx, fy) = (x.fract(), y.fract());
    let nearest = (y.round() as usize) * width + x.round() as usize;
    if photo.rgba[nearest * 4 + 3] < 200 {
        return None;
    }
    let mut out = [255; 4];
    for (channel, value) in out.iter_mut().take(3).enumerate() {
        let at = |dx, dy| f32::from(photo.rgba[((top + dy) * width + left + dx) * 4 + channel]);
        let upper = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
        let lower = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
        *value = (upper + (lower - upper) * fy) as u8;
    }
    Some(out)
}

/// Walks out both ways from a texel that has none to what is seen, and tiles
/// the gap with that, back and forth, so that the hammering carries on into it
/// without being stretched.
fn borrow(
    line: impl Fn(usize) -> Option<[u8; 4]>,
    at: usize,
    long: usize,
    wraps: bool,
) -> Option<[u8; 4]> {
    /// The most of what is seen that is gone over.
    const PATCH: usize = 160;
    const SKIP: usize = 24;
    let step = |from: usize, by: isize| {
        let to = from as isize + by;
        if wraps {
            Some(to.rem_euclid(long as isize) as usize)
        } else {
            (0..long as isize).contains(&to).then_some(to as usize)
        }
    };
    let seen = |place: Option<usize>| place.and_then(&line);
    for far in 1..long {
        for way in [-1_isize, 1] {
            let Some(edge) = step(at, way * far as isize) else {
                continue;
            };
            if line(edge).is_none() {
                continue;
            }
            // Step in past the very edge, where the shine of a rim is.
            let edge = (1..=SKIP)
                .rev()
                .find_map(|k| step(edge, way * k as isize).filter(|&to| line(to).is_some()))
                .unwrap_or(edge);
            let run = (0..PATCH)
                .take_while(|&k| seen(step(edge, way * k as isize)).is_some())
                .count();
            let mut back = (far - 1) % (2 * run);
            if back >= run {
                back = 2 * run - 1 - back;
            }
            return seen(step(edge, way * back as isize));
        }
    }
    None
}

/// Whether what was seen has next to no grain: one texel is much like the next.
fn plain(seen: &[Option<[u8; 4]>]) -> bool {
    let (mut sum, mut count) = (0_usize, 0_usize);
    for pair in seen.windows(2) {
        if let [Some(a), Some(b)] = pair {
            sum += usize::from(a[1].abs_diff(b[1]));
            count += 1;
        }
    }
    sum < count * 2
}

/// Blurs the texels that were borrowed, round the cup and then along it, until
/// no edges are left among them. What was seen stays as it was.
fn soften(filled: &mut [Option<[u8; 4]>], seen: &[Option<[u8; 4]>]) {
    const REACH: usize = 48;
    for pass in 0..4 {
        let round = pass % 2 == 0;
        let place = |line: usize, i: usize| {
            if round {
                line * SIDE + i
            } else {
                i * SIDE + line
            }
        };
        for line in 0..SIDE {
            let before: Vec<[u8; 4]> = (0..SIDE)
                .map(|i| filled[place(line, i)].unwrap_or([255; 4]))
                .collect();
            // Round the cup the ends meet; along it they do not.
            let at = |i: isize| {
                let i = if round {
                    i.rem_euclid(SIDE as isize)
                } else {
                    i.clamp(0, SIDE as isize - 1)
                };
                before[i as usize]
            };
            let reach = REACH as isize;
            let mut sum = [0_usize; 4];
            for i in -reach..=reach {
                let c = at(i);
                sum = std::array::from_fn(|k| sum[k] + usize::from(c[k]));
            }
            for i in 0..SIDE {
                if seen[place(line, i)].is_none() {
                    filled[place(line, i)] = Some(sum.map(|v| (v / (2 * REACH + 1)) as u8));
                }
                let (gone, come) = (at(i as isize - reach), at(i as isize + reach + 1));
                sum = std::array::from_fn(|k| sum[k] + usize::from(come[k]) - usize::from(gone[k]));
            }
        }
    }
}

/// Keeps only the marked texels whose neighbours within `reach` are all marked.
/// The columns meet round the cup; the rows do not.
fn shrink(marked: &[bool], reach: usize) -> Vec<bool> {
    let side = SIDE as isize;
    let near = -(reach as isize)..=reach as isize;
    let round: Vec<bool> = (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = ((i % SIDE) as isize, i / SIDE);
            near.clone()
                .all(|d| marked[y * SIDE + (x + d).rem_euclid(side) as usize])
        })
        .collect();
    (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = (i % SIDE, (i / SIDE) as isize);
            near.clone()
                .all(|d| round[(y + d).clamp(0, side - 1) as usize * SIDE + x])
        })
        .collect()
}

/// How much of each texel's neighbourhood is marked, from 0 to 255.
fn feather(marked: &[bool], reach: usize) -> Vec<u8> {
    let side = SIDE as isize;
    let near = -(reach as isize)..=reach as isize;
    let count = 2 * reach + 1;
    let round: Vec<usize> = (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = ((i % SIDE) as isize, i / SIDE);
            near.clone()
                .filter(|&d| marked[y * SIDE + (x + d).rem_euclid(side) as usize])
                .count()
        })
        .collect();
    (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = (i % SIDE, (i / SIDE) as isize);
            let sum: usize = near
                .clone()
                .map(|d| round[(y + d).clamp(0, side - 1) as usize * SIDE + x])
                .sum();
            (sum * 255 / (count * count)) as u8
        })
        .collect()
}

/// Steps in a table of shades, from facing left to facing right.
pub const SHADES: usize = 32;

/// The colour of a plain surface by the way it faces, from left to right, as
/// the light that the screen gives off.
pub type Shades = [[f32; 4]; SHADES];

/// A plain thing's shades, outside and inside: what is needed to paint it from
/// any side, including those the photo does not show.
pub type Material = [Shades; 2];

/// The shades of what was seen: for each way of facing, the middle colour of
/// the texels facing that way, and for the ways not seen, the nearest one's.
fn shades(seen: &[Option<[u8; 4]>], facing: impl Fn(usize) -> f32) -> Shades {
    let mut found: Vec<[Vec<u8>; 3]> = (0..SHADES).map(|_| Default::default()).collect();
    for (i, colour) in seen.iter().enumerate() {
        let Some(colour) = colour else { continue };
        let step = ((facing(i) + 1.0) / 2.0 * SHADES as f32) as usize;
        for (channel, values) in found[step.min(SHADES - 1)].iter_mut().enumerate() {
            values.push(colour[channel]);
        }
    }
    let middle: Vec<Option<[f32; 3]>> = found
        .into_iter()
        .map(|mut channels| {
            let enough = channels[0].len() > 64;
            enough.then(|| {
                std::array::from_fn(|k| {
                    channels[k].sort_unstable();
                    let v = f32::from(channels[k][channels[k].len() / 2]) / 255.0;
                    ((v + 0.055) / 1.055).powf(2.4)
                })
            })
        })
        .collect();
    let mut filled: Vec<[f32; 3]> = (0..SHADES)
        .map(|i| {
            (0..SHADES)
                .flat_map(|far| [i.checked_sub(far), Some(i + far)])
                .flatten()
                .find_map(|j| middle.get(j).copied().flatten())
                .unwrap_or([0.5; 3])
        })
        .collect();
    // Softened, so that one step does not show against the next.
    for _ in 0..3 {
        filled = (0..SHADES)
            .map(|i| {
                let (a, b) = (filled[i.saturating_sub(1)], filled[(i + 1).min(SHADES - 1)]);
                std::array::from_fn(|k| (a[k] + 2.0 * filled[i][k] + b[k]) / 4.0)
            })
            .collect();
    }
    std::array::from_fn(|i| {
        let [r, g, b] = filled[i];
        [r, g, b, 1.0]
    })
}

/// Paints one surface of one cup: what the camera saw, and the rest borrowed.
/// The alpha of each texel says how surely it was seen.
fn surface(
    photo: &Photo,
    cups: &[Cup],
    which: usize,
    inner: bool,
) -> (Vec<[u8; 4]>, Option<Shades>, usize) {
    let cup = &cups[which];
    let facing = if inner { -1.0 } else { 1.0 };
    let inset = if inner { THICK } else { 0.0 };
    let angle = |column: usize| (column as f32 + 0.5) / SIDE as f32 * TAU;
    let seen: Vec<Option<[u8; 4]>> = (0..SIDE * SIDE)
        .map(|i| {
            let along = (i / SIDE) as f32 / (SIDE - 1) as f32;
            let (place, out) = cup.point(angle(i % SIDE), along, inset);
            let toward = facing * -dot(out, unit(place));
            // The rim itself shines far brighter than the inside below it.
            if toward < 0.1 || (inner && along < 0.03) || cup.hides(place) {
                return None;
            }
            // Keep well clear of the other cup's edge, which the places do not
            // follow to the pixel.
            let margin = 14.0 * -place[2] / focal(photo.size);
            let near = [
                [0.0, 0.0],
                [1.0, 0.0],
                [-1.0, 0.0],
                [0.0, 1.0],
                [0.0, -1.0],
                [0.7, 0.7],
                [-0.7, 0.7],
                [0.7, -0.7],
                [-0.7, -0.7],
            ];
            let beside = cups.iter().enumerate().filter(|&(i, _)| i != which);
            if beside.into_iter().any(|(_, other)| {
                near.iter()
                    .any(|[x, y]| other.hides(add(place, [x * margin, y * margin, 0.0])))
            }) {
                return None;
            }
            colour(photo, project(place, photo.size))
        })
        .collect();

    // The fitted shape is a few pixels out here and there, so what is near an
    // edge of what was seen is not trusted: inside least of all, where the
    // bright rim is just the other side of the edge.
    let marked: Vec<bool> = seen.iter().map(Option::is_some).collect();
    let sure = shrink(&marked, if inner { 12 } else { 3 });
    let seen: Vec<Option<[u8; 4]>> = seen
        .into_iter()
        .zip(&sure)
        .map(|(c, &keep)| c.filter(|_| keep))
        .collect();

    let table = plain(&seen).then(|| {
        shades(&seen, |i| {
            let along = (i / SIDE) as f32 / (SIDE - 1) as f32;
            facing * cup.point(angle(i % SIDE), along, inset).1[0]
        })
    });

    // First from higher or lower, which keeps the upright streaks.
    let mut filled = seen.clone();
    for column in 0..SIDE {
        for row in 0..SIDE {
            if filled[row * SIDE + column].is_none() {
                filled[row * SIDE + column] = borrow(|r| seen[r * SIDE + column], row, SIDE, false);
            }
        }
    }
    // A column never seen is a back: mirror the front onto it.
    let [u, v] = cup.sides();
    let eye = scale(cup.mouth, -1.0);
    let front = dot(eye, v).atan2(dot(eye, u)) + if inner { PI } else { 0.0 };
    for row in 0..SIDE {
        let line: Vec<Option<[u8; 4]>> = filled[row * SIDE..(row + 1) * SIDE].to_vec();
        for column in 0..SIDE {
            if line[column].is_none() {
                let off = (angle(column) - front + PI).rem_euclid(TAU) - PI;
                let mirrored = front + off.signum() * (PI - off.abs());
                let from = (mirrored.rem_euclid(TAU) / TAU * SIDE as f32) as usize % SIDE;
                filled[row * SIDE + column] =
                    line[from].or_else(|| borrow(|c| line[c], column, SIDE, true));
            }
        }
    }
    // On a plain glazed thing the borrowed strips show as streaks, so there
    // they are blurred away. A grained thing keeps them, as its grain.
    if table.is_some() {
        soften(&mut filled, &seen);
    }
    // What nothing reaches takes the middling colour of what was seen.
    let count = seen.iter().flatten().count();
    let middling = std::array::from_fn(|k| {
        let sum: usize = seen.iter().flatten().map(|c| usize::from(c[k])).sum();
        (sum / count.max(1)) as u8
    });
    let texels = filled
        .into_iter()
        .zip(feather(&sure, 8))
        .map(|(c, sureness)| {
            let [r, g, b, _] = c.unwrap_or(middling);
            [r, g, b, sureness]
        })
        .collect();
    (texels, table, count)
}

/// The atlas of all the surfaces: the cups side by side, the outsides above
/// the insides. With it, the material of a single plain cup.
pub fn atlas(photo: &Photo, cups: &[Cup]) -> (Vec<u8>, Option<Material>) {
    let mut tables = Vec::new();
    let mut outer = Vec::new();
    let wide = SIDE * cups.len();
    let mut atlas = vec![0; wide * SIDE * 8];
    for which in 0..cups.len() {
        for inner in [false, true] {
            let (mut painted, mut table, count) = surface(photo, cups, which, inner);
            if !inner {
                outer.clone_from(&painted);
            } else if count < SIDE * SIDE / 50 {
                painted.clone_from(&outer);
                painted.iter_mut().for_each(|texel| texel[3] = 0);
                table = tables.last().copied();
            }
            tables.extend(table);
            for (row, line) in painted.chunks(SIDE).enumerate() {
                let start = ((usize::from(inner) * SIDE + row) * wide + which * SIDE) * 4;
                atlas[start..start + SIDE * 4].copy_from_slice(line.as_flattened());
            }
        }
    }
    let material = match (cups.len(), tables.as_slice()) {
        (1, &[outside, inside]) => Some([outside, inside]),
        _ => None,
    };
    (atlas, material)
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: V,
    pub uv: [f32; 2],
    /// How far the photo itself is to be taken here, rather than the atlas:
    /// 1 where the camera saw the surface, 0 where it did not, as far as the
    /// atlas agrees; 2 takes the photo whatever the atlas says; below 0 is for
    /// what stands in front of the cups, by as much as it is below.
    pub seen: f32,
    /// The way out of the surface, and 1 if it takes the inside's shades.
    pub normal: [f32; 4],
}

/// The triangles of both cups: outside, inside, the lip and the base.
pub fn mesh(cups: &[Cup]) -> Vec<Vertex> {
    const AROUND: usize = 240;
    const ALONG: usize = 60;
    let mut out = Vec::new();
    for (which, cup) in cups.iter().enumerate() {
        let angle = |i: usize| i as f32 / AROUND as f32 * TAU;
        // The place in this cup's quarter, kept half a texel inside it.
        let uv = |i: usize, along: f32, inner: bool| {
            let half = 0.5 / SIDE as f32;
            let inside = |t: f32| half + t.clamp(0.0, 1.0) * (1.0 - 2.0 * half);
            [
                (which as f32 + inside(i as f32 / AROUND as f32)) / cups.len() as f32,
                (f32::from(u8::from(inner)) + inside(along)) / 2.0,
            ]
        };
        // Whether another cup is in front of a place.
        let behind = |place: V| {
            cups.iter()
                .enumerate()
                .any(|(other, c)| other != which && c.hides(place))
        };
        let corner = |i: usize, along: f32, inner: bool| {
            let inset = if inner { THICK } else { 0.0 };
            let (position, out) = cup.point(angle(i), along, inset);
            let facing = if inner { -1.0 } else { 1.0 };
            let toward = facing * -dot(out, unit(position));
            let hidden = cup.hides(position) || behind(position);
            Vertex {
                position,
                uv: uv(i, along, inner),
                normal: [
                    facing * out[0],
                    facing * out[1],
                    facing * out[2],
                    f32::from(u8::from(inner)),
                ],
                seen: if hidden {
                    0.0
                } else {
                    (toward / 0.06).clamp(0.0, 1.0)
                },
            }
        };
        let mut quad = |[a, b, c, d]: [Vertex; 4]| out.extend([a, b, c, a, c, d]);
        for i in 0..AROUND {
            for j in 0..ALONG {
                let [from, to] = [j, j + 1].map(|j| j as f32 / ALONG as f32);
                for inner in [false, true] {
                    quad([
                        corner(i, from, inner),
                        corner(i + 1, from, inner),
                        corner(i + 1, to, inner),
                        corner(i, to, inner),
                    ]);
                }
            }
            // The lip takes the colour of the top of the outside.
            let lip = |i: usize, inset: f32| {
                let position = cup.point(angle(i), 0.0, inset).0;
                Vertex {
                    position,
                    uv: uv(i, 0.004, false),
                    normal: [-cup.axis[0], -cup.axis[1], -cup.axis[2], 0.0],
                    // The camera looks down on the whole of the lip, so it
                    // is taken from the photo however the walls under it are.
                    seen: if behind(position) { 0.0 } else { 2.0 },
                }
            };
            quad([
                lip(i, 0.0),
                lip(i + 1, 0.0),
                lip(i + 1, THICK),
                lip(i, THICK),
            ]);
        }
        // The base takes a flat patch of the front of the outside.
        let [u, v] = cup.sides();
        let eye = scale(cup.mouth, -1.0);
        let front = dot(eye, v).atan2(dot(eye, u)).rem_euclid(TAU) / TAU;
        let centre = add(cup.mouth, scale(cup.axis, cup.long));
        let flat = |at: V| {
            let off = sub(at, centre);
            let [x, y] = [u, v].map(|way| dot(off, way) / cup.narrow);
            let column = front.clamp(0.15, 0.85) + x * 0.14;
            let row = 0.55 + y * 0.2;
            Vertex {
                position: at,
                uv: [(which as f32 + column) / cups.len() as f32, row / 2.0],
                seen: 0.0,
                normal: [-cup.axis[0], -cup.axis[1], -cup.axis[2], 1.0],
            }
        };
        for i in 0..AROUND {
            let rim = |i: usize| flat(cup.point(angle(i), 1.0, 0.0).0);
            out.extend([flat(centre), rim(i), rim(i + 1)]);
        }
    }
    out
}

/// How far a mug's handle reaches from its middle line, in the plane of its
/// bend and sideways. `half` is half the thickness traced from the side, `gap`
/// how far the line is from the cup's wall there, and `room` the furthest it
/// ever is. It flares into the wall, and is broader than it is thick, which a
/// side view cannot show.
#[allow(dead_code)]
pub fn handle_section(half: f32, gap: f32, room: f32) -> [f32; 2] {
    let reach = (half * 3.5).min(room * 0.7).max(1.0e-6);
    let near = 1.0 - (gap / reach).clamp(0.0, 1.0);
    let flare = near * near;
    [half * (1.15 + 0.5 * flare), half * (1.5 + 0.2 * flare)]
}

/// How much a point of a handle takes the shading of the wall it runs into:
/// wholly where it meets the wall, not at all once clear of it, so that no
/// edge shows round the join.
#[allow(dead_code)]
pub fn handle_blend(clear: f32, half: f32) -> f32 {
    let near = 1.0 - (clear / (half * 0.7).max(1.0e-6)).clamp(0.0, 1.0);
    near * near * (3.0 - 2.0 * near)
}
