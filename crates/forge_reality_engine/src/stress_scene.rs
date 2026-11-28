// SPDX-License-Identifier: GPL-3.0-or-later
use std::f32::consts::TAU;

use crate::{InvalidMeshFace, Mesh, MeshFace, Transform};

const WORLD_SCALE: f32 = 5.0;
const SHAPES_HALF: f32 = 10.0;
const COLORS: [u32; 6] = [0x146c91, 0x204c91, 0x542a83, 0x942f72, 0xc34f69, 0x116c78];

#[derive(Clone, Debug)]
pub struct StressSceneObject {
    pub name: String,
    pub mesh: Mesh,
    pub transform: Transform,
}

#[derive(Debug)]
pub enum StressSceneError {
    GridTooSmall { side_length: usize },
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
    use super::{StressSceneError, build_stress_scene};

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
