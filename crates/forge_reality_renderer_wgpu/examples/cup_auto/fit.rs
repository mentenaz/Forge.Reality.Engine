// SPDX-License-Identifier: GPL-3.0-or-later
//! Finds one upright cup in a photo: what is not the white background, the
//! outline of that, and then the cup whose own outline falls on it.

use anyhow::ensure;

use crate::handle::Handle;
use crate::projection::{Cup, MOUTH, Photo, focal, project};

/// Points of the outline compared, and points round each rim of a tried cup.
const OUTLINE: usize = 180;
const ROUND: usize = 64;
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
    // How white the background is, from round the edge, so that a white thing
    // can still be told from it.
    let mut whites: Vec<u8> = edge
        .iter()
        .map(|&i| pixels[i][0].min(pixels[i][1]).min(pixels[i][2]))
        .collect();
    whites.sort_unstable();
    let limit = whites[whites.len() / 2].saturating_sub(3).max(225);
    let pale: Vec<bool> = pixels
        .iter()
        .map(|p| p[3] < 128 || p[..3].iter().all(|&c| c >= limit))
        .collect();
    let mut behind = vec![false; width * height];
    spread(sides, edge, &|i| pale[i], &mut behind);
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
    body: &[bool],
    sides: [usize; 2],
    side: f32,
    middle: f32,
) -> Option<Handle> {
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
        let Some(outer) = walk(inner, &|i| !apart.behind[i]) else {
            continue;
        };
        found.push((point((inner + outer) / 2.0), (outer - inner) / 2.0));
    }
    if found.len() < 12 {
        return None;
    }
    // Where the handle joins, a way can run on into the body and come out far
    // off: those are much too thick.
    let mut halves: Vec<f32> = found.iter().map(|f| f.1).collect();
    halves.sort_by(f32::total_cmp);
    let usual = halves[halves.len() / 2];
    found.retain(|f| f.1 < usual * 1.6 && f.1 > 1.5);
    if found.len() < 12 {
        return None;
    }
    // Carried on at both ends into the body, where it is fixed.
    let into = |p: [f32; 2]| [middle + side * half_body * 0.94, p[1]];
    let (first, last) = (found[0], found[found.len() - 1]);
    found.insert(0, (into(first.0), usual));
    found.push((into(last.0), usual));
    let count = found.len();
    let smooth = |i: usize, value: &dyn Fn(usize) -> f32| {
        if i == 0 || i == count - 1 {
            value(i)
        } else {
            (value(i - 1) + value(i) * 2.0 + value(i + 1)) / 4.0
        }
    };
    Some(Handle {
        line: (0..count)
            .map(|i| std::array::from_fn(|k| smooth(i, &|j| found[j].0[k])))
            .collect(),
        half: (0..count)
            .map(|i| smooth(i, &|j| found[j].1.min(usual * 1.25)))
            .collect(),
    })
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

/// The outline the camera would see of a cup: round both of its rims.
fn seen(cup: &Cup, size: [u32; 2]) -> Vec<P> {
    let rims = [0.0, 1.0].iter().flat_map(|&along| {
        (0..ROUND).map(move |i| {
            let angle = i as f32 / ROUND as f32 * std::f32::consts::TAU;
            project(cup.point(angle, along, 0.0).0, size)
        })
    });
    hull(rims.collect())
}

/// How badly a tried cup's outline and the photo's differ, each from the other.
fn cost(values: [f32; 7], marks: &[P], around: &[P], size: [u32; 2]) -> f32 {
    let [_, _, half, _, roll, narrow, long] = values;
    let sensible = half > 8.0
        && roll.abs() < 0.5
        && (0.08..0.8).contains(&narrow)
        && (0.15..3.0).contains(&long);
    if !sensible {
        return f32::MAX;
    }
    let tried = seen(&cup(values, size), size);
    let there: f32 = marks.iter().map(|&p| away(p, &tried)).sum::<f32>() / marks.len() as f32;
    let back: f32 = tried.iter().map(|&p| away(p, around)).sum::<f32>() / tried.len() as f32;
    there + back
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
    let handle = lies.and_then(|(side, middle)| trace(&apart, &body, sides, side, middle));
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
    let score = |v: [f32; 7]| cost(v, &marks, &around, photo.size);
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
    let Some((values, value)) = best else {
        anyhow::bail!("no cup could be tried");
    };
    let off = (value / 2.0).sqrt();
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
        cup: cup(values, photo.size),
        off,
        handle,
    })
}

#[cfg(test)]
mod tests {
    use super::{cup, find, seen};
    use crate::projection::Photo;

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
        let furthest = handle.line.iter().map(|p| p[0]).fold(0.0, f32::max);
        assert!((furthest - 532.0).abs() < 8.0, "{furthest}");
    }
}
