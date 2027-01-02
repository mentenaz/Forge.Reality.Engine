// SPDX-License-Identifier: GPL-3.0-or-later
//! The big house and its plot in plan: rooms, walls and what is cut from them,
//! doors and gates, and lamps. The walls drawn, what is in a walker's way and
//! what the shader knows of the place all come from here.

use std::f32::consts::FRAC_PI_2;

use crate::shapes::V;

/// The house's outer faces: left, right, back and front.
pub const HOUSE: [f32; 4] = [-11.0, 7.0, -6.0, 4.0];
/// The garage's, against the house's right-hand end.
pub const GARAGE: [f32; 4] = [7.0, 11.0, -3.0, 4.0];
/// The porch before the front door.
pub const PORCH: [f32; 4] = [-5.0, 2.0, 4.0, 6.2];
/// The water of the pool.
pub const POOL: [f32; 4] = [-4.0, 4.0, -12.5, -8.5];
/// Where the pool's water lies.
pub const LEVEL: f32 = -0.08;
/// The ceiling lamps: the room each lights, and where as x and z. The entry's
/// counts as the passage's.
pub const FITTINGS: [(&str, [f32; 2]); 13] = [
    ("passage", [-9.2, -0.25]),
    ("passage", [-5.6, -0.25]),
    ("passage", [-1.5, -0.25]),
    ("passage", [1.1, -0.25]),
    ("passage", [-1.5, 2.1]),
    ("kitchen", [3.4, -4.3]),
    ("kitchen", [5.6, -4.3]),
    ("kitchen", [3.4, -1.2]),
    ("kitchen", [5.6, -1.2]),
    ("lounge", [-9.0, 2.1]),
    ("lounge", [-5.0, 2.1]),
    ("garage", [9.0, -0.9]),
    ("garage", [9.0, 2.0]),
];
/// The water in the bath: its middle, and half its length and width.
pub const BATH_WATER: (V, [f32; 2]) = ([-2.5, 0.53 + RISE, -5.33], [0.719, 0.299]);
/// The glass over the basin, facing +x: its middle and radius.
pub const MIRROR: (V, f32) = ([-3.331, 1.58 + RISE, -3.0], 0.292);
/// The wicks of the candles on the dining table.
pub const WICKS: [V; 2] = [[3.3, 1.087 + RISE, 2.2], [3.9, 1.087 + RISE, 2.2]];
/// The fence round the property.
pub const FENCE: [f32; 4] = [-15.0, 15.0, -15.0, 12.0];
/// How far the house stands above the ground, on its stone base. The garage
/// stays down, for the drive.
pub const RISE: f32 = 0.45;
/// The steps up to the porch and to the back door: each from left to right and
/// back to front, and the height of its top.
pub const STEPS: [([f32; 4], f32); 4] = [
    ([-2.4, -0.6, 6.2, 6.5], RISE * 2.0 / 3.0),
    ([-2.4, -0.6, 6.5, 6.8], RISE / 3.0),
    ([5.0, 6.2, -6.3, -6.0], RISE * 2.0 / 3.0),
    ([5.0, 6.2, -6.6, -6.3], RISE / 3.0),
];
/// The road before the plot, from its near side to its far one.
pub const ROAD: [f32; 2] = [14.4, 20.4];
/// The heads of the street lamps, which hang over the road.
pub const STREET_LAMPS: [V; 6] = [
    [-17.0, 4.2, 14.8],
    [-5.0, 4.2, 14.8],
    [5.0, 4.2, 14.8],
    [17.0, 4.2, 14.8],
    [-11.0, 4.2, 20.0],
    [11.0, 4.2, 20.0],
];
/// How high the walls are, and how thick outside and in.
pub const HEIGHT: f32 = 2.61;
pub const OUTER: f32 = 0.2;
pub const INNER: f32 = 0.1;
/// How far what stands at a place is lifted: all of the house, none of the
/// garage or the grounds.
pub fn rise_at(x: f32, z: f32) -> f32 {
    let [left, right, back, front] = HOUSE;
    if x >= left && x < right - 0.01 && z >= back && z <= front {
        RISE
    } else {
        0.0
    }
}

/// How high the floor underfoot is.
pub fn floor_at(x: f32, z: f32) -> f32 {
    let on =
        |[left, right, back, front]: [f32; 4]| x >= left && x < right && z >= back && z < front;
    if on(PORCH) {
        return RISE + 0.07;
    }
    STEPS
        .iter()
        .find(|&&(step, _)| on(step))
        .map_or(rise_at(x, z), |&(_, high)| high)
}

/// How high doorways are.
pub const DOOR_HIGH: f32 = 2.15;

/// A room: its name, its floor from left to right and back to front, and
/// where its lamp hangs.
pub struct Room {
    pub name: &'static str,
    pub floor: [f32; 4],
    pub lamp: [f32; 2],
}

