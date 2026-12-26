// SPDX-License-Identifier: GPL-3.0-or-later
//! Offscreen check and timing of batched connections. Needs a GPU adapter.
//!
//! First verifies on rendered pixels that a connection appears where the
//! engine's camera projects it, that a nearer object hides it, and that the
//! selected one shows through, and that changing a shown graph in place draws
//! the same picture as uploading it again. Then times a grid of cubes joined by arched
//! connections and writes one image.
//!
//! ```text
//! cargo run --release -p forge-reality-renderer-wgpu --example connections
//! ```

use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant};

use anyhow::{Context as _, ensure};
use forge_reality_engine::{
    Arrow, Camera, Connection, ConnectionBatch, ConnectionPath, GraphState, GraphView, Mesh,
    Selection, Transform, WorkflowScene, glam::Vec3, parse_workflow,
};
use forge_reality_renderer_wgpu::GpuMeshRenderer;

const WORKFLOW: &str = include_str!("../../../examples/workflows/Order_Processing.flow.json");

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
const LINE_COLOR: u32 = 0x20e060;
const GOLD: [u8; 3] = [255, 199, 31];
const ROUNDS: usize = 6;
const WARMUP: usize = 10;
const FRAMES: usize = 30;

/// Whether any pixel within `reach` of `at` is `color`, allowing for rounding.
fn near_pixel(pixels: &[u8], at: [f32; 2], reach: i32, color: [u8; 3]) -> bool {
    let (x, y) = (at[0] as i32, at[1] as i32);
    (-reach..=reach).any(|dy| {
        (-reach..=reach).any(|dx| {
            let (x, y) = (x + dx, y + dy);
            if x < 0 || y < 0 || x >= WIDTH as i32 || y >= HEIGHT as i32 {
                return false;
            }
            let start = (y as usize * WIDTH as usize + x as usize) * 4;
            pixels
                .get(start..start + 3)
                .is_some_and(|found| found.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 2))
        })
    })
}

fn rgb(color: u32) -> [u8; 3] {
    [(color >> 16) as u8, (color >> 8) as u8, color as u8]
}

fn verify(renderer: &mut GpuMeshRenderer) -> anyhow::Result<()> {
    let path = ConnectionPath::arched(Vec3::new(-1.4, -0.4, -0.8), Vec3::new(1.4, 0.2, -0.8), 0.7);
    let mut batch = ConnectionBatch::new();
    batch
        .push(&Connection::new(path, LINE_COLOR), 0.002)
        .context("The test connection was rejected")?;
    renderer.set_connections(&batch)?;

    for camera in [Camera::front(), Camera::isometric(), Camera::top()] {
        let pixels = renderer.render_rgba(&[], &camera, WIDTH, HEIGHT)?;
        for step in 0..=20 {
            let point = path.point_at(step as f32 / 20.0).to_array();
            let at = camera.project_point(point, WIDTH as f32, HEIGHT as f32);
            ensure!(
                near_pixel(&pixels, at, 2, rgb(LINE_COLOR)),
                "No connection pixel at {at:?} for {camera:?}"
            );
        }
    }

    // A cube between the camera and the middle of the curve.
    let camera = Camera::front();
    let middle = path.point_at(0.5);
    let at = camera.project_point(middle.to_array(), WIDTH as f32, HEIGHT as f32);
    let cube = Mesh::cube();
    let toward_camera = Transform::new([middle.x, middle.y, middle.z + 0.9], [0.0; 3], [0.25; 3]);
    let hidden = renderer.render_rgba(&[(&cube, &toward_camera)], &camera, WIDTH, HEIGHT)?;
    ensure!(
        !near_pixel(&hidden, at, 2, rgb(LINE_COLOR)),
        "A nearer cube did not hide the connection"
    );
    renderer.set_selected_connection(Some(0))?;
    let selected = renderer.render_rgba(&[(&cube, &toward_camera)], &camera, WIDTH, HEIGHT)?;
    ensure!(
        near_pixel(&selected, at, 2, GOLD),
        "The selected connection did not show through the cube"
    );
    renderer.set_selected_connection(None)?;
    // The emphasized color is hidden by the cube like any other...
    renderer.set_connection_fade(0.3, Some(LINE_COLOR));
    let emphasized = renderer.render_rgba(&[(&cube, &toward_camera)], &camera, WIDTH, HEIGHT)?;
    ensure!(
        !near_pixel(&emphasized, at, 2, rgb(LINE_COLOR)),
        "A nearer cube did not hide an emphasized connection"
    );
    // ...but is drawn over a faded one, even one nearer the camera and later
    // in the batch.
    let nearer = Vec3::Z * 0.5;
    let crossing = ConnectionPath::Line {
        from: middle + nearer - Vec3::Y,
        to: middle + nearer + Vec3::Y,
    };
    batch
        .push(&Connection::new(crossing, 0x3060ff), 0.002)
        .context("The crossing connection was rejected")?;
    renderer.set_connections(&batch)?;
    let crossed = renderer.render_rgba(&[], &camera, WIDTH, HEIGHT)?;
    ensure!(
        near_pixel(&crossed, at, 0, rgb(LINE_COLOR)),
        "A faded connection covers an emphasized one"
    );
    renderer.set_connection_fade(1.0, None);
    println!("Verified: position under three cameras, occlusion, selection highlight, emphasis.");
    Ok(())
}

