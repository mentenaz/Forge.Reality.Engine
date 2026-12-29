// SPDX-License-Identifier: GPL-3.0-or-later
//! Turning a scene into instanced geometry: each distinct mesh is stored once,
//! in its own coordinates, and every object that uses it is one small
//! [`Instance`] record. Moving an object rewrites only its record.

use crate::RenderError;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use forge_reality_engine::{Aabb, Material, Mesh, Transform, glam::Quat, glam::Vec3};

/// The largest object number the shader's `f32` selection test keeps exact.
const MAX_OBJECTS: usize = 16_777_216;

/// A triangle corner in mesh coordinates.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) color: [f32; 4],
}

/// One end of an outline edge in mesh coordinates.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct EdgeVertex {
    pub(crate) position: [f32; 3],
}

/// One corner of the quad a mesh's shadow is drawn on.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct ShadowVertex {
    /// Each axis -1 or 1.
    pub(crate) corner: [f32; 2],
    /// Centre and half extents of the mesh's bounds.
    pub(crate) center: [f32; 3],
    pub(crate) half: [f32; 3],
}

/// Corners of each shadow quad: two triangles.
pub(crate) const SHADOW_VERTICES: u32 = 6;

/// Where one object is. The shaders compute
/// `rotate(rotation, position * scale) + translation`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Instance {
    /// Translation, then the object number.
    pub(crate) translation_id: [f32; 4],
    /// Unit quaternion (x, y, z, w).
    pub(crate) rotation: [f32; 4],
    /// Scale, then the material's glow.
    pub(crate) scale: [f32; 4],
    /// What a mesh normal is multiplied by before it is rotated; the fourth
    /// number holds the object's `DIMMED`, `HOVERED` and `MARKED` flags.
    pub(crate) normal_scale: [f32; 4],
    /// The material's opacity, shine, sharpness and metallic.
    pub(crate) material: [f32; 4],
}

/// What a record's flags can say about its object.
pub(crate) const DIMMED: u32 = 1;
pub(crate) const HOVERED: u32 = 2;
pub(crate) const MARKED: u32 = 4;

impl Instance {
    /// Sets or clears one flag; whether that changed anything.
    pub(crate) fn set_flag(&mut self, flag: u32, on: bool) -> bool {
        let flags = self.normal_scale[3] as u32;
        let next = if on { flags | flag } else { flags & !flag };
        self.normal_scale[3] = next as f32;
        next != flags
    }

    pub(crate) fn set_material(&mut self, material: &Material) {
        self.scale[3] = material.glow;
        self.material = [
            material.opacity,
            material.shine,
            material.sharpness,
            material.metallic,
        ];
    }

    /// Takes over what belongs to the object rather than to where it is.
    pub(crate) fn keep_look_of(&mut self, old: &Self) {
        self.scale[3] = old.scale[3];
        self.normal_scale[3] = old.normal_scale[3];
        self.material = old.material;
    }

    pub(crate) fn is_transparent(&self) -> bool {
        self.material[0] < 1.0
    }

    fn new(
        object: usize,
        transform: &Transform,
        bounds: Option<Aabb>,
    ) -> Result<Self, RenderError> {
        let finite = |values: [f32; 3]| values.iter().all(|value| value.is_finite());
        if !(finite(transform.translation) && finite(transform.rotation) && finite(transform.scale))
        {
            return Err(RenderError::InvalidGeometry(
                "Object transform is not finite",
            ));
        }
        // A huge but finite scale or position can still overflow.
        if let Some(bounds) = bounds
            && !bounds
                .corners()
                .iter()
                .all(|corner| finite(transform.transform_point(corner.to_array())))
        {
            return Err(RenderError::InvalidGeometry(
                "Mesh transform produced a non-finite vertex",
            ));
        }
        let [x, y, z] = transform.scale;
        // Normals transform by the cofactors of the scale, which also gets
        // mirrored and flattened objects right without dividing. Only the
        // direction matters, so keep the numbers near one.
        let cofactors = Vec3::new(y * z, x * z, x * y);
        let largest = cofactors.abs().max_element();
        let normal_scale = if largest > 0.0 && largest.is_finite() {
            cofactors / largest
        } else {
            Vec3::ZERO
        };
        let [tx, ty, tz] = transform.translation;
        let mut instance = Self {
            translation_id: [tx, ty, tz, object as f32],
            rotation: transform.rotation_quat().to_array(),
            scale: [x, y, z, 0.0],
            normal_scale: normal_scale.extend(0.0).to_array(),
            material: [0.0; 4],
        };
        instance.set_material(&Material::DEFAULT);
        Ok(instance)
    }
}

