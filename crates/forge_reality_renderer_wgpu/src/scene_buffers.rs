// SPDX-License-Identifier: GPL-3.0-or-later
//! A scene on the GPU: shared mesh geometry plus one record per object.

use crate::RenderError;
use forge_reality_engine::{
    Aabb, Material, Mesh, Transform,
    glam::{Quat, Vec3},
};
use wgpu::util::DeviceExt as _;

use std::collections::BTreeSet;
use std::sync::OnceLock;

use crate::geometry::{Floor, Instance, Layout, SHADOW_VERTICES, floor_under, prepare};

pub(crate) struct SceneBuffers {
    vertices: Option<wgpu::Buffer>,
    edges: Option<wgpu::Buffer>,
    instances: Option<wgpu::Buffer>,
    shadows: Option<wgpu::Buffer>,
    /// The records in the instance buffer, kept to change parts of them.
    records: Vec<Instance>,
    layout: Layout,
    /// The objects that anything shows through.
    transparent: BTreeSet<usize>,
    /// Worked out when first asked for, and again after an object moves.
    floor: OnceLock<Option<Floor>>,
}

impl SceneBuffers {
    pub(crate) fn new(
        device: &wgpu::Device,
        meshes: &[(&Mesh, &Transform)],
    ) -> Result<Self, RenderError> {
        let prepared = prepare(meshes)?;
        let buffer = |label, contents: &[u8], usage| -> Result<Option<wgpu::Buffer>, RenderError> {
            if contents.len() as u64 > device.limits().max_buffer_size {
                return Err(RenderError::TooLarge(
                    "Scene buffer exceeds the GPU's maximum buffer size",
                ));
            }
            Ok((!contents.is_empty()).then(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage,
                })
            }))
        };
        Ok(Self {
            vertices: buffer(
                "forge_reality_mesh_vertices",
                bytemuck::cast_slice(&prepared.vertices),
                wgpu::BufferUsages::VERTEX,
            )?,
            edges: buffer(
                "forge_reality_mesh_edges",
                bytemuck::cast_slice(&prepared.edges),
                wgpu::BufferUsages::VERTEX,
            )?,
            instances: buffer(
                "forge_reality_instances",
                bytemuck::cast_slice(&prepared.instances),
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            )?,
            shadows: buffer(
                "forge_reality_shadow_quads",
                bytemuck::cast_slice(&prepared.shadows),
                wgpu::BufferUsages::VERTEX,
            )?,
            records: prepared.instances,
            layout: prepared.layout,
            transparent: BTreeSet::new(),
            floor: OnceLock::new(),
        })
    }

    pub(crate) fn object_count(&self) -> usize {
        self.layout.object_count()
    }

    pub(crate) fn has_faces(&self) -> bool {
        self.vertices.is_some()
    }

    /// Distinct meshes, which is also the number of face draw calls.
    pub(crate) fn mesh_count(&self) -> usize {
        self.layout.groups.len()
    }

    /// Rewrites one object's record. Takes effect with the next submission.
    pub(crate) fn set_transform(
        &mut self,
        queue: &wgpu::Queue,
        object: usize,
        transform: &Transform,
    ) -> Result<(), RenderError> {
        let (slot, mut instance) = self.layout.place(object, transform)?;
        // Moving an object does not undim it or change its material.
        if let Some(record) = self.records.get_mut(slot as usize) {
            instance.keep_look_of(record);
            *record = instance;
        }
        self.floor = OnceLock::new();
        let buffer = self
            .instances
            .as_ref()
            .ok_or(RenderError::Internal("The scene has no objects"))?;
        let offset = u64::from(slot) * std::mem::size_of::<Instance>() as u64;
        queue.write_buffer(buffer, offset, bytemuck::bytes_of(&instance));
        Ok(())
    }

    /// Changes what one object's surface is like.
    pub(crate) fn set_material(
        &mut self,
        queue: &wgpu::Queue,
        object: usize,
        material: &Material,
    ) -> Result<(), RenderError> {
        let unknown = RenderError::UnknownObject(object);
        let (_, slot) = self.layout.object(object).ok_or(unknown)?;
        let (Some(record), Some(buffer)) = (self.records.get_mut(slot as usize), &self.instances)
        else {
            return Err(RenderError::Internal("The scene has no objects"));
        };
        record.set_material(material);
        if record.is_transparent() {
            self.transparent.insert(object);
        } else {
            self.transparent.remove(&object);
        }
        let offset = u64::from(slot) * std::mem::size_of::<Instance>() as u64;
        queue.write_buffer(buffer, offset, bytemuck::bytes_of(record));
        Ok(())
    }

    /// Draws the transparent objects from the farthest to the nearest, each
    /// one's far side before its near side, so that what is behind shows
    /// through what is in front. `view` turns the world as the camera sees it.
    /// The camera must already be bound.
    ///
    /// Objects are ordered by their centres, so two that pass through each
    /// other, or one inside another, can come out in the wrong order.
    pub(crate) fn draw_transparent(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: Quat,
        far_side: &wgpu::RenderPipeline,
        near_side: &wgpu::RenderPipeline,
    ) {
        let (Some(vertices), Some(instances)) = (&self.vertices, &self.instances) else {
            return;
        };
        let mut order: Vec<_> = self
            .transparent
            .iter()
            .filter_map(|&object| {
                let (group, slot) = self.layout.object(object)?;
                let record = self.records.get(slot as usize)?;
                let center = center_of(record, group.bounds()?);
                Some(((view * center).z, group, slot, record))
            })
            .collect();
        if order.is_empty() {
            return;
        }
        // The camera looks down -z, so the smallest is the farthest.
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));
        for (_, group, slot, record) in order {
            // A mirrored object has its faces wound the other way round.
            let [x, y, z, _] = record.scale;
            let sides = if x * y * z < 0.0 {
                [near_side, far_side]
            } else {
                [far_side, near_side]
            };
            for side in sides {
                pass.set_pipeline(side);
                pass.draw(group.vertices.clone(), slot..slot + 1);
            }
        }
    }

    /// Gives the flag to exactly the objects `on` names, uploading only what
    /// that changes.
    pub(crate) fn set_flag(&mut self, queue: &wgpu::Queue, flag: u32, on: impl Fn(usize) -> bool) {
        /// Past this many changes one upload is cheaper than many small ones.
        const SINGLY: usize = 64;
        let mut changed = Vec::new();
        for object in 0..self.layout.object_count() {
            let Some((_, slot)) = self.layout.object(object) else {
                continue;
            };
            if let Some(record) = self.records.get_mut(slot as usize)
                && record.set_flag(flag, on(object))
            {
                changed.push(slot as usize);
            }
        }
        let Some(buffer) = &self.instances else {
            return;
        };
        if changed.len() > SINGLY {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&self.records));
            return;
        }
        for slot in changed {
            let offset = (slot * std::mem::size_of::<Instance>()) as u64;
            queue.write_buffer(buffer, offset, bytemuck::bytes_of(&self.records[slot]));
        }
    }

    /// Where the floor under the scene is.
    pub(crate) fn floor(&self) -> Option<Floor> {
        *self
            .floor
            .get_or_init(|| floor_under(&self.layout.groups, &self.records))
    }

    /// Draws every face. The pipeline and camera must already be bound.
    pub(crate) fn draw_faces(&self, pass: &mut wgpu::RenderPass<'_>) {
        let (Some(vertices), Some(instances)) = (&self.vertices, &self.instances) else {
            return;
        };
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));
        for group in &self.layout.groups {
            if !group.vertices.is_empty() {
                pass.draw(group.vertices.clone(), group.instances.clone());
            }
        }
    }

    /// Draws every object's shadow. The pipeline and camera must already be
    /// bound.
    pub(crate) fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>) {
        let (Some(shadows), Some(instances)) = (&self.shadows, &self.instances) else {
            return;
        };
        pass.set_vertex_buffer(0, shadows.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));
        for (first, group) in (0..)
            .step_by(SHADOW_VERTICES as usize)
            .zip(&self.layout.groups)
        {
            pass.draw(first..first + SHADOW_VERTICES, group.instances.clone());
        }
    }

    /// Draws every object's edges. The pipeline and camera must already be
    /// bound.
    pub(crate) fn draw_edges(&self, pass: &mut wgpu::RenderPass<'_>) {
        let (Some(edges), Some(instances)) = (&self.edges, &self.instances) else {
            return;
        };
        pass.set_vertex_buffer(0, edges.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));
        for group in &self.layout.groups {
            if !group.edges.is_empty() {
                pass.draw(group.edges.clone(), group.instances.clone());
            }
        }
    }

    /// Whether `draw_outline` would draw anything for `object`.
    pub(crate) fn has_outline(&self, object: usize) -> bool {
        self.edges.is_some()
            && self
                .layout
                .object(object)
                .is_some_and(|(group, _)| !group.edges.is_empty())
    }

    /// Draws one object's edges. The pipeline and camera must already be bound.
    pub(crate) fn draw_outline(&self, pass: &mut wgpu::RenderPass<'_>, object: usize) {
        let (Some(edges), Some(instances)) = (&self.edges, &self.instances) else {
            return;
        };
        if let Some((group, slot)) = self.layout.object(object) {
            pass.set_vertex_buffer(0, edges.slice(..));
            pass.set_vertex_buffer(1, instances.slice(..));
            pass.draw(group.edges.clone(), slot..slot + 1);
        }
    }
}

/// The middle of an object's mesh, where the object is.
fn center_of(record: &Instance, bounds: Aabb) -> Vec3 {
    let [x, y, z, _] = record.scale;
    let [tx, ty, tz, _] = record.translation_id;
    Quat::from_array(record.rotation) * (bounds.center() * Vec3::new(x, y, z))
        + Vec3::new(tx, ty, tz)
}
