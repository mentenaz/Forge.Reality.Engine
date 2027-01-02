// SPDX-License-Identifier: GPL-3.0-or-later
//! A drink seen in a cup: told from the cup by its colour, and made into a flat
//! surface a little under the rim, painted with what the photo shows of it.

use std::f32::consts::TAU;

use crate::projection::{Cup, Photo, SIDE, THICK, Vertex, colour, project};
use crate::window::Extra;

/// How far down from the rim the surface is, as a share of the cup's length.
const LEVEL: f32 = 0.04;
/// Across the surface's colours, before they are spread over the atlas.
pub const ACROSS: usize = SIDE / 2;
/// Steps from the middle of the surface to its edge.
const RINGS_ACROSS: usize = 48;
/// The furthest down a drink's surface is looked for.
const DEEPEST: f32 = 0.22;
/// How much of the surface's width its colours are taken from, as the lip of a
/// cup is thicker than the wall it is drawn with.
const WITHIN: f32 = 0.95;
/// How open the surface must look, its height to its width, to be laid in as it
/// is and not made into rings.
const WELL_SEEN: f32 = 0.2;
/// Steps out from the middle, and round it, that the drink is sampled at.
const OUT: usize = 96;
const ROUNDS: usize = 360;

type V = [f32; 3];
type P = [f32; 2];

/// How strong the colour is, and how light.
fn tint_and_light(c: [u8; 4]) -> [f32; 2] {
    let [r, g, b, _] = c.map(f32::from);
    [r.max(g).max(b) - r.min(g).min(b), (r + g + b) / 3.0]
}

fn average(found: impl Iterator<Item = [u8; 4]>) -> Option<[f32; 2]> {
    let (mut sum, mut count) = ([0.0, 0.0], 0.0);
    for c in found {
        let of = tint_and_light(c);
        sum = [sum[0] + of[0], sum[1] + of[1]];
        count += 1.0;
    }
    (count > 0.0).then(|| sum.map(|v| v / count))
}

/// Whether a place is inside an outline that has no dents.
fn within([x, y]: P, outline: &[P]) -> bool {
    let mut sides = outline
        .iter()
        .zip(outline.iter().cycle().skip(1))
        .map(|(a, b)| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]));
    sides
        .try_fold(0.0_f32, |way, side| {
            (way * side >= 0.0).then_some(if side == 0.0 { way } else { side })
        })
        .is_some()
}

/// A colour for a place on the surface that cannot be seen, from one as far
/// from the middle: froth and crema lie in rings, which carry on so. The
/// nearest way round that shows is mirrored, so that its grain runs on.
fn carried_round([x, y]: P, clear: impl Fn(f32, f32) -> Option<[u8; 4]>) -> Option<[u8; 4]> {
    let (far, turn) = (x.hypot(y), y.atan2(x));
    [1.0, 0.96, 0.9, 0.82, 0.7].into_iter().find_map(|share| {
        let at = |turn: f32| {
            let (sin, cos) = turn.sin_cos();
            clear(far * share * cos, far * share * sin)
        };
        (1..=90).find_map(|step| {
            [-1.0, 1.0].into_iter().find_map(|way| {
                let round = way * step as f32 * TAU / 180.0;
                at(turn + round)?;
                // A little past the edge of what shows, then as far again.
                at(turn + round * 2.0).or_else(|| at(turn + round * 1.15))
            })
        })
    })
}

/// What was found in the cup.
pub struct Drink {
    pub surface: Extra,
    /// The surface seen from straight above, as a square of colours: right
    /// across, and toward the eye down.
    pub picture: Vec<[u8; 4]>,
    /// Where steam rises from, and how wide, if the photo showed any.
    pub steam: Option<[f32; 4]>,
}

/// The light steam has, as the photo's values.
const STEAM: f32 = 235.0;

/// How much blue a colour has for its red: little for a brown drink.
fn lean(c: &[u8; 4]) -> f32 {
    f32::from(c[2]) / f32::from(c[0]).max(1.0)
}