/// The objects that share one mesh, drawn with one call.
#[derive(Clone, Debug)]
pub(crate) struct Group {
    pub(crate) vertices: Range<u32>,
    pub(crate) edges: Range<u32>,
    pub(crate) instances: Range<u32>,
    bounds: Option<Aabb>,
}

impl Group {
    /// The bounds of the mesh in its own coordinates.
    pub(crate) fn bounds(&self) -> Option<Aabb> {
        self.bounds
    }
}

/// The level rectangle under a scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Floor {
    /// The bottom of the lowest object.
    pub(crate) height: f32,
    /// The middle (x, z) and half extents of all objects seen from above.
    pub(crate) area: [f32; 4],
}

/// The floor under these objects, or `None` if none of them has bounds.
pub(crate) fn floor_under(groups: &[Group], instances: &[Instance]) -> Option<Floor> {
    let mut low = Vec3::INFINITY;
    let mut high = Vec3::NEG_INFINITY;
    for group in groups {
        let Some(bounds) = group.bounds else {
            continue;
        };
        let records =
            instances.get(group.instances.start as usize..group.instances.end as usize)?;
        for record in records {
            let rotation = Quat::from_array(record.rotation);
            let [x, y, z, _] = record.scale;
            let [tx, ty, tz, _] = record.translation_id;
            let scale = Vec3::new(x, y, z);
            let center = rotation * (bounds.center() * scale) + Vec3::new(tx, ty, tz);
            let own = bounds.half_extents() * scale.abs();
            let half = (rotation * Vec3::new(own.x, 0.0, 0.0)).abs()
                + (rotation * Vec3::new(0.0, own.y, 0.0)).abs()
                + (rotation * Vec3::new(0.0, 0.0, own.z)).abs();
            low = low.min(center - half);
            high = high.max(center + half);
        }
    }
    let middle = (low + high) * 0.5;
    let half = (high - low) * 0.5;
    (low.is_finite() && half.is_finite()).then_some(Floor {
        height: low.y,
        area: [middle.x, middle.z, half.x, half.z],
    })
}

/// A scene ready for upload.
#[derive(Debug)]
pub(crate) struct Prepared {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) edges: Vec<EdgeVertex>,
    /// `SHADOW_VERTICES` for each group, in group order.
    pub(crate) shadows: Vec<ShadowVertex>,
    /// Ordered by group, not by object.
    pub(crate) instances: Vec<Instance>,
    pub(crate) layout: Layout,
}

/// Where each object ended up.
#[derive(Debug, Default)]
pub(crate) struct Layout {
    pub(crate) groups: Vec<Group>,
    /// For each object: its group and its place in the instance list.
    objects: Vec<(usize, u32)>,
}

impl Layout {
    pub(crate) fn object_count(&self) -> usize {
        self.objects.len()
    }

    /// The group and instance slot of an object.
    pub(crate) fn object(&self, index: usize) -> Option<(&Group, u32)> {
        let &(group, slot) = self.objects.get(index)?;
        Some((self.groups.get(group)?, slot))
    }

    /// The record that places object `index` at `transform`, and its slot.
    pub(crate) fn place(
        &self,
        index: usize,
        transform: &Transform,
    ) -> Result<(u32, Instance), RenderError> {
        let (group, slot) = self
            .object(index)
            .ok_or(RenderError::UnknownObject(index))?;
        Ok((slot, Instance::new(index, transform, group.bounds)?))
    }
}

/// A mesh's contents, for finding objects that can share one.
#[derive(PartialEq, Eq, Hash)]
struct MeshKey {
    vertices: Vec<[u32; 3]>,
    faces: Vec<(Vec<usize>, u32)>,
}

