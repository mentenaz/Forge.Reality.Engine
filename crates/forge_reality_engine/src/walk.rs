// SPDX-License-Identifier: GPL-3.0-or-later
//! Walking through a scene at eye level: where the walker stands and looks,
//! the camera that shows it, and not passing through things.
//!
//! A prototype: see `docs/WALK_MODE_PROTOTYPE.md`.

use glam::Vec3;

use crate::{Camera, Projection};

/// The height of the walker's eyes above the ground.
pub const EYE_HEIGHT: f32 = 1.7;
/// How close the walker's middle may come to a wall.
pub const BODY_RADIUS: f32 = 0.5;
/// Walking head-on into something this close to its end goes round it.
const CORNER: f32 = 1.5;
/// The camera's distance to its target at zoom 1, which sets how wide the view
/// is: about 65 degrees from top to bottom in a landscape window.
const LENS_DISTANCE: f32 = 2.31;
/// The steepest the walker can look up or down, in radians.
const MAX_TILT: f32 = 1.4;

/// The ground covered by something that cannot be walked through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    /// The smallest x and z.
    pub min: [f32; 2],
    /// The largest x and z.
    pub max: [f32; 2],
}

impl Footprint {
    /// Whether a walker standing at `[x, z]` would be in it or touching it.
    fn blocks(&self, [x, z]: [f32; 2]) -> bool {
        x > self.min[0] - BODY_RADIUS
            && x < self.max[0] + BODY_RADIUS
            && z > self.min[1] - BODY_RADIUS
            && z < self.max[1] + BODY_RADIUS
    }
}

/// Someone on foot in a scene whose ground is at height zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    /// Where they stand, as x and z.
    pub position: [f32; 2],
    /// Which way they face, in radians: 0 is toward negative z, and turning
    /// right adds to it.
    pub heading: f32,
    /// How far they look down, in radians; negative looks up.
    pub tilt: f32,
}

impl Walker {
    /// Stands at `position`, looking level toward negative z.
    pub fn new(position: [f32; 2]) -> Self {
        Self {
            position,
            heading: 0.0,
            tilt: 0.0,
        }
    }

    /// Turns the head by the two angles, in radians: right and down are
    /// positive.
    pub fn look(&mut self, right: f32, down: f32) {
        if right.is_finite() && down.is_finite() {
            self.heading = (self.heading + right).rem_euclid(std::f32::consts::TAU);
            self.tilt = (self.tilt + down).clamp(-MAX_TILT, MAX_TILT);
        }
    }

    /// Walks `distance` along `forward` and `sideways` (positive is to the
    /// right), stopping at any of `obstacles` and sliding along it. One met
    /// head-on near its corner is gone round. Walking both ways at once is no
    /// faster than one.
    pub fn walk(&mut self, forward: f32, sideways: f32, distance: f32, obstacles: &[Footprint]) {
        let (sin, cos) = self.heading.sin_cos();
        let along = [
            sin * forward + cos * sideways,
            -cos * forward + sin * sideways,
        ];
        let length = along[0].hypot(along[1]);
        if !(length > 0.0 && length.is_finite() && distance > 0.0 && distance.is_finite()) {
            return;
        }
        // In steps short enough that nothing is stepped over.
        let steps = (distance / (BODY_RADIUS * 0.5)).ceil().min(1000.0);
        let step = along.map(|value| value / length * distance / steps);
        // Whoever starts inside something is free to walk out of it.
        let outside: Vec<&Footprint> = obstacles
            .iter()
            .filter(|obstacle| !obstacle.blocks(self.position))
            .collect();
        for _ in 0..steps as usize {
            for (axis, change) in step.into_iter().enumerate() {
                let mut next = self.position;
                next[axis] += change;
                let Some(wall) = outside.iter().find(|obstacle| obstacle.blocks(next)) else {
                    self.position = next;
                    continue;
                };
                // Stopped dead unless there is some movement along the wall,
                // so near a corner make some.
                let other = 1 - axis;
                if step[other].abs() > change.abs() * 0.35 {
                    continue;
                }
                let low = self.position[other] - (wall.min[other] - BODY_RADIUS);
                let high = wall.max[other] + BODY_RADIUS - self.position[other];
                if low.min(high) <= CORNER {
                    let mut aside = self.position;
                    aside[other] += if low < high {
                        -change.abs()
                    } else {
                        change.abs()
                    };
                    if !outside.iter().any(|obstacle| obstacle.blocks(aside)) {
                        self.position = aside;
                    }
                }
            }
        }
    }