/// Takes the veil of steam off a drink's colours, and gives the share of them it
/// covered. Steam is near white, so it lifts the blue of a brown drink far
/// above what is usual for its red. The veil is judged over a neighbourhood,
/// which leaves the glints on bubbles alone.
fn clear_steam(colours: &mut [[u8; 4]]) -> f32 {
    let mut leans: Vec<f32> = colours.iter().step_by(7).map(lean).collect();
    leans.sort_by(f32::total_cmp);
    // Taken from the richer part, as steam may lie over half of it.
    let usual = leans[leans.len() / 6];
    // A milky drink is pale of itself, and would be taken for steam.
    if usual > 0.4 {
        return 0.0;
    }
    let veil: Vec<f32> = colours
        .iter()
        .map(|c| {
            let clear = usual * f32::from(c[0]);
            ((f32::from(c[2]) - clear) / (STEAM - clear) - 0.01).clamp(0.0, 0.8)
        })
        .collect();
    const REACH: isize = 2;
    let side = ACROSS as isize;
    let blurred = |from: &[f32], step: [isize; 2]| -> Vec<f32> {
        (0..side * side)
            .map(|i| {
                let (x, y) = (i % side, i / side);
                let sum: f32 = (-REACH..=REACH)
                    .map(|d| {
                        let x = (x + d * step[0]).clamp(0, side - 1);
                        let y = (y + d * step[1]).clamp(0, side - 1);
                        from[(y * side + x) as usize]
                    })
                    .sum();
                sum / (2 * REACH + 1) as f32
            })
            .collect()
    };
    let veil = blurred(&blurred(&veil, [1, 0]), [0, 1]);
    for (colour, &veil) in colours.iter_mut().zip(&veil) {
        for channel in colour.iter_mut().take(3) {
            *channel =
                ((f32::from(*channel) - veil * STEAM) / (1.0 - veil)).clamp(0.0, 255.0) as u8;
        }
    }
    // Only a heavy veil is counted, as shine on a dark drink lifts it a little
    // too, and only away from the edge, where the pale wall shows.
    let middle = |i: usize| {
        let place = |n: usize| (n as f32 + 0.5) / ACROSS as f32 * 2.0 - 1.0;
        place(i % ACROSS).hypot(place(i / ACROSS)) < 0.65
    };
    let heavy = veil
        .iter()
        .enumerate()
        .filter(|&(i, &v)| middle(i) && v > 0.3)
        .count();
    heavy as f32 / veil.len() as f32
}

/// How far down the cup the drink's surface is, as a share of its length: read
/// from where the back of it shows, looking up from its front edge.
fn level(photo: &Photo, cup: &Cup) -> f32 {
    let around = |along: f32, inset: f32| {
        (0..90).map(move |i| {
            let angle = i as f32 / 90.0 * TAU;
            project(cup.point(angle, along, inset).0, photo.size)
        })
    };
    let body = average((0..400).filter_map(|i| {
        let along = 0.25 + 0.5 * (i / 20) as f32 / 20.0;
        let angle = (i % 20) as f32 / 20.0 * TAU;
        let place = cup.point(angle, along, 0.0).0;
        (!cup.hides(place))
            .then(|| colour(photo, project(place, photo.size)))
            .flatten()
    }));
    let Some(body) = body else {
        return LEVEL;
    };
    let front = around(0.0, cup.wide * 0.06)
        .map(|p| p[1])
        .fold(f32::MIN, f32::max);
    let middle = project(cup.mouth, photo.size)[0];
    let half = around(0.0, 0.0)
        .map(|p| (p[0] - middle).abs())
        .fold(0.0, f32::max);
    // Read at several places across, and the shallowest taken: steam or a pale
    // pattern can hide the back edge at one and make the drink look deeper.
    [-0.6, -0.4, -0.2, 0.0, 0.2, 0.4, 0.6]
        .into_iter()
        .filter_map(|share| {
            let x = middle + share * half;
            // The highest row of drink that carries on up from near the front,
            // over gaps no wider than a glint.
            let (mut back, mut gap) = (None, 0);
            let mut y = front - half * 0.15;
            while y > 0.0 && gap < 8 {
                let drink = colour(photo, [x, y]).is_some_and(|c| {
                    let [tint, light] = tint_and_light(c);
                    tint > body[0] + 30.0 || light < body[1] * 0.4
                });
                if drink {
                    (back, gap) = (Some(y), 0);
                } else {
                    gap += 1;
                }
                y -= 1.0;
            }
            let back = back?;
            // A surface further down shows its back edge lower in the picture.
            let top = |along: f32| {
                around(along, THICK)
                    .filter(|p| (p[0] - x).abs() < half * 0.08)
                    .map(|p| p[1])
                    .fold(f32::MAX, f32::min)
            };
            let (mut high, mut low) = (LEVEL, DEEPEST);
            for _ in 0..20 {
                let between = (high + low) / 2.0;
                if top(between) < back {
                    high = between;
                } else {
                    low = between;
                }
            }
            Some(high)
        })
        .min_by(f32::total_cmp)
        .unwrap_or(LEVEL)
}

