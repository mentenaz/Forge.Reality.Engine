// SPDX-License-Identifier: GPL-3.0-or-later
//! Drawing a [`ConnectionBatch`]: every segment of every connection in one
//! instanced draw, depth tested against the scene, with the selected one drawn again in the
//! highlight color on top of everything.

use crate::RenderError;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use forge_reality_engine::{ConnectionBatch, LineVertex};
use wgpu::util::DeviceExt as _;

use crate::DEPTH_FORMAT;

/// The camera mapping matches the mesh shader in `lib.rs`.
pub(crate) const SHADER: &str = r#"
struct Camera {
    rotation: vec4<f32>,
    zoom_distance: vec4<f32>,
    viewport: vec4<f32>,
    // The point the camera looks at, then the line width.
    focus: vec4<f32>,
    // Strength, and the color always drawn in full.
    style: vec4<f32>,
    background: vec4<f32>,
    highlight: vec4<f32>,
};

// World to view space by a unit quaternion (xyz, w).
fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

@group(0) @binding(0)
var<uniform> camera: Camera;

// One segment: both ends.
struct Segment {
    @location(0) start: vec3<f32>,
    @location(1) start_color: u32,
    @location(2) head: f32,
    @location(3) finish: vec3<f32>,
    @location(4) finish_color: u32,
    @location(5) finish_head: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
};

fn view_of(point: vec3<f32>) -> vec3<f32> {
    return rotate(camera.rotation, point - camera.focus.xyz);
}

fn clip_of(view: vec3<f32>) -> vec4<f32> {
    let distance = camera.zoom_distance.y - view.z;
    let near = camera.zoom_distance.z;
    let far = camera.zoom_distance.w;
    let clip_scale = camera.viewport.z * camera.zoom_distance.x * 2.0
        / camera.viewport.x * camera.zoom_distance.y;
    return vec4<f32>(
        view.x * clip_scale,
        view.y * clip_scale * camera.viewport.x / camera.viewport.y,
        far / (far - near) * distance - far * near / (far - near),
        distance,
    );
}

// Each segment is a rectangle on screen, `camera.focus.w` pixels wide, or
// twice that for the connection under the pointer.
@vertex
fn vertex_main(segment: Segment, @builtin(vertex_index) corner: u32) -> VertexOutput {
    return place(segment, corner, camera.focus.w);
}

@vertex
fn vertex_hovered(segment: Segment, @builtin(vertex_index) corner: u32) -> VertexOutput {
    return place(segment, corner, camera.focus.w * 2.0);
}

// The emphasized connections only, to draw them over the faded ones.
@vertex
fn vertex_marked(segment: Segment, @builtin(vertex_index) corner: u32) -> VertexOutput {
    if f32(segment.start_color) != camera.style.y {
        var nothing: VertexOutput;
        nothing.position = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        return nothing;
    }
    return place(segment, corner, camera.focus.w);
}

