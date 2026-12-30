// SPDX-License-Identifier: GPL-3.0-or-later
//! The engine behind Forge Reality: cameras, meshes, transforms, scene graphs, picking, and the
//! layout of database schemas and workflows. It does not depend on any UI or graphics library.

use std::collections::BTreeSet;
use std::f32::consts::PI;

mod arena;
mod arrangement;
mod bounds;
mod connection;
mod flight;
mod graph_detail;
mod graph_handles;
mod graph_map;
mod graph_menu;
mod graph_search;
mod graph_session;
mod graph_view;
pub mod limits;
mod material;
pub mod math;
mod minimap;
mod obj;
mod projection;
mod ray;
mod scene;
mod scene_file;
mod schema;
mod screen_index;
mod stress_scene;
mod walk;
mod workflow;
mod workflow_actions;

/// The math library behind the engine's quaternions and matrices, re-exported
/// so every user of the engine shares one version.
pub use arena::{ArenaFull, ObjectArena, ObjectId};
pub use arrangement::{ARRANGEMENT_VERSION, Arrangement, ArrangementError};
pub use bounds::{Aabb, BoundingSphere};
pub use connection::{Arrow, Connection, ConnectionBatch, ConnectionPath, LineVertex};
pub use flight::CameraFlight;
pub use glam;
pub use graph_detail::NodeLabel;
pub use graph_handles::{Handle, HandleChange, HandleDrag, HandleShape, handle_at, handle_shapes};
pub use graph_map::GraphMap;
pub use graph_menu::{Menu, MenuAction};
pub use graph_search::{SearchBox, SearchHit};
pub use graph_session::{GraphState, GraphTheme, MARKED_LINK_COLOR, Selection};
pub use graph_view::{GraphView, Moved};
pub use material::Material;
pub use minimap::Minimap;
pub use obj::{ObjParseError, parse_obj};
pub use projection::{Lens, Projection};
pub use ray::{Cull, MeshHit, Ray};
pub use scene::{RayHit, SceneError, SceneGraph};
pub use scene_file::{SCENE_VERSION, SceneFile, SceneFileError, SceneObject};
pub use schema::{
    Column, ColumnLink, Relation, Schema, SchemaError, SchemaMatch, SchemaNode, SchemaScene, Table,
    parse_schema,
};
pub use screen_index::{ScreenIndex, box_screen_bounds};
pub use stress_scene::{
    StressSceneError, StressSceneObject, build_stress_scene, pick_stress_scene, stress_scene_graph,
};
pub use walk::{BODY_RADIUS, EYE_HEIGHT, Footprint, Walker};
pub use workflow::{
    ContainerKind, FlowDirection, LaneKind, NodeKind, Outcome, Placement, SearchMatch, Workflow,
    WorkflowEdge, WorkflowError, WorkflowLayout, WorkflowLayoutConfig, WorkflowNode, WorkflowScene,
    parse_workflow, parse_workflow_layout,
};
pub use workflow_actions::{
    MenuEntry, NodeAction, ViewerEvent, companion_component, http_body_companion_path, node_menu,
    preview_lines, script_companion_location,
};

const MIN_ZOOM: f32 = 0.005;
const MAX_ZOOM: f32 = 200.0;
/// Most a plane-following pan may exceed the target-depth pan by.
const PAN_PLANE_MAX_RATIO: f32 = 1.5;
/// Smallest pitch (radians, about 20 degrees) at which a pan follows the
/// ground plane; shallower views use the plain pan.
const PAN_PLANE_MIN_PITCH: f32 = 0.35;
/// The lowest pitch `Camera::orbit_above_floor` allows, in radians.
const FLOOR_MIN_PITCH: f32 = 0.05;
/// Normalised depth (0 = camera plane, 1 = far) at or below which a point
/// counts as behind the near plane: its perspective projection flips.
pub const NEAR_CULL_DEPTH: f32 = 0.02;
const FACE_VISIBILITY_EPSILON: f32 = 0.00001;

/// An orbiting camera: it looks at `target` from a direction given by three angles, and magnifies
/// by `zoom`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Turn round the upright axis, in radians.
    pub yaw: f32,
    /// Tilt in radians; positive looks down on the scene.
    pub pitch: f32,
    /// Lean round the viewing direction, in radians.
    pub roll: f32,
    /// Magnification; 1 is the unzoomed view.
    pub zoom: f32,
    /// World-space point the camera looks at and orbits around.
    pub target: [f32; 3],
    /// Camera distance and clipping.
    pub projection: Projection,
}

