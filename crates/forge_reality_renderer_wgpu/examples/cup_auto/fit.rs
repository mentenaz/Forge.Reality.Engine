// SPDX-License-Identifier: GPL-3.0-or-later
//! Finds one upright cup in a photo: what is not the white background, the
//! outline of that, and then the cup whose own outline falls on it.

use std::f32::consts::TAU;

use anyhow::ensure;

use crate::handle::Handle;
use crate::projection::{self, Cup, MOUTH, Photo, RINGS, focal, project};

/// Points of the outline compared, and points round each rim of a tried cup.
const OUTLINE: usize = 180;
const ROUND: usize = 64;
/// The width of a cup's lip, as a share of the mouth's radius.
const LIP: f32 = 0.06;
/// Points along a handle.
const POINTS: usize = 48;
/// How far off straight sides may be, as a share of the width, before curved
/// ones are tried.
const CURVED: f32 = 0.008;
/// How far, as a share of the cup's width, the outlines may be apart.
const ALLOWED: f32 = 0.012;
/// The same for a mug, whose body is half guessed and whose foot is rounded.
const ALLOWED_MUG: f32 = 0.022;

pub struct Found {
    pub cup: Cup,
    /// How far the outlines are apart, in pixels.
    pub off: f32,
    pub handle: Option<Handle>,
}

type P = [f32; 2];

/// What was told apart in a picture.
struct Apart {
    /// The pixels of the thing in front, holes and all.
    inside: Vec<bool>,
    /// The pixels as white as what is behind.
    pale: Vec<bool>,
    /// The pale ones that run in from the edges, or are clear.
    behind: Vec<bool>,
}

/// Every pixel that can be walked to from `from` through those `may` allows.
fn spread(
    [width, height]: [usize; 2],
    from: Vec<usize>,
    may: &dyn Fn(usize) -> bool,
    done: &mut [bool],
) -> Vec<usize> {
    let mut stack = from;
    let mut piece = Vec::new();
    while let Some(i) = stack.pop() {
        if done[i] || !may(i) {
            continue;
        }
        done[i] = true;
        piece.push(i);
        let (x, y) = (i % width, i / width);
        if x > 0 {
            stack.push(i - 1);
        }
        if x + 1 < width {
            stack.push(i + 1);
        }
        if y > 0 {
            stack.push(i - width);
        }
        if y + 1 < height {
            stack.push(i + width);
        }
    }
    piece
}

/// Gives to the background whatever stands out from it by only a few pixels:
/// the specks and fringes that a much saved picture has round its edges.
fn trim([width, height]: [usize; 2], behind: &mut [bool]) {
    const REACH: usize = 3;
    // Whether each pixel has one marked within reach, along and then down.
    let near = |marked: &[bool]| -> Vec<bool> {
        let along: Vec<bool> = (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                let to = (x + REACH).min(width - 1);
                (x.saturating_sub(REACH)..=to).any(|x| marked[y * width + x])
            })
            .collect();
        (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                let to = (y + REACH).min(height - 1);
                (y.saturating_sub(REACH)..=to).any(|y| along[y * width + x])
            })
            .collect()
    };
    // What is well inside the thing, then grown back out again.
    let deep: Vec<bool> = near(behind).iter().map(|&n| !n).collect();
    for (behind, kept) in behind.iter_mut().zip(near(&deep)) {
        *behind |= !kept;
    }
}

/// Tells the thing in front, the largest piece not joined to the background,
/// from what is behind it.
fn thing(photo: &Photo) -> anyhow::Result<Apart> {
    let sides = photo.size.map(|side| side as usize);
    let [width, height] = sides;
    ensure!(width >= 64 && height >= 64, "the picture is too small");
    let pixels = photo.rgba.as_chunks::<4>().0;
    let edge: Vec<usize> = (0..width)
        .flat_map(|x| [x, (height - 1) * width + x])
        .chain((0..height).flat_map(|y| [y * width, y * width + width - 1]))
        .collect();
    // How light the background is and how far from grey, from round the edge:
    // it may be plain white, or the checks that stand for nothing.
    let light = |p: &[u8; 4]| p[0].min(p[1]).min(p[2]);
    let tint = |p: &[u8; 4]| p[0].max(p[1]).max(p[2]) - light(p);
    let mut lights: Vec<u8> = edge.iter().map(|&i| light(&pixels[i])).collect();
    let mut tints: Vec<u8> = edge.iter().map(|&i| tint(&pixels[i])).collect();
    lights.sort_unstable();
    tints.sort_unstable();
    let limit = lights[lights.len() / 50].saturating_sub(3).max(200);
    let tinted = tints[tints.len() * 49 / 50].saturating_add(3);
    let pale: Vec<bool> = pixels
        .iter()
        .map(|p| p[3] < 128 || (light(p) >= limit && tint(p) <= tinted))
        .collect();
    let mut behind = vec![false; width * height];
    spread(sides, edge, &|i| pale[i], &mut behind);
    trim(sides, &mut behind);
    let mut done = behind.clone();
    let mut largest = Vec::new();
    for i in 0..width * height {
        let piece = spread(sides, vec![i], &|j| !behind[j], &mut done);
        if piece.len() > largest.len() {
            largest = piece;
        }
    }
    ensure!(
        largest.len() > width * height / 50,
        "nothing stands out from a white background"
    );
    let mut inside = vec![false; width * height];
    for i in largest {
        let (x, y) = (i % width, i / width);
        ensure!(
            x > 0 && y > 0 && x + 1 < width && y + 1 < height,
            "what is in the picture runs off its edge, or the background is not white"
        );
        inside[i] = true;
    }
    Ok(Apart {
        inside,
        pale,
        behind,
    })
}