fn place(segment: Segment, corner: u32, width: f32) -> VertexOutput {
    var ends = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
    var sides = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
    var output: VertexOutput;
    var a = view_of(segment.start);
    var b = view_of(segment.finish);
    // Cut at the near plane here: widening needs both ends on screen.
    let limit = camera.zoom_distance.y - camera.zoom_distance.z * 1.001;
    if a.z > limit && b.z > limit {
        output.position = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        output.color = vec3<f32>(0.0);
        return output;
    }
    if a.z > limit {
        a = mix(a, b, (a.z - limit) / (a.z - b.z));
    }
    if b.z > limit {
        b = mix(b, a, (b.z - limit) / (b.z - a.z));
    }
    let first = clip_of(a);
    let second = clip_of(b);
    let half_screen = camera.viewport.xy * 0.5;
    let across = second.xy / second.w * half_screen - first.xy / first.w * half_screen;
    var along = vec2<f32>(1.0, 0.0);
    if dot(across, across) > 0.000001 {
        along = normalize(across);
    }
    var end = ends[corner];
    var half_width = width * 0.5;
    // Half a width past each end closes the gaps where segments meet.
    let offset = vec2<f32>(-along.y, along.x) * sides[corner] * half_width
        + along * (end * 2.0 - 1.0) * half_width * 0.5;
    var shift = offset;
    if segment.head > 0.0 {
        end = 1.0;
        // A triangle facing the camera: its point at the tip, its back
        // behind it on screen. Its size follows the world's but stays
        // legible without ever growing large.
        let pixels = segment.head * camera.viewport.z * camera.zoom_distance.x
            * camera.zoom_distance.y / second.w;
        let wide = min(pixels, width * 4.0 + 5.0);
        // Too small to read, or pointing straight at the camera: no head.
        // Only one of the two triangles is needed.
        if pixels < 3.0 || dot(across, across) <= 0.000001 || corner >= 3u {
            shift = vec2<f32>(0.0);
        } else {
            var back = array<f32, 3>(0.0, 1.0, 1.0);
            var side = array<f32, 3>(0.0, 0.5, -0.5);
            shift = -along * back[corner] * wide * 1.2
                + vec2<f32>(-along.y, along.x) * side[corner] * wide;
        }
    }
    var position = select(first, second, end > 0.5);
    position = vec4<f32>(
        position.xy + shift / half_screen * position.w,
        position.z,
        position.w,
    );
    output.position = position;
    // 0xRRGGBB.
    let color = select(segment.start_color, segment.finish_color, end > 0.5);
    let full = vec3<f32>(
        f32((color >> 16u) & 255u),
        f32((color >> 8u) & 255u),
        f32(color & 255u),
    ) / 255.0;
    // Faded toward the background, except the emphasized color.
    var strength = camera.style.x;
    if f32(color) == camera.style.y {
        strength = 1.0;
    }
    output.color = mix(camera.background.rgb, full, strength);
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(input.color, 1.0);
}

