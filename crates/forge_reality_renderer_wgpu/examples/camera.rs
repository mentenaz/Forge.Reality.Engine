// SPDX-License-Identifier: GPL-3.0-or-later
//! Offscreen check of the camera on a scene hundreds of units wide. Needs a
//! GPU adapter.
//!
//! Verifies on rendered pixels that the whole scene is drawn where the engine
//! projects it when zoomed out to fit, that the camera follows its target to
//! any object, and that it still does at every step of a flight there.
//!
//! ```text
//! cargo run --release -p forge-reality-renderer-wgpu --example camera
//! ```

use anyhow::ensure;
use forge_reality_engine::{Camera, CameraFlight, Mesh, Projection, Transform};
use forge_reality_renderer_wgpu::GpuMeshRenderer;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
const PER_SIDE: usize = 21;
const SPACING: f32 = 20.0;
const HALF: f32 = 4.0;

fn pixel(pixels: &[u8], [x, y]: [f32; 2]) -> Option<[u8; 3]> {
    if !(x >= 0.0 && y >= 0.0 && x < WIDTH as f32 && y < HEIGHT as f32) {
        return None;
    }
    let start = (y as usize * WIDTH as usize + x as usize) * 4;
    pixels.get(start..start + 3)?.try_into().ok()
}

fn main() -> anyhow::Result<()> {
    let mut renderer = pollster::block_on(GpuMeshRenderer::new())?;
    println!("Adapter: {}", renderer.adapter_name());

    let cube = Mesh::cube();
    let reach = (PER_SIDE - 1) as f32 * SPACING / 2.0;
    let transforms: Vec<Transform> = (0..PER_SIDE * PER_SIDE)
        .map(|index| {
            let along = |step: usize| step as f32 * SPACING - reach;
            Transform::new(
                [along(index % PER_SIDE), 0.0, along(index / PER_SIDE)],
                [0.0; 3],
                [HALF; 3],
            )
        })
        .collect();
    let meshes: Vec<_> = transforms.iter().map(|t| (&cube, t)).collect();
    renderer.set_scene(&meshes)?;
    let corners: Vec<[f32; 3]> = transforms
        .iter()
        .flat_map(|t| cube.vertices().iter().map(|&v| t.transform_point(v)))
        .collect();
    let (width, height) = (WIDTH as f32, HEIGHT as f32);
    let background = pixel(
        &renderer.render_rgba(&[], &Camera::front(), WIDTH, HEIGHT)?,
        [1.0, 1.0],
    );
    let projection = Projection::for_scene(reach * 1.5);

    // Zoomed out to fit: every cube is where the engine says.
    for view in [Camera::top(), Camera::isometric()] {
        let mut camera = Camera { projection, ..view };
        camera.fit_to_points(&corners, width, height, 0.05);
        let pixels = renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)?;
        for transform in &transforms {
            let top = [transform.translation[0], HALF, transform.translation[2]];
            let at = camera.project_point(top, width, height);
            ensure!(
                pixel(&pixels, at) != background,
                "A cube is missing at {at:?} in the fitted view {camera:?}"
            );
        }
        println!(
            "Fitted view: all {} cubes drawn ({} units wide, zoom {:.4}, camera {:.0} units back)",
            transforms.len(),
            reach * 2.0,
            camera.zoom,
            camera.lens().distance,
        );
    }

    // Fly from the fitted view to a corner cube; it must stay drawn where
    // projected all the way, and end in the middle of the screen.
    let mut from = Camera {
        projection,
        ..Camera::isometric()
    };
    from.fit_to_points(&corners, width, height, 0.05);
    let goal = [reach, 0.0, -reach];
    let to = Camera {
        target: goal,
        zoom: 0.1,
        projection,
        ..Camera::isometric()
    };
    let flight = CameraFlight::new(from, to, 1.0);
    for step in 0..=20 {
        let camera = flight.at(step as f32 / 20.0);
        let pixels = renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)?;
        let at = camera.project_point([goal[0], HALF, goal[2]], width, height);
        ensure!(
            pixel(&pixels, at) != background,
            "The destination is missing at {at:?}, step {step}: {camera:?}"
        );
    }
    let arrived = flight.at(1.0).project_point(goal, width, height);
    ensure!(
        (arrived[0] - width / 2.0).abs() < 0.5 && (arrived[1] - height / 2.0).abs() < 0.5,
        "The flight did not arrive: {arrived:?}"
    );
    println!("Flight to a corner cube: drawn at every step and centred on arrival.");
    Ok(())
}