/// The first and last pixel of a row that are of the thing.
fn ends(row: &[bool]) -> Option<(usize, usize)> {
    Some((row.iter().position(|&v| v)?, row.iter().rposition(|&v| v)?))
}

/// Looks for a handle: one side reaching well past the other. If there is one,
/// gives the thing without it, that side made as the other is about the middle,
/// with the way it lies, and the middle.
fn without_handle(inside: &[bool], [width, height]: [usize; 2]) -> (Vec<bool>, Option<(f32, f32)>) {
    let rows: Vec<Option<(usize, usize)>> = inside.chunks(width).map(ends).collect();
    let filled: Vec<usize> = (0..height).filter(|&y| rows[y].is_some()).collect();
    let (Some(&top), Some(&bottom)) = (filled.first(), filled.last()) else {
        return (inside.to_vec(), None);
    };
    // The rim is above any handle, so its rows say where the middle is.
    let rim = top + 2..top + 2 + (bottom - top) / 12;
    let middles: Vec<f32> = rim
        .filter_map(|y| rows[y])
        .map(|(a, b)| (a + b + 1) as f32 / 2.0)
        .collect();
    let middle = middles.iter().sum::<f32>() / middles.len().max(1) as f32;
    let reach = |side: f32| {
        rows.iter()
            .flatten()
            .map(|&(a, b)| {
                let end = if side > 0.0 { b + 1 } else { a };
                side * (end as f32 - middle)
            })
            .fold(0.0, f32::max)
    };
    let (right, left) = (reach(1.0), reach(-1.0));
    let side = if right > left * 1.15 {
        1.0
    } else if left > right * 1.15 {
        -1.0
    } else {
        return (inside.to_vec(), None);
    };
    let mut body = inside.to_vec();
    for (y, row) in body.chunks_mut(width).enumerate() {
        let Some((a, b)) = rows[y] else { continue };
        let other = if side > 0.0 {
            middle - a as f32
        } else {
            (b + 1) as f32 - middle
        };
        for (x, pixel) in row.iter_mut().enumerate() {
            if side * (x as f32 + 0.5 - middle) > other {
                *pixel = false;
            }
        }
    }
    (body, Some((side, middle)))
}

