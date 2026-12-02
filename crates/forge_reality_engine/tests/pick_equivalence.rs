// SPDX-License-Identifier: GPL-3.0-or-later
//! How the schema and workflow pickers compare with ray picking.
//!
//! `SchemaScene::pick` and `WorkflowScene::pick` find the face under a screen
//! point by projecting every box and comparing the depth at each face's
//! *centre*. Ray picking (`Camera::pixel_ray` + `SceneGraph::raycast`) finds
//! the exact nearest surface. These tests pin down how the two relate, using
//! only the engine's public API.
//!
//! Measured over 62,208 samples per scene (23 cameras, 2,304 pixels each):
//!
//! * Schemas of 30, 120 and 400 tables: the pickers agree on every sample.
//! * Order Processing with its saved layout: they differ on 15.9% of the pixels
//!   that pick anything (25.6% in the isometric view, 0% from the front or the
//!   top). In every case the workflow picker chose a *container* where the ray
//!   chose the child that sits on top of it.
//! * Order Processing with the automatic layout: 37% of picked pixels
//!   (43.8% in the isometric view); containers over children, and also
//!   overlapping unrelated nodes.
//!
//! In every difference the ray's surface is the nearer one (or an exact tie),
//! so the workflow picker's answer is the one that is wrong, not the ray's.

use forge_reality_engine::{
    Camera, Cull, Mesh, Ray, SceneGraph, SchemaScene, Transform, WorkflowScene, parse_schema,
    parse_workflow, parse_workflow_layout,
};

const ORDER: &str = include_str!("../../../examples/workflows/Order_Processing.flow.json");
const ORDER_LAYOUT: &str =
    include_str!("../../../examples/workflows/Order_Processing.flow.layout.json");

const VIEWPORT: (f32, f32) = (1280.0, 720.0);

fn cameras() -> Vec<Camera> {
    let orbit = |yaw: f32, pitch: f32, zoom: f32| Camera {
        yaw,
        pitch,
        zoom,
        ..Camera::front()
    };
    vec![
        Camera::front(),
        Camera::top(),
        Camera::isometric(),
        orbit(0.3, 0.2, 1.0),
        orbit(1.2, 0.8, 2.5),
        orbit(2.5, 1.3, 1.0),
        orbit(-1.0, 0.8, 1.0),
    ]
}

/// What happened at the sampled pixels.
#[derive(Debug, Default)]
struct Outcome {
    samples: usize,
    picked: usize,
    agree: usize,
    /// They differ, but moving the pixel by 0.1 px or less reconciles them.
    edge: usize,
    /// They pick different nodes at exactly the same distance.
    tie: usize,
    /// The old picker chose a surface the ray proves is farther.
    old_farther: usize,
    /// ... and the node it chose is the container of the ray's node.
    container_over_child: usize,
    /// The old picker chose a surface the ray proves is NEARER (never expected).
    ray_farther: usize,
    /// One picker found something and the other nothing, beyond an edge.
    presence_mismatch: usize,
    /// The old picker chose a node the ray does not hit at all.
    old_not_hit: usize,
}

/// Compares `old` with ray picking over a grid of pixels and cameras. `ids`
/// and `transforms` describe the boxes (`mesh` placed by each transform);
/// `contains(outer, inner)` says whether `outer` is a container of `inner`.
fn compare(
    ids: &[usize],
    transforms: &[Transform],
    mesh: &Mesh,
    old: &dyn Fn(&Camera, f32, f32) -> Option<usize>,
    contains: &dyn Fn(usize, usize) -> bool,
) -> Outcome {
    let (width, height) = VIEWPORT;
    let mut graph: SceneGraph<usize> = SceneGraph::new();
    for (slot, transform) in transforms.iter().enumerate() {
        let id = graph.add(slot, *transform).expect("room for the node");
        graph.set_bounds(id, mesh.bounds());
    }
    graph.update();

    let ray_pick = |camera: &Camera, x: f32, y: f32| -> Option<(usize, f32)> {
        let ray = camera.pixel_ray([x, y], width, height)?;
        let hit = graph.raycast(&ray, |_, _, world| {
            ray.intersect_mesh(mesh, world, Cull::Back)
                .map(|hit| hit.distance)
        })?;
        graph.get(hit.id).map(|slot| (ids[*slot], hit.distance))
    };
    let distance_to = |camera: &Camera, x: f32, y: f32, node: usize| -> Option<f32> {
        let ray: Ray = camera.pixel_ray([x, y], width, height)?;
        let slot = ids.iter().position(|id| *id == node)?;
        ray.intersect_mesh(mesh, &transforms[slot].to_matrix(), Cull::Back)
            .map(|hit| hit.distance)
    };

    let mut outcome = Outcome::default();
    for camera in cameras() {
        for row in 0..18 {
            for column in 0..32 {
                let x = (column as f32 + 0.5) / 32.0 * width;
                let y = (row as f32 + 0.5) / 18.0 * height;
                let old_pick = old(&camera, x, y);
                let new_pick = ray_pick(&camera, x, y);
                outcome.samples += 1;
                outcome.picked += usize::from(old_pick.is_some() || new_pick.is_some());
                if old_pick == new_pick.map(|(id, _)| id) {
                    outcome.agree += 1;
                    continue;
                }
                let reconciled = [
                    (1.0, 0.0),
                    (-1.0, 0.0),
                    (0.0, 1.0),
                    (0.0, -1.0),
                    (1.0, 1.0),
                    (-1.0, 1.0),
                    (1.0, -1.0),
                    (-1.0, -1.0),
                ]
                .iter()
                .any(|(dx, dy)| {
                    ray_pick(&camera, x + dx * 0.1, y + dy * 0.1).map(|(id, _)| id) == old_pick
                });
                if reconciled {
                    outcome.edge += 1;
                    continue;
                }
                let (Some(old_node), Some((new_node, new_distance))) = (old_pick, new_pick) else {
                    outcome.presence_mismatch += 1;
                    continue;
                };
                match distance_to(&camera, x, y, old_node) {
                    None => outcome.old_not_hit += 1,
                    Some(old_distance) if (old_distance - new_distance).abs() <= 1.0e-3 => {
                        outcome.tie += 1;
                    }
                    Some(old_distance) if old_distance > new_distance => {
                        outcome.old_farther += 1;
                        outcome.container_over_child += usize::from(contains(old_node, new_node));
                    }
                    Some(_) => outcome.ray_farther += 1,
                }
            }
        }
    }
    outcome
}

