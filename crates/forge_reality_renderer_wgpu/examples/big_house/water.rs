// SPDX-License-Identifier: GPL-3.0-or-later
//! The flat things that mirror, the pool, the bath and the glass over the
//! basin, and the pictures they read: the scene drawn once more for each, as
//! it is seen in that plane.

use crate::plan::{BATH_WATER, LEVEL, MIRROR, POOL};
use crate::shapes::{V, add, dot, scale, sub};

pub type Matrix = [[f32; 4]; 4];

const SHADER: &str = include_str!("water.wgsl");
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// How near the small ones must be to be worth mirroring.
const NEAR: f32 = 9.0;
/// How far the mirrored views see.
const FAR: f32 = 400.0;

/// A flat thing that mirrors.
#[derive(Clone, Copy)]
pub struct Surface {
    /// As the shader counts them: 0 the pool, 1 the bath, 2 glass.
    kind: f32,
    middle: V,
    across: V,
    along: V,
    /// The way it faces.
    normal: V,
}

/// The pool, the bath and the glass, in that order.
pub fn surfaces() -> [Surface; 3] {
    let [left, right, back, front] = POOL;
    let up = [0.0, 1.0, 0.0];
    let (bath, [long, wide]) = BATH_WATER;
    let (glass, radius) = MIRROR;
    [
        Surface {
            kind: 0.0,
            middle: [(left + right) / 2.0, LEVEL, (back + front) / 2.0],
            across: [(right - left) / 2.0, 0.0, 0.0],
            along: [0.0, 0.0, (front - back) / 2.0],
            normal: up,
        },
        Surface {
            kind: 1.0,
            middle: bath,
            across: [long, 0.0, 0.0],
            along: [0.0, 0.0, wide],
            normal: up,
        },
        Surface {
            kind: 2.0,
            middle: glass,
            across: [0.0, 0.0, -radius],
            along: [0.0, radius, 0.0],
            normal: [1.0, 0.0, 0.0],
        },
    ]
}

impl Surface {
    /// How far a place stands in front of its plane.
    fn before(&self, p: V) -> f32 {
        dot(self.normal, sub(p, self.middle))
    }

    /// A way as seen in it.
    pub fn turned(&self, v: V) -> V {
        sub(v, scale(self.normal, 2.0 * dot(self.normal, v)))
    }

    /// A place as seen in it.
    pub fn mirrored(&self, p: V) -> V {
        sub(p, scale(self.normal, 2.0 * self.before(p)))
    }

    /// From the world as it mirrors it to the screen: `screen` after turning
    /// the world over in its plane, with nothing from behind the plane let in.
    /// `eye`, `forward`, `right` and `up` are the real view's, the last two
    /// scaled to the screen's edges.
    pub fn view(&self, screen: Matrix, [eye, forward, right, up]: [V; 4]) -> Matrix {
        let n = self.normal;
        let d = -dot(n, self.middle);
        // Where `screen` takes the plane's own way.
        let through: [f32; 4] = std::array::from_fn(|i| {
            screen[0][i] * n[0] + screen[1][i] * n[1] + screen[2][i] * n[2]
        });
        let mut out = screen;
        for (j, column) in out.iter_mut().enumerate() {
            let part = if j < 3 { n[j] } else { d };
            for (entry, through) in column.iter_mut().zip(through) {
                *entry -= 2.0 * part * through;
            }
        }
        // The depth is taken from the plane instead of the near end of the
        // view, scaled to reach 1 at the farthest corner of what is seen.
        let (eye, forward) = (self.mirrored(eye), self.turned(forward));
        let (right, up) = (self.turned(right), self.turned(up));
        let farthest = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .into_iter()
            .map(|(x, y)| {
                let way = add(forward, add(scale(right, x), scale(up, y)));
                self.before(add(eye, scale(way, FAR)))
            })
            .fold(1.0_f32, f32::max);
        let by = FAR / farthest;
        for (j, column) in out.iter_mut().enumerate() {
            column[2] = by * if j < 3 { n[j] } else { d };
        }
        out
    }

    /// Whether it is worth mirroring: on the screen, seen from in front, and,
    /// for the small ones, near enough.
    pub fn in_sight(&self, screen: Matrix, eye: V) -> bool {
        let corners = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, y)| {
            let p = add(
                self.middle,
                add(scale(self.across, x), scale(self.along, y)),
            );
            std::array::from_fn::<f32, 4, _>(|i| {
                screen[0][i] * p[0] + screen[1][i] * p[1] + screen[2][i] * p[2] + screen[3][i]
            })
        });
        // Out of sight only if every corner is past the same edge.
        let past = |side: fn(&[f32; 4]) -> bool| corners.iter().all(side);
        let off = sub(eye, self.middle);
        self.before(eye) > 0.0
            && (self.kind == 0.0 || dot(off, off) < NEAR * NEAR)
            && !(past(|c| c[0] > c[3])
                || past(|c| c[0] < -c[3])
                || past(|c| c[1] > c[3])
                || past(|c| c[1] < -c[3])
                || past(|c| c[3] < 0.0))
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    screen: Matrix,
    eye: [f32; 4],
    sun: [f32; 4],
    middle: [f32; 4],
    across: [f32; 4],
    along: [f32; 4],
    settings: [f32; 4],
}

/// What one mirrored scene is drawn into.
pub struct Picture {
    pub color: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    /// The finished picture, which the surface reads.
    pub shown: wgpu::TextureView,
    bound: wgpu::BindGroup,
}