/// Traces a handle's middle line: out from the middle of the hole in it, each
/// way that does not run into the body.
fn trace(
    apart: &Apart,
    gone: &[bool],
    body: &[bool],
    sides: [usize; 2],
    side: f32,
    middle: f32,
) -> Option<(Handle, Vec<usize>)> {
    let [width, height] = sides;
    let half_body = body
        .chunks(width)
        .filter_map(ends)
        .map(|(a, b)| (b + 1 - a) as f32 / 2.0)
        .fold(0.0, f32::max);
    // The largest hole that lies out beyond the body.
    let mut done = apart.behind.clone();
    let mut hole: Vec<usize> = Vec::new();
    for i in 0..width * height {
        let may = |j: usize| apart.pale[j] && apart.inside[j];
        let piece = spread(sides, vec![i], &may, &mut done);
        let beyond = piece
            .iter()
            .map(|&j| side * ((j % width) as f32 - middle))
            .sum::<f32>()
            / piece.len().max(1) as f32;
        if piece.len() > hole.len() && beyond > half_body * 0.9 {
            hole = piece;
        }
    }
    if hole.len() < width * height / 500 {
        return None;
    }
    let mean = |f: &dyn Fn(usize) -> usize| {
        hole.iter().map(|&i| f(i) as f32).sum::<f32>() / hole.len() as f32 + 0.5
    };
    let centre = [mean(&|i| i % width), mean(&|i| i / width)];
    let at = |p: [f32; 2]| {
        let inside = p[0] >= 0.0 && p[1] >= 0.0 && p[0] < width as f32 && p[1] < height as f32;
        inside.then(|| p[1] as usize * width + p[0] as usize)
    };
    let hollow: std::collections::HashSet<usize> = hole.iter().copied().collect();
    let mut found: Vec<([f32; 2], f32)> = Vec::new();
    // From under the hole, round the far side, to over it.
    for step in -50..=50_i8 {
        let angle = (f32::from(step) * 2.8).to_radians();
        let way = [side * angle.cos(), -angle.sin()];
        let point = |far: f32| [centre[0] + way[0] * far, centre[1] + way[1] * far];
        let walk = |from: f32, on: &dyn Fn(usize) -> bool| {
            (0..width)
                .map(|k| from + k as f32)
                .find(|&far| !at(point(far)).is_some_and(on))
        };
        let Some(inner) = walk(0.0, &|i| hollow.contains(&i)) else {
            continue;
        };
        if at(point(inner + 2.0)).is_none_or(|i| body[i]) {
            continue;
        }
        // The hole is only its plainly pale part: what is still background past
        // it is not the handle's.
        let Some(inner) = walk(inner, &|i| gone[i]) else {
            continue;
        };
        let Some(outer) = walk(inner, &|i| !gone[i]) else {
            continue;
        };
        found.push((point((inner + outer) / 2.0), (outer - inner) / 2.0));
    }
    if found.len() < 12 {
        return None;
    }
    // A way that crosses the handle on the slant is longer than it is thick.
    let found: Vec<([f32; 2], f32)> = (0..found.len())
        .map(|i| {
            let (a, b) = (
                found[i.saturating_sub(3)].0,
                found[(i + 3).min(found.len() - 1)].0,
            );
            let along = [b[0] - a[0], b[1] - a[1]];
            let (mid, half) = found[i];
            let way = [mid[0] - centre[0], mid[1] - centre[1]];
            let cross = along[0] * way[1] - along[1] * way[0];
            let long = along[0].hypot(along[1]) * way[0].hypot(way[1]);
            (mid, half * (cross.abs() / long.max(1.0e-6)).max(0.6))
        })
        .collect();
    let mut found = found;
    // Where the handle joins, a way can run on into the body and come out far
    // off: those are much too thick.
    let mut halves: Vec<f32> = found.iter().map(|f| f.1).collect();
    halves.sort_by(f32::total_cmp);
    let usual = halves[halves.len() / 2];
    found.retain(|f| f.1 < usual * 1.6 && f.1 > 1.5);
    // Near the body the handle widens into it, and the middle of that wanders.
    // So only what is clear of the joins is followed.
    // The body's half width at each height, as the side without the handle has
    // it, since a curved one is not the same all the way down.
    let halves: Vec<f32> = body
        .chunks(width)
        .map(|row| {
            ends(row).map_or(half_body, |(a, b)| {
                if side > 0.0 {
                    middle - a as f32
                } else {
                    (b + 1) as f32 - middle
                }
            })
        })
        .collect();
    let clear = |p: [f32; 2]| {
        let row = (p[1].max(0.0) as usize).min(height - 1);
        side * (p[0] - middle) - halves[row]
    };
    found.retain(|f| clear(f.0) > usual * 2.0);
    if found.len() < 12 {
        return None;
    }
    // The two arms are followed on into the body, a column at a time, so that
    // their own shape and thickness are kept and not guessed.
    let arm = |x: f32, y: f32| at([x, y]).is_some_and(|i| !gone[i] && !hollow.contains(&i));
    let follow = |from: [f32; 2]| -> Vec<[f32; 3]> {
        let mut columns: Vec<[f32; 3]> = Vec::new();
        let [mut x, mut y] = from;
        while clear([x, y]) > 0.0 {
            x -= side;
            if !arm(x, y) {
                break;
            }
            let reach = |way: f32| {
                (1..height)
                    .map(|k| k as f32)
                    .find(|&k| !arm(x, y + way * k))
                    .unwrap_or(0.0)
            };
            let [up, down] = [reach(-1.0), reach(1.0)];
            let half = (up + down - 1.0) / 2.0;
            // Wider than this and the column has run up into something else.
            if half > usual * 2.0 {
                break;
            }
            y += (down - up) / 2.0;
            columns.push([x, y, half]);
        }
        // A column cuts a sloping arm on the slant, which is longer than across.
        (0..columns.len())
            .map(|i| {
                let [a, b] = [
                    columns[i.saturating_sub(6)],
                    columns[(i + 6).min(columns.len() - 1)],
                ];
                let slope = (b[1] - a[1]) / (b[0] - a[0]).abs().max(1.0);
                let [x, y, half] = columns[i];
                let across = half / slope.clamp(-1.5, 1.5).hypot(1.0);
                // A little fuller into the join, as the fillet there is.
                [x, y, across.min(usual * 1.35)]
            })
            .collect()
    };
    let traced: Vec<[f32; 3]> = found.iter().map(|f| [f.0[0], f.0[1], usual]).collect();
    let mut lower = follow(found[0].0);
    let upper = follow(found[found.len() - 1].0);
    lower.reverse();
    let mut line: Vec<[f32; 3]> = lower.into_iter().chain(traced).chain(upper).collect();
    // Each end is carried on, level, into the body.
    for first in [true, false] {
        let [x, y, end] = line[if first { 0 } else { line.len() - 1 }];
        let mut at = [x, y];
        for _ in 0..width {
            if clear(at) <= -half_body * 0.06 {
                break;
            }
            at[0] -= side;
        }
        let place = if first { 0 } else { line.len() };
        line.insert(place, [at[0], at[1], end]);
    }
    let mut line = evenly(&line, POINTS);
    for _ in 0..24 {
        line = (0..POINTS)
            .map(|i| {
                let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(POINTS - 1)]);
                if i == 0 || i == POINTS - 1 {
                    line[i]
                } else {
                    std::array::from_fn(|k| (a[k] + 2.0 * line[i][k] + b[k]) / 4.0)
                }
            })
            .collect();
    }
    let half = line.iter().map(|p| p[2]).collect();
    let line = line.iter().map(|p| [p[0], p[1]]).collect();
    Some((Handle { line, half }, hole))
}