/// Uploads a graph from scratch, with the selection and dimming it has now.
fn upload_graph(renderer: &mut GpuMeshRenderer, state: &GraphState) -> anyhow::Result<()> {
    let view = state.view();
    let boxes = (0..view.node_count())
        .map(|node| {
            let mesh = view.mesh(node).context("A node has no box")?;
            let transform = view.transform(node).context("A node has no transform")?;
            Ok((mesh, transform))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let meshes: Vec<_> = boxes.iter().map(|(mesh, t)| (*mesh, t)).collect();
    let batch = view
        .batch(|link| {
            state
                .batch()
                .vertices_of(link)
                .first()
                .map_or(0, |vertex| vertex.color)
        })
        .context("A connection has a non-finite position")?;
    renderer.set_selected_object(None)?;
    renderer.set_selected_connection(None)?;
    renderer.set_scene(&meshes)?;
    renderer.set_connections(&batch)?;
    renderer.set_dimmed_objects(state.dimmed())?;
    renderer.set_selected_object(state.selected_node())?;
    Ok(renderer.set_selected_connection(state.selected_link())?)
}

/// Selects, zooms into a container and moves boxes in a workflow, telling the
/// renderer only what changed, as the GPUI viewer does.
fn verify_graph(renderer: &mut GpuMeshRenderer) -> anyhow::Result<()> {
    let workflow = parse_workflow(WORKFLOW)?;
    let view = GraphView::from_workflow(WorkflowScene::new(workflow, None));
    let mut state = GraphState::new(view).context("The example workflow cannot be drawn")?;
    let camera = state.fitted(Camera::isometric(), WIDTH as f32, HEIGHT as f32);
    // As the GPUI viewer draws: outlined, with smoothed edges.
    renderer.set_edges_visible(true);
    renderer.set_smoothing(true);
    upload_graph(renderer, &state)?;
    let before = renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)?;

    let count = state.view().node_count();
    let container = (0..count)
        .find(|&node| state.view().is_container(node))
        .context("The example workflow has no container")?;
    let mut changed = state.set_scope(Some(container));
    changed.extend(state.select(Some(Selection::Node(container))));
    for node in [0, container, count - 1] {
        let moved = state
            .move_node(node, [0.4, 0.3, -0.2])
            .context("A node did not move")?;
        for &node in &moved.nodes {
            let transform = state.view().transform(node).context("A node vanished")?;
            renderer.set_object_transform(node, &transform)?;
        }
        changed.extend(moved.links);
    }
    changed.sort_unstable();
    changed.dedup();
    renderer.update_connections(state.batch(), &changed)?;
    renderer.set_dimmed_objects(state.dimmed())?;
    renderer.set_selected_object(state.selected_node())?;
    let in_place = renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)?;
    ensure!(in_place != before, "The changes are not visible");
    upload_graph(renderer, &state)?;
    ensure!(
        renderer.render_scene_rgba(&camera, WIDTH, HEIGHT)? == in_place,
        "A graph changed in place differs from the same graph uploaded again"
    );
    println!("Verified: a graph changed in place matches a fresh upload, pixel for pixel.");
    Ok(())
}

