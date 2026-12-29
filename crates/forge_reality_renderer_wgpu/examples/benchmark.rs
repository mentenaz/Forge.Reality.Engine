// SPDX-License-Identifier: GPL-3.0-or-later
//! Times offscreen rendering of the stress scenes.

use std::hint::black_box;
use std::time::Duration;

use anyhow::{Context as _, ensure};
use forge_reality_engine::{Camera, StressSceneObject, build_stress_scene};
use forge_reality_renderer_wgpu::{GpuMeshRenderer, RenderMeasurement};

const VIEWPORT_WIDTH: u32 = 1200;
const VIEWPORT_HEIGHT: u32 = 800;
const BACKGROUND_RGB: [u8; 3] = [7, 17, 31];

struct BenchmarkMode {
    name: &'static str,
    warmup_frames: usize,
    measured_frames: usize,
}

fn benchmark_mode() -> anyhow::Result<BenchmarkMode> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    match arguments.as_slice() {
        [] => Ok(BenchmarkMode {
            name: "standard",
            warmup_frames: 30,
            measured_frames: 120,
        }),
        [argument] if argument == "--smoke" => Ok(BenchmarkMode {
            name: "smoke",
            warmup_frames: 1,
            measured_frames: 2,
        }),
        [argument] if argument == "--quick" => Ok(BenchmarkMode {
            name: "quick",
            warmup_frames: 5,
            measured_frames: 15,
        }),
        [argument] if argument == "--help" || argument == "-h" => {
            println!(
                "Usage: cargo run --release -p forge-reality-renderer-wgpu --example benchmark [--smoke|--quick]\n\
                 No option runs 30 warmup and 120 measured frames per workload."
            );
            std::process::exit(0);
        }
        _ => anyhow::bail!("Expected no arguments, --smoke, --quick, or --help"),
    }
}

fn measure_workload(
    renderer: &GpuMeshRenderer,
    mode: &BenchmarkMode,
    per_side: usize,
    expected_objects: usize,
) -> anyhow::Result<()> {
    let scene_started = std::time::Instant::now();
    let scene = build_stress_scene(per_side)?;
    let scene_build = scene_started.elapsed();
    ensure!(
        scene.len() == expected_objects,
        "Expected {expected_objects} stress objects, got {}",
        scene.len()
    );
    let meshes = scene_references(&scene);
    let camera = Camera {
        yaw: std::f32::consts::FRAC_PI_4,
        pitch: 0.55,
        ..Camera::front()
    };

    for _ in 0..mode.warmup_frames {
        let frame =
            renderer.render_rgba_measured(&meshes, &camera, VIEWPORT_WIDTH, VIEWPORT_HEIGHT)?;
        validate_frame(&frame, expected_objects)?;
        black_box(frame);
    }

    let mut cpu_render_submit = Vec::with_capacity(mode.measured_frames);
    let mut gpu_render = Vec::with_capacity(mode.measured_frames);
    let mut end_to_end = Vec::with_capacity(mode.measured_frames);
    for _ in 0..mode.measured_frames {
        let frame =
            renderer.render_rgba_measured(&meshes, &camera, VIEWPORT_WIDTH, VIEWPORT_HEIGHT)?;
        validate_frame(&frame, expected_objects)?;
        cpu_render_submit.push(frame.cpu_render_submit);
        if let Some(gpu_duration) = frame.gpu_render {
            gpu_render.push(gpu_duration);
        }
        end_to_end.push(frame.end_to_end);
        black_box(frame.pixels);
    }

    println!(
        "\n{expected_objects} objects ({per_side}x{per_side}), {} measured frames after {} warmup frames:",
        mode.measured_frames, mode.warmup_frames
    );
    println!(
        "  Scene construction: {:.3} ms",
        scene_build.as_secs_f64() * 1000.0
    );
    print_summary(
        "Offscreen CPU setup + encode + submit",
        summarize(&mut cpu_render_submit)?,
    );
    if gpu_render.len() == mode.measured_frames {
        print_summary("GPU render pass", summarize(&mut gpu_render)?);
    } else {
        println!("  GPU render pass: unsupported (adapter has no timestamp-query feature)");
    }
    print_summary(
        "End-to-end incl. GPU wait + readback",
        summarize(&mut end_to_end)?,
    );
    println!("  Output: all frames contained rendered scene pixels");
    Ok(())
}

