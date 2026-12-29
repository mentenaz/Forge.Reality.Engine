// SPDX-License-Identifier: GPL-3.0-or-later
//! The handles of a selected box: arrows that move it along one axis, a ring
//! that turns it, and knobs that resize it. Where they are on screen, which is
//! under a pixel, and what dragging one asks for. Presentation-independent.

use glam::{Quat, Vec3};

use crate::{Camera, Transform};

/// How far the arrows reach past the box, in pixels.
const ARROW: f32 = 46.0;
/// How far from an arrow's base it starts, leaving room for the height knob.
const GAP: f32 = 12.0;
/// How far outside the box's corners the ring runs, in pixels.
const RING: f32 = 14.0;
/// A handle shorter than this on screen points at the camera and is left out.
const SHORTEST: f32 = 12.0;
const RING_STEPS: usize = 48;

/// What a handle changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// Along the world's axis 0 (x), 1 (y, up) or 2 (z).
    Move(usize),
    /// Round the upright axis.
    Turn,
    /// The box's size along its own axis 0, 1 or 2.
    Size(usize),
}

/// One handle as drawn: a line, a knob, or an arrow with both.
#[derive(Clone, Debug, PartialEq)]
pub struct HandleShape {
    /// Which handle this is.
    pub handle: Handle,
    /// The points of the handle's line on screen, in order.
    pub line: Vec<[f32; 2]>,
    /// The arrow's tip or the knob.
    pub tip: Option<[f32; 2]>,
}

/// What a drag asks of the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HandleChange {
    /// Put the box's middle here.
    MoveTo([f32; 3]),
    /// The angle round the upright axis, in radians.
    TurnTo(f32),
    /// Half extents.
    SizeTo([f32; 3]),
}

/// The point the arrows start at: the middle of the box's top.
fn top(transform: Transform) -> Vec3 {
    Vec3::from(transform.translation) + Vec3::Y * transform.scale[1].abs()
}

/// Out of the face a size knob sits on: the box's own -x, +y or -z.
fn outward(transform: Transform, axis: usize) -> Vec3 {
    let turned = Quat::from_rotation_y(transform.rotation[1]);
    match axis {
        0 => turned * Vec3::NEG_X,
        2 => turned * Vec3::NEG_Z,
        _ => Vec3::Y,
    }
}

/// The handles of a box seen by `camera`, `pixel` being the screen pixels in
/// one of the handles' own (for high-density screens). Empty if the box is
/// behind the camera.
pub fn handle_shapes(
    transform: Transform,
    camera: &Camera,
    width: f32,
    height: f32,
    pixel: f32,
) -> Vec<HandleShape> {
    let origin = top(transform);
    if !(width > 0.0 && height > 0.0 && pixel > 0.0)
        || camera.is_behind_near_plane(origin.to_array())
    {
        return Vec::new();
    }
    let project = |point: Vec3| camera.project_point(point.to_array(), width, height);
    let base = project(origin);
    // Pixels a world unit covers at the box, along whichever axis shows most.
    let unit = (Vec3::from(transform.scale).max_element() * 0.5).max(1.0e-3);
    let scale = [Vec3::X, Vec3::Y, Vec3::Z]
        .map(|axis| apart(base, project(origin + axis * unit)) / unit)
        .into_iter()
        .fold(0.0, f32::max);
    if !(scale.is_finite() && scale > 0.0) {
        return Vec::new();
    }
    let world = |pixels: f32| pixels * pixel / scale;

    let mut shapes = Vec::new();
    let [half_x, _, half_z] = transform.scale.map(f32::abs);
    let radius = half_x.hypot(half_z) + world(RING);
    let ring: Vec<Vec3> = (0..=RING_STEPS)
        .map(|step| {
            let angle = step as f32 / RING_STEPS as f32 * std::f32::consts::TAU;
            origin + Vec3::new(angle.cos(), 0.0, angle.sin()) * radius
        })
        .collect();
    if !ring
        .iter()
        .any(|point| camera.is_behind_near_plane(point.to_array()))
    {
        shapes.push(HandleShape {
            handle: Handle::Turn,
            line: ring.into_iter().map(project).collect(),
            tip: None,
        });
    }

    for (axis, direction) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
        // Past the box's own side, however it is turned.
        let inside = if axis == 1 {
            0.0
        } else {
            let turned = Quat::from_rotation_y(transform.rotation[1]).inverse() * direction;
            (half_x / turned.x.abs().max(1.0e-6)).min(half_z / turned.z.abs().max(1.0e-6))
        };
        let tip = origin + direction * (inside + world(ARROW));
        if camera.is_behind_near_plane(tip.to_array()) {
            continue;
        }
        let tip = project(tip);
        if apart(base, tip) < SHORTEST * pixel {
            continue;
        }
        shapes.push(HandleShape {
            handle: Handle::Move(axis),
            line: vec![project(origin + direction * world(GAP)), tip],
            tip: Some(tip),
        });
    }

    for axis in 0..3 {
        // Sides at the top's height, and the middle of the top itself.
        let at = if axis == 1 {
            origin
        } else {
            let half = if axis == 0 { half_x } else { half_z };
            origin + outward(transform, axis) * half
        };
        if !camera.is_behind_near_plane(at.to_array()) {
            shapes.push(HandleShape {
                handle: Handle::Size(axis),
                line: Vec::new(),
                tip: Some(project(at)),
            });
        }
    }
    shapes
}

fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn from_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
    let length = abx * abx + aby * aby;
    let t = if length > 0.0 {
        (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    apart(p, [a[0] + abx * t, a[1] + aby * t])
}

/// The handle within `reach` pixels of `at`. Knobs and arrow tips win over
/// lines, and the nearest of either wins.
pub fn handle_at(shapes: &[HandleShape], at: [f32; 2], reach: f32) -> Option<Handle> {
    let nearest = |distance: &dyn Fn(&HandleShape) -> Option<f32>| {
        shapes
            .iter()
            .filter_map(|shape| Some((distance(shape)?, shape.handle)))
            .filter(|&(distance, _)| distance <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, handle)| handle)
    };
    nearest(&|shape| shape.tip.map(|tip| apart(at, tip))).or_else(|| {
        nearest(&|shape| {
            shape
                .line
                .windows(2)
                .map(|pair| from_segment(at, pair[0], pair[1]))
                .min_by(f32::total_cmp)
        })
    })
}

/// A handle being dragged, measured from where it was taken hold of, so that
/// a long drag does not gather rounding errors.
#[derive(Clone, Copy, Debug)]
pub struct HandleDrag {
    handle: Handle,
    start: Transform,
    /// Where along the handle's axis, or round its ring, it was taken.
    grabbed: f32,
}

impl HandleDrag {
    /// `None` if the pixel says nothing about that handle from this view.
    pub fn new(
        handle: Handle,
        transform: Transform,
        camera: &Camera,
        at: [f32; 2],
        width: f32,
        height: f32,
    ) -> Option<Self> {
        let grabbed = measure(handle, transform, camera, at, width, height)?;
        Some(Self {
            handle,
            start: transform,
            grabbed,
        })
    }

    /// The handle being dragged.
    pub fn handle(&self) -> Handle {
        self.handle
    }

    /// What the box should become with the pointer at `at`.
    pub fn change(
        &self,
        camera: &Camera,
        at: [f32; 2],
        width: f32,
        height: f32,
    ) -> Option<HandleChange> {
        let now = measure(self.handle, self.start, camera, at, width, height)?;
        let by = now - self.grabbed;
        let change = match self.handle {
            Handle::Move(axis) => {
                let mut to = self.start.translation;
                *to.get_mut(axis)? += by;
                HandleChange::MoveTo(to)
            }
            Handle::Turn => HandleChange::TurnTo(self.start.rotation[1] + by),
            Handle::Size(axis) => {
                let mut half = self.start.scale;
                // The base stays put, so the top goes twice as far as the
                // middle; the sides move out both ways.
                let share = if axis == 1 { 0.5 } else { 1.0 };
                *half.get_mut(axis)? += by * share;
                HandleChange::SizeTo(half)
            }
        };
        Some(change)
    }
}

