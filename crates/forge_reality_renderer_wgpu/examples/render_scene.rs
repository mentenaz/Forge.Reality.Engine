// SPDX-License-Identifier: GPL-3.0-or-later
//! Renders a small depth-buffered scene to an image file.

use std::fs::File;
use std::io::{BufWriter, Write};

use forge_reality_engine::{Camera, Mesh, Transform};
use forge_reality_renderer_wgpu::GpuMeshRenderer;

fn main() -> anyhow::Result<()> {
    let renderer = pollster::block_on(GpuMeshRenderer::new())?;
    let cube = Mesh::cube();
    let pyramid = Mesh::pyramid();
    let objects = [
        (
            &cube,
            &Transform::new([-0.8, 0.0, 0.0], [0.0; 3], [0.65; 3]),
        ),
        (
            &pyramid,
            &Transform::new([0.8, -0.2, 0.0], [0.0, 0.3, 0.0], [0.65; 3]),
        ),
    ];
    let pixels = renderer.render_rgba(&objects, &Camera::default(), 960, 640)?;
    let output_path = "target\\depth-buffered-scene.ppm";
    let mut output = BufWriter::new(File::create(output_path)?);
    write!(output, "P6\n960 640\n255\n")?;
    for pixel in pixels.as_chunks::<4>().0 {
        output.write_all(&pixel[..3])?;
    }
    output.flush()?;

    println!(
        "Rendered cube and pyramid on {} to {output_path}",
        renderer.adapter_name()
    );
    Ok(())
}
