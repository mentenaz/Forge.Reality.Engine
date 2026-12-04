// SPDX-License-Identifier: GPL-3.0-or-later
//! Drawing a [`ConnectionBatch`]: every connection in one line-list draw,
//! depth tested against the scene, with the selected one drawn again in the
//! highlight color on top of everything.

use std::ops::Range;

use anyhow::{Context as _, ensure};
use bytemuck::{Pod, Zeroable};
use forge_reality_engine::{ConnectionBatch, LineVertex};
use wgpu::util::DeviceExt as _;

use crate::DEPTH_FORMAT;

/// The camera mapping matches the mesh shader in `lib.rs`.
const SHADER: &str = r#"
struct Camera {
    rotation: vec4<f32>,
    zoom_distance: vec4<f32>,
    viewport: vec4<f32>,
    // The point the camera looks at.
    focus: vec4<f32>,
};

// World to view space by a unit quaternion (xyz, w).
fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: u32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let view = rotate(camera.rotation, input.position - camera.focus.xyz);
    let distance = camera.zoom_distance.y - view.z;
    let near = camera.zoom_distance.z;
    let far = camera.zoom_distance.w;
    let clip_scale = camera.viewport.z * camera.zoom_distance.x * 2.0
        / camera.viewport.x * camera.zoom_distance.y;
    output.position = vec4<f32>(
        view.x * clip_scale,
        view.y * clip_scale * camera.viewport.x / camera.viewport.y,
        far / (far - near) * distance - far * near / (far - near),
        distance,
    );
    // 0xRRGGBB.
    output.color = vec3<f32>(
        f32((input.color >> 16u) & 255u),
        f32((input.color >> 8u) & 255u),
        f32(input.color & 255u),
    ) / 255.0;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(input.color, 1.0);
}

@fragment
fn fragment_selected(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 0.78, 0.12, 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct GpuLineVertex {
    position: [f32; 3],
    color: u32,
}

impl From<&LineVertex> for GpuLineVertex {
    fn from(vertex: &LineVertex) -> Self {
        Self {
            position: vertex.position,
            color: vertex.color,
        }
    }
}

struct Uploaded {
    buffer: wgpu::Buffer,
    vertex_count: u32,
    ranges: Vec<Range<u32>>,
}

/// The connection pipelines and the batch currently on the GPU.
pub(crate) struct ConnectionLayer {
    lines: wgpu::RenderPipeline,
    highlight: wgpu::RenderPipeline,
    uploaded: Option<Uploaded>,
    /// Connections in the current batch, including ones without segments.
    count: usize,
    selected: Option<usize>,
}

impl ConnectionLayer {
    pub(crate) fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        layout: &wgpu::PipelineLayout,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forge_reality_connection_shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = |label, fragment, depth_write, depth_compare| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex_main"),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuLineVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32],
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::LineList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    unclipped_depth: false,
                    conservative: false,
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(depth_compare),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            lines: pipeline(
                "forge_reality_connection_pipeline",
                "fragment_main",
                true,
                wgpu::CompareFunction::Less,
            ),
            highlight: pipeline(
                "forge_reality_selected_connection_pipeline",
                "fragment_selected",
                false,
                wgpu::CompareFunction::Always,
            ),
            uploaded: None,
            count: 0,
            selected: None,
        }
    }

    /// Replaces the batch on the GPU. A selection beyond the new batch is
    /// dropped. On error nothing changes.
    pub(crate) fn set(
        &mut self,
        device: &wgpu::Device,
        batch: &ConnectionBatch,
    ) -> anyhow::Result<()> {
        let (vertices, ranges) = prepare(batch)?;
        let size = std::mem::size_of_val(vertices.as_slice()) as u64;
        ensure!(
            size <= device.limits().max_buffer_size,
            "Connection buffer exceeds the GPU's maximum buffer size"
        );
        let vertex_count =
            u32::try_from(vertices.len()).context("Connection vertex count exceeds GPU limits")?;
        self.uploaded = (vertex_count > 0).then(|| Uploaded {
            buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("forge_reality_connection_vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            }),
            vertex_count,
            ranges,
        });
        self.count = batch.len();
        self.selected = self.selected.filter(|&index| index < self.count);
        Ok(())
    }

    /// Sends only the listed connections of `batch`, which must otherwise be
    /// the one on the GPU. If any connection's size changed, everything is
    /// uploaded again. Returns whether it was done in place.
    pub(crate) fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        batch: &ConnectionBatch,
        changed: &[usize],
    ) -> anyhow::Result<bool> {
        ensure!(
            changed.iter().all(|&index| index < batch.len()),
            "Changed connection index is outside the batch"
        );
        let Some(uploaded) = self
            .uploaded
            .as_ref()
            .filter(|uploaded| same_layout(&uploaded.ranges, batch))
        else {
            self.set(device, batch)?;
            return Ok(false);
        };
        for &index in changed {
            let range = uploaded
                .ranges
                .get(index)
                .context("Connection range is missing")?;
            let vertices: Vec<GpuLineVertex> = batch
                .vertices_of(index)
                .iter()
                .map(GpuLineVertex::from)
                .collect();
            if !vertices.is_empty() {
                let offset = u64::from(range.start) * std::mem::size_of::<GpuLineVertex>() as u64;
                queue.write_buffer(&uploaded.buffer, offset, bytemuck::cast_slice(&vertices));
            }
        }
        Ok(true)
    }

    pub(crate) fn select(&mut self, selected: Option<usize>) -> anyhow::Result<()> {
        ensure!(
            selected.is_none_or(|index| index < self.count),
            "Selected connection index is outside the current batch"
        );
        self.selected = selected;
        Ok(())
    }

    /// Draws into a pass that has the scene's color and depth targets and has
    /// the camera bound at group 0. Draw the scene first.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(uploaded) = &self.uploaded else {
            return;
        };
        pass.set_vertex_buffer(0, uploaded.buffer.slice(..));
        pass.set_pipeline(&self.lines);
        pass.draw(0..uploaded.vertex_count, 0..1);
        if let Some(range) = self.selected.and_then(|index| uploaded.ranges.get(index))
            && !range.is_empty()
        {
            pass.set_pipeline(&self.highlight);
            pass.draw(range.clone(), 0..1);
        }
    }
}

