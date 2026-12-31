// SPDX-License-Identifier: GPL-3.0-or-later
//! What the town borrows from the leaf study: its sky, the haze of distance,
//! trees with that leaf, lighter so that hundreds can stand, and the ground.

use std::ops::Range;

use forge_reality_renderer_wgpu::{GpuMeshRenderer, LayerView, SceneLayers, wgpu};

use crate::ground::{Block, Ground};

/// The study's leaf, for its painted picture.
#[path = "../../../../crates/forge_reality_renderer_wgpu/examples/leaf_study/leaf.rs"]
#[allow(dead_code)]
mod leaf;

const SHADER: &str = concat!(include_str!("scenery.wgsl"), include_str!("ground.wgsl"));
/// Pixels across and down the picture of a spray of leaves.
const SPRAY: u32 = 512;
/// The kinds of tree: rounded, tall and narrow, and broad and low.
const SHAPES: [Shape; 3] = [
    Shape {
        middle: 4.7,
        radii: [2.5, 2.1],
        limbs: 6,
        sprays: 130,
    },
    Shape {
        middle: 5.4,
        radii: [1.8, 2.9],
        limbs: 8,
        sprays: 125,
    },
    Shape {
        middle: 4.3,
        radii: [3.2, 1.7],
        limbs: 7,
        sprays: 140,
    },
];

/// How one kind of tree is built.
struct Shape {
    /// How high the middle of the crown is.
    middle: f32,
    /// How far the crown goes out, and up and down, from there.
    radii: [f32; 2],
    limbs: u32,
    /// Sprays of leaves in the crown.
    sprays: u32,
}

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
    /// A tree at `[x, z]`; `seed` picks its kind, turn and tint, and how
    /// much larger or smaller than `size` and taller it is.
    pub fn new([x, z]: [f32; 2], size: f32, seed: u32) -> Self {
        // Not so small that the crown is in a walker's face.
        let size = (size * (0.7 + 0.65 * noise(seed * 7 + 3))).max(0.8);
        Self {
            place: [x, 0.08, z, size],
            own: [
                noise(seed * 3 + 1) * std::f32::consts::TAU,
                0.86 + 0.28 * noise(seed * 3 + 2),
                // Taller or squatter.
                0.88 + 0.3 * noise(seed * 7 + 5),
                // Which of `SHAPES`.
                (noise(seed * 7 + 6) * 2.999).floor(),
            ],
        }
    }

    fn shape(&self) -> usize {
        (self.own[3] as usize).min(SHAPES.len() - 1)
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
    town: [f32; 4],
}

pub struct Scenery {
    ground: Ground,
    /// The corners of the town, across and along.
    town: [f32; 4],
    shade: wgpu::RenderPipeline,
    trees: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    shade_bindings: wgpu::BindGroup,
    sky_bindings: wgpu::BindGroup,
    corners: wgpu::Buffer,
    /// The corners of each kind of tree, and the places where it stands.
    kinds: Vec<(Range<u32>, Range<u32>)>,
    places: wgpu::Buffer,
    standing: u32,
}

