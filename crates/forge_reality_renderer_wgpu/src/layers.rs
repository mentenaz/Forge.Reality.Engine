// SPDX-License-Identifier: GPL-3.0-or-later
//! Lets an application draw its own things into a frame, after the scene and
//! against the scene's depth.

use forge_reality_engine::glam::{Quat, Vec3};

use crate::camera::CameraUniform;

/// What an application needs to add passes of its own to a frame.
pub struct SceneLayers<'a> {
    /// The frame's commands so far, the scene's passes among them.
    pub encoder: &'a mut wgpu::CommandEncoder,
    /// What to draw into.
    pub color: &'a wgpu::TextureView,
    /// Where `color` is averaged down to when smoothing, else `None`. A pass
    /// that draws must give this as its resolve target.
    pub resolve: Option<&'a wgpu::TextureView>,
    /// The scene's depth (`Depth32Float`), to test against or to read.
    pub depth: &'a wgpu::TextureView,
    /// Samples per pixel of `color` and `depth`.
    pub samples: u32,
    /// Where the camera is and how it projects.
    pub view: LayerView,
}

/// The camera of a frame, in world terms. A point `p` is drawn at
/// `x = dot(p - eye, right) * scale[0]`, `y = dot(p - eye, up) * scale[1]`,
/// `w = dot(p - eye, forward)`, with the depth
/// `z = far / (far - near) * w - far * near / (far - near)`, which is what
/// the scene itself uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerView {
    /// The eye.
    pub eye: [f32; 3],
    /// Unit vector to the right of the picture.
    pub right: [f32; 3],
    /// Unit vector up the picture.
    pub up: [f32; 3],
    /// Unit vector the way the camera looks.
    pub forward: [f32; 3],
    /// How far a point moves across and up for its distance.
    pub scale: [f32; 2],
    /// The nearest distance drawn.
    pub near: f32,
    /// The farthest distance drawn.
    pub far: f32,
}

impl LayerView {
    pub(crate) fn of(uniform: &CameraUniform) -> Self {
        let back_to_world = Quat::from_array(uniform.rotation).inverse();
        let [zoom, distance, near, far] = uniform.zoom_distance;
        let [width, height, pixels, _] = uniform.viewport;
        let forward = -(back_to_world * Vec3::Z);
        let [x, y, z, _] = uniform.focus;
        let across = pixels * zoom * 2.0 / width * distance;
        Self {
            eye: (Vec3::new(x, y, z) - forward * distance).to_array(),
            right: (back_to_world * Vec3::X).to_array(),
            up: (back_to_world * Vec3::Y).to_array(),
            forward: forward.to_array(),
            scale: [across, across * width / height],
            near,
            far,
        }
    }
}

#[cfg(test)]
mod tests {
    use forge_reality_engine::Camera;

    use super::*;

    #[test]
    fn layers_project_points_where_the_scene_does() {
        let camera = Camera {
            yaw: 0.7,
            pitch: 0.3,
            zoom: 1.4,
            target: [2.0, 3.0, -4.0],
            ..Camera::front()
        };
        let (width, height) = (800.0, 500.0);
        let uniform = crate::camera::camera_uniform(&camera, 800, 500, None);
        let view = LayerView::of(&uniform);
        for point in [[2.0, 3.0, -4.0], [3.0, 2.0, -5.0], [0.0, 4.5, -3.0]] {
            let from: [f32; 3] = [0, 1, 2].map(|i| point[i] - view.eye[i]);
            let dot = |axis: [f32; 3]| (0..3).map(|i| from[i] * axis[i]).sum::<f32>();
            let distance = dot(view.forward);
            let drawn = [
                (dot(view.right) * view.scale[0] / distance + 1.0) / 2.0 * width,
                (1.0 - dot(view.up) * view.scale[1] / distance) / 2.0 * height,
            ];
            let expected = camera.project_point(point, width, height);
            for axis in 0..2 {
                assert!(
                    (drawn[axis] - expected[axis]).abs() < 0.01,
                    "{drawn:?} and {expected:?}"
                );
            }
        }
    }
}