@fragment
fn fragment_selected(input: VertexOutput) -> @location(0) vec4<f32> {
    return camera.highlight;
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct GpuLineVertex {
    position: [f32; 3],
    color: u32,
    /// Zero for a line, else the arrowhead's width.
    head: f32,
}

impl From<&LineVertex> for GpuLineVertex {
    fn from(vertex: &LineVertex) -> Self {
        Self {
            position: vertex.position,
            color: vertex.color,
            head: vertex.head,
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
    marked: wgpu::RenderPipeline,
    highlight: wgpu::RenderPipeline,
    hover: wgpu::RenderPipeline,
    uploaded: Option<Uploaded>,
    /// Connections in the current batch, including ones without segments.
    count: usize,
    selected: Option<usize>,
    /// The connection under the pointer.
    hovered: Option<usize>,
}

impl ConnectionLayer {
    pub(crate) fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        layout: &wgpu::PipelineLayout,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forge_reality_connection_shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = |label, vertex, fragment, depth_compare| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        // A segment is two consecutive vertices.
                        array_stride: 2 * std::mem::size_of::<GpuLineVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3,
                            1 => Uint32,
                            2 => Float32,
                            3 => Float32x3,
                            4 => Uint32,
                            5 => Float32
                        ],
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
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    unclipped_depth: false,
                    conservative: false,
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    // Boxes hide lines; lines do not hide one another, so
                    // that the order they are drawn in decides.
                    depth_write_enabled: Some(false),
                    depth_compare: Some(depth_compare),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            lines: pipeline(
                "forge_reality_connection_pipeline",
                "vertex_main",
                "fragment_main",
                wgpu::CompareFunction::Less,
            ),
            marked: pipeline(
                "forge_reality_marked_connection_pipeline",
                "vertex_marked",
                "fragment_main",
                wgpu::CompareFunction::Less,
            ),
            highlight: pipeline(
                "forge_reality_selected_connection_pipeline",
                "vertex_main",
                "fragment_selected",
                wgpu::CompareFunction::Always,
            ),
            hover: pipeline(
                "forge_reality_hovered_connection_pipeline",
                "vertex_hovered",
                "fragment_selected",
                wgpu::CompareFunction::Always,
            ),
            uploaded: None,
            count: 0,
            selected: None,
            hovered: None,
        }
    }

    /// Rebuilds the pipelines for a different number of samples per pixel,
    /// keeping the batch and selection.
    pub(crate) fn set_samples(
        &mut self,
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        layout: &wgpu::PipelineLayout,
        samples: u32,
    ) {
        // Everything but what is uploaded, so that no pipeline is left behind.
        *self = Self {
            uploaded: self.uploaded.take(),
            count: self.count,
            selected: self.selected,
            hovered: self.hovered,
            ..Self::new(device, color_format, layout, samples)
        };
    }

    /// Replaces the batch on the GPU. A selection beyond the new batch is
    /// dropped. On error nothing changes.
    pub(crate) fn set(
        &mut self,
        device: &wgpu::Device,
        batch: &ConnectionBatch,
    ) -> Result<(), RenderError> {
        let (vertices, ranges) = prepare(batch)?;
        let size = std::mem::size_of_val(vertices.as_slice()) as u64;
        if size > device.limits().max_buffer_size {
            return Err(RenderError::TooLarge(
                "Connection buffer exceeds the GPU's maximum buffer size",
            ));
        }
        let vertex_count = u32::try_from(vertices.len())
            .map_err(|_| RenderError::TooLarge("Connection vertex count exceeds GPU limits"))?;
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
        self.hovered = self.hovered.filter(|&index| index < self.count);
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
    ) -> Result<bool, RenderError> {
        if let Some(&index) = changed.iter().find(|&&index| index >= batch.len()) {
            return Err(RenderError::UnknownConnection(index));
        }
        let Some(uploaded) = self
            .uploaded
            .as_ref()
            .filter(|uploaded| same_layout(&uploaded.ranges, batch))
        else {
            self.set(device, batch)?;
            return Ok(false);
        };
        // Past a point one upload is cheaper than many small ones.
        if changed.len() > batch.len() / 4 {
            self.set(device, batch)?;
            return Ok(true);
        }
        for &index in changed {
            let range = uploaded
                .ranges
                .get(index)
                .ok_or(RenderError::Internal("Connection range is missing"))?;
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

    pub(crate) fn select(&mut self, selected: Option<usize>) -> Result<(), RenderError> {
        if let Some(index) = selected.filter(|&index| index >= self.count) {
            return Err(RenderError::UnknownConnection(index));
        }
        self.selected = selected;
        Ok(())
    }

    pub(crate) fn hover(&mut self, hovered: Option<usize>) -> Result<(), RenderError> {
        if let Some(index) = hovered.filter(|&index| index >= self.count) {
            return Err(RenderError::UnknownConnection(index));
        }
        self.hovered = hovered;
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
        pass.draw(0..6, 0..uploaded.vertex_count / 2);
        pass.set_pipeline(&self.marked);
        pass.draw(0..6, 0..uploaded.vertex_count / 2);
        for (pipeline, index) in [
            (&self.highlight, self.selected),
            (&self.hover, self.hovered),
        ] {
            if let Some(range) = index.and_then(|index| uploaded.ranges.get(index))
                && !range.is_empty()
            {
                pass.set_pipeline(pipeline);
                pass.draw(0..6, range.start / 2..range.end / 2);
            }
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
fn prepare(batch: &ConnectionBatch) -> Result<(Vec<GpuLineVertex>, Vec<Range<u32>>), RenderError> {
    let vertices = batch.vertices().iter().map(GpuLineVertex::from).collect();
    let ranges = (0..batch.len())
        .map(|index| {
            let range = batch
                .range(index)
                .ok_or(RenderError::Internal("Connection range is missing"))?;
            let number = |value: usize| {
                u32::try_from(value).map_err(|_| {
                    RenderError::TooLarge("Connection vertex count exceeds GPU limits")
                })
            };
            Ok(number(range.start)?..number(range.end)?)
        })
        .collect::<Result<_, RenderError>>()?;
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
                head: 0.0,
            }
        );
        assert_eq!(vertices.len(), 4);
        assert_eq!(std::mem::size_of::<GpuLineVertex>(), 20);
        assert!(same_layout(&ranges, &batch));
        // Moved but the same size: in place. Longer: not.
        batch.replace(0, &line(Vec3::ONE, Vec3::X, 1), 0.01);
        assert!(same_layout(&ranges, &batch));
        batch.replace(1, &line(Vec3::ONE, Vec3::X, 1), 0.01);
        assert!(!same_layout(&ranges, &batch));
    }
}