impl MeshKey {
    fn new(mesh: &Mesh) -> Self {
        Self {
            vertices: mesh
                .vertices()
                .iter()
                .map(|vertex| vertex.map(f32::to_bits))
                .collect(),
            faces: mesh
                .faces()
                .iter()
                .map(|face| (face.vertices.clone(), face.color))
                .collect(),
        }
    }
}

pub(crate) fn prepare(meshes: &[(&Mesh, &Transform)]) -> Result<Prepared, RenderError> {
    if meshes.len() > MAX_OBJECTS {
        return Err(RenderError::TooLarge(
            "Scene has too many objects for exact shader selection IDs",
        ));
    }
    let mut vertices = Vec::new();
    let mut edges = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    // The same reference is common (one box mesh for thousands of nodes), so
    // it is looked up before the contents are compared.
    let mut by_address: HashMap<*const Mesh, usize> = HashMap::new();
    let mut by_contents: HashMap<MeshKey, usize> = HashMap::new();
    let mut group_of = Vec::with_capacity(meshes.len());
    for &(mesh, _) in meshes {
        let address = std::ptr::from_ref(mesh);
        let group = match by_address.get(&address) {
            Some(&group) => group,
            None => {
                let key = MeshKey::new(mesh);
                let group = match by_contents.get(&key) {
                    Some(&group) => group,
                    None => {
                        groups.push(add_mesh(mesh, &mut vertices, &mut edges)?);
                        by_contents.insert(key, groups.len() - 1);
                        groups.len() - 1
                    }
                };
                by_address.insert(address, group);
                group
            }
        };
        group_of.push(group);
    }

    // Instances of a group must be next to each other.
    let mut counts = vec![0_u32; groups.len()];
    for &group in &group_of {
        counts[group] += 1;
    }
    let mut start = 0;
    for (group, count) in groups.iter_mut().zip(counts) {
        group.instances = start..start;
        start += count;
    }
    let mut instances = vec![Instance::zeroed(); meshes.len()];
    let mut objects = Vec::with_capacity(meshes.len());
    for (index, (&group, &(_, transform))) in group_of.iter().zip(meshes).enumerate() {
        let slot = groups[group].instances.end;
        groups[group].instances.end += 1;
        instances[slot as usize] = Instance::new(index, transform, groups[group].bounds)?;
        objects.push((group, slot));
    }
    let shadows = groups.iter().flat_map(shadow_quad).collect();
    Ok(Prepared {
        vertices,
        edges,
        shadows,
        instances,
        layout: Layout { groups, objects },
    })
}

/// The corners of a mesh's shadow; a mesh without bounds gets an empty one.
fn shadow_quad(group: &Group) -> [ShadowVertex; SHADOW_VERTICES as usize] {
    let (center, half) = group.bounds.map_or((Vec3::ZERO, Vec3::ZERO), |bounds| {
        (bounds.center(), bounds.half_extents())
    });
    [
        [-1.0, -1.0],
        [1.0, -1.0],
        [1.0, 1.0],
        [-1.0, -1.0],
        [1.0, 1.0],
        [-1.0, 1.0],
    ]
    .map(|corner| ShadowVertex {
        corner,
        center: center.to_array(),
        half: half.to_array(),
    })
}