    /// Where the walker's eyes are.
    pub fn eye(&self) -> [f32; 3] {
        [self.position[0], EYE_HEIGHT, self.position[1]]
    }

    /// The camera at the walker's eyes. `reach` is how far it must see.
    pub fn camera(&self, reach: f32) -> Camera {
        let mut camera = Camera {
            yaw: self.heading,
            pitch: self.tilt,
            projection: Projection {
                distance: LENS_DISTANCE,
                near: 0.1,
                far: reach.max(100.0),
                dolly_out: false,
            },
            ..Camera::front()
        };
        // The camera is described by what it looks at, which is that far ahead
        // of the eyes.
        let back = Vec3::from(camera.position());
        camera.target = (Vec3::from(self.eye()) - back).to_array();
        camera
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALL: Footprint = Footprint {
        min: [-2.0, -6.0],
        max: [2.0, -4.0],
    };

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0e-3)
    }

    #[test]
    fn the_camera_is_at_the_eyes_and_looks_where_the_walker_faces() {
        let mut walker = Walker::new([3.0, 4.0]);
        for (turn, ahead) in [
            (0.0, [3.0, EYE_HEIGHT, -6.0]),
            (std::f32::consts::FRAC_PI_2, [13.0, EYE_HEIGHT, 4.0]),
        ] {
            walker.heading = turn;
            let camera = walker.camera(500.0);
            assert!(close(camera.position(), walker.eye()));
            let [x, y] = camera.project_point(ahead, 800.0, 600.0);
            assert!((x - 400.0).abs() < 0.1 && (y - 300.0).abs() < 0.1);
            assert!(!camera.is_behind_near_plane(ahead));
        }
    }

    #[test]
    fn looking_down_moves_the_horizon_up_the_screen() {
        let mut walker = Walker::new([0.0, 0.0]);
        walker.look(0.0, 0.3);
        let [_, y] = walker
            .camera(500.0)
            .project_point([0.0, EYE_HEIGHT, -50.0], 800.0, 600.0);
        assert!(y < 300.0);
        walker.look(0.0, 9.0);
        assert_eq!(walker.tilt, MAX_TILT);
    }

    #[test]
    fn walking_goes_where_the_walker_faces_at_the_same_speed_diagonally() {
        let mut walker = Walker::new([0.0, 0.0]);
        walker.walk(1.0, 0.0, 3.0, &[]);
        assert!((walker.position[1] + 3.0).abs() < 1.0e-4);
        let mut walker = Walker::new([0.0, 0.0]);
        walker.walk(1.0, 1.0, 3.0, &[]);
        assert!((walker.position[0].hypot(walker.position[1]) - 3.0).abs() < 1.0e-4);
        assert!(walker.position[0] > 0.0);
    }

    #[test]
    fn a_wall_stops_a_long_stride_and_is_slid_along() {
        let mut walker = Walker::new([0.0, 0.0]);
        walker.walk(1.0, 0.0, 20.0, &[WALL]);
        assert!(walker.position[1] >= -4.0 + BODY_RADIUS - 1.0e-4);
        walker.walk(1.0, 1.0, 1.0, &[WALL]);
        assert!(walker.position[0] > 0.5 && walker.position[1] >= -3.5 - 1.0e-4);
    }

    #[test]
    fn a_corner_met_head_on_is_gone_round() {
        for side in [-1.5, 1.5] {
            let mut walker = Walker::new([side, 0.0]);
            walker.walk(1.0, 0.0, 20.0, &[WALL]);
            assert!(walker.position[1] < -7.0, "stuck at {:?}", walker.position);
            assert!(walker.position[0].abs() >= 2.0 + BODY_RADIUS - 1.0e-3);
        }
        // The middle of a wall still stops.
        let mut walker = Walker::new([0.0, 0.0]);
        walker.walk(1.0, 0.0, 20.0, &[WALL]);
        assert!((walker.position[0]).abs() < 1.0e-4 && walker.position[1] > -4.0);
    }

    #[test]
    fn whoever_starts_inside_something_can_walk_out() {
        let mut walker = Walker::new([0.0, -5.0]);
        walker.walk(0.0, 1.0, 10.0, &[WALL]);
        assert!(walker.position[0] > 9.0);
    }
}