const fn room(name: &'static str, floor: [f32; 4], lamp: [f32; 2]) -> Room {
    Room { name, floor, lamp }
}

pub const ROOMS: [Room; 10] = [
    room("main bedroom", [-10.8, -7.25, -5.8, -1.05], [-9.0, -3.4]),
    room("second bedroom", [-7.15, -3.45, -5.8, -1.05], [-5.3, -3.4]),
    room("washroom", [-3.35, -1.05, -5.8, -1.05], [-2.2, -3.4]),
    room("third bedroom", [-0.95, 2.15, -5.8, -1.05], [0.6, -3.4]),
    room("kitchen", [2.25, 6.8, -5.8, 0.45], [4.5, -2.8]),
    room("passage", [-10.8, 2.2, -0.95, 0.45], [-1.5, -0.25]),
    room("lounge", [-10.8, -3.05, 0.55, 3.8], [-7.2, 2.1]),
    room("entry", [-2.95, -0.05, 0.55, 3.8], [-1.5, 2.1]),
    room("dining room", [0.05, 6.8, 0.55, 3.8], [3.6, 2.2]),
    room("garage", [7.0, 10.8, -2.8, 3.8], [9.0, 0.5]),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// Glazed, and in no one's way but the wall's.
    Window,
    /// A doorway, with or without a door in it.
    Way,
}

/// A hole in a wall: where its middle is along the wall, half its width, and
/// its bottom and top.
pub struct Hole {
    pub at: f32,
    pub half: f32,
    pub low: f32,
    pub high: f32,
    pub fill: Fill,
}

const fn way(at: f32, half: f32) -> Hole {
    Hole {
        at,
        half,
        low: 0.0,
        high: DOOR_HIGH,
        fill: Fill::Way,
    }
}

const fn window(at: f32, half: f32, low: f32) -> Hole {
    Hole {
        at,
        half,
        low,
        high: 2.15,
        fill: Fill::Window,
    }
}

/// A straight wall, along x or along z: where it stands across that, from
/// where to where it runs, how thick it is and its holes.
pub struct Wall {
    pub along_x: bool,
    pub at: f32,
    pub run: [f32; 2],
    pub thick: f32,
    pub holes: &'static [Hole],
}

const fn along_x(at: f32, run: [f32; 2], thick: f32, holes: &'static [Hole]) -> Wall {
    Wall {
        along_x: true,
        at,
        run,
        thick,
        holes,
    }
}

const fn along_z(at: f32, run: [f32; 2], thick: f32, holes: &'static [Hole]) -> Wall {
    Wall {
        along_x: false,
        at,
        run,
        thick,
        holes,
    }
}

pub const WALLS: [Wall; 17] = [
    // Outside: front, back and the two ends.
    along_x(
        3.9,
        [-11.0, 7.0],
        OUTER,
        &[
            window(-9.0, 0.8, 0.75),
            window(-5.6, 0.8, 0.75),
            way(-1.5, 0.52),
            window(2.2, 0.75, 0.85),
            window(5.0, 0.75, 0.85),
        ],
    ),
    along_x(
        -5.9,
        [-11.0, 7.0],
        OUTER,
        &[
            window(-9.0, 0.7, 0.85),
            window(-5.3, 0.7, 0.85),
            window(-2.2, 0.35, 1.45),
            window(0.6, 0.7, 0.85),
            window(3.45, 0.6, 1.3),
            way(5.6, 0.48),
        ],
    ),
    along_z(
        -10.9,
        [-5.8, 3.8],
        OUTER,
        &[window(-3.4, 0.7, 0.85), window(2.2, 0.8, 0.75)],
    ),
    along_z(6.9, [-5.8, 3.8], OUTER, &[]),
    // The garage.
    along_x(3.9, [7.0, 11.0], OUTER, &[way(9.0, 1.4)]),
    along_x(-2.9, [7.0, 11.0], OUTER, &[]),
    along_z(10.9, [-2.8, 3.8], OUTER, &[window(0.4, 0.6, 1.2)]),
    // Behind the passage: a door to each bedroom and the washroom.
    along_x(
        -1.0,
        [-10.8, 2.2],
        INNER,
        &[
            way(-8.0, 0.45),
            way(-4.9, 0.45),
            way(-2.2, 0.45),
            way(0.3, 0.45),
        ],
    ),
    along_z(-7.2, [-5.8, -1.05], INNER, &[]),
    along_z(-3.4, [-5.8, -1.05], INNER, &[]),
    along_z(-1.0, [-5.8, -1.05], INNER, &[]),
    along_z(2.2, [-5.8, -1.05], INNER, &[]),
    // Before the passage: the lounge's door, and a wide way into the dining
    // room from the kitchen.
    along_x(0.5, [-10.8, -3.0], INNER, &[way(-4.5, 0.5)]),
    along_x(0.5, [0.0, 2.2], INNER, &[]),
    along_x(0.5, [2.2, 6.8], INNER, &[way(4.4, 1.1)]),
    along_z(-3.0, [0.55, 3.8], INNER, &[]),
    along_z(0.0, [0.55, 3.8], INNER, &[way(2.1, 0.8)]),
];

