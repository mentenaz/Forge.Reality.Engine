// SPDX-License-Identifier: GPL-3.0-or-later
//! Draws fixed scenes with the software renderer and compares them with the
//! reference pictures in `tests/golden`.
//!
//! The software renderer (WARP, part of Windows) needs no graphics card and
//! draws the same on a developer's machine and in CI, so these run everywhere
//! the other tests do on Windows.
//!
//! After a change that is meant to alter a picture, write new references with
//! `FORGE_UPDATE_GOLDENS=1 cargo test -p forge-reality-renderer-wgpu --test golden`
//! and look at them before committing. A failing test leaves what it drew, and
//! where that differs, under `target/tmp/golden`.
#![cfg(windows)]

use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail, ensure};
use forge_reality_engine::glam::Vec3;
use forge_reality_engine::{
    Arrow, Camera, Connection, ConnectionBatch, ConnectionPath, GraphState, GraphTheme, GraphView,
    Material, Mesh, Projection, Selection, Transform, WorkflowScene, parse_workflow,
};
use forge_reality_renderer_wgpu::GpuMeshRenderer;
use image::{Rgba, RgbaImage};

/// A pixel differs if any channel is further off than this.
const CHANNEL_TOLERANCE: u8 = 3;
/// How many pixels in a thousand may differ: edges can land a shade apart
/// between versions of the software renderer.
const DIFFERING_PER_THOUSAND: usize = 1;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 320;

fn renderer() -> anyhow::Result<GpuMeshRenderer> {
    Ok(pollster::block_on(GpuMeshRenderer::new_software())?)
}

/// A floor with a cube, a turned and stretched cube, a pyramid and one more
/// cube behind it.
fn boxes() -> Vec<(Mesh, Transform)> {
    let place = |at, turn, size| Transform::new(at, turn, size);
    vec![
        (
            Mesh::cube(),
            place([0.0, -1.2, 0.0], [0.0; 3], [5.0, 0.2, 4.0]),
        ),
        (Mesh::cube(), place([-2.6, 0.0, 0.0], [0.0; 3], [1.0; 3])),
        (
            Mesh::cube(),
            place([0.3, 0.2, 0.8], [0.3, 0.7, 0.2], [0.7, 1.2, 0.7]),
        ),
        (Mesh::pyramid(), place([2.8, 0.0, 0.6], [0.0; 3], [1.0; 3])),
        (Mesh::cube(), place([1.6, 0.0, -2.2], [0.0; 3], [1.0; 3])),
    ]
}

fn upload(renderer: &mut GpuMeshRenderer, scene: &[(Mesh, Transform)]) -> anyhow::Result<()> {
    let meshes: Vec<_> = scene
        .iter()
        .map(|(mesh, transform)| (mesh, transform))
        .collect();
    Ok(renderer.set_scene(&meshes)?)
}

fn camera() -> Camera {
    let mut camera = Camera {
        projection: Projection::for_scene(6.5),
        ..Camera::isometric()
    };
    let extremes: Vec<[f32; 3]> = [-5.0, 5.0]
        .into_iter()
        .flat_map(|x| [-1.4, 1.4].map(|y| [x, y]))
        .flat_map(|[x, y]| [-4.0, 4.0].map(|z| [x, y, z]))
        .collect();
    camera.fit_to_points(&extremes, WIDTH as f32, HEIGHT as f32, 0.04);
    camera
}