/// `count` points along a line, the same distance apart in the picture; what
/// is past the first two numbers is carried along with them.
fn evenly<const N: usize>(line: &[[f32; N]], count: usize) -> Vec<[f32; N]> {
    let mut far = vec![0.0];
    for pair in line.windows(2) {
        let [x, y] = [pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]];
        far.push(far[far.len() - 1] + x.hypot(y));
    }
    let whole = far[far.len() - 1];
    (0..count)
        .map(|i| {
            let want = whole * i as f32 / (count - 1) as f32;
            let at = far.partition_point(|&d| d < want).clamp(1, line.len() - 1);
            let share = (want - far[at - 1]) / (far[at] - far[at - 1]).max(1.0e-6);
            let share = share.clamp(0.0, 1.0);
            std::array::from_fn(|k| line[at - 1][k] + (line[at][k] - line[at - 1][k]) * share)
        })
        .collect()
}

/// The ends of every row and every column of the thing, which for a cup's
/// rounded shape are its whole outline.
fn outline(inside: &[bool], [width, height]: [usize; 2]) -> Vec<P> {
    let mut points = Vec::new();
    for y in 0..height {
        let row = &inside[y * width..(y + 1) * width];
        if let (Some(a), Some(b)) = (row.iter().position(|&v| v), row.iter().rposition(|&v| v)) {
            points.push([a as f32, y as f32 + 0.5]);
            points.push([b as f32 + 1.0, y as f32 + 0.5]);
        }
    }
    for x in 0..width {
        let mut column = (0..height).filter(|&y| inside[y * width + x]);
        if let Some(a) = column.next() {
            let b = column.next_back().unwrap_or(a);
            points.push([x as f32 + 0.5, a as f32]);
            points.push([x as f32 + 0.5, b as f32 + 1.0]);
        }
    }
    points
}