/// How a door or gate opens.
#[derive(Clone, Copy)]
pub enum Swing {
    /// Turns about the upright at one end, by this many radians: from +x
    /// toward -z, or from +z toward +x.
    Side(f32),
    /// The garage's, tipping up and in about its top.
    Up,
}

/// A door or gate: where its doorway's middle is as x and z, whether it runs
/// along x, half its width, the end it is hung at (-1 or 1) and how it opens.
#[derive(Clone, Copy)]
pub struct Door {
    pub name: &'static str,
    pub at: [f32; 2],
    pub along_x: bool,
    pub half: f32,
    pub hung: f32,
    pub swing: Swing,
}

const fn door(
    name: &'static str,
    at: [f32; 2],
    along_x: bool,
    half: f32,
    hung: f32,
    swing: Swing,
) -> Door {
    Door {
        name,
        at,
        along_x,
        half,
        hung,
        swing,
    }
}

const IN: f32 = FRAC_PI_2;

pub const DOORS: [Door; 11] = [
    door("front door", [-1.5, 3.9], true, 0.52, -1.0, Swing::Side(IN)),
    door("back door", [5.6, -5.9], true, 0.48, 1.0, Swing::Side(IN)),
    door(
        "main bedroom",
        [-8.0, -1.0],
        true,
        0.45,
        -1.0,
        Swing::Side(IN),
    ),
    door(
        "second bedroom",
        [-4.9, -1.0],
        true,
        0.45,
        -1.0,
        Swing::Side(IN),
    ),
    door("washroom", [-2.2, -1.0], true, 0.45, -1.0, Swing::Side(IN)),
    door(
        "third bedroom",
        [0.3, -1.0],
        true,
        0.45,
        -1.0,
        Swing::Side(IN),
    ),
    door("lounge", [-4.5, 0.5], true, 0.5, -1.0, Swing::Side(-IN)),
    door("garage", [9.0, 3.9], true, 1.4, -1.0, Swing::Up),
    door(
        "garden gate",
        [-1.5, 12.0],
        true,
        0.6,
        -1.0,
        Swing::Side(IN),
    ),
    door(
        "left drive gate",
        [8.1, 12.0],
        true,
        0.9,
        -1.0,
        Swing::Side(IN),
    ),
    door(
        "right drive gate",
        [9.9, 12.0],
        true,
        0.9,
        1.0,
        Swing::Side(-IN),
    ),
];

/// The lamps out of doors: by the walkway, the porch, the pool, the gates and
/// the garage.
pub const LIGHTS: [V; 16] = [
    [-2.5, 0.75, 7.5],
    [-0.5, 0.75, 9.5],
    [-2.5, 0.75, 11.2],
    [-2.3, 1.9 + RISE, 4.12],
    [-0.7, 1.9 + RISE, 4.12],
    [-6.6, 0.75, 6.0],
    [-11.6, 0.75, 3.0],
    [-13.2, 0.75, -3.0],
    [-11.6, 0.75, -8.0],
    [-6.0, 1.0, -7.4],
    [7.7, 1.0, -7.4],
    [-6.0, 1.0, -13.6],
    [6.0, 1.0, -13.6],
    [7.0, 1.55, 12.0],
    [11.0, 1.55, 12.0],
    [9.0, 2.45, 4.18],
];

/// What is in the way of walls and fences, each as its middle and half its
/// size in x and z.
pub fn solids() -> Vec<[f32; 4]> {
    let mut all = Vec::new();
    let mut add = |along_x: bool, at: f32, [from, to]: [f32; 2], thick: f32| {
        let (middle, half) = ((from + to) / 2.0, (to - from) / 2.0);
        all.push(if along_x {
            [middle, at, half, thick / 2.0]
        } else {
            [at, middle, thick / 2.0, half]
        });
    };
    for wall in &WALLS {
        let mut from = wall.run[0];
        for hole in wall.holes.iter().filter(|h| h.fill == Fill::Way) {
            add(
                wall.along_x,
                wall.at,
                [from, hole.at - hole.half],
                wall.thick,
            );
            from = hole.at + hole.half;
        }
        add(wall.along_x, wall.at, [from, wall.run[1]], wall.thick);
    }
    let [left, right, back, front] = FENCE;
    add(true, back, [left, right], 0.1);
    add(false, left, [back, front], 0.1);
    add(false, right, [back, front], 0.1);
    // The front, open at the two gates.
    add(true, front, [left, -2.1], 0.1);
    add(true, front, [-0.9, 7.2], 0.1);
    add(true, front, [10.8, right], 0.1);
    let [left, right, back, front] = POOL;
    all.push([
        (left + right) / 2.0,
        (back + front) / 2.0,
        (right - left) / 2.0,
        (front - back) / 2.0,
    ]);
    all
}