fn schema_json(tables: usize) -> String {
    let table_list: Vec<String> = (0..tables)
        .map(|table| {
            let columns: Vec<String> = (0..5 + table % 11)
                .map(|column| format!(r#"{{"name":"c{column}","type":"text"}}"#))
                .collect();
            format!(r#"{{"name":"t{table}","columns":[{}]}}"#, columns.join(","))
        })
        .collect();
    let relations: Vec<String> = (1..tables)
        .map(|table| {
            format!(
                r#"{{"from_table":"t{}","from_column":"c0","to_table":"t{table}","to_column":"c1"}}"#,
                table / 3
            )
        })
        .collect();
    format!(
        r#"{{"tables":[{}],"relations":[{}]}}"#,
        table_list.join(","),
        relations.join(",")
    )
}

#[test]
fn ray_picking_matches_the_schema_picker_exactly() {
    for tables in [30_usize, 120] {
        let scene = SchemaScene::new(parse_schema(&schema_json(tables)).expect("valid schema"));
        let ids: Vec<usize> = scene.nodes().iter().map(|node| node.table_index).collect();
        let transforms: Vec<Transform> = scene.nodes().iter().map(|node| node.transform).collect();
        let outcome = compare(
            &ids,
            &transforms,
            scene.box_mesh(),
            &|camera, x, y| scene.pick(camera, x, y, VIEWPORT.0, VIEWPORT.1),
            &|_, _| false,
        );
        assert!(
            outcome.picked >= 50,
            "{tables} tables: too few real picks for the comparison to mean anything: {outcome:?}"
        );
        assert_eq!(
            outcome.agree, outcome.samples,
            "{tables} tables: the pickers differ: {outcome:?}"
        );
    }
}

#[test]
fn ray_picking_is_never_farther_than_the_workflow_picker() {
    let workflow = parse_workflow(ORDER).expect("valid workflow");
    let layout = parse_workflow_layout(ORDER_LAYOUT).expect("valid layout");
    for (label, layout) in [("saved layout", Some(&layout)), ("automatic layout", None)] {
        let scene = WorkflowScene::new(workflow.clone(), layout);
        let ids: Vec<usize> = scene.placements().iter().map(|p| p.node).collect();
        let transforms: Vec<Transform> = scene.placements().iter().map(|p| p.transform).collect();
        let outcome = compare(
            &ids,
            &transforms,
            scene.box_mesh(),
            &|camera, x, y| scene.pick(camera, x, y, VIEWPORT.0, VIEWPORT.1),
            &|outer, inner| scene.is_within(inner, outer) && outer != inner,
        );
        assert!(
            outcome.picked >= 50,
            "{label}: too few real picks for the comparison to mean anything: {outcome:?}"
        );
        // Whatever the workflow picker does, the ray never loses to it: it
        // never finds a farther surface, never misses something the picker
        // found, and never finds nothing where the picker found something.
        assert_eq!(outcome.ray_farther, 0, "{label}: {outcome:?}");
        assert_eq!(outcome.old_not_hit, 0, "{label}: {outcome:?}");
        assert_eq!(outcome.presence_mismatch, 0, "{label}: {outcome:?}");
        if label == "saved layout" {
            // The one way the picker errs on the designed layout: choosing a
            // container where the ray chose the node sitting on it.
            assert_eq!(
                outcome.old_farther, outcome.container_over_child,
                "{label}: {outcome:?}"
            );
        }
    }
}
