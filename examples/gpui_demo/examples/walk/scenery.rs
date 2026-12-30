// SPDX-License-Identifier: GPL-3.0-or-later
//! What the town borrows from the leaf study: its sky, the haze of distance,
//! grass, and trees with that leaf, lighter so that hundreds can stand.

use forge_reality_renderer_wgpu::{GpuMeshRenderer, LayerView, SceneLayers, wgpu};

/// The study's leaf, for its painted picture.
#[path = "../../../../crates/forge_reality_renderer_wgpu/examples/leaf_study/leaf.rs"]
#[allow(dead_code)]
mod leaf;

const SHADER: &str = include_str!("scenery.wgsl");
/// Pixels across and down the picture of a spray of leaves.
const SPRAY: u32 = 512;
/// Sprays of leaves in one crown.
const SPRAYS: u32 = 130;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Corner {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    /// 1 for leaves and 0 for wood, then how much light gets in this far.
    kind: [f32; 2],
}

/// Where a tree stands, how large it is and which way it is turned.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Tree {
    place: [f32; 4],
    own: [f32; 4],
}

impl Tree {
    /// A tree at `[x, z]`; `seed` picks its turn and tint.
    pub fn new([x, z]: [f32; 2], size: f32, seed: u32) -> Self {
        Self {
            place: [x, 0.08, z, size],
            own: [
                noise(seed * 3 + 1) * std::f32::consts::TAU,
                0.86 + 0.28 * noise(seed * 3 + 2),
                0.0,
                0.0,
            ],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    eye: [f32; 4],
    lens: [f32; 4],
    screen: [f32; 4],
}

pub struct Scenery {
    ground: wgpu::RenderPipeline,
    shade: wgpu::RenderPipeline,
    trees: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    ground_bindings: wgpu::BindGroup,
    shade_bindings: wgpu::BindGroup,
    sky_bindings: wgpu::BindGroup,
    corners: wgpu::Buffer,
    count: u32,
    places: wgpu::Buffer,
    standing: u32,
}

impl Scenery {
    /// Everything needed to draw `trees` with `renderer`, which must be
    /// smoothing.
    pub fn new(renderer: &GpuMeshRenderer, trees: &[Tree]) -> Self {
        let (device, queue) = (renderer.device(), renderer.queue());
        let format = renderer.format();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("walk_scenery"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let corner = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2
        ];
        let tree = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4];
        let corner = Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Corner>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &corner,
        });
        let tree = Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Tree>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &tree,
        });
        // `solid` things hide what is behind them; the sky has no depth.
        let pipeline =
            |vertex: &str, fragment: &str, buffers: &[_], depth: Option<bool>, cover: bool| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fragment),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vertex),
                        buffers,
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: (!cover).then_some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: depth.map(|solid| wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(solid),
                        depth_compare: Some(wgpu::CompareFunction::Less),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: 4,
                        mask: !0,
                        alpha_to_coverage_enabled: cover,
                    },
                    multiview_mask: None,
                    cache: None,
                })
            };
        let ground = pipeline("ground_vertex", "ground_fragment", &[], Some(true), false);
        let shade = pipeline(
            "shade_vertex",
            "shade_fragment",
            std::slice::from_ref(&tree),
            Some(false),
            false,
        );
        let trees_pipeline = pipeline(
            "tree_vertex",
            "tree_fragment",
            &[corner, tree],
            Some(true),
            true,
        );
        let sky = pipeline("sky_vertex", "sky_fragment", &[], None, false);

        let filled = |usage, bytes: &[u8]| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("walk_scenery"),
                size: (bytes.len() as u64).max(4),
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let model = model();
        let corners = filled(wgpu::BufferUsages::VERTEX, bytemuck::cast_slice(&model));
        let places = filled(wgpu::BufferUsages::VERTEX, bytemuck::cast_slice(trees));
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("walk_scenery_view"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let picture = picture(device, queue, spray());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let uniform_only = |pipeline: &wgpu::RenderPipeline| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("walk_scenery_view"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                }],
            })
        };
        let ground_bindings = uniform_only(&ground);
        let shade_bindings = uniform_only(&shade);
        let sky_bindings = uniform_only(&sky);
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("walk_scenery_trees"),
            layout: &trees_pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&picture),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            ground,
            shade,
            trees: trees_pipeline,
            sky,
            uniforms,
            bindings,
            ground_bindings,
            shade_bindings,
            sky_bindings,
            corners,
            count: model.len() as u32,
            places,
            standing: trees.len() as u32,
        }
    }

    /// Draws the ground and trees into a frame of the town, then sky and haze.
    /// `time` moves the clouds, and the leaves when `wind` is above 0; `haze`
    /// is how strong the fading is, 0 for none.
    pub fn draw(
        &self,
        renderer: &GpuMeshRenderer,
        layers: SceneLayers<'_>,
        [width, height]: [u32; 2],
        time: f32,
        wind: f32,
        haze: f32,
    ) {
        if layers.samples != 4 {
            return;
        }
        let LayerView {
            eye,
            right,
            up,
            forward,
            scale,
            near,
            far,
        } = layers.view;
        let wide = |[x, y, z]: [f32; 3], w| [x, y, z, w];
        renderer.queue().write_buffer(
            &self.uniforms,
            0,
            bytemuck::bytes_of(&Uniforms {
                right: wide(right, 0.0),
                up: wide(up, 0.0),
                forward: wide(forward, 0.0),
                eye: wide(eye, time),
                lens: [scale[0], scale[1], near, far],
                screen: [width as f32, height as f32, haze, wind],
            }),
        );
        let depth = renderer
            .device()
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("walk_scenery_depth"),
                layout: &self.sky.get_bind_group_layout(1),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(layers.depth),
                }],
            });
        let color = Some(wgpu::RenderPassColorAttachment {
            view: layers.color,
            depth_slice: None,
            resolve_target: layers.resolve,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        });
        {
            let mut pass = layers
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("walk_scenery_pass"),
                    color_attachments: std::slice::from_ref(&color),
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: layers.depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            pass.set_pipeline(&self.ground);
            pass.set_bind_group(0, &self.ground_bindings, &[]);
            pass.draw(0..6, 0..1);
            if self.standing > 0 {
                pass.set_pipeline(&self.shade);
                pass.set_bind_group(0, &self.shade_bindings, &[]);
                pass.set_vertex_buffer(0, self.places.slice(..));
                pass.draw(0..6, 0..self.standing);
                pass.set_pipeline(&self.trees);
                pass.set_bind_group(0, &self.bindings, &[]);
                pass.set_vertex_buffer(0, self.corners.slice(..));
                pass.set_vertex_buffer(1, self.places.slice(..));
                pass.draw(0..self.count, 0..self.standing);
            }
        }
        let mut pass = layers
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("walk_sky_pass"),
                color_attachments: &[color],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(&self.sky);
        pass.set_bind_group(0, &self.sky_bindings, &[]);
        pass.set_bind_group(1, &depth, &[]);
        pass.draw(0..6, 0..1);
    }
}