/// The outline round some points, all of it bulging outward.
fn hull(mut points: Vec<P>) -> Vec<P> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let half = |points: &mut dyn Iterator<Item = &P>| {
        let mut out: Vec<P> = Vec::new();
        for &p in points {
            while let [.., a, b] = out[..] {
                let turn = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                if turn > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut all = half(&mut points.iter());
    all.extend(half(&mut points.iter().rev()));
    all
}

/// The square of how far a point is from a closed line.
fn away(p: P, line: &[P]) -> f32 {
    let mut least = f32::MAX;
    let mut a = line.last().copied().unwrap_or(p);
    for &b in line {
        let d = [b[0] - a[0], b[1] - a[1]];
        let q = [p[0] - a[0], p[1] - a[1]];
        let along = (q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1] + 1.0e-9);
        let t = along.clamp(0.0, 1.0);
        least = least.min((q[0] - t * d[0]).powi(2) + (q[1] - t * d[1]).powi(2));
        a = b;
    }
    least
}

/// A cup from the seven numbers sought, which are mostly as they look in the
/// picture, so that each changes one thing: where the middle of its mouth is
/// and how wide half the mouth is, all in pixels; how it leans toward the eye
/// and to the side; its base's radius and its length.
fn cup([u, v, half, tip, roll, narrow, long]: [f32; 7], size: [u32; 2]) -> Cup {
    let focal = focal(size);
    let z = -focal * MOUTH / half;
    let mouth = [
        -(u - size[0] as f32 / 2.0) * z / focal,
        (v - size[1] as f32 / 2.0) * z / focal,
        z,
    ];
    let axis = [roll.sin() * tip.cos(), -roll.cos() * tip.cos(), -tip.sin()];
    Cup::new(mouth, axis, 1.0, narrow, long)
}

/// Whether a cup's sides are straight.
fn straight(cup: &Cup) -> bool {
    (1..RINGS - 1).all(|k| {
        let line = cup.wide + (cup.narrow - cup.wide) * k as f32 / (RINGS - 1) as f32;
        (cup.profile[k] - line).abs() < 1.0e-5
    })
}

/// The outline the camera would see of a cup: round both of its rims, and if
/// its sides curve, round every step between.
fn seen(cup: &Cup, size: [u32; 2]) -> Vec<P> {
    let steps = if straight(cup) { 2 } else { RINGS };
    let rings = (0..steps).flat_map(|k| ring(cup, k as f32 / (steps - 1) as f32, size));
    hull(rings.collect())
}

/// A circle round a cup as the camera sees it.
fn ring(cup: &Cup, along: f32, size: [u32; 2]) -> impl Iterator<Item = P> {
    (0..ROUND).map(move |i| {
        let angle = i as f32 / ROUND as f32 * std::f32::consts::TAU;
        project(cup.point(angle, along, 0.0).0, size)
    })
}

/// How far a cup's outline and the photo's are apart, as `cost` has it.
fn apart_by(cup: &Cup, marks: &[P], around: &[P], size: [u32; 2]) -> f32 {
    let tried = seen(cup, size);
    let there: f32 = marks.iter().map(|&p| away(p, &tried)).sum::<f32>() / marks.len() as f32;
    let back: f32 = tried.iter().map(|&p| away(p, around)).sum::<f32>() / tried.len() as f32;
    there + back
}

/// Replaces measured sides with the smooth curve nearest to them that only
/// ever bellies out: how far they draw in from the mouth is made of a few
/// powers of the depth, none taken away, the high ones rounding the foot.
fn rounded(cup: &mut Cup) {
    const POWERS: [i32; 4] = [1, 3, 6, 14];
    let depth = |k: usize| k as f32 / (RINGS - 1) as f32;
    let drawn_in: [f32; RINGS] = std::array::from_fn(|k| cup.wide - cup.profile[k]);
    let mut amounts = [0.0_f32; POWERS.len()];
    // Each amount in turn is made the best for the others, until they settle.
    for _ in 0..2000 {
        for (which, &power) in POWERS.iter().enumerate() {
            let (mut with, mut own) = (0.0, 0.0);
            for (k, &drawn) in drawn_in.iter().enumerate() {
                let others: f32 = POWERS
                    .iter()
                    .zip(amounts)
                    .enumerate()
                    .filter(|&(other, _)| other != which)
                    .map(|(_, (&p, amount))| amount * depth(k).powi(p))
                    .sum();
                let term = depth(k).powi(power);
                with += term * (drawn - others);
                own += term * term;
            }
            amounts[which] = (with / own).max(0.0);
        }
    }
    for (k, radius) in cup.profile.iter_mut().enumerate() {
        let drawn: f32 = POWERS
            .iter()
            .zip(amounts)
            .map(|(&p, amount)| amount * depth(k).powi(p))
            .sum();
        *radius = (cup.wide - drawn).max(cup.wide * 0.15);
    }
    cup.narrow = cup.profile[RINGS - 1];
}

/// Curves a straight cup's sides until they follow the photo's, ring by ring,
/// and lengthens it until its foot is where the photo's is.
fn bend(mut cup: Cup, body: &[bool], width: usize, size: [u32; 2]) -> Cup {
    let rows: Vec<Option<(usize, usize)>> = body.chunks(width).map(ends).collect();
    let Some(bottom) = rows.iter().rposition(Option::is_some) else {
        return cup;
    };
    // One pixel, as a length at the cup's distance.
    let pixel = -cup.mouth[2] / focal(size);
    for _ in 0..40 {
        let mut next = cup.profile;
        for k in 1..RINGS {
            let along = k as f32 / (RINGS - 1) as f32;
            let points: Vec<P> = ring(&cup, along, size).collect();
            let by_x = |a: &&P, b: &&P| a[0].total_cmp(&b[0]);
            let (Some(left), Some(right)) =
                (points.iter().min_by(by_x), points.iter().max_by(by_x))
            else {
                continue;
            };
            let edge = |y: f32| rows[(y.max(0.0) as usize).min(bottom)];
            let (Some((a, _)), Some((_, b))) = (edge(left[1]), edge(right[1])) else {
                continue;
            };
            let narrow_by = (left[0] - a as f32 + (b + 1) as f32 - right[0]) / 2.0;
            next[k] =
                (cup.profile[k] + narrow_by * pixel * 0.5).clamp(cup.wide * 0.15, cup.wide * 1.3);
        }
        // Eased, so that one ring does not stand out from the next.
        for k in 1..RINGS - 1 {
            cup.profile[k] = next[k] * 0.8 + (next[k - 1] + next[k + 1]) * 0.1;
        }
        cup.profile[RINGS - 1] = next[RINGS - 1];
        cup.narrow = cup.profile[RINGS - 1];
        let lowest = ring(&cup, 1.0, size).map(|p| p[1]).fold(f32::MIN, f32::max);
        cup.long += ((bottom + 1) as f32 - lowest) * pixel * 0.5;
    }
    rounded(&mut cup);
    cup
}

/// Whether the numbers make a cup at all.
fn makes_a_cup([_, _, half, _, roll, narrow, long]: [f32; 7]) -> bool {
    half > 8.0 && roll.abs() < 0.5 && (0.08..0.8).contains(&narrow) && (0.15..3.0).contains(&long)
}

/// How far each step of a cup's sides stands out from a straight line.
fn bulge(cup: &Cup) -> [f32; RINGS] {
    std::array::from_fn(|k| {
        let share = k as f32 / (RINGS - 1) as f32;
        cup.profile[k] - (cup.wide + (cup.narrow - cup.wide) * share)
    })
}

/// A straight cup given those curves.
fn bulged(mut cup: Cup, curve: [f32; RINGS]) -> Cup {
    for (radius, out) in cup.profile.iter_mut().zip(curve) {
        *radius += out;
    }
    cup
}

/// How badly a tried cup's outline and the photo's differ, each from the other.
fn cost(values: [f32; 7], marks: &[P], around: &[P], size: [u32; 2]) -> f32 {
    if !makes_a_cup(values) {
        return f32::MAX;
    }
    apart_by(&cup(values, size), marks, around, size)
}

/// Walks downhill from a guess, by the method of Nelder and Mead.
fn settle(cost: &dyn Fn([f32; 7]) -> f32, start: [f32; 7], step: [f32; 7]) -> ([f32; 7], f32) {
    let mut corners: Vec<([f32; 7], f32)> = (0..8)
        .map(|i| {
            let mut at = start;
            if i > 0 {
                at[i - 1] += step[i - 1];
            }
            (at, cost(at))
        })
        .collect();
    for _ in 0..600 {
        corners.sort_by(|a, b| a.1.total_cmp(&b.1));
        if corners[7].1 - corners[0].1 < 1.0e-3 {
            break;
        }
        let (worst, high) = corners[7];
        let middle: [f32; 7] =
            std::array::from_fn(|j| corners[..7].iter().map(|c| c.0[j]).sum::<f32>() / 7.0);
        let toward = |k: f32| {
            let at: [f32; 7] = std::array::from_fn(|j| middle[j] + k * (middle[j] - worst[j]));
            (at, cost(at))
        };
        let turned = toward(1.0);
        if turned.1 < corners[0].1 {
            let further = toward(2.0);
            corners[7] = if further.1 < turned.1 {
                further
            } else {
                turned
            };
        } else if turned.1 < corners[6].1 {
            corners[7] = turned;
        } else {
            let closer = toward(if turned.1 < high { 0.5 } else { -0.5 });
            if closer.1 < turned.1.min(high) {
                corners[7] = closer;
            } else {
                let best = corners[0].0;
                for corner in corners.iter_mut().skip(1) {
                    let at = std::array::from_fn(|j| (corner.0[j] + best[j]) / 2.0);
                    *corner = (at, cost(at));
                }
            }
        }
    }
    corners.sort_by(|a, b| a.1.total_cmp(&b.1));
    corners[0]
}

/// Where the near side of the rim crosses the middle of the cup, if a drink
/// shows it: coming up the cup, the first place far richer in colour than the
/// cup is. An empty white cup gives nothing to go by.
fn rim_front(photo: &Photo, body: &[bool]) -> Option<f32> {
    let width = photo.size[0] as usize;
    let rows: Vec<Option<(usize, usize)>> = body.chunks(width).map(ends).collect();
    let top = rows.iter().position(Option::is_some)?;
    let bottom = rows.iter().rposition(Option::is_some)?;
    let high = bottom - top;
    let (a, b) = rows[top + high / 2]?;
    let middle = (a + b) / 2;
    // How strong the colour is, and how light, across a few pixels of a row.
    let look = |y: usize| {
        let across = middle.saturating_sub(4)..=(middle + 4).min(width - 1);
        let mut sum = [0, 0];
        for x in across.clone() {
            let p = &photo.rgba[(y * width + x) * 4..];
            let (least, most) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            sum[0] += u32::from(most - least);
            sum[1] += u32::from(most);
        }
        sum.map(|v| v / across.clone().count() as u32)
    };
    let below = top + high / 2..top + high * 3 / 4;
    let usual = below
        .map(look)
        .fold([0, 0], |sum, of| [sum[0] + of[0], sum[1] + of[1]])
        .map(|v| v / (high / 4).max(1) as u32);
    // The drink: richer in colour than the cup below it, or far darker, as
    // black coffee is.
    let drink = |y: usize| {
        let [tint, light] = look(y);
        tint > usual[0] + 30 || light * 5 < usual[1] * 2
    };
    let found = (top..top + high * 2 / 5)
        .rev()
        .find(|&y| (0..4).all(|up| drink(y.saturating_sub(up))))?;
    Some((found + 1) as f32)
}

/// How far a cup's near rim is from where the drink shows it to be, in the same
/// measure as the outlines' distance.
fn rim_apart(cup: &Cup, front: Option<f32>, size: [u32; 2]) -> f32 {
    front.map_or(0.0, |front| {
        // What is seen of the drink ends at the inside of the lip, not at
        // the outside of the rim.
        let lowest = (0..ROUND)
            .map(|i| {
                let angle = i as f32 / ROUND as f32 * TAU;
                projection::project(cup.point(angle, 0.0, cup.wide * LIP).0, size)[1]
            })
            .fold(f32::MIN, f32::max);
        (lowest - front) * (lowest - front) * 0.3
    })
}

/// Marks as clear the neutral greys and whites of a checked background that lie
/// beyond the body on the handle's side. It changes only what is painted.
fn clear_checks(photo: &mut Photo, body: &[bool], side: f32, middle: f32) {
    let width = photo.size[0] as usize;
    let corner = &photo.rgba[..width * 4 * 16];
    let lights = corner.as_chunks::<4>().0.iter().map(|p| p[1]);
    let (Some(low), Some(high)) = (lights.clone().min(), lights.max()) else {
        return;
    };
    if high - low <= 10 {
        return;
    }
    for (row, pixels) in body.chunks(width).zip(photo.rgba.chunks_mut(width * 4)) {
        let edge = ends(row).map(|(a, b)| {
            if side > 0.0 {
                (b + 1) as f32 - middle
            } else {
                middle - a as f32
            }
        });
        for (x, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let beyond = side * (x as f32 + 0.5 - middle) > edge.unwrap_or(0.0) + 1.0;
            let grey = p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) <= 2;
            if beyond && grey && p[1] >= low.saturating_sub(4) {
                p[3] = 0;
            }
        }
    }
}

