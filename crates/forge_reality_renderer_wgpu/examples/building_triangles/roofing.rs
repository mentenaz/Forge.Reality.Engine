// SPDX-License-Identifier: GPL-3.0-or-later
//! The cottage's roof: a gable laid with plain clay tiles. The tiles come from
//! the roof study; the gable ends and the timbers are built here, so that the
//! ends take the same brick or plaster as the walls.

use crate::cottage::{HALF_DEPTH, HALF_WIDTH, HEIGHT, THICK};
use crate::shapes::{Builder, V, Vertex, add, scale, stuff, sub, unit};
use crate::tiles::{self, Batch, Kind, SORTS};

/// How far the roof reaches past the walls, at the eaves and at the gables.
const EAVES_OUT: f32 = 0.27;
const VERGE_OUT: f32 = 0.12;
const HALF_WIDE: f32 = HALF_WIDTH + VERGE_OUT;
const HALF_DEEP: f32 = HALF_DEPTH + EAVES_OUT;

const TIMBER: V = [0.16, 0.085, 0.035];

/// How much of the roof is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cover {
    On,
    /// The front slope lifted off, to see in.
    Open,
    Off,
}

impl Cover {
    pub fn next(self) -> Self {
        match self {
            Self::On => Self::Open,
            Self::Open => Self::Off,
            Self::Off => Self::On,
        }
    }
}

fn pitch() -> f32 {
    SORTS
        .iter()
        .find(|sort| sort.kind == Kind::Plain)
        .map_or(42.0, |sort| sort.pitch)
        .to_radians()
}

/// How high the slopes' lower edges are: low enough that they clear the wall
/// tops by a timber's depth.
fn eaves() -> f32 {
    HEIGHT + 0.1 - EAVES_OUT * pitch().tan()
}

fn ridge() -> f32 {
    eaves() + HALF_DEEP * pitch().tan()
}

/// The height of a slope's face over a place `z` from the middle.
fn over(z: f32) -> f32 {
    ridge() - z.abs() * pitch().tan()
}

/// The tiles and what they hang on, and which of them are the front slope's.
pub struct Covering {
    pub batches: Vec<Batch>,
    front: usize,
}

impl Covering {
    pub fn shown(&self, cover: Cover, batch: usize) -> bool {
        match cover {
            Cover::On => true,
            // The ridge tiles go with the front slope.
            Cover::Open => batch >= self.front && batch + 1 < self.batches.len(),
            Cover::Off => false,
        }
    }
}

pub fn covering() -> Covering {
    let sort = &SORTS[0];
    let [front, back, ridge] = tiles::covering(sort, HALF_WIDE, HALF_DEEP, eaves());
    let count = front.len();
    let mut batches = front;
    batches.extend(back);
    batches.extend(ridge);
    Covering {
        batches,
        front: count,
    }
}

/// The parts of the roof drawn as the cottage is: what belongs to the front
/// slope, and the rest.
pub struct Shell {
    pub front: Vec<Vertex>,
    pub rest: Vec<Vertex>,
}

/// The rafters, boards and edges under one slope; `way` is 1 at the front and
/// -1 at the back.
fn timbers(way: f32) -> Vec<Vertex> {
    let mut b = Builder::default();
    let drop = 0.11;
    let foot = |x: f32| [x, over(HALF_DEEP) - drop, way * HALF_DEEP];
    let head = |x: f32| [x, ridge() - drop, 0.0];
    let mut x = -HALF_WIDTH + THICK + 0.3;
    while x < HALF_WIDTH - THICK {
        b.rod(foot(x), head(x), 0.045, stuff::WOOD, TIMBER);
        x += 0.6;
    }
    // The barge boards up each gable, and the board along the eaves.
    for x in [-HALF_WIDE, HALF_WIDE] {
        let lower = [x, over(HALF_DEEP) - 0.05, way * HALF_DEEP];
        b.rod(lower, [x, ridge() - 0.05, 0.0], 0.055, stuff::WOOD, TIMBER);
    }
    let edge = over(HALF_DEEP) - 0.07;
    b.rod(
        [-HALF_WIDE, edge, way * (HALF_DEEP - 0.02)],
        [HALF_WIDE, edge, way * (HALF_DEEP - 0.02)],
        0.05,
        stuff::WOOD,
        TIMBER,
    );
    // The plate the rafters sit on.
    b.block(
        [0.0, HEIGHT + 0.025, way * (HALF_DEPTH - THICK / 2.0)],
        [HALF_WIDTH, 0.025, THICK / 2.0],
        0.004,
        stuff::WOOD,
        TIMBER,
    );
    b.solid
}