fn connections() -> anyhow::Result<ConnectionBatch> {
    let arrow = Some(Arrow {
        length: 0.5,
        width: 0.4,
    });
    let line = |from: [f32; 3], to: [f32; 3], color| Connection {
        path: ConnectionPath::Line {
            from: from.into(),
            to: to.into(),
        },
        color,
        arrow,
    };
    let mut batch = ConnectionBatch::new();
    for connection in [
        line([-2.6, 1.1, 0.0], [2.8, 1.1, 0.6], 0x40b0e0),
        // Passes behind the turned cube.
        line([-3.5, 0.0, -1.5], [3.5, 0.0, -0.5], 0xe0a030),
        line([-4.0, -0.9, 3.0], [4.0, -0.9, 3.0], 0xe05060),
        Connection {
            path: ConnectionPath::arched(Vec3::new(-2.6, 1.1, 0.0), Vec3::new(1.6, 1.1, -2.2), 1.2),
            color: 0x60d080,
            arrow,
        },
    ] {
        batch
            .push(&connection, 0.01)
            .context("a connection was refused")?;
    }
    Ok(batch)
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// Compares `pixels` with the reference called `name`, or writes it when asked.
fn check(name: &str, pixels: Vec<u8>, width: u32, height: u32) -> anyhow::Result<()> {
    let drawn = RgbaImage::from_raw(width, height, pixels).context("a frame of the wrong size")?;
    let reference = folder().join(format!("{name}.png"));
    if std::env::var_os("FORGE_UPDATE_GOLDENS").is_some() {
        std::fs::create_dir_all(folder())?;
        drawn.save(&reference)?;
        return Ok(());
    }
    let expected = image::open(&reference)
        .with_context(|| {
            format!(
                "No reference {}; see the top of this file",
                reference.display()
            )
        })?
        .to_rgba8();
    ensure!(
        expected.dimensions() == drawn.dimensions(),
        "{name}: the reference is {:?}, the frame {:?}",
        expected.dimensions(),
        drawn.dimensions()
    );

    let mut differences = RgbaImage::new(width, height);
    let mut differing = 0;
    for ((was, is), mark) in expected
        .pixels()
        .zip(drawn.pixels())
        .zip(differences.pixels_mut())
    {
        let off = was
            .0
            .iter()
            .zip(is.0)
            .any(|(&a, b)| a.abs_diff(b) > CHANNEL_TOLERANCE);
        differing += usize::from(off);
        // Red where it differs, over a faint copy of the reference.
        let [r, g, b, _] = was.0.map(|channel| channel / 4);
        *mark = Rgba(if off {
            [255, 0, 0, 255]
        } else {
            [r, g, b, 255]
        });
    }
    let allowed = (width * height) as usize * DIFFERING_PER_THOUSAND / 1000;
    if differing <= allowed {
        return Ok(());
    }
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("golden");
    std::fs::create_dir_all(&out)?;
    drawn.save(out.join(format!("{name}.drawn.png")))?;
    differences.save(out.join(format!("{name}.differences.png")))?;
    bail!(
        "{name}: {differing} pixels differ from the reference ({allowed} allowed); see {}",
        out.display()
    )
}

fn check_scene(name: &str, renderer: &GpuMeshRenderer, camera: &Camera) -> anyhow::Result<()> {
    check(
        name,
        renderer.render_scene_rgba(camera, WIDTH, HEIGHT)?,
        WIDTH,
        HEIGHT,
    )
}

#[test]
fn lit_boxes_with_and_without_edges() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    upload(&mut renderer, &boxes())?;
    check_scene("boxes", &renderer, &camera())?;
    renderer.set_edges_visible(true);
    check_scene("boxes-edged", &renderer, &camera())
}

#[test]
fn selected_dimmed_hovered_and_marked_objects() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    renderer.set_edges_visible(true);
    upload(&mut renderer, &boxes())?;
    renderer.set_selected_object(Some(1))?;
    renderer.set_dimmed_objects(&[false, false, true])?;
    renderer.set_hovered_object(Some(3))?;
    renderer.set_marked_objects(&[4])?;
    check_scene("object-states", &renderer, &camera())
}

