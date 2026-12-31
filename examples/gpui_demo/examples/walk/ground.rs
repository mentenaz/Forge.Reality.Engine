// SPDX-License-Identifier: GPL-3.0-or-later
//! What is underfoot, borrowed from the pavement study: paving on the blocks
//! with tables, a kerb round each, asphalt between them with the relations
//! painted on it, and gravel paths, grass and daisies in the parks.

use forge_reality_renderer_wgpu::{GpuMeshRenderer, wgpu};

/// The study's painters.
#[path = "../../../../crates/forge_reality_renderer_wgpu/examples/pavement_study/park.rs"]
#[allow(dead_code)]
mod park;
#[path = "../../../../crates/forge_reality_renderer_wgpu/examples/pavement_study/stone.rs"]
#[allow(dead_code)]
mod stone;
#[path = "../../../../crates/forge_reality_renderer_wgpu/examples/pavement_study/street.rs"]
#[allow(dead_code)]
mod street;

/// Pixels along each side of the picture of the paving, and of the others.
const PAVING: u32 = 1024;
const LOOSE: u32 = 512;
/// Blades of grass close by to a park, eight to a tuft, and to a square of the
/// open ground round the town; then daisies to either.
const BLADES: u32 = 72_800;
const OPEN_BLADES: u32 = 46_800;
const DAISIES: u32 = 70;
/// Half the width of a square of open ground.
const OPEN_HALF: f32 = 4.0;
/// Grass further off than this is painted only.
const GRASS_REACH: f32 = 34.0;
/// Room for the parks and squares drawn with grass at once.
const SWARDS: usize = 256;
/// The paint's picture holds how far each place is from the nearest line, up
/// to this far, at so many pixels to a unit where the town is not too large.
const PAINT_REACH: f32 = 1.0;
const PAINT_DETAIL: f32 = 8.0;
const PAINT_MOST: f32 = 4096.0;
/// Leaves blowing about near the walker.
const LEAVES: u32 = 110;