/// `count` connections between cubes on a square grid that fits the view.
fn grid(count: usize) -> anyhow::Result<(Vec<Transform>, ConnectionBatch, Duration)> {
    let nodes = (count / 2).max(4);
    let side = (nodes as f32).sqrt().ceil() as usize;
    let spacing = 3.6 / side as f32;
    let position = |index: usize| {
        Vec3::new(
            (index % side) as f32 * spacing - 1.8,
            0.0,
            (index / side) as f32 * spacing - 1.8,
        )
    };
    let transforms = (0..nodes)
        .map(|index| Transform::new(position(index).to_array(), [0.0; 3], [spacing * 0.22; 3]))
        .collect();
    let top = Vec3::Y * spacing * 0.22;
    let arrow = Arrow {
        length: spacing * 0.2,
        width: spacing * 0.14,
    };
    let started = Instant::now();
    let mut batch = ConnectionBatch::new();
    let mut state = 0x9e37_79b9_u64;
    for index in 0..count {
        let from = index % nodes;
        // Mostly short hops, as in a laid-out graph.
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let hop = (state >> 40) as usize % 4;
        let to = (from + [1, side, side + 1, 2][hop]) % nodes;
        let path = ConnectionPath::arched(position(from) + top, position(to) + top, spacing * 0.5);
        batch
            .push(&Connection::new(path, 0x4ab8d8).with_arrow(arrow), 0.002)
            .context("A grid connection was rejected")?;
    }
    Ok((transforms, batch, started.elapsed()))
}

fn median(mut samples: Vec<Duration>) -> Option<Duration> {
    samples.sort_unstable();
    samples.get(samples.len() / 2).copied()
}

fn milliseconds(duration: Option<Duration>) -> String {
    duration.map_or_else(
        || "n/a".to_owned(),
        |value| format!("{:.3} ms", value.as_secs_f64() * 1000.0),
    )
}

fn main() -> anyhow::Result<()> {
    let mut renderer = pollster::block_on(GpuMeshRenderer::new())?;
    println!("Adapter: {}", renderer.adapter_name());
    verify(&mut renderer)?;
    verify_graph(&mut pollster::block_on(GpuMeshRenderer::new())?)?;

    let camera = Camera::isometric();
    let cube = Mesh::cube();
    for count in [1_000, 5_000, 20_000] {
        let (transforms, batch, build) = grid(count)?;
        let started = Instant::now();
        renderer.set_connections(&batch)?;
        let upload = started.elapsed();
        let meshes: Vec<_> = transforms.iter().map(|t| (&cube, t)).collect();
        // GPU time of the pass with and without the connections. The two are
        // measured in alternating rounds, so a change of GPU clock speed
        // during the run does not favour either.
        let (mut with, mut without) = (Vec::new(), Vec::new());
        for round in 0..ROUNDS * 2 {
            let connected = round % 2 == 0;
            if connected {
                renderer.set_connections(&batch)?;
            } else {
                renderer.set_connections(&ConnectionBatch::new())?;
            }
            for frame in 0..WARMUP + FRAMES {
                let measured = renderer.render_rgba_measured(&meshes, &camera, WIDTH, HEIGHT)?;
                if frame >= WARMUP {
                    let samples = if connected { &mut with } else { &mut without };
                    samples.extend(measured.gpu_render);
                }
            }
        }
        let (with, without) = (median(with), median(without));
        renderer.set_connections(&batch)?;
        let image = renderer.render_rgba(&meshes, &camera, WIDTH, HEIGHT)?;
        println!(
            "{count} connections, {} cubes: {} segments | build {} | upload {} | GPU pass {} (cubes alone {})",
            transforms.len(),
            batch.segment_count(),
            milliseconds(Some(build)),
            milliseconds(Some(upload)),
            milliseconds(with),
            milliseconds(without),
        );
        if count == 1_000 {
            let output_path = "target/connections.ppm";
            let mut output = BufWriter::new(File::create(output_path)?);
            write!(output, "P6\n{WIDTH} {HEIGHT}\n255\n")?;
            for pixel in image.as_chunks::<4>().0 {
                output.write_all(&pixel[..3])?;
            }
            output.flush()?;
            println!("Wrote {output_path}");
        }
    }
    Ok(())
}