/// A shut door as something in the way.
pub fn shut(door: &Door) -> [f32; 4] {
    let [x, z] = door.at;
    if door.along_x {
        [x, z, door.half, 0.06]
    } else {
        [x, z, 0.06, door.half]
    }
}

#[cfg(test)]
mod tests {
    use super::{DOORS, HOUSE, POOL, ROOMS, shut, solids};
    use std::collections::{HashSet, VecDeque};

    const STEP: f32 = 0.1;
    const BODY: f32 = 0.18;

    /// The squares reached by walking from a place, round what is in the way.
    fn reached(from: [f32; 2], blocked: &[[f32; 4]]) -> HashSet<(i32, i32)> {
        let square = |v: f32| (v / STEP).round() as i32;
        let mut seen = HashSet::new();
        let mut next = VecDeque::from([(square(from[0]), square(from[1]))]);
        while let Some((i, j)) = next.pop_front() {
            let (x, z) = (i as f32 * STEP, j as f32 * STEP);
            let outside = x.abs() > 16.0 || !(-16.0..24.0).contains(&z);
            let met = blocked
                .iter()
                .any(|&[bx, bz, w, d]| (x - bx).abs() < w + BODY && (z - bz).abs() < d + BODY);
            if outside || met || !seen.insert((i, j)) {
                continue;
            }
            next.extend([(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)]);
        }
        seen
    }

    fn holds(seen: &HashSet<(i32, i32)>, [left, right, back, front]: [f32; 4]) -> bool {
        seen.iter().any(|&(i, j)| {
            let (x, z) = (i as f32 * STEP, j as f32 * STEP);
            (left..right).contains(&x) && (back..front).contains(&z)
        })
    }

    #[test]
    fn the_steps_climb_to_the_porch_and_into_the_house() {
        use super::{RISE, floor_at};
        // Up the front walk, over the porch and in at the door.
        let climb = [6.9, 6.6, 6.3, 5.0].map(|z| floor_at(-1.5, z));
        assert!(
            climb
                .windows(2)
                .all(|pair| pair[1] > pair[0] && pair[1] - pair[0] < 0.25)
        );
        assert!((floor_at(-1.5, 3.0) - RISE).abs() < 1.0e-6);
        // The garage stays on the ground.
        assert!(floor_at(9.0, 0.0).abs() < 1.0e-6);
    }

    #[test]
    fn with_the_doors_open_every_room_can_be_walked_into() {
        let seen = reached([-1.5, 14.0], &solids());
        for room in &ROOMS {
            assert!(holds(&seen, room.floor), "{} is shut off", room.name);
        }
    }

    #[test]
    fn with_the_doors_shut_no_one_gets_in_and_the_pool_keeps_one_out() {
        let mut blocked = solids();
        blocked.extend(DOORS.iter().map(shut));
        let seen = reached([-1.5, 14.0], &blocked);
        assert!(!holds(&seen, HOUSE));
        assert!(!holds(&seen, [-14.0, 14.0, -14.0, 11.5]));
        let open = reached([-1.5, 14.0], &solids());
        assert!(!holds(
            &open,
            [POOL[0] + 0.1, POOL[1] - 0.1, POOL[2] + 0.1, POOL[3] - 0.1]
        ));
    }

    #[test]
    fn the_street_is_walked_to_through_the_gate_and_across() {
        let mut blocked = solids();
        blocked.extend(crate::street::solids());
        let seen = reached([-1.5, 10.0], &blocked);
        // The near sidewalk and the far one.
        assert!(holds(&seen, [-2.0, -1.0, 13.0, 14.0]));
        assert!(holds(&seen, [-2.0, -1.0, 21.0, 22.0]));
    }

    #[test]
    fn the_furniture_and_plants_leave_every_room_and_the_pool_side_reachable() {
        let mut blocked = solids();
        blocked.extend(crate::furniture::solids());
        blocked.extend(crate::outdoors::solids());
        blocked.extend(crate::garden::solids(&crate::plants::build()));
        blocked.extend(crate::street::solids());
        let seen = reached([-1.5, 13.6], &blocked);
        for room in &ROOMS {
            assert!(holds(&seen, room.floor), "{} cannot be got into", room.name);
        }
        // Beside the pool.
        assert!(holds(&seen, [-6.0, -5.0, -11.0, -10.0]));
    }
}
