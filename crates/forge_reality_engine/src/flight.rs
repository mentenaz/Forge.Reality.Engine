// SPDX-License-Identifier: GPL-3.0-or-later
//! A smooth move of the camera from one view to another.

use std::f32::consts::{PI, TAU};

use crate::Camera;

/// A camera on its way from one view to another. The start eases out and the
/// arrival eases in; the turn takes the short way round; and while the zoom
/// changes, the destination approaches steadily on screen instead of swinging
/// away first.
///
/// ```
/// use forge_reality_engine::{Camera, CameraFlight};
///
/// let mut flight = CameraFlight::new(Camera::front(), Camera::top(), 0.5);
/// let camera = flight.advance(0.25);
/// assert!(!flight.is_finished() && camera.pitch > 0.0);
/// assert_eq!(flight.advance(1.0), Camera::top());
/// assert!(flight.is_finished());
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraFlight {
    from: Camera,
    to: Camera,
    duration: f32,
    elapsed: f32,
}

impl CameraFlight {
    /// A flight lasting `seconds`. A duration that is not positive arrives on
    /// the first step.
    pub fn new(from: Camera, to: Camera, seconds: f32) -> Self {
        let duration = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        Self {
            from,
            to,
            duration,
            elapsed: 0.0,
        }
    }

    /// Moves `seconds` further along and returns the camera there.
    pub fn advance(&mut self, seconds: f32) -> Camera {
        if seconds.is_finite() && seconds > 0.0 {
            self.elapsed = (self.elapsed + seconds).min(self.duration);
        }
        if self.is_finished() {
            self.to
        } else {
            self.at(self.elapsed / self.duration)
        }
    }

    /// `true` once the flight has run its whole duration.
    pub fn is_finished(&self) -> bool {
        self.elapsed >= self.duration
    }

    /// Where the flight ends.
    pub fn destination(&self) -> Camera {
        self.to
    }

    /// The camera a fraction `t` of the flight's time along.
    pub fn at(&self, t: f32) -> Camera {
        if t <= 0.0 {
            return self.from;
        }
        // A time that is not a number counts as arrived.
        if t.is_nan() || t >= 1.0 {
            return self.to;
        }
        let eased = t * t * (3.0 - 2.0 * t);
        let (from, to) = (&self.from, &self.to);
        let mix = |a: f32, b: f32| a + (b - a) * eased;
        let turn = |a: f32, b: f32| a + ((b - a + PI).rem_euclid(TAU) - PI) * eased;
        // Zoom changes by equal ratios.
        let ratio = to.zoom / from.zoom;
        let zooming = ratio.is_finite() && ratio > 0.0 && (ratio - 1.0).abs() > 1.0e-4;
        let (zoom, progress) = if zooming {
            let gone = ratio.powf(-eased);
            // Cover ground in proportion to how much of it is on screen.
            (
                from.zoom * ratio.powf(eased),
                (1.0 - gone) / (1.0 - ratio.recip()),
            )
        } else {
            (mix(from.zoom, to.zoom), eased)
        };
        let mut target = from.target;
        for (coordinate, goal) in target.iter_mut().zip(to.target) {
            *coordinate += (goal - *coordinate) * progress;
        }
        Camera {
            yaw: turn(from.yaw, to.yaw).rem_euclid(TAU),
            pitch: mix(from.pitch, to.pitch),
            roll: turn(from.roll, to.roll),
            zoom,
            target,
            projection: to.projection,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Projection;

    #[test]
    fn a_flight_starts_and_ends_exactly_and_finishes_once_its_time_is_up() {
        let from = Camera::front();
        let to = Camera {
            target: [30.0, 2.0, -12.0],
            zoom: 4.0,
            ..Camera::isometric()
        };
        let mut flight = CameraFlight::new(from, to, 1.0);
        assert_eq!(flight.at(0.0), from);
        assert_eq!(flight.at(1.0), to);
        assert_eq!(flight.at(f32::NAN), to);
        for _ in 0..9 {
            flight.advance(0.1);
            assert!(!flight.is_finished());
        }
        assert_eq!(flight.advance(0.2), to);
        assert!(flight.is_finished());
        assert!(CameraFlight::new(from, to, -1.0).is_finished());
        assert!(CameraFlight::new(from, to, f32::NAN).is_finished());
    }

    #[test]
    fn turning_takes_the_short_way_round() {
        let from = Camera {
            yaw: 0.1,
            ..Camera::front()
        };
        let to = Camera {
            yaw: TAU - 0.1,
            ..Camera::front()
        };
        let flight = CameraFlight::new(from, to, 1.0);
        for step in 1..20 {
            let yaw = flight.at(step as f32 / 20.0).yaw;
            assert!(
                !(0.11..TAU - 0.11).contains(&yaw),
                "went the long way: {yaw}"
            );
        }
    }

    #[test]
    fn the_destination_only_ever_gets_closer_on_screen() {
        let (width, height) = (1280.0, 800.0);
        // Zooming far in, far out, and not at all.
        for (start, end) in [(0.02, 8.0), (8.0, 0.02), (1.0, 1.0)] {
            // A scene this wide needs a camera that moves back with the zoom.
            let projection = Projection::for_scene(60.0);
            let from = Camera {
                zoom: start,
                projection,
                ..Camera::isometric()
            };
            let to = Camera {
                zoom: end,
                target: [40.0, 0.0, 25.0],
                projection,
                ..Camera::isometric()
            };
            let flight = CameraFlight::new(from, to, 1.0);
            let off_centre = |t: f32| {
                let camera = flight.at(t);
                let [x, y] = camera.project_point(to.target, width, height);
                (x - width / 2.0).hypot(y - height / 2.0)
            };
            // Zooming in, it must never swing away; zooming out it may,
            // because the whole view shrinks, but it still has to arrive.
            if end >= start {
                let mut last = off_centre(0.0);
                for step in 1..=100 {
                    let now = off_centre(step as f32 / 100.0);
                    assert!(
                        now <= last + 0.5,
                        "{start}->{end} at {step}: {last} then {now}"
                    );
                    last = now;
                }
            }
            assert!(off_centre(1.0) < 1.0e-2);
            let zoom = flight.at(0.5).zoom;
            assert!((zoom - (start * end).sqrt()).abs() < 1.0e-4 * zoom.max(1.0));
        }
    }
}