impl Camera {
    /// Looking straight at the front, unzoomed, at the origin.
    pub fn front() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            zoom: 1.0,
            target: [0.0; 3],
            projection: Projection::DEFAULT,
        }
    }

    /// Looks straight down on the scene (the +Y faces are visible).
    pub fn top() -> Self {
        Self {
            pitch: 1.55,
            ..Self::front()
        }
    }

    /// Looks down on the scene from a corner (the +Y faces are visible).
    pub fn isometric() -> Self {
        Self {
            yaw: PI / 4.0,
            pitch: 0.55,
            ..Self::front()
        }
    }

    /// Turns the camera by the two angles, in radians. The tilt stops just short of straight up and
    /// straight down.
    pub fn orbit(&mut self, horizontal_delta: f32, vertical_delta: f32) {
        self.yaw = (self.yaw + horizontal_delta).rem_euclid(2.0 * PI);
        self.pitch = (self.pitch + vertical_delta).clamp(-1.55, 1.55);
    }

    /// `orbit`, stopping just above level so the camera never swings under
    /// the floor and shows the scene from beneath.
    pub fn orbit_above_floor(&mut self, horizontal_delta: f32, vertical_delta: f32) {
        self.orbit(horizontal_delta, vertical_delta);
        self.pitch = self.pitch.max(FLOOR_MIN_PITCH);
    }

    /// Multiplies the zoom by `factor`, within the zoom limits. A factor that is not
    /// finite and positive does nothing.
    pub fn zoom_by(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        }
    }

    /// Moves the target in the view plane by a screen-space pixel delta, so
    /// the scene follows the pointer. Non-finite or degenerate input is
    /// ignored.
    pub fn pan_pixels(&mut self, delta_x: f32, delta_y: f32, width: f32, height: f32) {
        let pixels_per_unit = width.min(height) * 0.34 * self.zoom;
        if !(delta_x.is_finite() && delta_y.is_finite() && pixels_per_unit > 0.0) {
            return;
        }
        let world =
            self.unrotate_point([-delta_x / pixels_per_unit, delta_y / pixels_per_unit, 0.0]);
        for (coordinate, offset) in self.target.iter_mut().zip(world) {
            *coordinate += offset;
        }
    }

    /// Pans so the point of the plane `y = plane_y` that was under `previous`
    /// ends up under `current`: the scene under the pointer follows it
    /// exactly, even when it is much nearer the camera than the target
    /// (where `pan_pixels` would run several times faster than the pointer).
    /// Never faster than `PAN_PLANE_MAX_RATIO` times `pan_pixels` (the ground
    /// point under the pointer races away toward the horizon). In level views,
    /// or when either pixel misses the plane, it falls back to `pan_pixels`.
    pub fn pan_on_plane(
        &mut self,
        previous: [f32; 2],
        current: [f32; 2],
        width: f32,
        height: f32,
        plane_y: f32,
    ) {
        let delta = [current[0] - previous[0], current[1] - previous[1]];
        let mut fallback = *self;
        fallback.pan_pixels(delta[0], delta[1], width, height);
        let fallback_shift = [
            fallback.target[0] - self.target[0],
            fallback.target[1] - self.target[1],
            fallback.target[2] - self.target[2],
        ];
        // A level view sees the ground edge-on; following it makes no sense.
        if self.pitch.abs() < PAN_PLANE_MIN_PITCH {
            self.target = fallback.target;
            return;
        }
        let before = self.unproject_to_plane(previous, width, height, plane_y);
        let after = self.unproject_to_plane(current, width, height, plane_y);
        if let (Some(before), Some(after)) = (before, after) {
            let mut shift = [before[0] - after[0], 0.0, before[2] - after[2]];
            let length = shift[0].hypot(shift[2]);
            let fallback_length = fallback_shift.iter().map(|v| v * v).sum::<f32>().sqrt();
            if length.is_finite() {
                // Toward the horizon the ground point under the pointer races
                // away and would fling the view off the scene; never pan
                // faster than a little over the plain pan.
                let limit = PAN_PLANE_MAX_RATIO * fallback_length;
                if length > limit && length > 0.0 {
                    let keep = limit / length;
                    shift[0] *= keep;
                    shift[2] *= keep;
                }
                for (coordinate, offset) in self.target.iter_mut().zip(shift) {
                    *coordinate += offset;
                }
                return;
            }
        }
        self.target = fallback.target;
    }

    /// Keeps the target within `[min, max]` on the ground plane (x, z) grown
    /// by `margin` on every side, so panning can never carry the view off the
    /// scene and leave it empty. Ignores non-finite input.
    pub fn clamp_target_to_bounds(&mut self, min: [f32; 2], max: [f32; 2], margin: f32) {
        let valid = min.iter().chain(&max).all(|value| value.is_finite())
            && margin.is_finite()
            && min[0] <= max[0]
            && min[1] <= max[1];
        if !valid {
            return;
        }
        let margin = margin.max(0.0);
        self.target[0] = self.target[0].clamp(min[0] - margin, max[0] + margin);
        self.target[2] = self.target[2].clamp(min[1] - margin, max[1] + margin);
    }

    /// The target that makes `point` appear `offset` pixels from the screen
    /// centre (right and down are positive) at the target's depth. Use it to
    /// focus a point in the middle of the free area when a panel covers part
    /// of the window. Returns the current target for invalid input.
    pub fn target_for_screen_offset(
        &self,
        point: [f32; 3],
        offset: [f32; 2],
        width: f32,
        height: f32,
    ) -> [f32; 3] {
        let pixels_per_unit = width.min(height) * 0.34 * self.zoom;
        if !(point.iter().chain(&offset).all(|value| value.is_finite()) && pixels_per_unit > 0.0) {
            return self.target;
        }
        let shift = self.unrotate_point([
            offset[0] / pixels_per_unit,
            -offset[1] / pixels_per_unit,
            0.0,
        ]);
        [
            point[0] - shift[0],
            point[1] - shift[1],
            point[2] - shift[2],
        ]
    }

    /// The world-to-view rotation. `yaw`, `pitch` and `roll` are the Euler
    /// interface to it: yaw about Y, then pitch about X, then roll about Z
    /// (see [`math::euler_to_quat`]).
    pub fn rotation(&self) -> glam::Quat {
        math::euler_to_quat([self.pitch, self.yaw, self.roll])
    }

    /// The camera distance and clipping distances at the current zoom.
    pub fn lens(&self) -> Lens {
        self.projection.at_zoom(self.zoom)
    }

    /// The matrix from world space to view space: the target moves to the
    /// origin, then [`Camera::rotation`] applies. The camera sits at
    /// `(0, 0, distance)` in view space looking down -Z, with the distance
    /// from [`Camera::lens`].
    pub fn view_matrix(&self) -> glam::Mat4 {
        glam::Mat4::from_quat(self.rotation())
            * glam::Mat4::from_translation(-glam::Vec3::from(self.target))
    }

    /// Where the camera is: the target pushed back along the view direction by
    /// the camera distance.
    pub fn position(&self) -> [f32; 3] {
        let back = self.unrotate_point([0.0, 0.0, self.lens().distance]);
        [
            self.target[0] + back[0],
            self.target[1] + back[1],
            self.target[2] + back[2],
        ]
    }

    /// The ray from the camera through a screen pixel, consistent with
    /// [`Camera::project_point`]: a point that projects to a pixel lies on
    /// that pixel's ray. `None` for a non-finite pixel or an empty viewport.
    pub fn pixel_ray(&self, screen: [f32; 2], width: f32, height: f32) -> Option<Ray> {
        let scale = width.min(height) * 0.34 * self.zoom;
        if !(screen.iter().all(|value| value.is_finite()) && scale > 0.0) {
            return None;
        }
        // The same view-space ray `unproject_to_plane` uses.
        let distance = self.lens().distance;
        let kx = (screen[0] - width / 2.0) / (scale * distance);
        let ky = (height / 2.0 - screen[1]) / (scale * distance);
        let direction = self.unrotate_point([kx, ky, -1.0]);
        Ray::new(
            glam::Vec3::from(self.position()),
            glam::Vec3::from(direction),
        )
    }

    /// Intersects the view ray through a screen pixel with the horizontal
    /// plane `y = plane_y`. Returns `None` when the ray is parallel to the
    /// plane, points away from it, or the input is invalid.
    pub fn unproject_to_plane(
        &self,
        screen: [f32; 2],
        width: f32,
        height: f32,
        plane_y: f32,
    ) -> Option<[f32; 3]> {
        let scale = width.min(height) * 0.34 * self.zoom;
        if !(screen.iter().all(|value| value.is_finite()) && plane_y.is_finite() && scale > 0.0) {
            return None;
        }
        // A view-space point on the ray is `u * (kx, ky, -1) + (0, 0, D)`.
        let distance = self.lens().distance;
        let kx = (screen[0] - width / 2.0) / (scale * distance);
        let ky = (height / 2.0 - screen[1]) / (scale * distance);
        let direction = self.unrotate_point([kx, ky, -1.0]);
        let base = self.unrotate_point([0.0, 0.0, distance]);
        if direction[1].abs() < 1.0e-5 {
            return None;
        }
        let u = (plane_y - self.target[1] - base[1]) / direction[1];
        if !(u.is_finite() && u > 0.0) {
            return None;
        }
        Some([
            self.target[0] + base[0] + u * direction[0],
            plane_y,
            self.target[2] + base[2] + u * direction[2],
        ])
    }

    /// Centres the camera on the bounding box of `points` and sets the zoom
    /// so they all fit in the viewport, leaving `margin` (0..1) of it free.
    /// Does nothing for empty or non-finite input or a degenerate viewport.
    pub fn fit_to_points(&mut self, points: &[[f32; 3]], width: f32, height: f32, margin: f32) {
        if points.is_empty()
            || !(width > 0.0 && height > 0.0 && margin.is_finite())
            || points.iter().flatten().any(|value| !value.is_finite())
        {
            return;
        }
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for point in points {
            for axis in 0..3 {
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        self.target = [
            (min[0] + max[0]) / 2.0,
            (min[1] + max[1]) / 2.0,
            (min[2] + max[2]) / 2.0,
        ];
        if self.projection.dolly_out {
            self.fit_zoom_by_search(points, width, height, margin);
            return;
        }
        let (mut max_dx, mut max_dy) = (0.0_f32, 0.0_f32);
        for point in points {
            let [x, y] = self.project_point(*point, width, height);
            max_dx = max_dx.max((x - width / 2.0).abs());
            max_dy = max_dy.max((y - height / 2.0).abs());
        }
        let usable = (1.0 - margin.clamp(0.0, 0.9)).max(0.1);
        let mut factor = f32::MAX;
        if max_dx > 1.0e-3 {
            factor = factor.min(width / 2.0 * usable / max_dx);
        }
        if max_dy > 1.0e-3 {
            factor = factor.min(height / 2.0 * usable / max_dy);
        }
        if factor < f32::MAX {
            self.zoom_by(factor);
        }
    }

    /// The largest zoom at which every point is in front of the camera and
    /// inside the usable part of the viewport.
    fn fit_zoom_by_search(&mut self, points: &[[f32; 3]], width: f32, height: f32, margin: f32) {
        let usable = (1.0 - margin.clamp(0.0, 0.9)).max(0.1);
        let rotation = self.view_rotation();
        let seen: Vec<glam::Vec3> = points
            .iter()
            .map(|&point| self.view_with(&rotation, point.into()))
            .collect();
        let fits = |zoom: f32| {
            let camera = Self { zoom, ..*self };
            let lens = camera.lens();
            seen.iter().all(|view| {
                // Both what clips and what `is_behind_near_plane` leaves out,
                // which reaches further from the camera.
                let ahead = lens.distance - view.z;
                if ahead <= lens.near || ahead / (2.0 * lens.distance) <= NEAR_CULL_DEPTH {
                    return false;
                }
                let [x, y] = camera.project_view_point(view.to_array(), width, height);
                (x - width / 2.0).abs() <= width / 2.0 * usable
                    && (y - height / 2.0).abs() <= height / 2.0 * usable
            })
        };
        // Bisect the logarithm of the zoom.
        let (mut low, mut high) = (MIN_ZOOM.ln(), MAX_ZOOM.ln());
        for _ in 0..40 {
            let middle = (low + high) / 2.0;
            if fits(middle.exp()) {
                low = middle;
            } else {
                high = middle;
            }
        }
        self.zoom = low.exp().clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// Moves the target a fraction `factor` (0..=1) of the way toward `goal`.
    /// Returns `true` once the target has reached the goal.
    pub fn move_target_toward(&mut self, goal: [f32; 3], factor: f32) -> bool {
        if !(goal.iter().all(|value| value.is_finite()) && factor.is_finite()) {
            return true;
        }
        let factor = factor.clamp(0.0, 1.0);
        let mut distance_squared = 0.0;
        for (coordinate, goal) in self.target.iter_mut().zip(goal) {
            *coordinate += (goal - *coordinate) * factor;
            distance_squared += (goal - *coordinate).powi(2);
        }
        if distance_squared < 1.0e-8 {
            self.target = goal;
            return true;
        }
        false
    }

    /// Where a world point appears, in pixels of a `width` by `height` view with the origin at the
    /// top left.
    pub fn project_point(&self, point: [f32; 3], width: f32, height: f32) -> [f32; 2] {
        let view_point = self.rotate_point(point);
        self.project_view_point(view_point, width, height)
    }

    /// `true` when `point` is at or behind the near plane, so its projection
    /// is meaningless and it should be neither drawn nor picked.
    pub fn is_behind_near_plane(&self, point: [f32; 3]) -> bool {
        let [_, _, z] = self.rotate_point(point);
        let distance = self.lens().distance;
        (distance - z) / (2.0 * distance) <= NEAR_CULL_DEPTH
    }

    /// Projection with the rotation built once, for many points.
    fn projector(&self, width: f32, height: f32) -> Projector {
        Projector {
            camera: *self,
            rotation: self.view_rotation(),
            width,
            height,
        }
    }

    /// A world point as `[x, y, depth]` for a GPU: `x` and `y` run from -1 to 1 with `y` up, and
    /// `depth` from 0 (nearest) to 1.
    pub fn project_point_with_depth(&self, point: [f32; 3], width: f32, height: f32) -> [f32; 3] {
        let [x, y, z] = self.rotate_point(point);
        let [screen_x, screen_y] = self.project_view_point([x, y, z], width, height);
        let ndc_x = screen_x / width.max(1.0) * 2.0 - 1.0;
        let ndc_y = 1.0 - screen_y / height.max(1.0) * 2.0;
        let distance = self.lens().distance;
        let depth = ((distance - z) / (2.0 * distance)).clamp(0.0, 1.0);
        [ndc_x, ndc_y, depth]
    }

    fn project_view_point(&self, [x, y, z]: [f32; 3], width: f32, height: f32) -> [f32; 2] {
        let half_width = width.max(0.0) * 0.5;
        let half_height = height.max(0.0) * 0.5;
        let scale = width.min(height).max(0.0) * 0.34 * self.zoom;
        let distance = self.lens().distance;
        let perspective = distance / (distance - z);

        [
            half_width + x * scale * perspective,
            half_height - y * scale * perspective,
        ]
    }

    /// World point to view space: relative to the target, then rotated.
    fn rotate_point(&self, point: [f32; 3]) -> [f32; 3] {
        self.view_with(&self.view_rotation(), point.into())
            .to_array()
    }

    /// The rotation as a matrix. Build it once when moving many points.
    fn view_rotation(&self) -> glam::Mat3 {
        glam::Mat3::from_quat(self.rotation())
    }

    /// `rotate_point` with the rotation already built.
    fn view_with(&self, rotation: &glam::Mat3, point: glam::Vec3) -> glam::Vec3 {
        *rotation * (point - glam::Vec3::from(self.target))
    }

    /// Converts a view-space direction back to a world-space direction.
    fn unrotate_point(&self, direction: [f32; 3]) -> [f32; 3] {
        (self.rotation().inverse() * glam::Vec3::from(direction)).to_array()
    }
}

struct Projector {
    camera: Camera,
    rotation: glam::Mat3,
    width: f32,
    height: f32,
}

impl Projector {
    /// The screen position, or `None` behind the near plane.
    fn project(&self, point: [f32; 3]) -> Option<glam::Vec2> {
        let view = self.camera.view_with(&self.rotation, point.into());
        let distance = self.camera.lens().distance;
        if (distance - view.z) / (2.0 * distance) <= NEAR_CULL_DEPTH {
            return None;
        }
        Some(
            self.camera
                .project_view_point(view.to_array(), self.width, self.height)
                .into(),
        )
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self::isometric()
    }
}

/// Where an object is: it is scaled, then rotated, then moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// The object's position.
    pub translation: [f32; 3],
    /// Rotation in radians about the x, y and z axes.
    pub rotation: [f32; 3],
    /// Size factor along each of the object's own axes.
    pub scale: [f32; 3],
}

impl Transform {
    /// A transform from its three parts.
    pub fn new(translation: [f32; 3], rotation: [f32; 3], scale: [f32; 3]) -> Self {
        Self {
            translation,
            rotation,
            scale,
        }
    }

    /// A point of the object, in world space.
    pub fn transform_point(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let mut point = glam::Vec3::new(x, y, z) * glam::Vec3::from(self.scale);
        // Most boxes are not rotated: skip building the quaternion for them.
        if self.rotation != [0.0; 3] {
            point = self.rotation_quat() * point;
        }
        (point + glam::Vec3::from(self.translation)).to_array()
    }

    /// `transform_point` prepared for many points: the matrix is built once,
    /// and skipped altogether for the usual unrotated box.
    fn placer(&self) -> impl Fn(glam::Vec3) -> glam::Vec3 {
        let matrix = (self.rotation != [0.0; 3]).then(|| self.to_matrix());
        let (scale, translation) = (
            glam::Vec3::from(self.scale),
            glam::Vec3::from(self.translation),
        );
        move |point| match &matrix {
            Some(matrix) => matrix.transform_point3(point),
            None => point * scale + translation,
        }
    }

    /// The rotation as a quaternion (the same rotation as the Euler angles).
    pub fn rotation_quat(&self) -> glam::Quat {
        math::euler_to_quat(self.rotation)
    }

    /// The matrix that maps a local point to world space: scale, then
    /// rotate, then translate. `matrix.transform_point3(p)` equals
    /// [`Transform::transform_point`] up to rounding.
    pub fn to_matrix(&self) -> glam::Mat4 {
        glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::from(self.scale),
            self.rotation_quat(),
            glam::Vec3::from(self.translation),
        )
    }

    /// The transform whose matrix is `matrix`. Only matrices made of a scale,
    /// a rotation and a translation (no shear, no mirroring) can be split
    /// apart; anything else gives the closest such transform. The Euler
    /// angles are the equivalent set described at [`math::quat_to_euler`].
    pub fn from_matrix(matrix: glam::Mat4) -> Self {
        let (scale, rotation, translation) = matrix.to_scale_rotation_translation();
        Self {
            translation: translation.to_array(),
            rotation: math::quat_to_euler(rotation),
            scale: scale.to_array(),
        }
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

/// One flat polygon of a mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshFace {
    /// Indices into the mesh's vertices, counterclockwise seen from outside.
    pub vertices: Vec<usize>,
    /// The face's color (0xRRGGBB).
    pub color: u32,
}

impl MeshFace {
    /// Creates a polygon face whose vertices are ordered counterclockwise
    /// when viewed from outside the mesh.
    pub fn new(vertices: impl Into<Vec<usize>>, color: u32) -> Self {
        Self {
            vertices: vertices.into(),
            color,
        }
    }
}

/// A solid made of vertices and flat faces, checked when built.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    vertices: Vec<[f32; 3]>,
    faces: Vec<MeshFace>,
}

