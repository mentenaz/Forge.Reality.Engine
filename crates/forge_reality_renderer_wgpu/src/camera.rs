// SPDX-License-Identifier: GPL-3.0-or-later
//! The camera uniform the scene shaders share, and how it is bound.

use bytemuck::{Pod, Zeroable};
use forge_reality_engine::Camera;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct CameraUniform {
    /// World-to-view rotation quaternion (x, y, z, w).
    pub(crate) rotation: [f32; 4],
    /// Zoom, camera distance, near, far.
    pub(crate) zoom_distance: [f32; 4],
    pub(crate) viewport: [f32; 4],
    /// The camera target, then the connection width in pixels.
    pub(crate) focus: [f32; 4],
    /// How strongly connections are drawn, and the one color (0xRRGGBB, or
    /// negative for none) always drawn in full, then the height of the floor.
    /// The last is the color (0xRRGGBB) mixed into selected faces.
    pub(crate) style: [f32; 4],
    /// What frames are cleared to and dimmed things fade into (RGB).
    pub(crate) background: [f32; 4],
    /// The color of what is selected (RGB).
    pub(crate) highlight: [f32; 4],
    /// The middle (x, z) and half extents of what stands on the floor.
    pub(crate) floor: [f32; 4],
}

pub(crate) const BACKGROUND: [f32; 3] = [0.027, 0.067, 0.122];
pub(crate) const HIGHLIGHT: [f32; 3] = [1.0, 0.78, 0.12];

pub(crate) fn create_camera_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("forge_reality_camera_bind_group_layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

pub(crate) fn create_camera_pipeline_layout(
    device: &wgpu::Device,
    camera_bind_group_layout: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("forge_reality_camera_pipeline_layout"),
        bind_group_layouts: &[Some(camera_bind_group_layout)],
        immediate_size: 0,
    })
}

pub(crate) fn create_camera_resources(
    device: &wgpu::Device,
    camera_bind_group_layout: &wgpu::BindGroupLayout,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forge_reality_camera_uniform"),
        size: std::mem::size_of::<CameraUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("forge_reality_camera_bind_group"),
        layout: camera_bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (buffer, bind_group)
}

pub(crate) fn camera_uniform(
    camera: &Camera,
    width: u32,
    height: u32,
    selected_object: Option<usize>,
) -> CameraUniform {
    let lens = camera.lens();
    let [x, y, z] = camera.target;
    CameraUniform {
        rotation: camera.rotation().to_array(),
        zoom_distance: [camera.zoom, lens.distance, lens.near, lens.far],
        viewport: [
            width as f32,
            height as f32,
            width.min(height) as f32 * 0.34,
            selected_object.map_or(-1.0, |index| index as f32),
        ],
        focus: [x, y, z, 0.0],
        style: [1.0, -1.0, 0.0, 0.0],
        background: opaque(BACKGROUND),
        highlight: opaque(HIGHLIGHT),
        floor: [0.0; 4],
    }
}

pub(crate) fn opaque([r, g, b]: [f32; 3]) -> [f32; 4] {
    [r, g, b, 1.0]
}

#[cfg(test)]
pub(crate) fn shader_project_point(point: [f32; 3], uniform: CameraUniform) -> [f32; 3] {
    let [zoom, camera_distance, near, far] = uniform.zoom_distance;
    let [width, height, base_scale, _] = uniform.viewport;
    // The shader's `rotate`, written out the same way.
    let [qx, qy, qz, qw] = uniform.rotation;
    let q = forge_reality_engine::glam::Vec3::new(qx, qy, qz);
    let [fx, fy, fz, _] = uniform.focus;
    let v = forge_reality_engine::glam::Vec3::from(point)
        - forge_reality_engine::glam::Vec3::new(fx, fy, fz);
    let t = 2.0 * q.cross(v);
    let view = v + qw * t + q.cross(t);
    let (view_x, view_y) = (view.x, view.y);
    let view_distance = camera_distance - view.z;
    let clip_scale = base_scale * zoom * 2.0 / width * camera_distance;
    [
        view_x * clip_scale / view_distance,
        view_y * clip_scale * width / height / view_distance,
        (far / (far - near) * view_distance - far * near / (far - near)) / view_distance,
    ]
}