/// Whether every connection of `batch` has the vertices it had on upload.
fn same_layout(ranges: &[Range<u32>], batch: &ConnectionBatch) -> bool {
    ranges.len() == batch.len()
        && ranges.iter().enumerate().all(|(index, uploaded)| {
            batch.range(index).is_some_and(|range| {
                range.start == uploaded.start as usize && range.end == uploaded.end as usize
            })
        })
}

/// The batch as GPU vertices, with each connection's range.
fn prepare(batch: &ConnectionBatch) -> anyhow::Result<(Vec<GpuLineVertex>, Vec<Range<u32>>)> {
    let vertices = batch.vertices().iter().map(GpuLineVertex::from).collect();
    let ranges = (0..batch.len())
        .map(|index| {
            let range = batch.range(index).context("Connection range is missing")?;
            Ok(u32::try_from(range.start)?..u32::try_from(range.end)?)
        })
        .collect::<anyhow::Result<_>>()?;
    Ok((vertices, ranges))
}

#[cfg(test)]
mod tests {
    use super::{GpuLineVertex, prepare, same_layout};
    use forge_reality_engine::{Connection, ConnectionBatch, ConnectionPath, glam::Vec3};

    #[test]
    fn vertices_and_ranges_carry_over_to_the_gpu_layout() {
        let mut batch = ConnectionBatch::new();
        let line = |from, to, color| Connection::new(ConnectionPath::Line { from, to }, color);
        batch.push(&line(Vec3::ZERO, Vec3::X, 0x102030), 0.01);
        // No length: an index without segments.
        batch.push(&line(Vec3::Y, Vec3::Y, 0), 0.01);
        batch.push(&line(Vec3::Y, Vec3::Z, 0xffffff), 0.01);
        let (vertices, ranges) = prepare(&batch).expect("small batch");
        assert_eq!(ranges, [0..2, 2..2, 2..4]);
        assert_eq!(
            vertices[1],
            GpuLineVertex {
                position: [1.0, 0.0, 0.0],
                color: 0x102030,
            }
        );
        assert_eq!(vertices.len(), 4);
        assert_eq!(std::mem::size_of::<GpuLineVertex>(), 16);
        assert!(same_layout(&ranges, &batch));
        // Moved but the same size: in place. Longer: not.
        batch.replace(0, &line(Vec3::ONE, Vec3::X, 1), 0.01);
        assert!(same_layout(&ranges, &batch));
        batch.replace(1, &line(Vec3::ONE, Vec3::X, 1), 0.01);
        assert!(!same_layout(&ranges, &batch));
    }
}