/// Appends a mesh's triangles and outline edges.
fn add_mesh(
    mesh: &Mesh,
    vertices: &mut Vec<Vertex>,
    edges: &mut Vec<EdgeVertex>,
) -> Result<Group, RenderError> {
    let corner = |index: usize| -> Result<[f32; 3], RenderError> {
        let vertex = *mesh
            .vertices()
            .get(index)
            .ok_or(RenderError::InvalidGeometry(
                "Mesh face references a missing vertex",
            ))?;
        if !vertex.iter().all(|coordinate| coordinate.is_finite()) {
            return Err(RenderError::InvalidGeometry("Mesh has a non-finite vertex"));
        }
        Ok(vertex)
    };
    let count = |length: usize| {
        u32::try_from(length).map_err(|_| RenderError::TooLarge("Vertex count exceeds GPU limits"))
    };
    let first_vertex = count(vertices.len())?;
    let first_edge = count(edges.len())?;
    let mut outline = BTreeSet::new();
    for face in mesh.faces() {
        if face.vertices.len() < 3 {
            return Err(RenderError::InvalidGeometry(
                "Mesh face must contain at least three vertices",
            ));
        }
        let color = [
            ((face.color >> 16) & 0xff) as f32 / 255.0,
            ((face.color >> 8) & 0xff) as f32 / 255.0,
            (face.color & 0xff) as f32 / 255.0,
            1.0,
        ];
        for index in 1..face.vertices.len() - 1 {
            let positions = [
                corner(face.vertices[0])?,
                corner(face.vertices[index])?,
                corner(face.vertices[index + 1])?,
            ];
            let [a, b, c] = positions.map(Vec3::from);
            let normal = (b - a)
                .cross(c - a)
                .try_normalize()
                .unwrap_or(Vec3::Z)
                .to_array();
            vertices.extend(positions.map(|position| Vertex {
                position,
                normal,
                color,
            }));
        }
        for index in 0..face.vertices.len() {
            let start = face.vertices[index];
            let end = face.vertices[(index + 1) % face.vertices.len()];
            outline.insert((start.min(end), start.max(end)));
        }
    }
    for (start, end) in outline {
        for index in [start, end] {
            edges.push(EdgeVertex {
                position: corner(index)?,
            });
        }
    }
    Ok(Group {
        vertices: first_vertex..count(vertices.len())?,
        edges: first_edge..count(edges.len())?,
        instances: 0..0,
        bounds: mesh.bounds(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Instance, Prepared, floor_under, prepare};
    use forge_reality_engine::{Mesh, Transform, build_stress_scene, glam::Quat, glam::Vec3};

    fn numbers(seed: u64) -> impl FnMut() -> f32 {
        let mut state = seed;
        move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((state >> 40) as f32 / (1_u64 << 24) as f32) * 2.0 - 1.0
        }
    }

    /// The shaders' `rotate(q, position * scale) + translation`.
    fn place(instance: &Instance, position: [f32; 3]) -> Vec3 {
        let [x, y, z, w] = instance.rotation;
        let [sx, sy, sz, _] = instance.scale;
        let [tx, ty, tz, _] = instance.translation_id;
        Quat::from_xyzw(x, y, z, w) * (Vec3::from(position) * Vec3::new(sx, sy, sz))
            + Vec3::new(tx, ty, tz)
    }

    fn turn_normal(instance: &Instance, normal: [f32; 3]) -> Vec3 {
        let [x, y, z, w] = instance.rotation;
        let [sx, sy, sz, _] = instance.normal_scale;
        (Quat::from_xyzw(x, y, z, w) * (Vec3::from(normal) * Vec3::new(sx, sy, sz))).normalize()
    }

    fn instance_of(prepared: &Prepared, object: usize) -> &Instance {
        let (_, slot) = prepared.layout.object(object).expect("object exists");
        &prepared.instances[slot as usize]
    }

    #[test]
    fn the_floor_lies_under_every_object() {
        let cube = Mesh::cube();
        let low = Transform::new([-3.0, -1.0, 0.0], [0.0; 3], [1.0; 3]);
        let high = Transform::new([4.0, 2.0, 6.0], [0.0; 3], [2.0, 1.0, 1.0]);
        let prepared = prepare(&[(&cube, &low), (&cube, &high)]).expect("meshes");
        let floor = floor_under(&prepared.layout.groups, &prepared.instances).expect("bounds");
        assert_eq!(floor.height, -2.0);
        // From x -4 to 6 and z -1 to 7.
        assert_eq!(floor.area, [1.0, 3.0, 5.0, 4.0]);
        assert_eq!(floor_under(&[], &[]), None);
    }

    #[test]
    fn equal_meshes_are_stored_once() {
        let cube = Mesh::cube();
        let copy = Mesh::cube();
        let pyramid = Mesh::pyramid();
        let at = Transform::default();
        let prepared = prepare(&[(&cube, &at), (&pyramid, &at), (&copy, &at), (&cube, &at)])
            .expect("built-in meshes");
        assert_eq!(prepared.layout.groups.len(), 2);
        assert_eq!(prepared.vertices.len(), (6 * 2 + 2 + 4) * 3);
        assert_eq!(prepared.edges.len(), (12 + 8) * 2);
        assert_eq!(prepared.layout.groups[0].instances, 0..3);
        assert_eq!(prepared.layout.groups[1].instances, 3..4);
        // Every object keeps its own number wherever its record went.
        for object in 0..4 {
            assert_eq!(
                instance_of(&prepared, object).translation_id[3],
                object as f32
            );
        }
    }

    #[test]
    fn the_stress_scene_needs_far_fewer_meshes_than_objects() {
        let scene = build_stress_scene(20).expect("valid workload");
        let meshes: Vec<_> = scene.iter().map(|o| (&o.mesh, &o.transform)).collect();
        let prepared = prepare(&meshes).expect("stress scene");
        assert!(
            prepared.layout.groups.len() <= 36,
            "{}",
            prepared.layout.groups.len()
        );
        let drawn: u32 = prepared
            .layout
            .groups
            .iter()
            .map(|g| g.instances.len() as u32 * g.vertices.len() as u32)
            .sum();
        let faces: usize = scene
            .iter()
            .flat_map(|o| o.mesh.faces())
            .map(|f| (f.vertices.len() - 2) * 3)
            .sum();
        assert_eq!(drawn as usize, faces, "every triangle is still drawn");
    }

    #[test]
    fn instances_place_points_and_normals_as_baking_them_would() {
        let mesh = Mesh::pyramid();
        let mut next = numbers(77);
        for _ in 0..300 {
            let mut three = || [next(), next(), next()];
            // Scales of either sign: mirrored objects included.
            let transform = Transform::new(
                three().map(|v| v * 4.0),
                three().map(|v| v * 3.0),
                three().map(|v| v * 2.0),
            );
            if transform.scale.iter().any(|s| s.abs() < 0.05) {
                continue;
            }
            let prepared = prepare(&[(&mesh, &transform)]).expect("finite");
            let instance = instance_of(&prepared, 0);
            for triangle in prepared.vertices.chunks(3) {
                let baked: Vec<Vec3> = triangle
                    .iter()
                    .map(|v| Vec3::from(transform.transform_point(v.position)))
                    .collect();
                for (vertex, expected) in triangle.iter().zip(&baked) {
                    assert!(place(instance, vertex.position).distance(*expected) < 1.0e-4);
                }
                let expected = (baked[1] - baked[0]).cross(baked[2] - baked[0]).normalize();
                let found = turn_normal(instance, triangle[0].normal);
                assert!(found.distance(expected) < 1.0e-3, "{transform:?}");
            }
        }
    }

    #[test]
    fn placing_an_object_again_touches_only_its_record() {
        let cube = Mesh::cube();
        let pyramid = Mesh::pyramid();
        let at = Transform::default();
        let prepared = prepare(&[(&cube, &at), (&pyramid, &at), (&cube, &at)]).expect("meshes");
        let moved = Transform::new([3.0, 1.0, -2.0], [0.2, 0.0, 0.0], [0.5; 3]);
        let (slot, record) = prepared.layout.place(2, &moved).expect("valid move");
        // The same record a full rebuild would produce, in the same slot.
        let rebuilt = prepare(&[(&cube, &at), (&pyramid, &at), (&cube, &moved)]).expect("meshes");
        assert_eq!(record, *instance_of(&rebuilt, 2));
        assert_eq!(slot, prepared.layout.object(2).expect("object").1);
        for other in [0, 1] {
            assert_eq!(instance_of(&prepared, other), instance_of(&rebuilt, other));
        }
        assert!(prepared.layout.place(3, &moved).is_err());
        let broken = Transform::new([f32::NAN, 0.0, 0.0], [0.0; 3], [1.0; 3]);
        assert!(prepared.layout.place(0, &broken).is_err());
        let overflowing = Transform::new([f32::MAX, 0.0, 0.0], [0.0; 3], [f32::MAX; 3]);
        assert!(prepared.layout.place(0, &overflowing).is_err());
    }
}