/// What stands on a block.
#[derive(Clone, Copy, PartialEq)]
pub enum BlockKind {
    Table,
    ParkWithPath,
    ParkWithPond,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Block {
    /// Its middle across and along, then its kind.
    at: [f32; 4],
}

impl Block {
    pub fn new([x, z]: [f32; 2], kind: BlockKind) -> Self {
        let number = match kind {
            BlockKind::Table => 1.0,
            BlockKind::ParkWithPath => 2.0,
            BlockKind::ParkWithPond => 3.0,
        };
        Self {
            at: [x, z, number, 0.0],
        }
    }
}

pub struct Ground {
    streets: wgpu::RenderPipeline,
    blocks: wgpu::RenderPipeline,
    grass: wgpu::RenderPipeline,
    leaves: wgpu::RenderPipeline,
    /// The bindings of `streets`, `blocks`, `grass` and `leaves`.
    bindings: [wgpu::BindGroup; 4],
    places: wgpu::Buffer,
    list: Vec<Block>,
    /// The parks and squares of open ground with grass in this frame: the last
    /// number of each says how much wider than usual its blades are.
    swards: wgpu::Buffer,
    /// The corners of the town, across and along.
    town: [f32; 4],
}

impl Ground {
    pub fn new(
        renderer: &GpuMeshRenderer,
        shader: &wgpu::ShaderModule,
        uniforms: &wgpu::Buffer,
        list: &[Block],
        lines: &[[[f32; 2]; 2]],
        town: [f32; 4],
    ) -> Self {
        let (device, queue) = (renderer.device(), renderer.queue());
        let block = wgpu::vertex_attr_array![0 => Float32x4];
        let block = Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Block>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &block,
        });
        let pipeline = |vertex: &str, fragment: &str, buffers: &[_]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: None,
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(vertex),
                    buffers,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fragment),
                    targets: &[Some(renderer.format().into())],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: 4,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let streets = pipeline("street_vertex", "street_fragment", &[]);
        let blocks = pipeline(
            "block_vertex",
            "block_fragment",
            std::slice::from_ref(&block),
        );
        let grass = pipeline(
            "grass_vertex",
            "grass_fragment",
            std::slice::from_ref(&block),
        );
        let leaves = pipeline("leaf_vertex", "leaf_fragment", &[]);

        let pictures = paint().map(|(size, srgb, pixels)| {
            let format = if srgb {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            };
            upload(device, queue, format, size, pixels)
        });
        let (size, distances) = painted(lines, town);
        let paint = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("walk_road_paint"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            paint.as_image_copy(),
            &distances,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size[0]),
                rows_per_image: Some(size[1]),
            },
            paint.size(),
        );
        let paint = paint.create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        // Each pipeline is given only what its shaders read.
        let bind = |pipeline: &wgpu::RenderPipeline, used: &[u32]| {
            let entries: Vec<_> = used
                .iter()
                .map(|&binding| wgpu::BindGroupEntry {
                    binding,
                    resource: match binding {
                        0 => uniforms.as_entire_binding(),
                        2 => wgpu::BindingResource::Sampler(&sampler),
                        9 => wgpu::BindingResource::TextureView(&paint),
                        _ => wgpu::BindingResource::TextureView(&pictures[binding as usize - 3]),
                    },
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("walk_ground"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let bindings = [
            bind(&streets, &[0, 2, 5, 6, 9]),
            bind(&blocks, &[0, 2, 3, 4, 7, 8, 9]),
            bind(&grass, &[0]),
            bind(&leaves, &[0]),
        ];
        let places = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("walk_blocks"),
            size: (size_of_val(list) as u64).max(16),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&places, 0, bytemuck::cast_slice(list));
        let swards = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("walk_grass"),
            size: (SWARDS * size_of::<Block>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            swards,
            town,
            streets,
            blocks,
            grass,
            leaves,
            bindings,
            places,
            list: list.to_vec(),
        }
    }

    /// Draws it all as seen from `eye` looking `forward`; with `windy`, leaves
    /// blow about too.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        eye: [f32; 3],
        forward: [f32; 3],
        windy: bool,
    ) {
        let [streets, blocks, grass, leaves] = &self.bindings;
        pass.set_pipeline(&self.streets);
        pass.set_bind_group(0, streets, &[]);
        pass.draw(0..6, 0..1);
        if self.list.is_empty() {
            return;
        }
        pass.set_pipeline(&self.blocks);
        pass.set_bind_group(0, blocks, &[]);
        pass.set_vertex_buffer(0, self.places.slice(..));
        pass.draw(0..30, 0..self.list.len() as u32);
        let (swards, blades) = self.swards(eye, forward);
        if !swards.is_empty() {
            queue.write_buffer(&self.swards, 0, bytemuck::cast_slice(&swards));
            pass.set_pipeline(&self.grass);
            pass.set_bind_group(0, grass, &[]);
            pass.set_vertex_buffer(0, self.swards.slice(..));
            for (number, blades) in (0..).zip(blades) {
                pass.draw(0..blades * 9, number..number + 1);
                pass.draw(BLADES * 9..(BLADES + DAISIES * 2) * 9, number..number + 1);
            }
        }
        if windy {
            pass.set_pipeline(&self.leaves);
            pass.set_bind_group(0, leaves, &[]);
            pass.draw(0..6, 0..LEAVES);
        }
    }
}