/// A number from 0 to 1 that looks random and is always the same for `n`.
fn noise(n: u32) -> f32 {
    let mixed = (n ^ 0x5bd1_e995).wrapping_mul(2_654_435_761);
    ((mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d) >> 16) as f32 / 65_535.0
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scaled(a: [f32; 3], by: f32) -> [f32; 3] {
    a.map(|value| value * by)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// One tree, about 7 high: a trunk, limbs, and a round crown of sprays.
fn model() -> Vec<Corner> {
    let mut corners = Vec::new();
    wood(&mut corners, [0.0, 0.0, 0.0], [0.0, 0.5, 0.0], [0.55, 0.3]);
    wood(&mut corners, [0.0, 0.5, 0.0], [0.05, 3.2, 0.0], [0.3, 0.2]);
    wood(&mut corners, [0.05, 3.2, 0.0], [0.0, 5.4, 0.0], [0.2, 0.06]);
    for limb in 0..6 {
        let round = limb as f32 * 2.4;
        let (sin, cos) = round.sin_cos();
        let from = 2.3 + limb as f32 * 0.33;
        let out = 1.7 - limb as f32 * 0.12;
        wood(
            &mut corners,
            [0.0, from, 0.0],
            [cos * out, from + 1.1, sin * out],
            [0.13, 0.035],
        );
    }
    let middle = [0.0, 4.7, 0.0];
    let radii = [2.5, 2.1, 2.5];
    for spray in 0..SPRAYS {
        let chance = |salt: u32| noise(spray * 11 + salt);
        // Spread evenly round a ball, most of them near its outside.
        let height = 1.0 - 2.0 * (spray as f32 + 0.5) / SPRAYS as f32;
        let ring = (1.0 - height * height).sqrt();
        let (sin, cos) = (spray as f32 * 2.399).sin_cos();
        let out = [cos * ring, height, sin * ring];
        let depth = 0.45 + 0.55 * chance(1).sqrt();
        let centre = add(
            middle,
            [0, 1, 2].map(|i| out[i] * radii[i] * depth * (0.9 + 0.2 * chance(2 + i as u32))),
        );
        // Facing mostly outward, each tipped its own way.
        let facing = leaf::unit(add(
            out,
            [chance(5) - 0.5, chance(6), chance(7) - 0.5].map(|v| v * 1.3),
        ));
        let aside = leaf::unit(cross(facing, [0.3, 1.0, 0.2]));
        let above = cross(aside, facing);
        let (sin, cos) = (chance(8) * std::f32::consts::TAU).sin_cos();
        let right = add(scaled(aside, cos), scaled(above, sin));
        let top = add(scaled(above, cos), scaled(aside, -sin));
        let half = 0.62 + 0.22 * chance(9);
        // Light falls on the crown as on a ball, less of it deep inside.
        let normal = leaf::unit(add(out, [0.0, 0.25, 0.0]));
        let light = 0.3 + 0.7 * depth * (0.75 + 0.25 * (height * 0.5 + 0.5));
        let corner = |x: f32, y: f32| Corner {
            position: add(centre, add(scaled(right, x * half), scaled(top, y * half))),
            normal,
            uv: [(x + 1.0) / 2.0, (1.0 - y) / 2.0],
            kind: [1.0, light],
        };
        let [a, b, c, d] = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        corners.extend([a, b, c, a, c, d]);
    }
    corners
}

/// A tapering length of wood from `from` to `to`.
fn wood(corners: &mut Vec<Corner>, from: [f32; 3], to: [f32; 3], [thick, thin]: [f32; 2]) {
    const SIDES: u32 = 8;
    let along = [0, 1, 2].map(|i| to[i] - from[i]);
    let length = along.iter().map(|v| v * v).sum::<f32>().sqrt();
    let way = leaf::unit(along);
    let aside = leaf::unit(cross(way, [0.21, 0.13, 0.97]));
    let other = cross(way, aside);
    let corner = |side: u32, end: bool| {
        let turn = side as f32 / SIDES as f32;
        let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
        let normal = add(scaled(aside, cos), scaled(other, sin));
        let (centre, radius) = if end { (to, thin) } else { (from, thick) };
        Corner {
            position: add(centre, scaled(normal, radius)),
            normal,
            uv: [turn, from[1] + if end { length } else { 0.0 }],
            // Shaded where the crown stands over it.
            kind: [0.0, if from[1] > 2.0 { 0.45 } else { 0.85 }],
        }
    };
    for side in 0..SIDES {
        let [a, b, c, d] = [
            corner(side, false),
            corner(side + 1, false),
            corner(side + 1, true),
            corner(side, true),
        ];
        corners.extend([a, b, c, a, c, d]);
    }
}

/// A spray of the study's leaves on their twigs, as one picture.
fn spray() -> Vec<u8> {
    let painted = leaf::pictures(false);
    // Shrunk first, so that stamping it small does not sparkle.
    let (half, size) = leaf::halve(&painted.color, leaf::PICTURE);
    let (small, [across, down]) = leaf::halve(&half, size);
    let side = SPRAY as usize;
    let mut picture = vec![0_u8; side * side * 4];
    for pixel in picture.as_chunks_mut::<4>().0 {
        // Seen only where mipmaps blend leaf with nothing.
        *pixel = [70, 110, 40, 0];
    }
    for number in 0..17_u32 {
        let chance = |salt: u32| noise(number * 13 + salt);
        // Where the leaf's stalk is and which way it lies, in a picture 1
        // across: most out from the middle, the last few over it.
        let round = number as f32 * 2.4;
        let (sin, cos) = round.sin_cos();
        let start = if number < 12 { 0.13 } else { 0.0 } + 0.08 * chance(1);
        let base = [0.5 + cos * start, 0.5 + sin * start];
        let lean = round + (chance(2) - 0.5) * 1.2;
        let (dy, dx) = lean.sin_cos();
        let length = 0.24 + 0.1 * chance(3);
        let bright = 0.75 + 0.4 * chance(4);
        // The twig it grows from.
        stroke(&mut picture, [0.5, 0.5], base, 0.006, [92, 68, 40]);
        for row in 0..side {
            for column in 0..side {
                let x = (column as f32 + 0.5) / SPRAY as f32 - base[0];
                let y = (row as f32 + 0.5) / SPRAY as f32 - base[1];
                // Along the leaf from its stalk, and across it.
                let along = (x * dx + y * dy) / length;
                let aside = (y * dx - x * dy) / length;
                let u = (aside * 2.0 / leaf::HALF_PICTURE + 1.0) / 2.0;
                let v = 1.0 - along;
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                let from = ((v * down as f32) as usize * across as usize
                    + (u * across as f32) as usize)
                    * 4;
                let cover = f32::from(small[from + 3]) / 255.0;
                let to = (row * side + column) * 4;
                for channel in 0..3 {
                    let new = (f32::from(small[from + channel]) * bright).min(255.0);
                    let old = f32::from(picture[to + channel]);
                    picture[to + channel] = (old + (new - old) * cover) as u8;
                }
                picture[to + 3] = picture[to + 3].max(small[from + 3]);
            }
        }
    }
    picture
}

/// A thin line across the spray's picture.
fn stroke(picture: &mut [u8], from: [f32; 2], to: [f32; 2], half: f32, color: [u8; 3]) {
    let side = SPRAY as usize;
    let steps = 120;
    let across = (half * SPRAY as f32).ceil() as i32;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let at = [0, 1].map(|i| ((from[i] + (to[i] - from[i]) * t) * SPRAY as f32) as i32);
        for row in at[1] - across..at[1] + across {
            for column in at[0] - across..at[0] + across {
                if (0..SPRAY as i32).contains(&row) && (0..SPRAY as i32).contains(&column) {
                    let to = (row as usize * side + column as usize) * 4;
                    picture[to..to + 3].copy_from_slice(&color);
                    picture[to + 3] = 255;
                }
            }
        }
    }
}

/// The spray with all its smaller copies, on the GPU.
fn picture(device: &wgpu::Device, queue: &wgpu::Queue, mut pixels: Vec<u8>) -> wgpu::TextureView {
    let mut size = [SPRAY, SPRAY];
    let levels = SPRAY.ilog2() + 1;
    let extent = |[width, height]: [u32; 2]| wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("walk_scenery_spray"),
        size: extent(size),
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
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
                bytes_per_row: Some(size[0] * 4),
                rows_per_image: Some(size[1]),
            },
            extent(size),
        );
        (pixels, size) = leaf::halve(&pixels, size);
    }
    texture.create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_is_valid() {
        let module = naga::front::wgsl::parse_str(SHADER).expect("the shader parses");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("the shader is valid");
    }
}