/// Finds the cup in a photo, or says why not.
///
/// Marks the photo's background as clear, so that it is not painted with.
pub fn find(photo: &mut Photo) -> anyhow::Result<Found> {
    let apart = thing(photo)?;
    let sides = photo.size.map(|side| side as usize);
    for (pixel, &behind) in photo
        .rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(&apart.behind)
    {
        pixel[3] = if behind { 0 } else { 255 };
    }
    let (body, lies) = without_handle(&apart.inside, sides);
    // A checked background can be shut in between the handle and the body,
    // where it was not reached. It is cleared before the handle is traced, so
    // that it is not taken for part of it.
    if let Some((side, middle)) = lies {
        clear_checks(photo, &body, side, middle);
    }
    let gone: Vec<bool> = photo
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[3] == 0)
        .collect();
    let traced = lies.and_then(|(side, middle)| trace(&apart, &gone, &body, sides, side, middle));
    // What shows through a handle is background too, not to be painted with.
    let handle = traced.map(|(handle, hole)| {
        for i in hole {
            photo.rgba[i * 4 + 3] = 0;
        }
        handle
    });
    // Only a side with a hole through it is a handle; anything else sticking
    // out stays, and is judged with the rest.
    let shape = if handle.is_some() {
        &body
    } else {
        &apart.inside
    };
    let all = outline(shape, sides);
    let marks: Vec<P> = all
        .iter()
        .step_by((all.len() / OUTLINE).max(1))
        .copied()
        .collect();
    let least = |k: usize| all.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
    let most = |k: usize| all.iter().map(|p| p[k]).fold(f32::MIN, f32::max);
    let (left, right, top, bottom) = (least(0), most(0), least(1), most(1));
    let (wide, high) = (right - left, bottom - top);

    // A first guess from the box it fills, tried leaning a little and more.
    let around = hull(all.clone());
    let front = rim_front(photo, shape);
    let score = |v: [f32; 7]| {
        let apart = cost(v, &marks, &around, photo.size);
        if makes_a_cup(v) {
            apart + rim_apart(&cup(v, photo.size), front, photo.size)
        } else {
            apart
        }
    };
    let mut best: Option<([f32; 7], f32)> = None;
    let guesses = [0.08_f32, 0.25, 0.5]
        .into_iter()
        .flat_map(|tip| [(tip, 0.75), (tip, 0.98)]);
    for (tip, taper) in guesses {
        let half = wide / 2.0;
        let rim = half * tip.sin();
        let long = (high - rim) / (wide / (2.0 * MOUTH));
        let u = (left + right) / 2.0;
        let mut at = [u, top + rim, half, tip, 0.0, MOUTH * taper, long];
        let mut step = [wide * 0.03, high * 0.03, wide * 0.02, 0.12, 0.03, 0.04, 0.1];
        let mut value = f32::MAX;
        // Started again from where it settled, as it can stall short.
        for _ in 0..4 {
            (at, value) = settle(&score, at, step);
            step = step.map(|s| s * 0.6);
        }
        if best.is_none_or(|(_, least)| value < least) {
            best = Some((at, value));
        }
    }
    let Some((values, _)) = best else {
        anyhow::bail!("no cup could be tried");
    };
    let mut found = cup(values, photo.size);
    let mut off = (apart_by(&found, &marks, &around, photo.size) / 2.0).sqrt();
    let mut least =
        apart_by(&found, &marks, &around, photo.size) + rim_apart(&found, front, photo.size);
    // Straight sides that do not fit are tried curved.
    if off > wide * CURVED {
        let mut values = values;
        let mut curved = found;
        // The curve changes what the best lean and place are, and they change
        // what the best curve is, so each is found again after the other.
        for _ in 0..4 {
            curved = bend(curved, shape, sides[0], photo.size);
            let curve = bulge(&curved);
            values[5] = curved.narrow;
            values[6] = curved.long;
            let score = |v: [f32; 7]| {
                if makes_a_cup(v) {
                    let tried = bulged(cup(v, photo.size), curve);
                    apart_by(&tried, &marks, &around, photo.size)
                        + rim_apart(&tried, front, photo.size)
                } else {
                    f32::MAX
                }
            };
            let step = [
                wide * 0.01,
                high * 0.01,
                wide * 0.005,
                0.08,
                0.01,
                0.01,
                0.03,
            ];
            (values, _) = settle(&score, values, step);
            curved = bulged(cup(values, photo.size), curve);
            let outline = apart_by(&curved, &marks, &around, photo.size);
            let all = outline + rim_apart(&curved, front, photo.size);
            if all < least {
                (found, off, least) = (curved, (outline / 2.0).sqrt(), all);
            }
        }
    }
    // A curved cup is rounded under too, which its outline hardly shows.
    if !straight(&found) {
        found.foot = [0.12, found.narrow * 0.2];
    }
    let allowed = if handle.is_some() {
        ALLOWED_MUG
    } else {
        ALLOWED
    };
    ensure!(
        off < wide * allowed,
        "this is not one upright tapered cup: the nearest is {off:.0} pixels off its outline"
    );
    Ok(Found {
        cup: found,
        off,
        handle,
    })
}