/// The wall that fills the end of the roof, `way` being -1 at the left and 1 at
/// the right.
fn gable(b: &mut Builder, way: f32) {
    let outside = way * HALF_WIDTH;
    let inside = way * (HALF_WIDTH - THICK);
    let under = 0.06;
    // Round the end, from the foot at the front.
    let outline = [
        [HALF_DEPTH, HEIGHT],
        [HALF_DEPTH, over(HALF_DEPTH) - under],
        [0.0, ridge() - under],
        [-HALF_DEPTH, over(HALF_DEPTH) - under],
        [-HALF_DEPTH, HEIGHT],
    ];
    let at = |x: f32, [z, y]: [f32; 2]| [x, y, z];
    for (x, normal) in [(outside, [way, 0.0, 0.0]), (inside, [-way, 0.0, 0.0])] {
        for i in 1..outline.len() - 1 {
            let corners = [outline[0], outline[i], outline[i + 1]].map(|p| (at(x, p), normal));
            b.triangle(corners, stuff::WALL, [1.0; 3]);
        }
    }
}

pub fn shell() -> Shell {
    let mut ends = Builder::default();
    gable(&mut ends, -1.0);
    gable(&mut ends, 1.0);
    let mut rest = ends.solid;
    rest.extend(timbers(-1.0));
    // The ridge board, which both slopes meet at.
    let mut board = Builder::default();
    let top = ridge() - 0.14;
    board.rod(
        [-HALF_WIDTH, top, 0.0],
        [HALF_WIDTH, top, 0.0],
        0.05,
        stuff::WOOD,
        TIMBER,
    );
    rest.extend(board.solid);
    Shell {
        front: timbers(1.0),
        rest,
    }
}

/// Whether the roof stands between an eye and a place.
pub fn hides(cover: Cover, eye: V, place: V) -> bool {
    let way = sub(place, eye);
    [1.0_f32, -1.0].into_iter().any(|side| {
        let drawn = match cover {
            Cover::On => true,
            Cover::Open => side < 0.0,
            Cover::Off => false,
        };
        let (sin, cos) = pitch().sin_cos();
        let out = unit([0.0, cos, side * sin]);
        let foot = [0.0, eaves(), side * HALF_DEEP];
        let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let toward = dot(way, out);
        if !drawn || toward.abs() < 1.0e-6 {
            return false;
        }
        let part = dot(sub(foot, eye), out) / toward;
        let at = add(eye, scale(way, part));
        (0.0..0.999).contains(&part)
            && at[0].abs() <= HALF_WIDE
            && at[2] * side >= 0.0
            && at[2].abs() <= HALF_DEEP
    })
}

#[cfg(test)]
mod tests {
    use super::{Cover, HALF_DEPTH, HEIGHT, covering, eaves, hides, over, shell};

    #[test]
    fn the_roof_clears_the_walls_and_the_windows() {
        assert!(over(HALF_DEPTH) > HEIGHT);
        // The highest window reaches a little over two metres.
        assert!(eaves() > 2.3);
    }

    #[test]
    fn open_shows_the_back_slope_only() {
        let roof = covering();
        let count = |cover| {
            (0..roof.batches.len())
                .filter(|&i| roof.shown(cover, i))
                .count()
        };
        assert_eq!(count(Cover::Off), 0);
        assert!(count(Cover::Open) < count(Cover::On));
        assert!(count(Cover::Open) > 0);
        assert!(!shell().front.is_empty());
    }

    #[test]
    fn a_click_does_not_go_through_the_roof() {
        let eye = [0.0, 12.0, 8.0];
        let window = [-1.9, 1.4, HALF_DEPTH];
        assert!(!hides(Cover::Off, eye, window));
        let floor = [0.0, 0.1, 0.0];
        assert!(hides(Cover::On, eye, floor));
        assert!(!hides(Cover::Open, eye, floor));
    }
}