fn scene_references(
    scene: &[StressSceneObject],
) -> Vec<(
    &forge_reality_engine::Mesh,
    &forge_reality_engine::Transform,
)> {
    scene
        .iter()
        .map(|object| (&object.mesh, &object.transform))
        .collect()
}

fn validate_frame(frame: &RenderMeasurement, expected_objects: usize) -> anyhow::Result<()> {
    let expected_pixel_bytes = u64::from(VIEWPORT_WIDTH) * u64::from(VIEWPORT_HEIGHT) * 4;
    ensure!(
        frame.pixels.len() as u64 == expected_pixel_bytes,
        "Expected {expected_pixel_bytes} output bytes, got {}",
        frame.pixels.len()
    );
    let rendered_pixels = frame
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[..3] != BACKGROUND_RGB)
        .count();
    ensure!(
        rendered_pixels > expected_objects,
        "Only {rendered_pixels} non-background pixels for {expected_objects} objects"
    );
    Ok(())
}

fn summarize(samples: &mut [Duration]) -> anyhow::Result<[Duration; 4]> {
    ensure!(!samples.is_empty(), "Cannot summarize an empty sample set");
    samples.sort_unstable();
    Ok([
        percentile(samples, 0.50).context("Median sample was not available")?,
        percentile(samples, 0.95).context("p95 sample was not available")?,
        percentile(samples, 0.99).context("p99 sample was not available")?,
        samples
            .last()
            .copied()
            .context("Maximum sample was not available")?,
    ])
}

fn percentile(samples: &[Duration], percentile: f64) -> Option<Duration> {
    if samples.is_empty() {
        return None;
    }
    let index = ((samples.len() as f64 * percentile).ceil() as usize)
        .saturating_sub(1)
        .min(samples.len() - 1);
    samples.get(index).copied()
}

fn print_summary(label: &str, [median, p95, p99, maximum]: [Duration; 4]) {
    println!(
        "  {label}: median {:.3} ms | p95 {:.3} ms | p99 {:.3} ms | max {:.3} ms",
        median.as_secs_f64() * 1000.0,
        p95.as_secs_f64() * 1000.0,
        p99.as_secs_f64() * 1000.0,
        maximum.as_secs_f64() * 1000.0,
    );
}

fn main() -> anyhow::Result<()> {
    let mode = benchmark_mode()?;
    let renderer = pollster::block_on(GpuMeshRenderer::new())?;
    println!("WGPU renderer benchmark ({})", mode.name);
    println!("Adapter: {}", renderer.adapter_name());
    println!(
        "Viewport: {VIEWPORT_WIDTH}x{VIEWPORT_HEIGHT}; GPU timestamps: {}",
        if renderer.supports_gpu_timestamps() {
            "supported"
        } else {
            "unavailable"
        }
    );
    println!(
        "CPU timing includes offscreen target/readback setup and command encoding through queue submission. GPU timing covers only the render pass. End-to-end also includes synchronous GPU wait and pixel readback."
    );
    for (per_side, object_count) in [(5, 25), (10, 100), (20, 400)] {
        measure_workload(&renderer, &mode, per_side, object_count)
            .with_context(|| format!("Benchmarking {object_count} objects"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{percentile, summarize};
    use std::time::Duration;

    #[test]
    fn summary_reports_median_tail_and_maximum() {
        let mut samples = [
            Duration::from_millis(5),
            Duration::from_millis(1),
            Duration::from_millis(4),
            Duration::from_millis(2),
            Duration::from_millis(3),
        ];

        assert_eq!(
            summarize(&mut samples).expect("sample set is non-empty"),
            [
                Duration::from_millis(3),
                Duration::from_millis(5),
                Duration::from_millis(5),
                Duration::from_millis(5),
            ]
        );
    }

    #[test]
    fn percentile_uses_nearest_rank_for_small_samples() {
        let samples = [
            Duration::from_millis(1),
            Duration::from_millis(2),
            Duration::from_millis(3),
            Duration::from_millis(4),
        ];

        assert_eq!(percentile(&samples, 0.50), Some(Duration::from_millis(2)));
        assert_eq!(percentile(&samples, 0.95), Some(Duration::from_millis(4)));
    }
}
