// SPDX-License-Identifier: GPL-3.0-or-later
//! Walking about the cottage, used by both examples so that they move alike.
//! Walls, shut doors and furniture are in the way; open doors let you through.

use std::{collections::HashSet, time::Instant};

use winit::keyboard::KeyCode;

/// How wide an angle is seen while walking, top to bottom.
pub const FIELD: f32 = 1.05;
/// How high the eyes are.
const EYE: f32 = 1.6;
/// How near anything the walker can come.
const BODY: f32 = 0.18;
const PACE: f32 = 1.6;
const RUN: f32 = 3.2;
/// How fast the arrows turn, in radians a second.
const TURNING: f32 = 1.8;
/// As far as there is ground to walk on.
const REACH: f32 = 25.0;

// The cottage in plan, as x and z.
const HALF_WIDTH: f32 = 2.844;
const HALF_DEPTH: f32 = 2.133;
const THICK: f32 = 0.25;
/// Half the clear width of the front door, and of the doors at the back.
const FRONT: f32 = 0.44;
const BACK: f32 = 0.68;
/// How far in the door leaves hang, and how far they swing.
const INSET: f32 = 0.165;
const SWUNG: f32 = 1.15;
/// Which openings are the doors.
const FRONT_DOOR: usize = 0;
const BACK_DOORS: usize = 3;

/// The walls, with gaps for the doors, and the furniture: each as its middle
/// and half its size.
pub const SOLIDS: [[f32; 4]; 11] = {
    let front = (HALF_WIDTH - FRONT) / 2.0;
    let back = (HALF_WIDTH - BACK) / 2.0;
    let deep = HALF_DEPTH - THICK / 2.0;
    let wide = HALF_WIDTH - THICK / 2.0;
    [
        [-(FRONT + front), deep, front, THICK / 2.0],
        [FRONT + front, deep, front, THICK / 2.0],
        [-(BACK + back), -deep, back, THICK / 2.0],
        [BACK + back, -deep, back, THICK / 2.0],
        [-wide, 0.0, THICK / 2.0, HALF_DEPTH],
        [wide, 0.0, THICK / 2.0, HALF_DEPTH],
        // The fireplace and its hearth, the coffee table, the armchair, the
        // dining table with its chairs, and the bookcase.
        [-1.66, -1.49, 0.86, 0.34],
        [-1.56, -0.43, 0.56, 0.32],
        [-1.55, 0.95, 0.46, 0.45],
        [1.5, 0.2, 0.75, 0.75],
        [1.72, -1.68, 0.54, 0.18],
    ]
};

/// A door inside the house, which stands along z when shut: which opening it
/// is, its hinge as x and z, its length, and how far it swings toward less x.
#[allow(dead_code)] // Not every example that walks has one.
#[derive(Clone, Copy)]
pub struct Inner {
    pub which: usize,
    pub hinge: [f32; 2],
    pub length: f32,
    pub swung: f32,
}

impl Inner {
    /// From its hinge to its free edge.
    fn leaf(self, open: &[f32]) -> ([f32; 2], [f32; 2]) {
        let open = open.get(self.which).copied().unwrap_or(0.0);
        // Eased as it is drawn.
        let (sin, cos) = (open * open * (3.0 - 2.0 * open) * self.swung).sin_cos();
        let [x, z] = self.hinge;
        (self.hinge, [x - sin * self.length, z - cos * self.length])
    }
}

pub struct Walker {
    /// Where the walker stands, as x and z.
    pub at: [f32; 2],
    /// Which way they face, 0 being toward the back, and how far up.
    turn: f32,
    pitch: f32,
    held: HashSet<KeyCode>,
    /// The walls and furniture.
    pub fixed: Vec<[f32; 4]>,
    /// What else is in the way, besides walls and furniture.
    pub blocked: Vec<[f32; 4]>,
    /// Whether the cottage's own front and back doors stand in the way.
    pub cottage_doors: bool,
    /// A door inside the house, if there is one.
    pub inner: Option<Inner>,
    stepped: Instant,
}

impl Default for Walker {
    // On the path, facing the front door.
    fn default() -> Self {
        Self {
            at: [0.0, 5.2],
            turn: 0.0,
            pitch: -0.08,
            held: HashSet::new(),
            fixed: SOLIDS.to_vec(),
            blocked: Vec::new(),
            cottage_doors: true,
            inner: None,
            stepped: Instant::now(),
        }
    }
}

impl Walker {
    /// A walker with other walls and furniture in the way than the cottage's
    /// own. Not every example that walks has any.
    #[allow(dead_code)]
    pub fn among(fixed: Vec<[f32; 4]>) -> Self {
        Self {
            fixed,
            ..Self::default()
        }
    }

    /// Notes a key going down or up.
    pub fn key(&mut self, code: KeyCode, down: bool) {
        if down {
            self.held.insert(code);
        } else {
            self.held.remove(&code);
        }
    }

    /// Lets go of every key, as when the window is left.
    pub fn let_go(&mut self) {
        self.held.clear();
    }

    pub fn look(&mut self, right: f32, down: f32) {
        self.turn += right;
        self.pitch = (self.pitch - down).clamp(-1.3, 1.3);
    }

    pub fn eye(&self) -> [f32; 3] {
        [self.at[0], EYE, self.at[1]]
    }

    pub fn forward(&self) -> [f32; 3] {
        let (sin, cos) = self.turn.sin_cos();
        let (up, level) = self.pitch.sin_cos();
        [sin * level, up, -cos * level]
    }

