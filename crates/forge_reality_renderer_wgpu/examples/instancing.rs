// SPDX-License-Identifier: GPL-3.0-or-later
//! Offscreen check and timing of instanced scenes. Needs a GPU adapter.
//!
//! First verifies on rendered pixels that moving objects one at a time gives
//! exactly the picture a full rebuild gives, selection outline included. Then
//! times both for several scene sizes.
//!
//! ```text
//! cargo run --release -p forge-reality-renderer-wgpu --example instancing
//! ```

use std::time::{Duration, Instant};

use anyhow::ensure;
use forge_reality_engine::{Camera, Mesh, StressSceneObject, Transform, build_stress_scene};
use forge_reality_renderer_wgpu::GpuMeshRenderer;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
const SAMPLES: usize = 30;

fn meshes(scene: &[StressSceneObject]) -> Vec<(&Mesh, &Transform)> {
    scene.iter().map(|o| (&o.mesh, &o.transform)).collect()
}

fn verify(renderer: &mut GpuMeshRenderer) -> anyhow::Result<()> {
    let camera = Camera::isometric();
    let mut scene = build_stress_scene(10)?;
    renderer.set_scene(&meshes(&scene))?;
    renderer.set_selected_object(Some(44))?;
    let before = renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)?;

    // Lift, turn, resize and mirror a spread of objects, the selected one too.
    for (step, index) in [0, 17, 44, 45, 63, 99].into_iter().enumerate() {
        let old = scene[index].transform;
        let [x, y, z] = old.translation;
        let [sx, sy, sz] = old.scale;
        let mirror = if step % 2 == 0 { -1.0 } else { 1.0 };
        let new = Transform::new(
            [x + 0.1, y + 0.4 + step as f32 * 0.05, z],
            [0.3 * step as f32, 0.5, 0.1],
            [sx * 1.5 * mirror, sy * 0.7, sz * 1.2],
        );
        renderer.set_object_transform(index, &new)?;
        scene[index].transform = new;
    }
    let updated = renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)?;
    ensure!(
        updated != before,
        "Moving objects did not change the picture"
    );
    renderer.set_scene(&meshes(&scene))?;
    let rebuilt = renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)?;
    ensure!(
        updated == rebuilt,
        "Moving objects one at a time differs from rebuilding the scene"
    );
    // A kept frame target gives the same pixels as one made for the frame,
    // again after it has been used, and after smoothing is switched.
    let mut target = renderer.create_frame_target(WIDTH, HEIGHT)?;
    for smooth in [false, false, true, false] {
        renderer.set_smoothing(smooth);
        let fresh = renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)?;
        let kept = renderer.render_scene_into(&camera, &mut target)?.pixels;
        ensure!(
            kept == fresh,
            "A kept frame target differs (smoothing {smooth})"
        );
    }
    renderer.set_selected_object(None)?;
    println!("Verified: updating objects in place matches a full rebuild, pixel for pixel.");
    println!("Verified: frames drawn into a kept target match, smoothed or not.");
    Ok(())
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples.get(samples.len() / 2).copied().unwrap_or_default()
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn main() -> anyhow::Result<()> {
    let mut renderer = pollster::block_on(GpuMeshRenderer::new())?;
    println!("Adapter: {}", renderer.adapter_name());
    verify(&mut renderer)?;

    let camera = Camera::isometric();
    for side in [20, 50, 100] {
        let mut scene = build_stress_scene(side)?;
        let mut rebuild = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            let references = meshes(&scene);
            let started = Instant::now();
            renderer.set_scene(&references)?;
            rebuild.push(started.elapsed());
        }
        let (mut update, mut submit, mut gpu) = (Vec::new(), Vec::new(), Vec::new());
        for sample in 0..SAMPLES {
            let index = sample * 7 % scene.len();
            scene[index].transform.translation[1] += 0.05;
            let started = Instant::now();
            renderer.set_object_transform(index, &scene[index].transform)?;
            update.push(started.elapsed());
            let frame = renderer.render_scene_rgba_measured(&camera, WIDTH, HEIGHT)?;
            submit.push(frame.cpu_render_submit);
            gpu.extend(frame.gpu_render);
        }
        println!(
            "{} objects, {} meshes: full rebuild {:.3} ms | move one object {:.4} ms | frame CPU {:.3} ms | GPU pass {:.3} ms",
            scene.len(),
            renderer.scene_mesh_count(),
            milliseconds(median(rebuild)),
            milliseconds(median(update)),
            milliseconds(median(submit)),
            milliseconds(median(gpu)),
        );
    }
    Ok(())
}