#[test]
fn wide_connections_with_arrows_behind_boxes() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    upload(&mut renderer, &boxes())?;
    renderer.set_connection_width(3.0);
    renderer.set_connections(&connections()?)?;
    check_scene("connections", &renderer, &camera())?;
    // One selected, the rest faded but for those of a kept color.
    renderer.set_selected_connection(Some(1))?;
    renderer.set_connection_fade(0.3, Some(0x60d080));
    check_scene("connections-selected", &renderer, &camera())?;
    // The one under the pointer is drawn wider.
    renderer.set_selected_connection(None)?;
    renderer.set_hovered_connection(Some(2))?;
    check_scene("connections-hovered", &renderer, &camera())
}

#[test]
fn a_light_background_with_smoothed_edges() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    renderer.set_theme_colors(GraphTheme::LIGHT.background, GraphTheme::LIGHT.marked);
    renderer.set_edges_visible(true);
    renderer.set_smoothing(true);
    upload(&mut renderer, &boxes())?;
    renderer.set_selected_object(Some(2))?;
    renderer.set_dimmed_objects(&[false, true])?;
    renderer.set_connections(&connections()?)?;
    check_scene("light-smoothed", &renderer, &camera())
}

#[test]
fn shadows_under_boxes_on_a_floor() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    renderer.set_theme_colors(GraphTheme::LIGHT.background, GraphTheme::LIGHT.marked);
    renderer.set_shadows_visible(true);
    renderer.set_smoothing(true);
    upload(&mut renderer, &boxes())?;
    renderer.set_dimmed_objects(&[false, false, false, false, true])?;
    check_scene("shadows", &renderer, &camera())?;
    // Without the box that served as one, on the renderer's own floor.
    renderer.set_theme_colors(GraphTheme::DARK.background, GraphTheme::DARK.marked);
    renderer.set_floor_visible(true);
    upload(&mut renderer, &boxes()[1..])?;
    check_scene("floor", &renderer, &camera())
}

/// A pane of glass in front of a metal and a glowing box, with a matte one.
#[test]
fn glass_metal_glow_and_matte() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    renderer.set_edges_visible(true);
    renderer.set_shadows_visible(true);
    renderer.set_floor_visible(true);
    renderer.set_smoothing(true);
    upload(&mut renderer, &boxes()[1..])?;
    renderer.set_object_material(1, &Material::GLASS)?;
    renderer.set_object_material(2, &Material::METAL)?;
    renderer.set_object_material(0, &Material::GLOWING)?;
    renderer.set_object_material(3, &Material::MATTE)?;
    check_scene("materials", &renderer, &camera())
}

/// The middle pixel of a view from the front.
fn middle(renderer: &GpuMeshRenderer) -> anyhow::Result<[u8; 3]> {
    let pixels = renderer.render_scene_rgba(&Camera::front(), 65, 65)?;
    let at = (32 * 65 + 32) * 4;
    let pixel = pixels.get(at..at + 3).context("no middle pixel")?;
    Ok(pixel.try_into()?)
}

/// Two boxes, one behind the other, as seen from the front. `near_first`
/// chooses which of them is object 0.
fn pair(near_first: bool) -> Vec<(Mesh, Transform)> {
    let place = |z| Transform::new([0.0, 0.0, z], [0.0; 3], [0.5; 3]);
    let near = (Mesh::cube(), place(0.8));
    let far = (Mesh::pyramid(), place(-0.8));
    if near_first {
        vec![near, far]
    } else {
        vec![far, near]
    }
}

#[test]
fn what_is_behind_glass_shows_through_it() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    let both = pair(true);
    upload(&mut renderer, &both)?;
    let solid = middle(&renderer)?;
    upload(&mut renderer, &both[..1])?;
    renderer.set_object_material(0, &Material::GLASS)?;
    let over_nothing = middle(&renderer)?;
    upload(&mut renderer, &both)?;
    renderer.set_object_material(0, &Material::GLASS)?;
    let over_the_other = middle(&renderer)?;
    assert_ne!(over_the_other, solid);
    assert_ne!(over_the_other, over_nothing);
    // Back to solid, the frame is as it was.
    renderer.set_object_material(0, &Material::DEFAULT)?;
    assert_eq!(middle(&renderer)?, solid);
    Ok(())
}