impl Ground {
    /// What near `eye` and not behind it has grass, and how many blades each
    /// gets: all of them close by, fewer and wider further off.
    fn swards(&self, eye: [f32; 3], forward: [f32; 3]) -> (Vec<Block>, Vec<u32>) {
        let mut swards = Vec::new();
        let mut blades = Vec::new();
        let mut add = |[x, z]: [f32; 2], kind: f32, half: f32, most: u32| {
            // How far off its nearest part is.
            let dx = ((x - eye[0]).abs() - half).max(0.0);
            let dz = ((z - eye[2]).abs() - half).max(0.0);
            let away = dx.hypot(dz).hypot(eye[1]);
            let ahead = (x - eye[0]) * forward[0] + (z - eye[2]) * forward[2] > -2.0 * half;
            if away > GRASS_REACH || !ahead || swards.len() == SWARDS {
                return;
            }
            let share: f32 = match away {
                ..7.0 => 1.0,
                ..13.0 => 0.55,
                ..21.0 => 0.28,
                _ => 0.14,
            };
            swards.push(Block {
                at: [x, z, kind, share.sqrt().recip()],
            });
            blades.push((most as f32 * share) as u32 / 8 * 8);
        };
        for block in &self.list {
            let [x, z, kind, _] = block.at;
            if kind > 1.5 {
                add([x, z], kind, 5.2, BLADES);
            }
        }
        // The squares of open ground near by that are not all town.
        let wide = 2.0 * OPEN_HALF;
        let around = (GRASS_REACH / wide).ceil() as i32;
        let middle = [eye[0], eye[2]].map(|value| (value / wide).floor() as i32);
        let [left, top, right, bottom] = self.town;
        for row in middle[1] - around..=middle[1] + around {
            for column in middle[0] - around..=middle[0] + around {
                let at = [column, row].map(|i| (i as f32 + 0.5) * wide);
                let town = at[0] - OPEN_HALF >= left
                    && at[0] + OPEN_HALF <= right
                    && at[1] - OPEN_HALF >= top
                    && at[1] + OPEN_HALF <= bottom;
                if !town {
                    add(at, 0.0, OPEN_HALF, OPEN_BLADES);
                }
            }
        }
        (swards, blades)
    }
}

/// The pictures in the order of their bindings, from 3 on: each with its size
/// and whether it is a picture of colour.
fn paint() -> [(u32, bool, Vec<u8>); 6] {
    let paving = stone::pictures(true, PAVING, 2.5, stone::Ground::Paving);
    // Squares of loose stuff that meet themselves at every edge.
    let asphalt = tile(3.0, street::asphalt);
    let gravel = tile(3.0, |x, y| park::gravel(x, y, 0.0, false));
    [
        (PAVING, true, paving.color),
        (PAVING, false, paving.relief),
        (LOOSE, true, asphalt.0),
        (LOOSE, false, asphalt.1),
        (LOOSE, true, gravel.0),
        (LOOSE, false, gravel.1),
    ]
}

/// How far each pixel of the town, from `town`'s first two corners to its last
/// two, is from the nearest of `lines`: 255 is `PAINT_REACH` or further. With
/// the picture's width and height.
fn painted(lines: &[[[f32; 2]; 2]], [left, top, right, bottom]: [f32; 4]) -> ([u32; 2], Vec<u8>) {
    let (wide, deep) = (right - left, bottom - top);
    let detail = PAINT_DETAIL.min(PAINT_MOST / wide.max(deep).max(1.0));
    let size = [wide, deep].map(|length| ((length * detail) as u32).max(1));
    let [columns, rows] = size.map(|value| value as usize);
    let texel = [wide / columns as f32, deep / rows as f32];
    let mut distances = vec![255_u8; columns * rows];
    for &[from, to] in lines {
        let along = [to[0] - from[0], to[1] - from[1]];
        let length = along[0] * along[0] + along[1] * along[1];
        // The pixels near enough to matter.
        let span = |axis: usize, corner: f32, count: usize| {
            let low = from[axis].min(to[axis]) - PAINT_REACH - corner;
            let high = from[axis].max(to[axis]) + PAINT_REACH - corner;
            let first = (low / texel[axis]).max(0.0) as usize;
            first..((high / texel[axis]).max(0.0) as usize + 1).min(count)
        };
        for row in span(1, top, rows) {
            for column in span(0, left, columns) {
                let at = [
                    left + (column as f32 + 0.5) * texel[0],
                    top + (row as f32 + 0.5) * texel[1],
                ];
                let offset = [at[0] - from[0], at[1] - from[1]];
                let t = ((offset[0] * along[0] + offset[1] * along[1]) / length.max(1.0e-6))
                    .clamp(0.0, 1.0);
                let away = (offset[0] - along[0] * t).hypot(offset[1] - along[1] * t);
                let value = ((away / PAINT_REACH).min(1.0) * 255.0) as u8;
                let pixel = &mut distances[row * columns + column];
                *pixel = (*pixel).min(value);
            }
        }
    }
    (size, distances)
}

