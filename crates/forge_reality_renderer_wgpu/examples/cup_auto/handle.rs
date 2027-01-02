// SPDX-License-Identifier: GPL-3.0-or-later
//! A mug's handle, seen from the side: its middle line traced round the hole in
//! it, made into a bent bar in the plane through the cup's upright.

use std::f32::consts::TAU;

use crate::projection::{
    self, Cup, Photo, SIDE, THICK, Vertex, colour, focal, handle_blend, handle_section,
};
use crate::window::Extra;

/// Steps round the bar.
const ROUND: usize = 48;

type V = [f32; 3];

/// The middle line of a handle in the picture, and half its thickness along it,
/// both in pixels.
pub struct Handle {
    pub line: Vec<[f32; 2]>,
    pub half: Vec<f32>,
}

/// A handle's shading at a place, turned toward the wall's where it meets it.
fn blended(cup: &Cup, place: V, way: V, half: f32) -> V {
    let from: V = std::array::from_fn(|k| place[k] - cup.mouth[k]);
    let along: f32 = (0..3).map(|k| from[k] * cup.axis[k]).sum();
    let out: V = std::array::from_fn(|k| from[k] - along * cup.axis[k]);
    let far = out[0].hypot(out[1]).hypot(out[2]).max(1.0e-6);
    let share = (along / cup.long).clamp(0.0, 1.0);
    let blend = handle_blend(far - cup.radius(share), half);
    let mixed: V = std::array::from_fn(|k| way[k] * (1.0 - blend) + out[k] / far * blend);
    let size = mixed[0].hypot(mixed[1]).hypot(mixed[2]).max(1.0e-6);
    mixed.map(|v| v / size)
}

/// A place that would be inside the cup, moved out into its wall, so that the
/// ends of the handle do not come through.
fn kept_out(cup: &Cup, place: V) -> V {
    let from: V = std::array::from_fn(|k| place[k] - cup.mouth[k]);
    let along: f32 = (0..3).map(|k| from[k] * cup.axis[k]).sum();
    let out: V = std::array::from_fn(|k| from[k] - along * cup.axis[k]);
    let far = out[0].hypot(out[1]).hypot(out[2]);
    let share = along / cup.long;
    let wall = cup.radius(share) - THICK / 2.0;
    if !(0.0..=1.0).contains(&share) || far >= wall || far < 1.0e-6 {
        return place;
    }
    std::array::from_fn(|k| place[k] + out[k] * (wall / far - 1.0))
}

impl Handle {
    /// The way across the bar, in the picture, at a point of its line.
    fn across(&self, i: usize) -> [f32; 2] {
        let from = self.line[i.saturating_sub(1)];
        let to = self.line[(i + 1).min(self.line.len() - 1)];
        let [x, y] = [to[0] - from[0], to[1] - from[1]];
        let long = x.hypot(y).max(1.0e-6);
        [-y / long, x / long]
    }

    /// Whether an end of the line is far enough into the cup that none of the
    /// bar's end shows outside it.
    fn is_home(&self, photo: &Photo, cup: &Cup, end: usize) -> bool {
        let [far, down, radius] = self.in_cup(photo, cup)[end];
        far.abs() + radius <= cup.radius((down / cup.long).clamp(0.0, 1.0))
    }

    /// Carries both ends on, level, until they are in the cup. Its outline in the picture is not quite where its side is,
    /// most of all where that curves in, and an end would be left short.
    pub fn join(&mut self, photo: &Photo, cup: &Cup) {
        for first in [true, false] {
            let end = |line: &[[f32; 2]]| if first { 0 } else { line.len() - 1 };
            let i = end(&self.line);
            // Level toward the cup: heading on downward would pass under it.
            let axis = projection::project(cup.mouth, photo.size)[0];
            let toward = (axis - self.line[i][0]).signum();
            let half = self.half[i];
            for _ in 0..photo.size[0] {
                let i = end(&self.line);
                if self.is_home(photo, cup, i) {
                    break;
                }
                let at = [self.line[i][0] + toward * 2.0, self.line[i][1]];
                let place = if first { 0 } else { self.line.len() };
                self.line.insert(place, at);
                self.half.insert(place, half);
            }
        }
    }

    /// Marks the handle's pixels in the photo, so that the cup behind is not
    /// painted with them.
    pub fn mark(&self, photo: &mut Photo) {
        let width = photo.size[0] as usize;
        let pixels = photo.rgba.as_chunks_mut::<4>().0;
        for (i, ends) in self.line.windows(2).enumerate() {
            let [from, to] = [ends[0], ends[1]];
            let half = self.half[i].max(self.half[i + 1]) * 1.15;
            let [x, y] = [to[0] - from[0], to[1] - from[1]];
            let long = (x * x + y * y).max(1.0e-6);
            let low = |k: usize| (from[k].min(to[k]) - half).max(0.0) as usize;
            let high = |k: usize| (from[k].max(to[k]) + half).max(0.0) as usize;
            for row in low(1)..=high(1).min(photo.size[1] as usize - 1) {
                for column in low(0)..=high(0).min(width - 1) {
                    let [dx, dy] = [column as f32 + 0.5 - from[0], row as f32 + 0.5 - from[1]];
                    let along = ((dx * x + dy * y) / long).clamp(0.0, 1.0);
                    let alpha = &mut pixels[row * width + column][3];
                    if *alpha > 0 && (dx - along * x).hypot(dy - along * y) < half {
                        *alpha = 160;
                    }
                }
            }
        }
    }