#[cfg(test)]
mod tests {
    use super::{cup, find, seen};
    use crate::projection::{MOUTH, Photo, RINGS};

    /// A white picture with the outlines given filled in.
    fn picture(size: [u32; 2], outlines: &[Vec<[f32; 2]>]) -> Photo {
        let mut rgba = vec![255; (size[0] * size[1] * 4) as usize];
        for (i, pixel) in rgba.chunks_exact_mut(4).enumerate() {
            let p = [
                (i as u32 % size[0]) as f32 + 0.5,
                (i as u32 / size[0]) as f32 + 0.5,
            ];
            let within = outlines.iter().any(|line| {
                let mut a = line[line.len() - 1];
                line.iter().all(|&b| {
                    let side = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                    a = b;
                    side >= 0.0
                })
            });
            if within {
                pixel[..3].copy_from_slice(&[150, 80, 40]);
            }
        }
        Photo { size, rgba }
    }

    #[test]
    fn a_drawn_cup_is_found_again() {
        let size = [500, 600];
        let drawn = cup([255.0, 130.0, 128.0, 0.25, 0.03, 0.23, 0.95], size);
        let mut photo = picture(size, &[seen(&drawn, size)]);
        let found = find(&mut photo);
        assert!(found.is_ok(), "{:?}", found.err());
        let Ok(found) = found else { return };
        assert!(found.off < 2.0, "{}", found.off);
        assert!((found.cup.narrow - 0.23).abs() < 0.02, "{:?}", found.cup);
        assert!((found.cup.long - 0.95).abs() < 0.05, "{:?}", found.cup);
    }