/// Why [`Mesh::new`] refused a face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvalidMeshFace {
    /// A face has fewer than three vertices.
    TooFewVertices {
        /// Index of the face.
        face_index: usize,
    },
    /// A face names a vertex the mesh does not have.
    MissingVertex {
        /// Index of the face.
        face_index: usize,
        /// The vertex index that does not exist.
        vertex_index: usize,
    },
}

impl std::fmt::Display for InvalidMeshFace {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooFewVertices { face_index } => {
                write!(
                    formatter,
                    "mesh face {face_index} has fewer than three vertices"
                )
            }
            Self::MissingVertex {
                face_index,
                vertex_index,
            } => write!(
                formatter,
                "mesh face {face_index} references missing vertex {vertex_index}"
            ),
        }
    }
}

impl std::error::Error for InvalidMeshFace {}

impl Mesh {
    /// A mesh from vertices and faces. Fails if a face has too few vertices or names one that does
    /// not exist.
    pub fn new(vertices: Vec<[f32; 3]>, faces: Vec<MeshFace>) -> Result<Self, InvalidMeshFace> {
        for (face_index, face) in faces.iter().enumerate() {
            if face.vertices.len() < 3 {
                return Err(InvalidMeshFace::TooFewVertices { face_index });
            }
            for vertex_index in &face.vertices {
                if *vertex_index >= vertices.len() {
                    return Err(InvalidMeshFace::MissingVertex {
                        face_index,
                        vertex_index: *vertex_index,
                    });
                }
            }
        }

        Ok(Self { vertices, faces })
    }