/// The drink in the cup, if there seems to be one. Its pixels are marked in the
/// photo, so that the inside of the cup is not painted with them.
pub fn find(photo: &mut Photo, cup: &Cup) -> Option<Drink> {
    let [u, v] = cup.sides();
    let level = level(photo, cup);
    let radius = cup.radius(level) - THICK;
    let centre: V = std::array::from_fn(|k| cup.mouth[k] + cup.axis[k] * level * cup.long);
    let at = |x: f32, y: f32| -> V {
        std::array::from_fn(|k| centre[k] + (u[k] * x + v[k] * y) * radius)
    };
    let seen = |photo: &Photo, place: V| {
        (!cup.hides(place))
            .then(|| colour(photo, project(place, photo.size)))
            .flatten()
    };
    let surface = average((0..400).filter_map(|i| {
        let far = 0.7 * ((i as f32 + 0.5) / 400.0).sqrt();
        let (sin, cos) = (i as f32 * 2.4).sin_cos();
        seen(photo, at(far * cos, far * sin))
    }))?;
    let body = average((0..400).filter_map(|i| {
        let along = 0.25 + 0.5 * (i / 20) as f32 / 20.0;
        let angle = (i % 20) as f32 / 20.0 * TAU;
        seen(photo, cup.point(angle, along, 0.0).0)
    }))?;
    // Coffee and tea are far richer in colour than a cup's glaze, or far
    // darker.
    if surface[0] < body[0] + 25.0 && surface[1] * 2.0 > body[1] {
        return None;
    }

    let middle = colour(photo, project(centre, photo.size)).unwrap_or([120, 80, 50, 255]);
    // Seen nearly edge on, the drink cannot be stretched into a circle without
    // smearing. From side to side it is not foreshortened, so its colours are
    // taken along there, and carried round in rings.
    let [eu, ev] = [u, v].map(|way| -(0..3).map(|k| way[k] * centre[k]).sum::<f32>());
    let long = eu.hypot(ev).max(1.0e-6);
    let across = [-ev / long, eu / long];
    let mut rings: Vec<[f32; 4]> = Vec::new();
    for step in 0..RINGS_ACROSS {
        let far = 0.93 * step as f32 / (RINGS_ACROSS - 1) as f32;
        let mut sum = [0.0; 4];
        let mut count = 0.0;
        for side in [-1.0, 1.0] {
            let [x, y] = across.map(|a| a * far * side);
            if let Some(c) = seen(photo, at(x, y)) {
                sum = std::array::from_fn(|k| sum[k] + f32::from(c[k]));
                count += 1.0;
            }
        }
        rings.push(if count > 0.0 {
            sum.map(|v| v / count)
        } else {
            rings.last().copied().unwrap_or(middle.map(f32::from))
        });
    }
    let flat: Vec<P> = (0..90)
        .map(|i| {
            let (sin, cos) = (i as f32 / 90.0 * TAU).sin_cos();
            project(at(cos, sin), photo.size)
        })
        .collect();
    let span = |k: usize| {
        let values = flat.iter().map(|p| p[k]);
        values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
    };
    // Seen well enough, the surface itself is laid in, bubbles and all.
    let open = span(1) > span(0) * WELL_SEEN;
    // Kept a little inside the mouth, since the fitted rim is a few pixels out.
    let mouth_inner: Vec<P> = (0..90)
        .map(|i| {
            let angle = i as f32 / 90.0 * TAU;
            project(cup.point(angle, 0.0, THICK + cup.wide * 0.05).0, photo.size)
        })
        .collect();
    // At its edge a rich drink is kept clear of the pale wall of the cup.
    let mut rich: Vec<f32> = (0..200)
        .filter_map(|i| {
            let far = 0.7 * ((i as f32 + 0.5) / 200.0).sqrt();
            let (sin, cos) = (i as f32 * 2.4).sin_cos();
            seen(photo, at(far * cos, far * sin)).map(|c| lean(&c))
        })
        .collect();
    rich.sort_by(f32::total_cmp);
    let rich = rich.get(rich.len() / 4).is_some_and(|&l| l < 0.4);
    let clear = |x: f32, y: f32| {
        let place = at(x * WITHIN, y * WITHIN);
        within(project(place, photo.size), &mouth_inner)
            .then(|| seen(photo, place))
            .flatten()
            .filter(|c| !rich || x.hypot(y) < 0.72 || lean(c) < 0.45)
    };
    // What is clear, sampled once by how far out and how far round, as the
    // places that cannot be seen are many and each is looked for widely.
    let round: Vec<Option<[u8; 4]>> = if open {
        (0..OUT * ROUNDS)
            .map(|i| {
                let far = (i / ROUNDS) as f32 / (OUT - 1) as f32;
                let (sin, cos) = ((i % ROUNDS) as f32 / ROUNDS as f32 * TAU).sin_cos();
                clear(far * cos, far * sin)
            })
            .collect()
    } else {
        Vec::new()
    };
    let sampled = |x: f32, y: f32| {
        let far = (x.hypot(y).min(1.0) * (OUT - 1) as f32).round() as usize;
        let turn = (y.atan2(x) / TAU).rem_euclid(1.0) * ROUNDS as f32;
        round[far * ROUNDS + turn.round() as usize % ROUNDS]
    };
    let mut small: Vec<[u8; 4]> = (0..ACROSS * ACROSS)
        .map(|i| {
            let place = |n: usize| (n as f32 + 0.5) / ACROSS as f32 * 2.0 - 1.0;
            let [x, y] = [place(i % ACROSS), place(i / ACROSS)];
            let out = x.hypot(y);
            if open {
                let [x, y] = [x / out.max(1.0), y / out.max(1.0)];
                // What the near rim hides, or lies past the edge of what is
                // clear, is taken from the same way out but further round.
                return clear(x, y)
                    .or_else(|| carried_round([x, y], sampled))
                    .unwrap_or(middle);
            }
            let at = (out / 0.93).min(1.0) * (RINGS_ACROSS - 1) as f32;
            let k = (at as usize).min(RINGS_ACROSS - 2);
            let share = at - k as f32;
            std::array::from_fn(|c| (rings[k][c] + (rings[k + 1][c] - rings[k][c]) * share) as u8)
        })
        .collect();
    // A drink with no steam on it is left just as it was.
    let mut cleared = small.clone();
    let steamy = open && clear_steam(&mut cleared) > 0.02;
    if steamy {
        small = cleared;
    }
    let colours = (0..SIDE * SIDE * 2)
        .map(|i| {
            let (column, row) = (i % SIDE, i / SIDE);
            small[(row * ACROSS / (2 * SIDE)) * ACROSS + column * ACROSS / SIDE]
        })
        .collect();

    // The part of the photo that shows the surface is inside both the mouth
    // and the surface's own outline.
    let mouth: Vec<P> = (0..90)
        .map(|i| {
            let angle = i as f32 / 90.0 * TAU;
            project(cup.point(angle, 0.0, THICK).0, photo.size)
        })
        .collect();
    let width = photo.size[0] as usize;
    for (i, pixel) in photo.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let here = [(i % width) as f32 + 0.5, (i / width) as f32 + 0.5];
        if pixel[3] > 0 && within(here, &mouth) && within(here, &flat) {
            pixel[3] = 160;
        }
    }

    const ROUND: usize = 120;
    let corner = |x: f32, y: f32| Vertex {
        position: at(x, y),
        uv: [0.5 + x * 0.498, 0.5 + y * 0.498],
        // Steam in the photo must not come back from the front.
        seen: if steamy { 0.0 } else { 1.0 },
        normal: [-cup.axis[0], -cup.axis[1], -cup.axis[2], 2.0],
    };
    let rim = |i: usize| {
        let (sin, cos) = (i as f32 / ROUND as f32 * TAU).sin_cos();
        corner(cos, sin)
    };
    let corners = (0..ROUND)
        .flat_map(|i| [corner(0.0, 0.0), rim(i), rim(i + 1)])
        .collect();
    Some(Drink {
        surface: Extra { colours, corners },
        picture: small,
        steam: steamy.then(|| [centre[0], centre[1], centre[2], radius]),
    })
}

#[cfg(test)]
mod tests {
    use super::carried_round;

    #[test]
    fn a_hidden_part_of_a_drink_keeps_its_rings() {
        // Only the far half shows: a ring of froth round dark coffee.
        let clear = |x: f32, y: f32| {
            let froth = x.hypot(y) > 0.7;
            (y > 0.0).then_some(if froth { [200; 4] } else { [20; 4] })
        };
        assert_eq!(carried_round([0.0, -0.85], clear), Some([200; 4]));
        assert_eq!(carried_round([0.1, -0.4], clear), Some([20; 4]));
        assert_eq!(carried_round([0.0, -0.5], |_, _| None), None);
    }
}
