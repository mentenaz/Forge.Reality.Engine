// SPDX-License-Identifier: GPL-3.0-or-later
use std::f32::consts::TAU;

use crate::{Cull, InvalidMeshFace, Mesh, MeshFace, Ray, SceneGraph, Transform};

const WORLD_SCALE: f32 = 5.0;
const SHAPES_HALF: f32 = 10.0;
const COLORS: [u32; 6] = [0x146c91, 0x204c91, 0x542a83, 0x942f72, 0xc34f69, 0x116c78];

/// One object of a stress scene.
#[derive(Clone, Debug)]
pub struct StressSceneObject {
    /// A name for the object.
    pub name: String,
    /// Its shape.
    pub mesh: Mesh,
    /// Where it is.
    pub transform: Transform,
}

/// The objects as a flat scene graph: a node's data is the object's index, its
/// local transform is the object's, and its bounds are the mesh's. An object
/// whose mesh has no bounds (no vertices, or a non-finite one) cannot be hit.
pub fn stress_scene_graph(scene: &[StressSceneObject]) -> SceneGraph<usize> {
    let mut graph = SceneGraph::new();
    for (index, object) in scene.iter().enumerate() {
        if let Ok(id) = graph.add(index, object.transform) {
            graph.set_bounds(id, object.mesh.bounds());
        }
    }
    graph.update();
    graph
}

/// Index of the nearest object `ray` hits. `graph` must be
/// [`stress_scene_graph`] of the same `scene`. Faces count from either side,
/// so imported meshes with unusual winding can still be picked.
pub fn pick_stress_scene(
    graph: &SceneGraph<usize>,
    scene: &[StressSceneObject],
    ray: &Ray,
) -> Option<usize> {
    let hit = graph.raycast(ray, |_, &index, world| {
        ray.intersect_mesh(&scene.get(index)?.mesh, world, Cull::None)
            .map(|hit| hit.distance)
    })?;
    graph.get(hit.id).copied()
}

/// Why a stress scene could not be built.
#[derive(Debug)]
pub enum StressSceneError {
    /// Fewer than two objects along a side.
    GridTooSmall {
        /// The number asked for.
        side_length: usize,
    },
    /// A shape of the scene is not a valid mesh.
    InvalidMesh(InvalidMeshFace),
}

impl std::fmt::Display for StressSceneError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GridTooSmall { side_length } => {
                write!(
                    formatter,
                    "stress scene grid must have at least 2 rows, got {side_length}"
                )
            }
            Self::InvalidMesh(error) => write!(formatter, "invalid stress scene mesh: {error}"),
        }
    }
}

impl std::error::Error for StressSceneError {}

impl From<InvalidMeshFace> for StressSceneError {
    fn from(error: InvalidMeshFace) -> Self {
        Self::InvalidMesh(error)
    }
}

/// A grid of `per_side` by `per_side` mixed shapes, the same every time, for tests and timings.
pub fn build_stress_scene(per_side: usize) -> Result<Vec<StressSceneObject>, StressSceneError> {
    if per_side < 2 {
        return Err(StressSceneError::GridTooSmall {
            side_length: per_side,
        });
    }
    let spacing = SHAPES_HALF * 2.0 / (per_side - 1) as f32;
    let radius = spacing * 0.24;
    let mut scene = Vec::with_capacity(per_side * per_side);
    for row in 0..per_side {
        for column in 0..per_side {
            let kind = (row * 2 + column) % 6;
            let color = row + column * 2;
            let (name, mesh, shape) = match kind {
                0 => ("Cube", Mesh::cube(), [1.0, 1.0, 1.0]),
                1 => ("Pyramid", Mesh::pyramid(), [1.0, 1.2, 1.0]),
                2 => ("Octahedron", octahedron(color)?, [1.2, 1.2, 1.2]),
                3 => ("Hexagonal prism", prism(6, color)?, [1.1, 0.8, 1.1]),
                4 => ("16-sided prism", prism(16, color)?, [1.0, 1.1, 1.0]),
                _ => ("4-sided prism", prism(4, color)?, [1.6, 0.35, 1.1]),
            };
            let scale = shape.map(|axis| axis * radius);
            let lowest = mesh
                .vertices()
                .iter()
                .map(|vertex| vertex[1])
                .fold(f32::INFINITY, f32::min);
            let position = [
                column as f32 * spacing - SHAPES_HALF,
                -lowest * scale[1],
                row as f32 * spacing - SHAPES_HALF,
            ];
            scene.push(StressSceneObject {
                name: format!("{name} ({}, {})", row + 1, column + 1),
                mesh,
                transform: Transform::new(
                    position.map(|axis| axis / WORLD_SCALE),
                    [0.0; 3],
                    scale.map(|axis| axis / WORLD_SCALE),
                ),
            });
        }
    }
    Ok(scene)
}

fn prism(sides: usize, color: usize) -> Result<Mesh, InvalidMeshFace> {
    let mut vertices = Vec::with_capacity(sides * 2);
    for y in [-1.0, 1.0] {
        for index in 0..sides {
            let angle = TAU * (index as f32 + 0.5) / sides as f32;
            vertices.push([angle.cos(), y, angle.sin()]);
        }
    }
    let shade = |index: usize| COLORS[(color + index % 2) % COLORS.len()];
    let mut faces = vec![
        MeshFace::new((0..sides).collect::<Vec<_>>(), shade(0)),
        MeshFace::new((sides..sides * 2).rev().collect::<Vec<_>>(), shade(1)),
    ];
    for index in 0..sides {
        let next = (index + 1) % sides;
        faces.push(MeshFace::new(
            vec![index, sides + index, sides + next, next],
            shade(index),
        ));
    }
    Mesh::new(vertices, faces)
}

