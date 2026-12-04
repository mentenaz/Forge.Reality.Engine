// SPDX-License-Identifier: GPL-3.0-or-later
//! Turning meshes into vertex lists.

use std::collections::BTreeSet;

use anyhow::{Context as _, ensure};
use bytemuck::{Pod, Zeroable};
use forge_reality_engine::{Mesh, Transform};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) color: [f32; 4],
    pub(crate) object_id: f32,
}

pub(crate) fn make_world_vertices(meshes: &[(&Mesh, &Transform)]) -> anyhow::Result<Vec<Vertex>> {
    let mut vertices = Vec::new();
    for (object_index, (mesh, transform)) in meshes.iter().enumerate() {
        ensure!(
            object_index <= 16_777_216,
            "Scene has too many objects for exact shader selection IDs"
        );
        for face in mesh.faces() {
            ensure!(
                face.vertices.len() >= 3,
                "Mesh face must contain at least three vertices"
            );
            let first_index = *face.vertices.first().context("Mesh face has no vertices")?;
            for index in 1..face.vertices.len() - 1 {
                let triangle_indices =
                    [first_index, face.vertices[index], face.vertices[index + 1]];
                let positions = triangle_indices
                    .map(|vertex_index| {
                        mesh.vertices()
                            .get(vertex_index)
                            .copied()
                            .map(|vertex| transform.transform_point(vertex))
                            .context("Mesh face references a missing vertex")
                    })
                    .into_iter()
                    .collect::<anyhow::Result<Vec<_>>>()?;
                let first = *positions.first().context("Triangle has no vertices")?;
                let second = *positions.get(1).context("Triangle is missing a vertex")?;
                let third = *positions.get(2).context("Triangle is missing a vertex")?;
                let normal = normalize(cross(subtract(second, first), subtract(third, first)));
                ensure!(
                    normal.iter().all(|coordinate| coordinate.is_finite()),
                    "Mesh face produced a non-finite normal"
                );
                for (vertex_index, position) in triangle_indices.into_iter().zip(positions) {
                    let vertex = *mesh
                        .vertices()
                        .get(vertex_index)
                        .context("Mesh face references a missing vertex")?;
                    ensure!(
                        vertex.iter().all(|coordinate| coordinate.is_finite())
                            && position.iter().all(|coordinate| coordinate.is_finite()),
                        "Mesh transform produced a non-finite vertex"
                    );
                    vertices.push(Vertex {
                        position,
                        normal,
                        color: [
                            ((face.color >> 16) & 0xff) as f32 / 255.0,
                            ((face.color >> 8) & 0xff) as f32 / 255.0,
                            (face.color & 0xff) as f32 / 255.0,
                            1.0,
                        ],
                        object_id: object_index as f32,
                    });
                }
            }
        }
    }
    Ok(vertices)
}

pub(crate) fn make_outline_vertices(meshes: &[(&Mesh, &Transform)]) -> anyhow::Result<Vec<Vertex>> {
    let mut vertices = Vec::new();
    for (object_index, (mesh, transform)) in meshes.iter().enumerate() {
        ensure!(
            object_index <= 16_777_216,
            "Scene has too many objects for exact shader selection IDs"
        );
        let mut edges = BTreeSet::new();
        for face in mesh.faces() {
            ensure!(
                face.vertices.len() >= 3,
                "Mesh face must contain at least three vertices"
            );
            for index in 0..face.vertices.len() {
                let start = *face
                    .vertices
                    .get(index)
                    .context("Mesh face references a missing edge vertex")?;
                let end = *face
                    .vertices
                    .get((index + 1) % face.vertices.len())
                    .context("Mesh face references a missing edge vertex")?;
                ensure!(
                    start < mesh.vertices().len() && end < mesh.vertices().len(),
                    "Mesh face references a missing edge vertex"
                );
                edges.insert((start.min(end), start.max(end)));
            }
        }
        for (start, end) in edges {
            for vertex_index in [start, end] {
                let position = transform.transform_point(
                    *mesh
                        .vertices()
                        .get(vertex_index)
                        .context("Mesh edge references a missing vertex")?,
                );
                ensure!(
                    position.iter().all(|coordinate| coordinate.is_finite()),
                    "Mesh transform produced a non-finite outline vertex"
                );
                vertices.push(Vertex {
                    position,
                    normal: [0.0, 0.0, 1.0],
                    color: [1.0, 0.78, 0.12, 1.0],
                    object_id: object_index as f32,
                });
            }
        }
    }
    Ok(vertices)
}

pub(crate) fn subtract(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

pub(crate) fn cross(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

pub(crate) fn normalize(vector: [f32; 3]) -> [f32; 3] {
    let length = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
    if length.is_finite() && length > f32::EPSILON {
        [vector[0] / length, vector[1] / length, vector[2] / length]
    } else {
        [0.0, 0.0, 1.0]
    }
}