    #[test]
    fn two_cups_or_none_are_refused() {
        let size = [500, 600];
        let one = cup([190.0, 150.0, 128.0, 0.2, 0.0, 0.23, 0.9], size);
        let two = cup([340.0, 300.0, 128.0, 0.2, 0.0, 0.23, 0.6], size);
        let mut both = picture(size, &[seen(&one, size), seen(&two, size)]);
        assert!(find(&mut both).is_err());
        assert!(find(&mut picture(size, &[])).is_err());
    }

    #[test]
    fn a_rounded_cup_is_curved_to_fit() {
        let size = [500, 600];
        let mut drawn = cup([255.0, 130.0, 128.0, 0.25, 0.0, 0.2, 0.9], size);
        // A belly, drawing in to a small foot.
        for k in 0..RINGS {
            let share = k as f32 / (RINGS - 1) as f32;
            drawn.profile[k] = MOUTH * (1.0 - 0.4 * share * share * share);
        }
        drawn.narrow = drawn.profile[RINGS - 1];
        let mut photo = picture(size, &[seen(&drawn, size)]);
        let found = find(&mut photo);
        assert!(found.is_ok(), "{:?}", found.err());
        let Ok(found) = found else { return };
        assert!(found.off < 2.0, "{}", found.off);
        for along in [0.25, 0.5, 0.75] {
            let (got, want) = (found.cup.radius(along), drawn.radius(along));
            assert!((got - want).abs() < 0.015, "{got} for {want} at {along}");
        }
    }

    #[test]
    fn a_checked_background_is_told_from_a_cream_cup() {
        let size = [500, 600];
        let drawn = cup([255.0, 130.0, 128.0, 0.25, 0.0, 0.23, 0.95], size);
        let mut photo = picture(size, &[seen(&drawn, size)]);
        for (i, pixel) in photo.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let checked = if (i % 500 / 12 + i / 500 / 12) % 2 == 0 {
                255
            } else {
                229
            };
            if pixel[0] == 255 {
                pixel[..3].copy_from_slice(&[checked; 3]);
            } else {
                pixel[..3].copy_from_slice(&[250, 246, 234]);
            }
        }
        let found = find(&mut photo);
        assert!(found.is_ok_and(|f| f.off < 2.0));
    }

    #[test]
    fn a_mug_is_found_with_its_handle() {
        let size = [700, 600];
        let drawn = cup([300.0, 140.0, 140.0, 0.2, 0.0, 0.33, 1.0], size);
        let mut photo = picture(size, &[seen(&drawn, size)]);
        // A ring of a handle, out to the right from the side of the body.
        for (i, pixel) in photo.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((i % 700) as f32, (i / 700) as f32);
            let far = ((x - 450.0) / 100.0).hypot((y - 310.0) / 120.0);
            if x > 425.0 && (0.65..1.0).contains(&far) {
                pixel[..3].copy_from_slice(&[150, 80, 40]);
            }
        }
        let found = find(&mut photo);
        assert!(found.is_ok(), "{:?}", found.err());
        let Ok(found) = found else { return };
        assert!((found.cup.narrow - 0.33).abs() < 0.02, "{:?}", found.cup);
        let Some(handle) = found.handle else {
            panic!("no handle");
        };
        // No part of it turns sharply from the part before.
        for three in handle.line.windows(3) {
            let way = |a: [f32; 2], b: [f32; 2]| (b[1] - a[1]).atan2(b[0] - a[0]);
            let turn = way(three[1], three[2]) - way(three[0], three[1]);
            let turn = turn.sin().atan2(turn.cos()).abs();
            assert!(turn < 0.35, "{turn} at {three:?}");
        }
        let furthest = handle.line.iter().map(|p| p[0]).fold(0.0, f32::max);
        assert!((furthest - 532.0).abs() < 8.0, "{furthest}");
    }
}