    /// The same shape with every face in `color` (0xRRGGBB).
    pub fn recolored(&self, color: u32) -> Self {
        let mut mesh = self.clone();
        for face in &mut mesh.faces {
            face.color = color;
        }
        mesh
    }

    /// A cube from -1 to 1 on every axis.
    pub fn cube() -> Self {
        Self {
            vertices: vec![
                [-1.0, -1.0, -1.0],
                [1.0, -1.0, -1.0],
                [1.0, 1.0, -1.0],
                [-1.0, 1.0, -1.0],
                [-1.0, -1.0, 1.0],
                [1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0],
                [-1.0, 1.0, 1.0],
            ],
            faces: vec![
                MeshFace::new(vec![0, 3, 2, 1], 0x112f63),
                MeshFace::new(vec![4, 5, 6, 7], 0x174c82),
                MeshFace::new(vec![0, 1, 5, 4], 0x116c78),
                MeshFace::new(vec![3, 7, 6, 2], 0x204c91),
                MeshFace::new(vec![0, 4, 7, 3], 0x542a83),
                MeshFace::new(vec![1, 2, 6, 5], 0x146c91),
            ],
        }
    }

    /// A square-based pyramid from -1 to 1 on every axis, point upward.
    pub fn pyramid() -> Self {
        Self {
            vertices: vec![
                [-1.0, -1.0, -1.0],
                [1.0, -1.0, -1.0],
                [1.0, -1.0, 1.0],
                [-1.0, -1.0, 1.0],
                [0.0, 1.0, 0.0],
            ],
            faces: vec![
                MeshFace::new(vec![0, 1, 2, 3], 0x5b2b88),
                MeshFace::new(vec![0, 4, 1], 0x942f72),
                MeshFace::new(vec![1, 4, 2], 0xc34f69),
                MeshFace::new(vec![2, 4, 3], 0x8c4ac1),
                MeshFace::new(vec![3, 4, 0], 0x514ac1),
            ],
        }
    }

    /// The vertex positions, in the mesh's own space.
    pub fn vertices(&self) -> &[[f32; 3]] {
        &self.vertices
    }

    /// The axis-aligned box around every vertex, in the mesh's own space.
    /// `None` for a mesh with no vertices or a non-finite one.
    pub fn bounds(&self) -> Option<Aabb> {
        Aabb::from_points(self.vertices.iter().map(|vertex| glam::Vec3::from(*vertex)))
    }

    /// A sphere around every vertex, in the mesh's own space (see
    /// [`BoundingSphere::from_points`]).
    pub fn bounding_sphere(&self) -> Option<BoundingSphere> {
        let points: Vec<glam::Vec3> = self
            .vertices
            .iter()
            .map(|vertex| glam::Vec3::from(*vertex))
            .collect();
        BoundingSphere::from_points(&points)
    }

    /// The faces.
    pub fn faces(&self) -> &[MeshFace] {
        &self.faces
    }