/// Colour and relief of a square `period` wide which repeats without a seam:
/// near its edges it is blended with what lies a period away.
fn tile(period: f32, point: impl Fn(f32, f32) -> stone::Point + Sync) -> (Vec<u8>, Vec<u8>) {
    let size = LOOSE as usize;
    let texel = period / LOOSE as f32;
    let mut points = vec![stone::Point::default(); size * size];
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let rows = size.div_ceil(workers);
    std::thread::scope(|scope| {
        for (band, part) in points.chunks_mut(rows * size).enumerate() {
            let point = &point;
            scope.spawn(move || {
                for (i, out) in part.iter_mut().enumerate() {
                    let x = (i % size) as f32 * texel;
                    let y = (band * rows + i / size) as f32 * texel;
                    let share = |t: f32| stone::step(0.25, 0.75, t / period);
                    let (u, v) = (share(x), share(y));
                    for (dx, dy, weight) in [
                        (0.0, 0.0, (1.0 - u) * (1.0 - v)),
                        (period, 0.0, u * (1.0 - v)),
                        (0.0, period, (1.0 - u) * v),
                        (period, period, u * v),
                    ] {
                        if weight > 0.0 {
                            let there = point(x - dx, y - dy);
                            out.height += there.height * weight;
                            out.rough += there.rough * weight;
                            for (into, from) in out.color.iter_mut().zip(there.color) {
                                *into += from * weight;
                            }
                        }
                    }
                }
            });
        }
    });
    let mut color = Vec::with_capacity(size * size * 4);
    let mut relief = Vec::with_capacity(size * size * 4);
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    for row in 0..size {
        for column in 0..size {
            let at = |c: usize, r: usize| points[(r % size) * size + (c % size)].height;
            let here = points[row * size + column];
            color.extend(here.color.map(stone::shown));
            color.push(byte(here.rough));
            let across = at(column + 1, row) - at(column + size - 1, row);
            let along = at(column, row + 1) - at(column, row + size - 1);
            let normal = [-across, 2.0 * texel, -along];
            let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            for axis in [0, 2, 1] {
                relief.push(byte(normal[axis] / length * 0.5 + 0.5));
            }
            relief.push(255);
        }
    }
    (color, relief)
}

/// A square picture on the GPU with all its smaller copies.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    mut size: u32,
    mut pixels: Vec<u8>,
) -> wgpu::TextureView {
    let levels = size.ilog2() + 1;
    let extent = |size| wgpu::Extent3d {
        width: size,
        height: size,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("walk_ground_picture"),
        size: extent(size),
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for level in 0..levels {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: Some(size),
            },
            extent(size),
        );
        (pixels, size) = stone::halve(&pixels, size);
    }
    texture.create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_lies_along_its_line() {
        let lines = [[[2.0, 5.0], [8.0, 5.0]]];
        let ([columns, rows], distances) = painted(&lines, [0.0, 0.0, 10.0, 10.0]);
        let at = |x: f32, z: f32| {
            let column = (x / 10.0 * columns as f32) as usize;
            let row = (z / 10.0 * rows as f32) as usize;
            distances[row * columns as usize + column]
        };
        assert!(at(5.0, 5.0) < 25);
        assert_eq!(at(5.0, 8.0), 255);
        assert_eq!(at(9.8, 5.0), 255);
    }
}