/// How far along a handle's axis, or what angle round its ring, a pixel is.
fn measure(
    handle: Handle,
    transform: Transform,
    camera: &Camera,
    at: [f32; 2],
    width: f32,
    height: f32,
) -> Option<f32> {
    let origin = top(transform);
    let axis = match handle {
        Handle::Turn => {
            let point = camera.unproject_to_plane(at, width, height, origin.y)?;
            let (x, z) = (point[0] - origin.x, point[2] - origin.z);
            // Turning from +x toward -z is positive.
            return (x.hypot(z) > 1.0e-6).then(|| (-z).atan2(x));
        }
        Handle::Move(0) => Vec3::X,
        Handle::Move(1) => Vec3::Y,
        Handle::Move(_) => Vec3::Z,
        Handle::Size(axis) => outward(transform, axis),
    };
    // The point of the axis nearest the ray through the pixel.
    let ray = camera.pixel_ray(at, width, height)?;
    let away = origin - ray.origin();
    let along = axis.dot(ray.direction());
    let spread = 1.0 - along * along;
    (spread > 1.0e-4)
        .then(|| (along * ray.direction().dot(away) - axis.dot(away)) / spread)
        .filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 1280.0;
    const HEIGHT: f32 = 800.0;

    fn cube() -> Transform {
        Transform::new([0.0; 3], [0.0; 3], [0.5, 0.25, 0.5])
    }

    fn shape(shapes: &[HandleShape], handle: Handle) -> Option<&HandleShape> {
        shapes.iter().find(|shape| shape.handle == handle)
    }

    fn seen(camera: &Camera) -> Vec<HandleShape> {
        handle_shapes(cube(), camera, WIDTH, HEIGHT, 1.0)
    }

    #[test]
    fn every_handle_shows_and_is_found_from_the_isometric_view() {
        let shapes = seen(&Camera::isometric());
        assert_eq!(shapes.len(), 7);
        for shape in &shapes {
            let at = shape.tip.unwrap_or_else(|| shape.line[5]);
            assert_eq!(handle_at(&shapes, at, 3.0), Some(shape.handle));
        }
        assert_eq!(handle_at(&shapes, [2.0, 2.0], 8.0), None);
    }

    #[test]
    fn the_arrow_pointing_at_the_camera_is_left_out() {
        let shapes = seen(&Camera::top());
        assert!(shape(&shapes, Handle::Move(0)).is_some());
        assert!(shape(&shapes, Handle::Move(1)).is_none());
    }

    #[test]
    fn dragging_an_arrow_moves_along_its_axis_only() {
        let camera = Camera::isometric();
        for axis in 0..3 {
            let mut to = [0.0; 3];
            to[axis] = 0.7;
            let start = top(cube());
            let pixel = |point: Vec3| camera.project_point(point.to_array(), WIDTH, HEIGHT);
            let handle = Handle::Move(axis);
            let drag = HandleDrag::new(handle, cube(), &camera, pixel(start), WIDTH, HEIGHT)
                .expect("grab");
            let end = pixel(start + Vec3::from(to));
            let Some(HandleChange::MoveTo(moved)) = drag.change(&camera, end, WIDTH, HEIGHT) else {
                panic!("not a move");
            };
            assert!(
                Vec3::from(moved).distance(Vec3::from(to)) < 1.0e-3,
                "{moved:?}"
            );
        }
    }

    #[test]
    fn dragging_the_ring_turns_and_dragging_a_knob_resizes() {
        let camera = Camera::isometric();
        let origin = top(cube());
        let pixel = |point: Vec3| camera.project_point(point.to_array(), WIDTH, HEIGHT);
        let grab = |handle, from: Vec3| {
            HandleDrag::new(handle, cube(), &camera, pixel(from), WIDTH, HEIGHT).expect("grab")
        };

        let turn = grab(Handle::Turn, origin + Vec3::X);
        let quarter = pixel(origin + Vec3::NEG_Z);
        let Some(HandleChange::TurnTo(angle)) = turn.change(&camera, quarter, WIDTH, HEIGHT) else {
            panic!("not a turn");
        };
        assert!(
            (angle - std::f32::consts::FRAC_PI_2).abs() < 1.0e-3,
            "{angle}"
        );

        // The side knob follows the pointer, growing the box both ways.
        let wide = grab(Handle::Size(0), origin + Vec3::NEG_X * 0.5);
        let out = pixel(origin + Vec3::NEG_X * 0.8);
        let Some(HandleChange::SizeTo(half)) = wide.change(&camera, out, WIDTH, HEIGHT) else {
            panic!("not a size");
        };
        assert!(
            (half[0] - 0.8).abs() < 1.0e-3 && half[1] == 0.25,
            "{half:?}"
        );

        // The top knob takes the top with it.
        let tall = grab(Handle::Size(1), origin);
        let up = pixel(origin + Vec3::Y * 0.4);
        let Some(HandleChange::SizeTo(half)) = tall.change(&camera, up, WIDTH, HEIGHT) else {
            panic!("not a size");
        };
        assert!((half[1] - 0.45).abs() < 1.0e-3, "{half:?}");
    }
}