    /// The mesh as seen by the camera on a `width` by `height` screen, with faces ordered farthest
    /// first.
    pub fn project(
        &self,
        camera: &Camera,
        transform: &Transform,
        width: f32,
        height: f32,
    ) -> ProjectedMesh {
        let (rotation, place) = (camera.view_rotation(), transform.placer());
        let view_vertices = self
            .vertices
            .iter()
            .map(|vertex| {
                camera
                    .view_with(&rotation, place((*vertex).into()))
                    .to_array()
            })
            .collect::<Vec<_>>();
        let vertices = view_vertices
            .iter()
            .map(|vertex| camera.project_view_point(*vertex, width, height))
            .collect::<Vec<_>>();
        let mut faces = self
            .faces
            .iter()
            .map(|face| {
                let center = face.vertices.iter().fold([0.0; 3], |mut center, index| {
                    for (coordinate, value) in center.iter_mut().zip(view_vertices[*index]) {
                        *coordinate += value / face.vertices.len() as f32;
                    }
                    center
                });
                let depth = center[2];
                let first = view_vertices[face.vertices[0]];
                let second = view_vertices[face.vertices[1]];
                let third = view_vertices[face.vertices[2]];
                let normal = cross(subtract(second, first), subtract(third, first));
                let to_camera = [-center[0], -center[1], camera.lens().distance - depth];
                let mirrored_transform =
                    transform.scale[0] * transform.scale[1] * transform.scale[2] < 0.0;
                let facing = dot(normal, to_camera) * if mirrored_transform { -1.0 } else { 1.0 };
                ProjectedFace {
                    vertices: face.vertices.clone(),
                    points: face.vertices.iter().map(|index| vertices[*index]).collect(),
                    depth,
                    color: face.color,
                    visible: facing > FACE_VISIBILITY_EPSILON,
                }
            })
            .collect::<Vec<_>>();
        faces.sort_by(|left, right| left.depth.total_cmp(&right.depth));

        let mut edges = BTreeSet::new();
        for face in faces.iter().filter(|face| face.visible) {
            for index in 0..face.vertices.len() {
                let start = face.vertices[index];
                let end = face.vertices[(index + 1) % face.vertices.len()];
                edges.insert((start.min(end), start.max(end)));
            }
        }

        ProjectedMesh {
            vertices,
            faces,
            edges: edges.into_iter().map(|(start, end)| [start, end]).collect(),
        }
    }
}

/// A face after projection.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedFace {
    /// Indices into the projected vertices.
    pub vertices: Vec<usize>,
    /// The corners on screen, in pixels.
    pub points: Vec<[f32; 2]>,
    /// How near the face's middle is in view space; larger is nearer.
    pub depth: f32,
    /// The face's color (0xRRGGBB).
    pub color: u32,
    /// `true` when the face is turned toward the camera.
    pub visible: bool,
}

/// A mesh after projection.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedMesh {
    /// Every vertex on screen, in pixels.
    pub vertices: Vec<[f32; 2]>,
    /// The faces, farthest first.
    pub faces: Vec<ProjectedFace>,
    /// The outlines of the visible faces, each edge once, as pairs of vertex indices.
    pub edges: Vec<[usize; 2]>,
}