fn octahedron(color: usize) -> Result<Mesh, InvalidMeshFace> {
    let vertices = vec![
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let faces = [
        [4, 0, 2],
        [0, 5, 2],
        [5, 1, 2],
        [1, 4, 2],
        [0, 4, 3],
        [5, 0, 3],
        [1, 5, 3],
        [4, 1, 3],
    ]
    .iter()
    .enumerate()
    .map(|(index, face)| MeshFace::new(face.to_vec(), COLORS[(color + index % 3) % COLORS.len()]))
    .collect();
    Mesh::new(vertices, faces)
}

#[cfg(test)]
mod tests {
    use super::{
        StressSceneError, StressSceneObject, build_stress_scene, pick_stress_scene,
        stress_scene_graph,
    };
    use crate::glam::Vec3;
    use crate::{Aabb, Camera, Cull, Mesh, MeshFace, Transform};

    #[test]
    fn the_scene_graph_holds_every_object_with_its_box() {
        let scene = build_stress_scene(10).expect("builds");
        let graph = stress_scene_graph(&scene);
        assert_eq!(graph.len(), scene.len());
        for (id, &index) in graph.iter() {
            let object = &scene[index];
            // Stress objects are not rotated, so the box is exactly tight.
            let tight = Aabb::from_points(
                object
                    .mesh
                    .vertices()
                    .iter()
                    .map(|v| Vec3::from(object.transform.transform_point(*v))),
            )
            .expect("vertices");
            let world = graph.world_bounds(id).expect("bounds");
            assert!(
                (world.min() - tight.min()).length() < 1.0e-5,
                "{}",
                object.name
            );
            assert!(
                (world.max() - tight.max()).length() < 1.0e-5,
                "{}",
                object.name
            );
        }
    }

    #[test]
    fn picking_through_the_graph_matches_testing_every_object() {
        let (width, height) = (800.0, 600.0);
        for per_side in [5, 10] {
            let scene = build_stress_scene(per_side).expect("builds");
            let graph = stress_scene_graph(&scene);
            let mut hits = 0;
            for camera in [Camera::front(), Camera::top(), Camera::isometric()] {
                for row in 0..30 {
                    for column in 0..40 {
                        let pixel = [column as f32 * 20.0 + 7.0, row as f32 * 20.0 + 9.0];
                        let ray = camera.pixel_ray(pixel, width, height).expect("pixel");
                        let every = scene
                            .iter()
                            .enumerate()
                            .filter_map(|(index, object)| {
                                let world = object.transform.to_matrix();
                                ray.intersect_mesh(&object.mesh, &world, Cull::None)
                                    .map(|hit| (index, hit.distance))
                            })
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                            .map(|(index, _)| index);
                        assert_eq!(pick_stress_scene(&graph, &scene, &ray), every, "{pixel:?}");
                        hits += usize::from(every.is_some());
                    }
                }
            }
            assert!(hits > 100, "only {hits} pixels hit anything");
        }
    }

    #[test]
    fn a_face_seen_from_behind_can_still_be_picked() {
        let corners = vec![
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ];
        // Wound so that the front faces away from the front camera.
        let mesh = Mesh::new(corners, vec![MeshFace::new(vec![0, 3, 2, 1], 0)]).expect("quad");
        let scene = [StressSceneObject {
            name: "sheet".to_owned(),
            mesh,
            transform: Transform::default(),
        }];
        let ray = Camera::front()
            .pixel_ray([400.0, 300.0], 800.0, 600.0)
            .expect("centre pixel");
        assert_eq!(
            pick_stress_scene(&stress_scene_graph(&scene), &scene, &ray),
            Some(0)
        );
    }

    #[test]
    fn builds_fixed_stress_workloads() {
        for (per_side, expected_objects) in [(5, 25), (10, 100), (20, 400)] {
            let scene = build_stress_scene(per_side).expect("fixed stress scene should build");

            assert_eq!(scene.len(), expected_objects);
            assert!(scene.iter().all(|object| !object.mesh.faces().is_empty()));
            let names = scene
                .iter()
                .map(|object| object.name.as_str())
                .collect::<std::collections::HashSet<_>>();
            assert_eq!(names.len(), expected_objects);
        }
    }

    #[test]
    fn names_stress_scene_objects_by_shape_and_grid_position() {
        let scene = build_stress_scene(2).expect("minimum stress scene should build");

        assert_eq!(scene[0].name, "Cube (1, 1)");
        assert_eq!(scene[1].name, "Pyramid (1, 2)");
        assert_eq!(scene[2].name, "Octahedron (2, 1)");
        assert_eq!(scene[3].name, "Hexagonal prism (2, 2)");
    }

    #[test]
    fn rejects_grid_sizes_that_cannot_be_spaced() {
        assert!(matches!(
            build_stress_scene(1),
            Err(StressSceneError::GridTooSmall { side_length: 1 })
        ));
    }
}