pub struct Water {
    pipeline: wgpu::RenderPipeline,
    uniforms: [wgpu::Buffer; 3],
    sampler: wgpu::Sampler,
    pub pictures: [Picture; 3],
    screen: [u32; 2],
}

fn picture(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    uniforms: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    format: wgpu::TextureFormat,
    samples: u32,
    size: [u32; 2],
) -> Picture {
    let texture = |format, samples, usage| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("big_house_mirrored"),
                size: wgpu::Extent3d {
                    width: size[0].max(1),
                    height: size[1].max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    };
    let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
    let shown = texture(format, 1, drawn | wgpu::TextureUsages::TEXTURE_BINDING);
    let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("big_house_water"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&shown),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    Picture {
        color: texture(format, samples, drawn),
        depth: texture(DEPTH, samples, drawn),
        shown,
        bound,
    }
}

impl Water {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        screen: [u32; 2],
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("big_house_water"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("big_house_water"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("water_vertex"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("water_fragment"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // The colour comes already weighed by how much it covers.
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let uniforms = std::array::from_fn(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("big_house_water"),
                size: size_of::<Uniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pictures = Self::fit(
            device, &pipeline, &uniforms, &sampler, format, samples, screen,
        );
        Self {
            pipeline,
            uniforms,
            sampler,
            pictures,
            screen,
        }
    }

    /// The three pictures for a screen of this size: the waters' at half of
    /// it, and the glass's sharp.
    fn fit(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        uniforms: &[wgpu::Buffer; 3],
        sampler: &wgpu::Sampler,
        format: wgpu::TextureFormat,
        samples: u32,
        screen: [u32; 2],
    ) -> [Picture; 3] {
        std::array::from_fn(|i| {
            let size = screen.map(|side| if i == 2 { side } else { side / 2 });
            picture(
                device,
                pipeline,
                &uniforms[i],
                sampler,
                format,
                samples,
                size,
            )
        })
    }

    pub fn resize(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        screen: [u32; 2],
    ) {
        self.screen = screen;
        self.pictures = Self::fit(
            device,
            &self.pipeline,
            &self.uniforms,
            &self.sampler,
            format,
            samples,
            screen,
        );
    }

    /// Tells each surface the view, and whether its picture is up to date.
    pub fn set(
        &self,
        queue: &wgpu::Queue,
        screen: Matrix,
        [eye, sun]: [[f32; 4]; 2],
        seconds: f32,
        live: [bool; 3],
    ) {
        let wide = |v: V, w: f32| [v[0], v[1], v[2], w];
        let [width, height] = self.screen.map(|side| side as f32);
        for ((surface, buffer), live) in surfaces().iter().zip(&self.uniforms).zip(live) {
            let uniforms = Uniforms {
                screen,
                eye,
                sun,
                middle: wide(surface.middle, surface.kind),
                across: wide(surface.across, 0.0),
                along: wide(surface.along, 0.0),
                settings: [seconds, f32::from(u8::from(live)), width, height],
            };
            queue.write_buffer(buffer, 0, bytemuck::bytes_of(&uniforms));
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        for picture in &self.pictures {
            pass.set_bind_group(0, &picture.bound, &[]);
            pass.draw(0..6, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Matrix, SHADER, surfaces};
    use crate::shapes::{V, add, scale};

    #[test]
    fn the_water_shader_is_valid() -> Result<(), String> {
        let module =
            naga::front::wgsl::parse_str(SHADER).map_err(|error| error.emit_to_string(SHADER))?;
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .map_err(|error| error.emit_to_string(SHADER))?;
        Ok(())
    }

    fn seen(m: Matrix, p: V) -> [f32; 4] {
        std::array::from_fn(|i| m[0][i] * p[0] + m[1][i] * p[1] + m[2][i] * p[2] + m[3][i])
    }

    /// Looking along +z from the origin with a square screen: w is z.
    const AHEAD: Matrix = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 1.0],
        [0.0, 0.0, -0.1, 0.0],
    ];

    #[test]
    fn a_mirror_shows_a_place_where_its_image_would_be_and_nothing_behind_it() {
        for surface in surfaces() {
            let view = surface.view(
                AHEAD,
                [
                    [0.0, 2.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                ],
            );
            let normal = surface.normal;
            let front = add(surface.middle, add(scale(normal, 0.5), [0.1, 0.1, 0.2]));
            let (a, b) = (seen(view, front), seen(AHEAD, surface.mirrored(front)));
            for i in [0, 1, 3] {
                assert!((a[i] - b[i]).abs() < 1.0e-3, "{a:?} {b:?}");
            }
            // In front of the plane is kept, behind it is cut away.
            assert!(a[2] > 0.0);
            let behind = add(surface.middle, scale(normal, -0.5));
            assert!(seen(view, behind)[2] < 0.0);
        }
    }

    #[test]
    fn what_is_behind_below_or_far_off_is_not_mirrored() {
        let [pool, bath, glass] = surfaces();
        // The pool lies at -z, behind a view along +z.
        assert!(!pool.in_sight(AHEAD, [0.0, 2.0, 0.0]));
        assert!(!bath.in_sight(AHEAD, [0.0, -1.0, 0.0]));
        assert!(!glass.in_sight(AHEAD, [20.0, 2.0, -3.0]));
    }
}