fn subtract(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn cross(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

fn dot(left: [f32; 3], right: [f32; 3]) -> f32 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

#[cfg(test)]
mod tests {
    use super::{
        Camera, InvalidMeshFace, MAX_ZOOM, MIN_ZOOM, Mesh, MeshFace, PAN_PLANE_MAX_RATIO, Transform,
    };

    #[test]
    fn a_large_scene_fits_in_view_with_a_dollying_camera() {
        let (width, height) = (1280.0, 800.0);
        let mut points = Vec::new();
        for x in [-200.0, 0.0, 200.0] {
            for z in [-150.0, 150.0] {
                points.push([x, 0.0, z]);
                points.push([x, 8.0, z]);
            }
        }
        for view in [
            crate::Camera::front(),
            crate::Camera::top(),
            crate::Camera::isometric(),
        ] {
            let mut camera = crate::Camera {
                projection: crate::Projection::for_scene(260.0),
                ..view
            };
            camera.fit_to_points(&points, width, height, 0.1);
            let lens = camera.lens();
            let mut widest = 0.0_f32;
            for &point in &points {
                assert!(!camera.is_behind_near_plane(point), "{point:?} {camera:?}");
                let distance =
                    (lens.distance - camera.view_matrix().transform_point3(point.into()).z).abs();
                assert!(
                    distance > lens.near && distance < lens.far,
                    "{distance} {lens:?}"
                );
                let [x, y] = camera.project_point(point, width, height);
                assert!(x >= 0.0 && x <= width && y >= 0.0 && y <= height, "{x},{y}");
                widest = widest
                    .max((x - width / 2.0).abs() / (width / 2.0))
                    .max((y - height / 2.0).abs() / (height / 2.0));
            }
            // As large as the margin allows, not merely somewhere inside.
            assert!(widest > 0.89, "{widest} for {camera:?}");
            // Rays and projection still agree at this distance.
            let at = camera.project_point(points[0], width, height);
            let ray = camera.pixel_ray(at, width, height).expect("valid pixel");
            let toward = (crate::glam::Vec3::from(points[0]) - ray.origin()).normalize();
            assert!(toward.distance(ray.direction()) < 1.0e-4);
        }
    }

    #[test]
    fn built_in_meshes_project_finite_geometry() {
        let camera = Camera::default();
        for mesh in [Mesh::cube(), Mesh::pyramid()] {
            let projected = mesh.project(&camera, &Transform::default(), 800.0, 600.0);
            assert!(!projected.vertices.is_empty());
            assert!(!projected.faces.is_empty());
            assert!(
                projected
                    .vertices
                    .iter()
                    .flatten()
                    .all(|coordinate| coordinate.is_finite())
            );
            assert!(
                projected
                    .faces
                    .iter()
                    .flat_map(|face| face.points.iter().flatten())
                    .all(|coordinate| coordinate.is_finite())
            );
        }
    }

    #[test]
    fn front_view_excludes_back_faces_and_edges() {
        let projected = Mesh::cube().project(&Camera::front(), &Transform::default(), 800.0, 600.0);

        assert_eq!(
            projected.faces.iter().filter(|face| face.visible).count(),
            1
        );
        assert_eq!(projected.edges.len(), 4);
    }

    #[test]
    fn isometric_view_keeps_only_edges_of_visible_cube_faces() {
        let projected =
            Mesh::cube().project(&Camera::isometric(), &Transform::default(), 800.0, 600.0);

        assert_eq!(
            projected.faces.iter().filter(|face| face.visible).count(),
            3
        );
        assert_eq!(projected.edges.len(), 9);
    }

    #[test]
    fn zero_sized_viewport_projects_without_non_finite_values() {
        let projected = Mesh::cube().project(&Camera::front(), &Transform::default(), 0.0, 0.0);

        assert!(
            projected
                .vertices
                .iter()
                .flatten()
                .all(|coordinate| coordinate.is_finite())
        );
    }

    #[test]
    fn invalid_face_indices_are_reported() {
        let result = Mesh::new(
            vec![[0.0, 0.0, 0.0]],
            vec![MeshFace::new(vec![0, 1, 0], 0xffffff)],
        );

        assert_eq!(
            result,
            Err(InvalidMeshFace::MissingVertex {
                face_index: 0,
                vertex_index: 1,
            })
        );
    }

    #[test]
    fn faces_need_at_least_three_vertices() {
        let result = Mesh::new(
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            vec![MeshFace::new(vec![0, 1], 0xffffff)],
        );

        assert_eq!(
            result,
            Err(InvalidMeshFace::TooFewVertices { face_index: 0 })
        );
    }

    #[test]
    fn a_fitted_view_leaves_no_point_too_near_to_be_drawn() {
        // Found by the property tests: one point ended up past the near
        // distance but inside the part that is not drawn.
        let points = [
            [17.190_624, 8.052_962, -16.628_977],
            [-19.261_572, -11.540_603, 0.0],
            [0.0, 0.0, 5.418_366],
        ];
        let mut camera = super::Camera {
            yaw: 4.166_714_7,
            pitch: 0.428_217_5,
            projection: super::Projection::for_scene(40.0),
            zoom: 1.0,
            ..super::Camera::front()
        };
        camera.fit_to_points(&points, 1200.0, 800.0, 0.1);
        for point in points {
            assert!(!camera.is_behind_near_plane(point), "{point:?} is behind");
        }
    }

    #[test]
    fn orbit_above_floor_never_looks_from_beneath() {
        let mut camera = Camera::isometric();
        camera.orbit_above_floor(0.0, -10.0);
        assert_eq!(camera.pitch, super::FLOOR_MIN_PITCH);
        camera.orbit_above_floor(0.0, 0.5);
        assert!((camera.pitch - (super::FLOOR_MIN_PITCH + 0.5)).abs() < 1e-6);
        camera.orbit_above_floor(0.0, 10.0);
        assert_eq!(camera.pitch, 1.55);
    }

    #[test]
    fn orbit_and_zoom_keep_camera_within_valid_limits() {
        let mut camera = Camera::front();
        camera.orbit(1.0, 10.0);
        camera.zoom_by(f32::INFINITY);

        assert!(camera.pitch <= 1.55);
        assert!(camera.zoom <= MAX_ZOOM);

        camera.zoom_by(0.001);
        assert!(camera.zoom >= MIN_ZOOM);
    }

    #[test]
    fn camera_presets_project_meshes_to_finite_coordinates() {
        for camera in [Camera::front(), Camera::top(), Camera::isometric()] {
            let projected = Mesh::cube().project(&camera, &Transform::default(), 800.0, 600.0);
            assert!(
                projected
                    .vertices
                    .iter()
                    .flatten()
                    .all(|coordinate| coordinate.is_finite())
            );
        }
    }

    #[test]
    fn transform_translation_changes_projected_mesh_position() {
        let camera = Camera::front();
        let mesh = Mesh::cube();
        let origin = mesh.project(&camera, &Transform::default(), 800.0, 600.0);
        let translated = mesh.project(
            &camera,
            &Transform::new([1.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            800.0,
            600.0,
        );

        assert!(translated.vertices[0][0] > origin.vertices[0][0]);
    }

    #[test]
    fn pan_on_plane_keeps_the_ground_point_under_the_pointer() {
        let mut camera = Camera::top();
        camera.zoom_by(3.0);
        let (width, height) = (800.0, 600.0);
        let (from, to) = ([300.0, 250.0], [340.0, 275.0]);
        let ground = camera
            .unproject_to_plane(from, width, height, 0.0)
            .expect("top view looks at the ground");
        camera.pan_on_plane(from, to, width, height, 0.0);
        let [x, y] = camera.project_point(ground, width, height);
        assert!(
            (x - to[0]).abs() < 0.5 && (y - to[1]).abs() < 0.5,
            "{x},{y}"
        );
    }

    #[test]
    fn pan_on_plane_never_flings_the_view_toward_the_horizon() {
        // Dragging up in an isometric view moves the ground point under the
        // pointer ever faster as it nears the horizon; the pan must stay
        // within the cap of the plain pan however far the drag goes.
        let (width, height) = (1290.0, 820.0);
        let mut camera = Camera::isometric();
        let mut plain = camera;
        let mut pointer = [645.0_f32, 700.0];
        for _ in 0..40 {
            let next = [pointer[0], pointer[1] - 12.0];
            let before = camera.target;
            let plain_before = plain.target;
            camera.pan_on_plane(pointer, next, width, height, 0.0);
            plain.pan_pixels(0.0, -12.0, width, height);
            let moved = (0..3)
                .map(|axis| (camera.target[axis] - before[axis]).powi(2))
                .sum::<f32>()
                .sqrt();
            let plain_moved = (0..3)
                .map(|axis| (plain.target[axis] - plain_before[axis]).powi(2))
                .sum::<f32>()
                .sqrt();
            assert!(moved.is_finite());
            assert!(
                moved <= PAN_PLANE_MAX_RATIO * plain_moved + 1.0e-4,
                "{moved} vs {plain_moved}"
            );
            pointer = next;
        }
    }

    /// Transforms with every rotation axis, mixed signs and uneven scale.
    fn sample_transforms() -> Vec<Transform> {
        let mut transforms = Vec::new();
        for rotation in [
            [0.0, 0.0, 0.0],
            [0.5, -0.8, 1.1],
            [-1.2, 2.3, -0.4],
            [1.4, 0.2, 2.9],
        ] {
            for scale in [[1.0, 1.0, 1.0], [2.0, 0.5, 3.0], [0.2, 4.0, 1.5]] {
                transforms.push(Transform::new([1.5, -2.0, 0.7], rotation, scale));
            }
        }
        transforms
    }

    #[test]
    fn the_matrix_maps_points_like_transform_point() {
        for transform in sample_transforms() {
            let matrix = transform.to_matrix();
            for point in [[1.0, 0.0, 0.0], [0.0, -1.0, 2.0], [0.3, 0.9, -1.7]] {
                let expected = glam::Vec3::from(transform.transform_point(point));
                let actual = matrix.transform_point3(glam::Vec3::from(point));
                assert!(
                    (expected - actual).length() < 1.0e-4,
                    "{transform:?} on {point:?}: {expected} vs {actual}"
                );
            }
        }
    }

    #[test]
    fn a_matrix_splits_back_into_an_equivalent_transform() {
        for transform in sample_transforms() {
            let rebuilt = Transform::from_matrix(transform.to_matrix());
            for point in [[1.0, 0.0, 0.0], [0.0, -1.0, 2.0], [0.3, 0.9, -1.7]] {
                let expected = glam::Vec3::from(transform.transform_point(point));
                let actual = glam::Vec3::from(rebuilt.transform_point(point));
                assert!(
                    (expected - actual).length() < 1.0e-3,
                    "{transform:?} -> {rebuilt:?} on {point:?}"
                );
            }
        }
    }

    #[test]
    fn the_default_transform_is_the_identity_matrix() {
        assert!(
            Transform::default()
                .to_matrix()
                .abs_diff_eq(glam::Mat4::IDENTITY, 1.0e-6)
        );
    }

    #[test]
    fn mesh_bounds_surround_every_vertex() {
        for mesh in [Mesh::cube(), Mesh::pyramid()] {
            let bounds = mesh.bounds().expect("built-in meshes have vertices");
            let sphere = mesh
                .bounding_sphere()
                .expect("built-in meshes have vertices");
            for vertex in mesh.vertices() {
                let point = glam::Vec3::from(*vertex);
                assert!(bounds.contains_point(point), "{point} outside {bounds:?}");
                assert!(point.distance(sphere.center()) <= sphere.radius() + 1.0e-5);
            }
            // The box is tight: each face of it touches a vertex.
            let lows = mesh
                .vertices()
                .iter()
                .map(|v| v[0])
                .fold(f32::MAX, f32::min);
            assert_eq!(bounds.min().x, lows);
        }
        let cube = Mesh::cube().bounds().expect("vertices");
        assert_eq!(cube.center(), glam::Vec3::ZERO);
        // The built-in cube runs from -1 to 1 on every axis.
        assert_eq!(cube.size(), glam::Vec3::splat(2.0));
    }

    /// Cameras covering the presets, a roll, and several zooms and targets.
    fn sample_cameras() -> Vec<Camera> {
        let mut cameras = vec![Camera::front(), Camera::top(), Camera::isometric()];
        for (yaw, pitch, roll, zoom, target) in [
            (0.7, 0.4, 0.0, 1.0, [0.0, 0.0, 0.0]),
            (-2.1, -0.3, 0.5, 2.5, [1.0, -0.5, 2.0]),
            (3.0, 1.2, -0.9, 0.3, [-4.0, 1.0, 0.5]),
        ] {
            cameras.push(Camera {
                projection: Default::default(),
                yaw,
                pitch,
                roll,
                zoom,
                target,
            });
        }
        cameras
    }

    #[test]
    fn a_pixel_ray_passes_through_every_point_that_projects_to_that_pixel() {
        let (width, height) = (1280.0, 720.0);
        for camera in sample_cameras() {
            for offset in [
                [0.0, 0.0, 0.0],
                [1.0, 0.5, -0.5],
                [-1.5, 1.0, 1.0],
                [0.3, -1.2, 0.8],
            ] {
                let point = glam::Vec3::from(camera.target) + glam::Vec3::from(offset);
                let pixel = camera.project_point(point.to_array(), width, height);
                let ray = camera.pixel_ray(pixel, width, height).expect("valid pixel");
                let to_point = point - ray.origin();
                let off_ray = ray.direction().cross(to_point).length();
                assert!(
                    off_ray < 1.0e-3,
                    "{camera:?}: {point} is {off_ray} from its pixel ray"
                );
                assert!(
                    to_point.dot(ray.direction()) > 0.0,
                    "the point must be in front"
                );
            }
        }
    }

    #[test]
    fn pixel_rays_start_at_the_camera_and_the_centre_pixel_looks_at_the_target() {
        let (width, height) = (800.0, 600.0);
        for camera in sample_cameras() {
            let ray = camera
                .pixel_ray([width / 2.0, height / 2.0], width, height)
                .expect("centre pixel");
            assert!((ray.origin() - glam::Vec3::from(camera.position())).length() < 1.0e-5);
            let target = glam::Vec3::from(camera.target);
            assert!(ray.direction().cross(target - ray.origin()).length() < 1.0e-4);
            // The target sits one camera distance in front of the camera.
            assert!(((target - ray.origin()).length() - 4.5).abs() < 1.0e-4);
        }
    }

    #[test]
    fn pixel_rays_refuse_bad_input() {
        let camera = Camera::isometric();
        assert!(camera.pixel_ray([f32::NAN, 10.0], 800.0, 600.0).is_none());
        assert!(
            camera
                .pixel_ray([10.0, f32::INFINITY], 800.0, 600.0)
                .is_none()
        );
        assert!(camera.pixel_ray([10.0, 10.0], 0.0, 600.0).is_none());
        assert!(camera.pixel_ray([10.0, 10.0], 800.0, -1.0).is_none());
    }

    #[test]
    fn the_camera_rotates_exactly_like_the_euler_formula() {
        let (width, height) = (1280.0, 720.0);
        for camera in sample_cameras() {
            for point in [
                [0.0, 0.0, 0.0],
                [1.0, 0.5, -0.5],
                [-1.5, 1.0, 1.0],
                [0.3, -1.2, 0.8],
            ] {
                let relative = [
                    point[0] - camera.target[0],
                    point[1] - camera.target[1],
                    point[2] - camera.target[2],
                ];
                let expected = crate::math::tests::euler_formula(
                    relative,
                    [camera.pitch, camera.yaw, camera.roll],
                );
                let viewed = camera.rotate_point(point);
                let matrix = camera.view_matrix().transform_point3(point.into());
                assert!((glam::Vec3::from(viewed) - expected).length() < 1.0e-5);
                assert!((matrix - expected).length() < 1.0e-5);
                // And the way back is the inverse.
                let back = glam::Vec3::from(camera.unrotate_point(viewed))
                    + glam::Vec3::from(camera.target);
                assert!((back - glam::Vec3::from(point)).length() < 1.0e-5);
                // Projection agrees with the formula's view coordinates.
                let expected_pixel = camera.project_view_point(expected.to_array(), width, height);
                let pixel = camera.project_point(point, width, height);
                assert!((pixel[0] - expected_pixel[0]).abs() < 1.0e-2);
                assert!((pixel[1] - expected_pixel[1]).abs() < 1.0e-2);
            }
        }
    }

    #[test]
    fn target_is_kept_within_the_scene_bounds() {
        let mut camera = Camera::isometric();
        camera.target = [50.0, 0.3, -80.0];
        camera.clamp_target_to_bounds([-2.0, -3.0], [2.0, 3.0], 0.5);
        assert_eq!(camera.target, [2.5, 0.3, -3.5]);
        // A target already inside is untouched, and bad input is ignored.
        camera.target = [0.1, 0.0, 0.2];
        camera.clamp_target_to_bounds([-2.0, -3.0], [2.0, 3.0], 0.5);
        assert_eq!(camera.target, [0.1, 0.0, 0.2]);
        camera.clamp_target_to_bounds([f32::NAN, 0.0], [1.0, 1.0], 0.5);
        camera.clamp_target_to_bounds([2.0, 0.0], [1.0, 1.0], 0.5);
        assert_eq!(camera.target, [0.1, 0.0, 0.2]);
    }

    #[test]
    fn pan_on_plane_falls_back_when_the_plane_is_missed() {
        // A level front view never meets the ground plane.
        let mut camera = Camera::front();
        let before = camera.target;
        camera.pan_on_plane([100.0, 100.0], [140.0, 100.0], 800.0, 600.0, 0.0);
        assert_ne!(camera.target, before);
        assert!(camera.target.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn target_for_screen_offset_places_the_point_at_the_offset() {
        let mut camera = Camera::isometric();
        camera.zoom_by(2.0);
        let (width, height) = (800.0, 600.0);
        let point = [0.7, 0.2, -0.4];
        for offset in [[-178.0, 0.0], [60.0, -40.0], [0.0, 0.0]] {
            camera.target = camera.target_for_screen_offset(point, offset, width, height);
            let [x, y] = camera.project_point(point, width, height);
            assert!(
                (x - (width / 2.0 + offset[0])).abs() < 0.5,
                "{x} for {offset:?}"
            );
            assert!(
                (y - (height / 2.0 + offset[1])).abs() < 0.5,
                "{y} for {offset:?}"
            );
        }
        let kept = camera.target;
        assert_eq!(
            camera.target_for_screen_offset([f32::NAN, 0.0, 0.0], [0.0; 2], width, height),
            kept
        );
    }

    #[test]
    fn zoom_and_orbit_change_projected_point() {
        let point = [1.0, 0.0, 0.0];
        let mut camera = Camera::front();
        let front = camera.project_point(point, 800.0, 600.0);

        camera.zoom_by(2.0);
        let zoomed = camera.project_point(point, 800.0, 600.0);
        assert!(zoomed[0] > front[0]);

        camera.orbit(std::f32::consts::FRAC_PI_2, 0.0);
        let orbited = camera.project_point(point, 800.0, 600.0);
        assert_ne!(orbited, zoomed);
    }

    #[test]
    fn target_recentres_projection() {
        let mut camera = Camera::isometric();
        camera.target = [1.5, 0.5, -0.5];
        let [x, y] = camera.project_point([1.5, 0.5, -0.5], 800.0, 600.0);
        assert!((x - 400.0).abs() < 1.0e-3 && (y - 300.0).abs() < 1.0e-3);
    }

    #[test]
    fn pan_moves_scene_with_the_pointer() {
        for mut camera in [
            Camera::front(),
            Camera::top(),
            Camera::isometric(),
            Camera {
                projection: Default::default(),
                yaw: 1.2,
                pitch: -0.8,
                roll: 0.37,
                zoom: 2.0,
                target: [0.3, -0.2, 0.1],
            },
        ] {
            // A point in the view plane through the target, away from its centre,
            // so perspective does not change how far it moves.
            let offset = camera.unrotate_point([0.4, 0.2, 0.0]);
            let point = [
                camera.target[0] + offset[0],
                camera.target[1] + offset[1],
                camera.target[2] + offset[2],
            ];
            let [before_x, before_y] = camera.project_point(point, 800.0, 600.0);
            camera.pan_pixels(30.0, -20.0, 800.0, 600.0);
            let [after_x, after_y] = camera.project_point(point, 800.0, 600.0);
            assert!((after_x - before_x - 30.0).abs() < 0.05);
            assert!((after_y - before_y + 20.0).abs() < 0.05);
        }
    }

    #[test]
    fn pan_ignores_invalid_input() {
        let mut camera = Camera::default();
        let original = camera;
        camera.pan_pixels(f32::NAN, 1.0, 800.0, 600.0);
        camera.pan_pixels(1.0, 1.0, 0.0, 600.0);
        assert_eq!(camera, original);
    }

    #[test]
    fn target_moves_toward_goal_and_settles() {
        let mut camera = Camera::front();
        let goal = [2.0, 1.0, -1.0];
        assert!(!camera.move_target_toward(goal, 0.5));
        assert_eq!(camera.target, [1.0, 0.5, -0.5]);
        let mut settled = false;
        for _ in 0..100 {
            settled = camera.move_target_toward(goal, 0.5);
            if settled {
                break;
            }
        }
        assert!(settled);
        assert_eq!(camera.target, goal);
        assert!(camera.move_target_toward([f32::NAN, 0.0, 0.0], 0.5));
        assert_eq!(camera.target, goal);
    }

    #[test]
    fn top_and_isometric_presets_look_down_on_the_scene() {
        for camera in [Camera::top(), Camera::isometric()] {
            let projected = Mesh::cube().project(&camera, &Transform::default(), 800.0, 600.0);
            let visible_y_faces = |y: f32| {
                projected
                    .faces
                    .iter()
                    .filter(|face| face.visible)
                    .filter(|face| {
                        face.vertices
                            .iter()
                            .all(|&index| Mesh::cube().vertices()[index][1] == y)
                    })
                    .count()
            };
            assert_eq!(visible_y_faces(1.0), 1, "top face should be visible");
            assert_eq!(visible_y_faces(-1.0), 0, "bottom face should be hidden");
        }
    }

    #[test]
    fn higher_points_are_nearer_when_looking_down() {
        for camera in [Camera::top(), Camera::isometric()] {
            let low = camera.project_point_with_depth([0.0, 0.0, 0.0], 800.0, 600.0)[2];
            let high = camera.project_point_with_depth([0.0, 1.0, 0.0], 800.0, 600.0)[2];
            assert!(high < low, "smaller depth means nearer");
        }
    }

    #[test]
    fn fit_to_points_frames_everything_in_the_viewport() {
        let points = [
            [-2.0, 0.0, -3.0],
            [2.0, 0.5, 3.0],
            [1.0, 0.1, -1.0],
            [-1.5, 0.3, 2.5],
        ];
        for mut camera in [Camera::front(), Camera::top(), Camera::isometric()] {
            camera.fit_to_points(&points, 800.0, 600.0, 0.1);
            for point in &points {
                let [x, y] = camera.project_point(*point, 800.0, 600.0);
                assert!(
                    (0.0..=800.0).contains(&x) && (0.0..=600.0).contains(&y),
                    "{point:?} projects outside the viewport: {x}, {y}"
                );
            }
            assert!(camera.zoom >= MIN_ZOOM && camera.zoom <= MAX_ZOOM);
        }
    }

    #[test]
    fn fit_to_points_ignores_invalid_input() {
        let mut camera = Camera::default();
        let original = camera;
        camera.fit_to_points(&[], 800.0, 600.0, 0.1);
        camera.fit_to_points(&[[f32::NAN, 0.0, 0.0]], 800.0, 600.0, 0.1);
        camera.fit_to_points(&[[1.0, 0.0, 0.0]], 0.0, 600.0, 0.1);
        assert_eq!(camera, original);
    }

    #[test]
    fn unproject_to_plane_inverts_projection() {
        let points = [[0.4, 0.1, -0.3], [-1.2, 0.1, 1.5], [0.0, 0.1, 0.0]];
        for camera in [
            Camera::top(),
            Camera::isometric(),
            Camera {
                projection: Default::default(),
                yaw: 1.2,
                pitch: 0.7,
                roll: 0.2,
                zoom: 1.6,
                target: [0.3, 0.05, -0.4],
            },
        ] {
            for point in points {
                let screen = camera.project_point(point, 800.0, 600.0);
                let back = camera
                    .unproject_to_plane(screen, 800.0, 600.0, 0.1)
                    .expect("ray hits the plane");
                for axis in 0..3 {
                    assert!(
                        (back[axis] - point[axis]).abs() < 2.0e-3,
                        "{point:?} came back as {back:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn unproject_to_plane_rejects_parallel_rays_and_bad_input() {
        // A level front view never meets the ground plane through its centre.
        assert!(
            Camera::front()
                .unproject_to_plane([400.0, 300.0], 800.0, 600.0, 0.0)
                .is_none()
        );
        assert!(
            Camera::top()
                .unproject_to_plane([f32::NAN, 0.0], 800.0, 600.0, 0.0)
                .is_none()
        );
        assert!(
            Camera::top()
                .unproject_to_plane([1.0, 1.0], 0.0, 600.0, 0.0)
                .is_none()
        );
    }
}