    /// Where each point of the line is, with the bar's radius there, and the
    /// way out of the plane they lie in.
    fn placed(&self, photo: &Photo, cup: &Cup) -> (Vec<(V, f32)>, V) {
        let focal = focal(photo.size);
        // The plane holding the cup's axis and the way across the picture.
        let [_, ay, az] = cup.axis;
        let long = az.hypot(ay).max(1.0e-6);
        let normal = [0.0, az / long, -ay / long];
        let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let placed = (0..self.line.len())
            .map(|i| {
                let [u, v] = self.line[i];
                let ray = [
                    (u - photo.size[0] as f32 / 2.0) / focal,
                    -(v - photo.size[1] as f32 / 2.0) / focal,
                    -1.0,
                ];
                let far = dot(cup.mouth, normal) / dot(ray, normal);
                (ray.map(|r| r * far), self.half[i] * far / focal)
            })
            .collect();
        (placed, normal)
    }

    /// The line as the cup has it: how far out from the axis (to the right, or
    /// to the left if below 0), how far down from the mouth, and the radius.
    pub fn in_cup(&self, photo: &Photo, cup: &Cup) -> Vec<[f32; 3]> {
        self.placed(photo, cup)
            .0
            .into_iter()
            .map(|(at, radius)| {
                let from: V = std::array::from_fn(|k| at[k] - cup.mouth[k]);
                let down: f32 = (0..3).map(|k| from[k] * cup.axis[k]).sum();
                let out: V = std::array::from_fn(|k| from[k] - down * cup.axis[k]);
                let far = out[0].hypot(out[1]).hypot(out[2]);
                [far.copysign(out[0]), down, radius]
            })
            .collect()
    }

    /// The handle's triangles and colours. The camera saw one side of it; the
    /// other is given the same.
    pub fn build(&self, photo: &Photo, cup: &Cup) -> Extra {
        let (placed, normal) = self.placed(photo, cup);
        let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let points = self.line.len();
        // How far each point of the line is from the cup's wall.
        let gaps: Vec<f32> = self
            .in_cup(photo, cup)
            .iter()
            .map(|&[out, down, _]| out.abs() - cup.radius((down / cup.long).clamp(0.0, 1.0)))
            .collect();
        let room = gaps.iter().copied().fold(0.0, f32::max);
        let section = |i: usize| handle_section(placed[i].1, gaps[i], room);
        let corner = |i: usize, j: usize| {
            let (sin, cos) = (j as f32 / ROUND as f32 * TAU).sin_cos();
            let at = placed[i].0;
            let [thick, broad] = section(i);
            let [before, after] = [i.saturating_sub(1), (i + 1).min(points - 1)];
            let step: V = std::array::from_fn(|k| placed[after].0[k] - placed[before].0[k]);
            let long = dot(step, step).sqrt().max(1.0e-6);
            let [x, y] = self.across(i);
            // Across the picture is x and down; toward the eye is the normal.
            let out = [x, -y, 0.0];
            let toward = if dot(normal, at) < 0.0 { 1.0 } else { -1.0 };
            // The way out of an oval bar, leaning where it swells.
            let slope = (section(after)[0] - section(before)[0]) / long;
            let way: V =
                std::array::from_fn(|k| cos / thick * out[k] + sin / broad * toward * normal[k]);
            let size = dot(way, way).sqrt();
            let way: V =
                std::array::from_fn(|k| way[k] / size - slope * cos.abs() * step[k] / long);
            let size = dot(way, way).sqrt();
            let way = way.map(|v| v / size);
            let place: V = std::array::from_fn(|k| {
                at[k] + thick * cos * out[k] + broad * sin * toward * normal[k]
            });
            let way = blended(cup, place, way, placed[i].1);
            Vertex {
                position: kept_out(cup, place),
                normal: [way[0], way[1], way[2], 0.0],
                uv: [
                    (j as f32 + 0.5) / (ROUND + 1) as f32,
                    (i as f32 + 0.5) / points as f32,
                ],
                // The side turned to the camera takes the photo itself.
                seen: -sin.max(0.0),
            }
        };
        let mut corners = Vec::new();
        for i in 0..points - 1 {
            for j in 0..ROUND {
                let [a, b, c, d] = [
                    corner(i, j),
                    corner(i, j + 1),
                    corner(i + 1, j + 1),
                    corner(i + 1, j),
                ];
                corners.extend([a, b, c, a, c, d]);
            }
        }
        // Where there is no photo to take, the colour half way along.
        let usual = colour(photo, self.line[points / 2]).unwrap_or([200, 200, 200, 255]);
        let colours = (0..SIDE * SIDE * 2)
            .map(|texel| {
                let (column, row) = (texel % SIDE, texel / SIDE);
                let along = row as f32 / (SIDE * 2) as f32 * points as f32 - 0.5;
                let i = (along.max(0.0) as usize).min(points - 2);
                let share = (along - i as f32).clamp(0.0, 1.0);
                let turn = column as f32 / SIDE as f32 * (ROUND + 1) as f32 - 0.5;
                let cos = (turn / ROUND as f32 * TAU).cos();
                // Kept a little inside the edges, which the white runs into.
                let pixel = |i: usize| {
                    let [x, y] = self.across(i);
                    let out = cos * self.half[i] * 0.82;
                    [self.line[i][0] + x * out, self.line[i][1] + y * out]
                };
                let (from, to) = (pixel(i), pixel(i + 1));
                let at = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * share);
                colour(photo, at)
                    .or_else(|| colour(photo, self.line[i]))
                    .unwrap_or(usual)
            })
            .collect();
        Extra { colours, corners }
    }
}