    /// Walks as the held keys say for the time since last asked. Whether any
    /// key that moves is held.
    pub fn step(&mut self, open: &[f32]) -> bool {
        let seconds = self.stepped.elapsed().as_secs_f32().min(0.05);
        self.stepped = Instant::now();
        let held = |a: KeyCode, b: KeyCode| {
            f32::from(u8::from(self.held.contains(&a) || self.held.contains(&b)))
        };
        let forward =
            held(KeyCode::KeyW, KeyCode::ArrowUp) - held(KeyCode::KeyS, KeyCode::ArrowDown);
        let sideways = held(KeyCode::KeyD, KeyCode::KeyD) - held(KeyCode::KeyA, KeyCode::KeyA);
        let turn = held(KeyCode::ArrowRight, KeyCode::ArrowRight)
            - held(KeyCode::ArrowLeft, KeyCode::ArrowLeft);
        if forward == 0.0 && sideways == 0.0 && turn == 0.0 {
            return false;
        }
        let running = held(KeyCode::ShiftLeft, KeyCode::ShiftRight) > 0.0;
        let speed = if running { RUN } else { PACE };
        self.turn += turn * TURNING * seconds;
        self.advance(forward, sideways, speed * seconds, open);
        true
    }

    /// Goes a short way, sliding along whatever is met. `open` is how far open
    /// each window and door is.
    pub fn advance(&mut self, forward: f32, sideways: f32, distance: f32, open: &[f32]) {
        let (sin, cos) = self.turn.sin_cos();
        let way = [
            sin * forward + cos * sideways,
            -cos * forward + sin * sideways,
        ];
        let by = distance / way[0].hypot(way[1]).max(1.0);
        self.at = [0, 1].map(|i| (self.at[i] + way[i] * by).clamp(-REACH, REACH));
        // Twice, as being pushed off one thing may push into another.
        for _ in 0..2 {
            let in_the_way = self.fixed.iter().chain(&self.blocked).copied();
            for [x, z, w, d] in in_the_way.collect::<Vec<_>>() {
                let nearest = [
                    self.at[0].clamp(x - w, x + w),
                    self.at[1].clamp(z - d, z + d),
                ];
                self.keep_from(nearest, BODY);
            }
            let inner = self.inner.map(|door| door.leaf(open));
            let outer = self.cottage_doors.then(|| leaves(open));
            for (from, to) in outer.into_iter().flatten().chain(inner) {
                let along = [to[0] - from[0], to[1] - from[1]];
                let length = along[0] * along[0] + along[1] * along[1];
                let part = ((self.at[0] - from[0]) * along[0] + (self.at[1] - from[1]) * along[1])
                    / length;
                let part = part.clamp(0.0, 1.0);
                self.keep_from(
                    [from[0] + along[0] * part, from[1] + along[1] * part],
                    BODY + 0.025,
                );
            }
        }
    }

    fn keep_from(&mut self, point: [f32; 2], gap: f32) {
        let off = [self.at[0] - point[0], self.at[1] - point[1]];
        let away = off[0].hypot(off[1]);
        if away < gap && away > 1.0e-6 {
            self.at = [0, 1].map(|i| point[i] + off[i] * gap / away);
        }
    }
}

/// Each door leaf as it now hangs, from its hinge to its free edge.
fn leaves(open: &[f32]) -> [([f32; 2], [f32; 2]); 3] {
    // Eased as they are drawn.
    let swung = |which: usize| {
        let open = open[which];
        (open * open * (3.0 - 2.0 * open) * SWUNG).sin_cos()
    };
    // Which side the hinge is on, the wall it is in, and the leaf's length.
    let leaf = |hinge: f32, wall: f32, length: f32, which: usize| {
        let (sin, cos) = swung(which);
        let from = [hinge, wall * (HALF_DEPTH - INSET)];
        let to = [
            from[0] - hinge.signum() * cos * length,
            from[1] - wall * sin * length,
        ];
        (from, to)
    };
    [
        leaf(FRONT, 1.0, 2.0 * FRONT, FRONT_DOOR),
        leaf(-BACK, -1.0, BACK, BACK_DOORS),
        leaf(BACK, -1.0, BACK, BACK_DOORS),
    ]
}

#[cfg(test)]
mod tests {
    use super::{HALF_DEPTH, Walker};

    /// Walks forward a long way in short steps, and says where that ends.
    fn walked(from: [f32; 2], open: &[f32; 6]) -> [f32; 2] {
        let mut walker = Walker {
            at: from,
            ..Walker::default()
        };
        for _ in 0..200 {
            walker.advance(1.0, 0.0, 0.05, open);
        }
        walker.at
    }

    #[test]
    fn a_shut_door_stops_and_an_open_one_lets_in() {
        let shut = walked([0.0, 5.0], &[0.0; 6]);
        assert!(shut[1] > HALF_DEPTH - 0.2);
        let mut open = [0.0; 6];
        open[0] = 1.0;
        assert!(walked([-0.15, 5.0], &open)[1] < HALF_DEPTH - 1.0);
    }

    #[test]
    fn walls_and_furniture_are_in_the_way() {
        assert!(walked([1.9, 5.0], &[1.0; 6])[1] > HALF_DEPTH);
        // Up to the coffee table from the front of the room.
        assert!(walked([-1.56, 0.3], &[0.0; 6])[1] > -0.2);
    }

    #[test]
    fn what_is_planted_is_in_the_way_too() {
        let mut walker = Walker {
            at: [2.0, 5.0],
            blocked: vec![[2.0, 4.0, 0.3, 0.3]],
            ..Walker::default()
        };
        for _ in 0..100 {
            walker.advance(1.0, 0.0, 0.05, &[0.0; 6]);
        }
        assert!(walker.at[1] > 4.3);
    }
}
