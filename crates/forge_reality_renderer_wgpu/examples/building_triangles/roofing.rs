// SPDX-License-Identifier: GPL-3.0-or-later
//! The cottage's roof: a gable laid with plain clay tiles. The tiles come from
//! the roof study; the gable ends and the timbers are built here, so that the
//! ends take the same brick or plaster as the walls. The chimney stands over
//! the fireplace, through the back slope. The kitchen has a smaller gable of
//! its own, built the same way against the right-hand end.

use crate::cottage::{
    HALF_DEPTH, HALF_WIDTH, HEIGHT, KITCHEN_HALF_DEPTH, KITCHEN_MIDDLE, KITCHEN_WIDTH, THICK,
};
use crate::shapes::{Builder, V, Vertex, add, scale, stuff, sub, unit};
use crate::tiles::{self, Batch, Kind, SORTS};

/// How far the roof reaches past the walls, at the eaves and at the gables.
const EAVES_OUT: f32 = 0.27;
const VERGE_OUT: f32 = 0.12;

/// One gabled roof: how far it runs along x, the ends of the walls under it,
/// and half their depth from front to back.
#[derive(Clone, Copy)]
struct Wing {
    roof: [f32; 2],
    walls: [f32; 2],
    half: f32,
}

const HOUSE: Wing = Wing {
    roof: [-HALF_WIDTH - VERGE_OUT, HALF_WIDTH + VERGE_OUT],
    walls: [-HALF_WIDTH, HALF_WIDTH],
    half: HALF_DEPTH,
};
const KITCHEN: Wing = Wing {
    roof: [HALF_WIDTH, HALF_WIDTH + KITCHEN_WIDTH + VERGE_OUT],
    walls: [HALF_WIDTH, HALF_WIDTH + KITCHEN_WIDTH],
    half: KITCHEN_HALF_DEPTH,
};

const BATHROOM: Wing = Wing {
    roof: [-HALF_WIDTH - KITCHEN_WIDTH - VERGE_OUT, -HALF_WIDTH],
    walls: [-HALF_WIDTH - KITCHEN_WIDTH, -HALF_WIDTH],
    half: KITCHEN_HALF_DEPTH,
};

const TIMBER: V = [0.16, 0.085, 0.035];
const LEAD: V = [0.17, 0.18, 0.2];
const CLAY: V = [0.45, 0.16, 0.07];

/// The middle of the stack in plan, over the fireplace, and half its size.
const STACK: [f32; 2] = [-1.66, -1.66];
const STACK_HALF: [f32; 2] = [0.32, 0.2];
/// How far the stack rises above the ridge, and how tall its pots are.
const STACK_OVER: f32 = 0.3;
const POT: f32 = 0.3;
/// How far either side of the stack's middle the two pots stand.
const POTS_APART: f32 = 0.14;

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

impl Wing {
    /// From the middle out to the lower edge of a slope.
    fn deep(self) -> f32 {
        self.half + EAVES_OUT
    }

    fn ridge(self) -> f32 {
        eaves() + self.deep() * pitch().tan()
    }