#[test]
fn glass_looks_the_same_whatever_order_the_objects_are_in() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    let mut frames = Vec::new();
    for near_first in [true, false] {
        upload(&mut renderer, &pair(near_first))?;
        for object in 0..2 {
            renderer.set_object_material(object, &Material::GLASS)?;
        }
        frames.push(renderer.render_scene_rgba(&Camera::front(), 65, 65)?);
    }
    assert!(
        frames[0] == frames[1],
        "the farther box must be drawn first"
    );
    Ok(())
}

#[test]
fn a_moved_object_keeps_its_material() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    let scene = pair(true);
    upload(&mut renderer, &scene)?;
    renderer.set_object_material(0, &Material::GLASS)?;
    let before = renderer.render_scene_rgba(&Camera::front(), 65, 65)?;
    let moved = Transform::new([2.0, 0.0, 0.8], [0.0; 3], [0.5; 3]);
    renderer.set_object_transform(0, &moved)?;
    renderer.set_object_transform(0, &scene[0].1)?;
    assert!(renderer.render_scene_rgba(&Camera::front(), 65, 65)? == before);
    let spoilt = Material {
        opacity: 2.0,
        ..Material::DEFAULT
    };
    assert!(renderer.set_object_material(0, &spoilt).is_err());
    assert!(renderer.set_object_material(9, &Material::GLASS).is_err());
    assert!(renderer.render_scene_rgba(&Camera::front(), 65, 65)? == before);
    Ok(())
}

/// The example workflow as the viewer draws it, with a step selected.
#[test]
fn selected_faces_can_have_a_color_of_their_own() -> anyhow::Result<()> {
    let mut renderer = renderer()?;
    renderer.set_theme_colors(GraphTheme::LIGHT.background, GraphTheme::LIGHT.marked);
    upload(&mut renderer, &pair(true))?;
    renderer.set_selected_object(Some(0))?;
    let highlighted = middle(&renderer)?;
    renderer.set_selected_face_color(GraphTheme::LIGHT.selected_face);
    let brighter = middle(&renderer)?;
    assert!(brighter[1] > highlighted[1], "{brighter:?} {highlighted:?}");
    // Setting the theme again puts the highlight back.
    renderer.set_theme_colors(GraphTheme::LIGHT.background, GraphTheme::LIGHT.marked);
    assert_eq!(middle(&renderer)?, highlighted);
    Ok(())
}

#[test]
fn the_example_workflow() -> anyhow::Result<()> {
    let json = include_str!("../../../examples/workflows/Order_Processing.flow.json");
    let view = GraphView::from_workflow(WorkflowScene::new(parse_workflow(json)?, None));
    let mut state = GraphState::new(view).context("an empty workflow")?;
    let step = (0..state.view().node_count())
        .find(|&node| state.view().label(node) == Some("Validate Order"))
        .context("the step to select")?;
    state.select(Some(Selection::Node(step)));

    let (width, height) = (800, 500);
    let camera = state.fitted(Camera::isometric(), width as f32, height as f32);
    let mut renderer = renderer()?;
    renderer.set_edges_visible(true);
    renderer.set_shadows_visible(true);
    renderer.set_floor_visible(true);
    renderer.set_smoothing(true);
    let view = state.view();
    let meshes = (0..view.node_count())
        .map(|node| Some((view.mesh(node)?, view.transform(node)?)))
        .collect::<Option<Vec<_>>>()
        .context("a node without a box")?;
    let references: Vec<_> = meshes
        .iter()
        .map(|(mesh, transform)| (*mesh, transform))
        .collect();
    renderer.set_scene(&references)?;
    renderer.set_connections(state.batch())?;
    renderer.set_connection_width(2.0);
    renderer.set_dimmed_objects(state.dimmed())?;
    renderer.set_selected_object(state.selected_node())?;
    check(
        "workflow",
        renderer.render_scene_rgba(&camera, width, height)?,
        width,
        height,
    )
}
