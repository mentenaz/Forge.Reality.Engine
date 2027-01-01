// SPDX-License-Identifier: GPL-3.0-or-later
//! Proves the converted dummy picture: compiles its Rust, draws it with its
//! shader on the graphics card, and compares what comes back with its pixels.
//!
//! `cargo run -p forge-reality-png --example show`

#[path = "../tests/generated/dummy.rs"]
mod dummy;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(dummy::SHADER.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("picture_vertex"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("picture_fragment"),
            targets: &[Some(FORMAT.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let picture = dummy::texture(&device, &queue).create_view(&Default::default());
    let sampler = device.create_sampler(&Default::default());
    let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&picture),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });

    let size = wgpu::Extent3d {
        width: dummy::WIDTH,
        height: dummy::HEIGHT,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    // Rows copied out must start on a multiple of 256 bytes.
    let row = (dummy::WIDTH * 4).next_multiple_of(256);
    let copied = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * dummy::HEIGHT),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let view = target.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations::default(),
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.draw(0..3, 0..1);
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &copied,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    copied.map_async(wgpu::MapMode::Read, .., |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;

    let mapped = copied.get_mapped_range(..)?;
    let drawn = mapped
        .chunks_exact(row as usize)
        .flat_map(|line| &line[..dummy::WIDTH as usize * 4]);
    let furthest = drawn
        .zip(dummy::PIXELS)
        .map(|(&drawn, &meant)| drawn.abs_diff(meant))
        .max()
        .ok_or("nothing was drawn")?;
    // Turning sRGB to light and back may round a step.
    if furthest > 1 {
        return Err(format!("what was drawn is {furthest} steps out").into());
    }
    println!(
        "{}x{} drawn on {}, at most {furthest} steps from the PNG",
        dummy::WIDTH,
        dummy::HEIGHT,
        adapter.get_info().name
    );
    Ok(())
}