impl Scenery {
    /// Everything needed to draw `trees`, and the ground of the `blocks` of a
    /// town reaching from `town`'s first two to its last two with `lines`
    /// painted on it, with `renderer`, which must be smoothing.
    pub fn new(
        renderer: &GpuMeshRenderer,
        trees: &[Tree],
        blocks: &[Block],
        lines: &[[[f32; 2]; 2]],
        town: [f32; 4],
    ) -> Self {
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
        // Trees of a kind stand together in the list, to be drawn in one go.
        let mut trees = trees.to_vec();
        trees.sort_by_key(Tree::shape);
        let mut model = Vec::new();
        let mut kinds = Vec::new();
        let mut from = 0;
        for (number, shape) in SHAPES.iter().enumerate() {
            let first = model.len() as u32;
            grow(&mut model, shape);
            let count = trees.iter().filter(|tree| tree.shape() == number).count() as u32;
            kinds.push((first..model.len() as u32, from..from + count));
            from += count;
        }
        let corners = filled(wgpu::BufferUsages::VERTEX, bytemuck::cast_slice(&model));
        let places = filled(wgpu::BufferUsages::VERTEX, bytemuck::cast_slice(&trees));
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
        let ground = Ground::new(renderer, &shader, &uniforms, blocks, lines, town);
        Self {
            ground,
            town,
            shade,
            trees: trees_pipeline,
            sky,
            uniforms,
            bindings,
            shade_bindings,
            sky_bindings,
            corners,
            kinds,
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
                town: self.town,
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
            self.ground
                .draw(renderer.queue(), &mut pass, eye, forward, wind > 0.0);
            if self.standing > 0 {
                pass.set_pipeline(&self.shade);
                pass.set_bind_group(0, &self.shade_bindings, &[]);
                pass.set_vertex_buffer(0, self.places.slice(..));
                pass.draw(0..6, 0..self.standing);
                pass.set_pipeline(&self.trees);
                pass.set_bind_group(0, &self.bindings, &[]);
                pass.set_vertex_buffer(0, self.corners.slice(..));
                pass.set_vertex_buffer(1, self.places.slice(..));
                for (corners, places) in &self.kinds {
                    pass.draw(corners.clone(), places.clone());
                }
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

/// A tree of one kind, about 7 high: a trunk, limbs, and a crown of sprays.
fn grow(corners: &mut Vec<Corner>, shape: &Shape) {
    let [wide, tall] = shape.radii;
    let top = shape.middle + tall * 0.35;
    wood(corners, [0.0, 0.0, 0.0], [0.0, 0.5, 0.0], [0.55, 0.3]);
    wood(corners, [0.0, 0.5, 0.0], [0.05, 3.0, 0.0], [0.3, 0.2]);
    wood(corners, [0.05, 3.0, 0.0], [0.0, top, 0.0], [0.2, 0.06]);
    for limb in 0..shape.limbs {
        let (sin, cos) = (limb as f32 * 2.4).sin_cos();
        let along = limb as f32 / shape.limbs as f32;
        let from = 2.2 + along * (top - 3.0);
        let out = wide * (0.72 - 0.25 * along);
        let rise = 0.5 + tall * 0.3;
        // In two lengths, so that it bends upward.
        let elbow = [cos * out * 0.55, from + rise * 0.4, sin * out * 0.55];
        wood(corners, [0.0, from, 0.0], elbow, [0.14, 0.08]);
        // Begun a little inside the first, so that no gap shows at the bend.
        let inside = [elbow[0] * 0.88, elbow[1] - rise * 0.05, elbow[2] * 0.88];
        wood(
            corners,
            inside,
            [cos * out, from + rise, sin * out],
            [0.085, 0.02],
        );
    }
    let middle = [0.0, shape.middle, 0.0];
    let radii = [wide, tall, wide];
    for spray in 0..shape.sprays {
        let chance = |salt: u32| noise(spray * 11 + salt);
        // Spread evenly round a ball, most of them near its outside.
        let height = 1.0 - 2.0 * (spray as f32 + 0.5) / shape.sprays as f32;
        let ring = (1.0 - height * height).sqrt();
        let (sin, cos) = (spray as f32 * 2.399).sin_cos();
        let out = [cos * ring, height, sin * ring];
        let depth = 0.45 + 0.55 * chance(1).sqrt();
        let centre = add(
            middle,
            [0, 1, 2].map(|i| out[i] * radii[i] * depth * (0.85 + 0.35 * chance(2 + i as u32))),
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
        let upward = add(scaled(above, cos), scaled(aside, -sin));
        let half = 0.62 + 0.22 * chance(9);
        // Light falls on the crown as on a ball, less of it deep inside.
        let normal = leaf::unit(add(out, [0.0, 0.25, 0.0]));
        let light = 0.3 + 0.7 * depth * (0.75 + 0.25 * (height * 0.5 + 0.5));
        let corner = |x: f32, y: f32| Corner {
            position: add(
                centre,
                add(scaled(right, x * half), scaled(upward, y * half)),
            ),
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
    // A twig up the picture and one out to each side, as points in a picture
    // 1 across, with how many leaves each carries.
    let twigs: [([f32; 2], [f32; 2], u32); 3] = [
        ([0.5, 0.95], [0.52, 0.24], 9),
        ([0.5, 0.74], [0.23, 0.36], 6),
        ([0.51, 0.62], [0.77, 0.34], 6),
    ];
    let mut number = 0_u32;
    for (from, to, leaves) in twigs {
        stroke(&mut picture, from, to, 0.004, [48, 40, 26]);
        let course = (to[1] - from[1]).atan2(to[0] - from[0]);
        for place in 0..leaves {
            number += 1;
            let chance = |salt: u32| noise(number * 13 + salt);
            // In turn to one side and the other, and the last off the end.
            let last = place + 1 == leaves;
            let t = if last {
                1.0
            } else {
                (place as f32 + 0.7) / leaves as f32
            };
            let base = [0, 1].map(|i| from[i] + (to[i] - from[i]) * t);
            let side = if place % 2 == 0 { 1.0 } else { -1.0 };
            let lean = course + if last { 0.0 } else { side * 0.95 } + (chance(2) - 0.5) * 0.7;
            let (dy, dx) = lean.sin_cos();
            let length = 0.19 + 0.08 * chance(3);
            let bright = 0.75 + 0.4 * chance(4);
            stamp(
                &mut picture,
                (&small, [across, down]),
                base,
                [dx, dy],
                length,
                bright,
            );
        }
    }
    picture
}

/// Lays one leaf on the spray's picture, its stalk at `base` and pointing
/// `[dx, dy]`, `length` long in a picture 1 across.
fn stamp(
    picture: &mut [u8],
    (leaf_picture, [across, down]): (&[u8], [u32; 2]),
    base: [f32; 2],
    [dx, dy]: [f32; 2],
    length: f32,
    bright: f32,
) {
    let side = SPRAY as usize;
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
            let from =
                ((v * down as f32) as usize * across as usize + (u * across as f32) as usize) * 4;
            let cover = f32::from(leaf_picture[from + 3]) / 255.0;
            let to = (row * side + column) * 4;
            for channel in 0..3 {
                let new = (f32::from(leaf_picture[from + channel]) * bright).min(255.0);
                let old = f32::from(picture[to + channel]);
                picture[to + channel] = (old + (new - old) * cover) as u8;
            }
            picture[to + 3] = picture[to + 3].max(leaf_picture[from + 3]);
        }
    }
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