    /// The height of a slope's face over a place `z` from the middle.
    fn over(self, z: f32) -> f32 {
        self.ridge() - z.abs() * pitch().tan()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Front,
    Back,
    Ridge,
}

/// The tiles and what they hang on, and which side of a roof each batch is.
pub struct Covering {
    pub batches: Vec<Batch>,
    sides: Vec<Side>,
}

impl Covering {
    pub fn shown(&self, cover: Cover, batch: usize) -> bool {
        match cover {
            Cover::On => true,
            // The ridge tiles go with the front slope.
            Cover::Open => self.sides[batch] == Side::Back,
            Cover::Off => false,
        }
    }
}

pub fn covering() -> Covering {
    let sort = &SORTS[0];
    let mut batches = Vec::new();
    let mut sides = Vec::new();
    for wing in [HOUSE, KITCHEN, BATHROOM] {
        let [left, right] = wing.roof;
        let slopes = tiles::covering(sort, (right - left) / 2.0, wing.deep(), eaves());
        for (side, slope) in [Side::Front, Side::Back, Side::Ridge]
            .into_iter()
            .zip(slopes)
        {
            for (vertices, mut lies) in slope {
                // Laid about the middle, then moved along to its place.
                for lie in &mut lies {
                    lie.origin[0] += (left + right) / 2.0;
                }
                batches.push((vertices, lies));
                sides.push(side);
            }
        }
    }
    Covering { batches, sides }
}

/// The parts of the roof drawn as the cottage is: what goes when the roof is
/// opened (the front slope and the ceiling), and the rest.
pub struct Shell {
    pub front: Vec<Vertex>,
    pub rest: Vec<Vertex>,
}

/// The rafters, boards and edges under one slope; `way` is 1 at the front and
/// -1 at the back.
fn timbers(wing: Wing, way: f32) -> Vec<Vertex> {
    let mut b = Builder::default();
    let deep = wing.deep();
    let [left, right] = wing.walls;
    let drop = 0.11;
    let foot = |x: f32| [x, wing.over(deep) - drop, way * deep];
    let head = |x: f32| [x, wing.ridge() - drop, 0.0];
    let mut x = left + THICK + 0.3;
    while x < right - THICK {
        b.rod(foot(x), head(x), 0.045, stuff::WOOD, TIMBER);
        x += 0.6;
    }
    // The barge boards up each gable that shows, and the board along the eaves.
    let [from, to] = wing.roof;
    for x in [from, to] {
        // Where a smaller roof meets the house there is no gable to edge.
        if (x == HALF_WIDTH && from == HALF_WIDTH) || (x == -HALF_WIDTH && to == -HALF_WIDTH) {
            continue;
        }
        let lower = [x, wing.over(deep) - 0.05, way * deep];
        b.rod(
            lower,
            [x, wing.ridge() - 0.05, 0.0],
            0.055,
            stuff::WOOD,
            TIMBER,
        );
    }
    let edge = wing.over(deep) - 0.07;
    b.rod(
        [from, edge, way * (deep - 0.02)],
        [to, edge, way * (deep - 0.02)],
        0.05,
        stuff::WOOD,
        TIMBER,
    );
    // The plate the rafters sit on.
    b.block(
        [
            (left + right) / 2.0,
            HEIGHT + 0.025,
            way * (wing.half - THICK / 2.0),
        ],
        [(right - left) / 2.0, 0.025, THICK / 2.0],
        0.004,
        stuff::WOOD,
        TIMBER,
    );
    b.solid
}

/// The wall that fills the end of a roof, at the end of the walls at `outside`,
/// `way` being -1 if it faces left and 1 if right.
fn gable(b: &mut Builder, wing: Wing, outside: f32, way: f32) {
    let inside = outside - way * THICK;
    let under = 0.06;
    let half = wing.half;
    // Round the end, from the foot at the front.
    let outline = [
        [half, HEIGHT],
        [half, wing.over(half) - under],
        [0.0, wing.ridge() - under],
        [-half, wing.over(half) - under],
        [-half, HEIGHT],
    ];
    let at = |x: f32, [z, y]: [f32; 2]| [x, y, z];
    for (x, normal) in [(outside, [way, 0.0, 0.0]), (inside, [-way, 0.0, 0.0])] {
        for i in 1..outline.len() - 1 {
            let corners = [outline[0], outline[i], outline[i + 1]].map(|p| (at(x, p), normal));
            b.triangle(corners, stuff::WALL, [1.0; 3]);
        }
    }
}

/// Where the smoke comes out: the height of the tops of the pots.
pub fn pot_top() -> f32 {
    HOUSE.ridge() + STACK_OVER + 0.05 + POT
}

/// The flue up from the fireplace, the brick stack through the roof, its cap
/// and pots, and the lead round its foot.
fn chimney(b: &mut Builder) {
    let [x, z] = STACK;
    let [wide, deep] = STACK_HALF;
    let top = HOUSE.ridge() + STACK_OVER;
    // The back slope falls away behind, so the stack is met lower there.
    let low = HOUSE.over(z - deep);
    let mut block = |from: f32, to: f32, more: f32, stuff: u32, color: V| {
        b.block(
            [x, (from + to) / 2.0, z],
            [wide + more, (to - from) / 2.0, deep + more],
            0.006,
            stuff,
            color,
        );
    };
    block(low - 0.12, top, 0.0, stuff::BRICK, [1.0; 3]);
    // Two courses stepped out, and a stone cap.
    block(top - 0.2, top - 0.13, 0.025, stuff::BRICK, [1.0; 3]);
    block(top - 0.07, top, 0.035, stuff::BRICK, [1.0; 3]);
    block(top, top + 0.05, 0.05, stuff::STONE, [0.5, 0.45, 0.35]);
    for side in [-1.0, 1.0] {
        b.turned(
            [x + side * POTS_APART, top + 0.05, z],
            &[
                [0.095, 0.0],
                [0.075, 0.05],
                [0.065, POT - 0.05],
                [0.085, POT - 0.04],
                [0.085, POT],
                [0.055, POT],
                [0.05, POT - 0.06],
            ],
            stuff::PLAIN,
            CLAY,
        );
    }
    // The flue, from the top of the chimney breast into the stack.
    b.block(
        [x, (1.8 + low) / 2.0, -HALF_DEPTH + THICK + 0.14],
        [0.42, (low - 1.8) / 2.0, 0.14],
        0.01,
        stuff::WALL,
        [1.0; 3],
    );
    // Lead dressed round where the tiles meet the brick.
    let (left, right) = (x - wide - 0.02, x + wide + 0.02);
    let (behind, before) = (z - deep - 0.02, z + deep + 0.02);
    let (under, above) = (HOUSE.over(behind) + 0.05, HOUSE.over(before) + 0.05);
    let corners = [
        [left, under, behind],
        [right, under, behind],
        [right, above, before],
        [left, above, before],
    ];
    for i in 0..4 {
        b.rod(corners[i], corners[(i + 1) % 4], 0.035, stuff::PLAIN, LEAD);
    }
}

/// A lamp on its cord: a shade with the bulb showing beneath. The shaders
/// light each room from the same places.
fn lamp(b: &mut Builder, [x, z]: [f32; 2]) {
    b.rod(
        [x, HEIGHT - 0.02, z],
        [x, 2.14, z],
        0.008,
        stuff::PLAIN,
        LEAD,
    );
    // Down the inside of the shade and up the outside of it.
    b.turned(
        [x, 1.98, z],
        &[
            [0.0, 0.155],
            [0.065, 0.14],
            [0.175, 0.05],
            [0.21, 0.0],
            [0.19, 0.06],
            [0.075, 0.165],
            [0.0, 0.18],
        ],
        stuff::SHINY,
        [0.05, 0.14, 0.11],
    );
    b.turned(
        [x, 1.995, z],
        &[
            [0.0, 0.0],
            [0.035, 0.012],
            [0.05, 0.045],
            [0.035, 0.085],
            [0.018, 0.11],
            [0.0, 0.145],
        ],
        stuff::BULB,
        [1.0, 0.85, 0.6],
    );
}

/// Boards across the tops of the walls, on beams that run from front to back.
fn ceiling() -> Vec<Vertex> {
    let mut b = Builder::default();
    let (wide, deep) = (HALF_WIDTH - THICK, HALF_DEPTH - THICK);
    let under = HEIGHT - 0.04;
    b.block(
        [0.0, HEIGHT - 0.02, 0.0],
        [wide, 0.02, deep],
        0.0,
        stuff::BOARDS,
        [1.0; 3],
    );
    for i in -3_i8..=3 {
        b.block(
            [f32::from(i) * 0.74, under - 0.06, 0.0],
            [0.055, 0.06, deep],
            0.012,
            stuff::WOOD,
            TIMBER,
        );
    }
    lamp(&mut b, [1.15, 0.2]);

    // The kitchen's, the same way.
    let end = HALF_WIDTH + KITCHEN_WIDTH - THICK;
    let deep = KITCHEN_HALF_DEPTH - THICK;
    b.block(
        [(HALF_WIDTH + end) / 2.0, HEIGHT - 0.02, 0.0],
        [(end - HALF_WIDTH) / 2.0, 0.02, deep],
        0.0,
        stuff::BOARDS,
        [1.0; 3],
    );
    for i in -1_i8..=1 {
        b.block(
            [KITCHEN_MIDDLE + f32::from(i) * 0.7, under - 0.06, 0.0],
            [0.055, 0.06, deep],
            0.012,
            stuff::WOOD,
            TIMBER,
        );
    }
    lamp(&mut b, [KITCHEN_MIDDLE, 0.0]);

    // The bathroom's.
    b.block(
        [-(HALF_WIDTH + end) / 2.0, HEIGHT - 0.02, 0.0],
        [(end - HALF_WIDTH) / 2.0, 0.02, deep],
        0.0,
        stuff::BOARDS,
        [1.0; 3],
    );
    lamp(&mut b, [-KITCHEN_MIDDLE, 0.0]);
    b.solid
}

pub fn shell() -> Shell {
    let mut ends = Builder::default();
    gable(&mut ends, HOUSE, -HALF_WIDTH, -1.0);
    gable(&mut ends, HOUSE, HALF_WIDTH, 1.0);
    gable(&mut ends, KITCHEN, HALF_WIDTH + KITCHEN_WIDTH, 1.0);
    gable(&mut ends, BATHROOM, -HALF_WIDTH - KITCHEN_WIDTH, -1.0);
    let mut rest = ends.solid;
    let mut front = Vec::new();
    for wing in [HOUSE, KITCHEN, BATHROOM] {
        rest.extend(timbers(wing, -1.0));
        front.extend(timbers(wing, 1.0));
        // The ridge board, which both slopes meet at.
        let mut board = Builder::default();
        let top = wing.ridge() - 0.14;
        let [left, right] = wing.walls;
        board.rod(
            [left, top, 0.0],
            [right, top, 0.0],
            0.05,
            stuff::WOOD,
            TIMBER,
        );
        rest.extend(board.solid);
    }
    let mut stack = Builder::default();
    chimney(&mut stack);
    rest.extend(stack.solid);
    front.extend(ceiling());
    Shell { front, rest }
}

/// Whether the roof stands between an eye and a place.
pub fn hides(cover: Cover, eye: V, place: V) -> bool {
    let way = sub(place, eye);
    let slopes = [HOUSE, KITCHEN, BATHROOM]
        .into_iter()
        .flat_map(|wing| [(wing, 1.0_f32), (wing, -1.0)]);
    slopes.into_iter().any(|(wing, side)| {
        let drawn = match cover {
            Cover::On => true,
            Cover::Open => side < 0.0,
            Cover::Off => false,
        };
        let (sin, cos) = pitch().sin_cos();
        let out = unit([0.0, cos, side * sin]);
        let foot = [0.0, eaves(), side * wing.deep()];
        let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let toward = dot(way, out);
        if !drawn || toward.abs() < 1.0e-6 {
            return false;
        }
        let part = dot(sub(foot, eye), out) / toward;
        let at = add(eye, scale(way, part));
        (0.0..0.999).contains(&part)
            && (wing.roof[0]..=wing.roof[1]).contains(&at[0])
            && at[2] * side >= 0.0
            && at[2].abs() <= wing.deep()
    })
}

#[cfg(test)]
mod tests {
    use super::{
        Cover, HALF_DEPTH, HEIGHT, HOUSE, KITCHEN, STACK, STACK_HALF, covering, eaves, hides,
        pot_top, shell,
    };

    #[test]
    fn the_roof_clears_the_walls_and_the_windows() {
        assert!(HOUSE.over(HALF_DEPTH) > HEIGHT);
        assert!(KITCHEN.ridge() < HOUSE.ridge());
        // The highest window reaches a little over two metres.
        assert!(eaves() > 2.3);
    }

    #[test]
    fn the_chimney_stands_clear_of_the_ridge_within_the_walls() {
        assert!(pot_top() > HOUSE.ridge() + 0.4);
        assert!(STACK[1] - STACK_HALF[1] > -HALF_DEPTH);
        assert!(STACK[1] + STACK_HALF[1] < 0.0);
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
