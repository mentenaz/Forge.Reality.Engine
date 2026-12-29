// SPDX-License-Identifier: GPL-3.0-or-later
//! Rays and ray casting: "what does this line hit, and how far away?"
//!
//! A [`Ray`] starts at a point and runs forever in one direction. Every
//! `intersect_*` method returns the *distance along the ray* to the first
//! hit (in world units, because the direction has length one), or `None` for
//! a miss. A ray that starts inside a box or sphere hits it at distance 0.
//!
//! Picking works in two steps. A cheap test against an object's bounds
//! ([`Ray::intersect_aabb`], [`Ray::intersect_sphere`]) throws out most
//! objects; the survivors get the exact test against their triangles
//! ([`Ray::intersect_mesh`]). `SceneGraph::raycast` does exactly that over a
//! whole scene, and `Camera::pixel_ray` makes the ray for a screen pixel.

use glam::{Mat4, Vec3};

use crate::Mesh;
use crate::bounds::{Aabb, BoundingSphere};

/// Whether triangles seen from behind count as hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cull {
    /// Both sides count.
    None,
    /// Triangles whose counter-clockwise side faces away from the ray are
    /// skipped, matching how the renderers draw (a mesh's front faces are
    /// counter-clockwise seen from outside).
    Back,
}

/// A ray: an origin and a unit direction. Always finite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    origin: Vec3,
    direction: Vec3,
}

/// The first triangle of a mesh that a ray hits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshHit {
    /// Distance along the ray (world units).
    pub distance: f32,
    /// Index of the mesh face that was hit.
    pub face: usize,
}

impl Ray {
    /// A ray from `origin` toward `direction`. `None` if either is not
    /// finite or the direction is (nearly) zero. The direction is normalised.
    pub fn new(origin: Vec3, direction: Vec3) -> Option<Self> {
        if !origin.is_finite() || !direction.is_finite() {
            return None;
        }
        let direction = direction.try_normalize()?;
        Some(Self { origin, direction })
    }

    /// A ray from one point through another; `None` if they coincide.
    pub fn from_points(from: Vec3, to: Vec3) -> Option<Self> {
        Self::new(from, to - from)
    }

    /// Where the ray starts.
    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    /// The unit direction.
    pub fn direction(&self) -> Vec3 {
        self.direction
    }

    /// The point `distance` along the ray.
    pub fn at(&self, distance: f32) -> Vec3 {
        self.origin + self.direction * distance
    }

    /// Distance to where the ray enters the box (0 if it starts inside);
    /// `None` if it misses.
    pub fn intersect_aabb(&self, bounds: &Aabb) -> Option<f32> {
        // Slab method: the ray is inside the box while it is inside all
        // three pairs of parallel planes at once.
        let (mut entry, mut exit) = (0.0_f32, f32::INFINITY);
        for axis in 0..3 {
            let (origin, direction) = (self.origin[axis], self.direction[axis]);
            let (low, high) = (bounds.min()[axis], bounds.max()[axis]);
            if direction.abs() < 1.0e-12 {
                // Parallel to these planes: it never crosses them, so it
                // must already be between them. (Dividing by ~0 would give
                // the same answer, but only because `f32::min`/`max` ignore
                // the NaN from `0 * infinity`; this says it outright.)
                if origin < low || origin > high {
                    return None;
                }
                continue;
            }
            let inverse = 1.0 / direction;
            let (mut near, mut far) = ((low - origin) * inverse, (high - origin) * inverse);
            if near > far {
                std::mem::swap(&mut near, &mut far);
            }
            entry = entry.max(near);
            exit = exit.min(far);
            if entry > exit {
                return None;
            }
        }
        Some(entry)
    }

    /// Distance to where the ray enters the sphere (0 if it starts inside);
    /// `None` if it misses.
    pub fn intersect_sphere(&self, sphere: &BoundingSphere) -> Option<f32> {
        let to_center = sphere.center() - self.origin;
        let along = to_center.dot(self.direction);
        let radius_squared = sphere.radius() * sphere.radius();
        let center_distance_squared = to_center.length_squared();
        if center_distance_squared <= radius_squared {
            return Some(0.0);
        }
        if along < 0.0 {
            return None; // outside, and pointing away
        }
        let miss_squared = center_distance_squared - along * along;
        if miss_squared > radius_squared {
            return None;
        }
        Some(along - (radius_squared - miss_squared).sqrt())
    }

    /// Distance to the triangle `a, b, c` (counter-clockwise seen from its
    /// front); `None` for a miss, a ray parallel to it, or (with
    /// [`Cull::Back`]) a hit from behind.
    pub fn intersect_triangle(&self, a: Vec3, b: Vec3, c: Vec3, cull: Cull) -> Option<f32> {
        triangle_distance(self.origin, self.direction, a, b, c, cull)
    }

    /// The first face of `mesh` the ray hits when the mesh is placed in the
    /// world by `world`. Polygon faces are split into triangles. `None` for
    /// a miss or a matrix that cannot be inverted.
    ///
    /// With [`Cull::Back`] this agrees with what is drawn: a mirrored mesh
    /// (a matrix with negative determinant) shows its faces inside-out, so
    /// from outside it is the far inner faces that count.
    pub fn intersect_mesh(&self, mesh: &Mesh, world: &Mat4, cull: Cull) -> Option<MeshHit> {
        let determinant = world.determinant();
        if !determinant.is_finite() || determinant.abs() < 1.0e-20 {
            return None;
        }
        // Test in the mesh's own space. The ray's parameter is preserved by
        // an affine map, so a distance found there (with the direction left
        // unnormalised) is the world distance.
        let inverse = world.inverse();
        let origin = inverse.transform_point3(self.origin);
        let direction = inverse.transform_vector3(self.direction);
        let mirrored = determinant < 0.0;
        let vertices = mesh.vertices();
        let mut best: Option<MeshHit> = None;
        for (face_index, face) in mesh.faces().iter().enumerate() {
            let corners = &face.vertices;
            let Some(&first) = corners.first() else {
                continue;
            };
            let first = Vec3::from(vertices[first]);
            for pair in corners.windows(2).skip(1) {
                let mut second = Vec3::from(vertices[pair[0]]);
                let mut third = Vec3::from(vertices[pair[1]]);
                if mirrored {
                    std::mem::swap(&mut second, &mut third);
                }
                if let Some(distance) =
                    triangle_distance(origin, direction, first, second, third, cull)
                    && best.is_none_or(|hit| distance < hit.distance)
                {
                    best = Some(MeshHit {
                        distance,
                        face: face_index,
                    });
                }
            }
        }
        best
    }
}

/// How far outside a triangle's edge (as a fraction of the triangle) a ray may
/// land and still count as inside. A ray aimed exactly at an edge two
/// triangles share, such as the diagonal of a quad face, is on the edge of
/// both; rounding could reject it from both and let the ray slip through the
/// crack. This is far below a pixel (1e-5 of a triangle that spans a whole
/// 1000-pixel screen is 0.01 px).
const EDGE_TOLERANCE: f32 = 1.0e-5;

/// Moller-Trumbore. The direction need not have length one; the distance is
/// in units of that direction.
fn triangle_distance(
    origin: Vec3,
    direction: Vec3,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    cull: Cull,
) -> Option<f32> {
    let (edge1, edge2) = (b - a, c - a);
    let pvec = direction.cross(edge2);
    let determinant = edge1.dot(pvec);
    // Positive when the front (counter-clockwise) side faces the ray.
    let facing_away = determinant < 0.0;
    if determinant.abs() < 1.0e-12 || (cull == Cull::Back && facing_away) {
        return None;
    }
    let inverse = 1.0 / determinant;
    let from_a = origin - a;
    let u = from_a.dot(pvec) * inverse;
    if !(-EDGE_TOLERANCE..=1.0 + EDGE_TOLERANCE).contains(&u) {
        return None;
    }
    let qvec = from_a.cross(edge1);
    let v = direction.dot(qvec) * inverse;
    if v < -EDGE_TOLERANCE || u + v > 1.0 + EDGE_TOLERANCE {
        return None;
    }
    let distance = edge2.dot(qvec) * inverse;
    (distance >= 0.0).then_some(distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(seed: u64) -> impl FnMut() -> f32 {
        let mut state = seed;
        move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((state >> 40) as f32 / (1_u64 << 24) as f32) * 2.0 - 1.0
        }
    }

    fn ray(origin: [f32; 3], direction: [f32; 3]) -> Ray {
        Ray::new(Vec3::from(origin), Vec3::from(direction)).expect("a valid ray")
    }

    fn unit_box() -> Aabb {
        Aabb::new(Vec3::splat(-1.0), Vec3::splat(1.0)).expect("valid")
    }

    // ---- Ray

    #[test]
    fn a_ray_has_a_unit_direction_and_rejects_bad_input() {
        let r = ray([1.0, 2.0, 3.0], [0.0, 0.0, 5.0]);
        assert_eq!(r.direction(), Vec3::Z);
        assert_eq!(r.at(2.0), Vec3::new(1.0, 2.0, 5.0));
        assert!(Ray::new(Vec3::ZERO, Vec3::ZERO).is_none());
        assert!(Ray::new(Vec3::ZERO, Vec3::new(f32::NAN, 0.0, 1.0)).is_none());
        assert!(Ray::new(Vec3::new(f32::INFINITY, 0.0, 0.0), Vec3::Z).is_none());
        assert!(Ray::from_points(Vec3::ONE, Vec3::ONE).is_none());
        let through = Ray::from_points(Vec3::ZERO, Vec3::new(0.0, 4.0, 0.0)).expect("distinct");
        assert_eq!(through.direction(), Vec3::Y);
    }

    // ---- boxes

    #[test]
    fn a_ray_hits_a_box_where_it_enters() {
        let bounds = unit_box();
        assert_eq!(
            ray([0.0, 0.0, -5.0], [0.0, 0.0, 1.0]).intersect_aabb(&bounds),
            Some(4.0)
        );
        assert_eq!(
            ray([-5.0, 0.5, 0.5], [1.0, 0.0, 0.0]).intersect_aabb(&bounds),
            Some(4.0)
        );
        // Diagonal: enters through the corner region at the right distance.
        let hit = ray([-3.0, -3.0, -3.0], [1.0, 1.0, 1.0])
            .intersect_aabb(&bounds)
            .expect("hits the corner");
        assert!((hit - 2.0 * 3.0_f32.sqrt()).abs() < 1.0e-4, "{hit}");
    }

    #[test]
    fn a_ray_starting_inside_hits_at_distance_zero() {
        assert_eq!(
            ray([0.0, 0.2, 0.0], [0.3, 1.0, 0.1]).intersect_aabb(&unit_box()),
            Some(0.0)
        );
        // On the surface counts as inside.
        assert_eq!(
            ray([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]).intersect_aabb(&unit_box()),
            Some(0.0)
        );
    }

    #[test]
    fn misses_pointing_away_and_beside_are_misses() {
        let bounds = unit_box();
        assert_eq!(
            ray([0.0, 0.0, -5.0], [0.0, 0.0, -1.0]).intersect_aabb(&bounds),
            None
        );
        assert_eq!(
            ray([3.0, 0.0, -5.0], [0.0, 0.0, 1.0]).intersect_aabb(&bounds),
            None
        );
        assert_eq!(
            ray([0.0, 1.5, -5.0], [0.0, 0.0, 1.0]).intersect_aabb(&bounds),
            None
        );
        // Aimed just past a corner.
        assert_eq!(
            ray([-3.0, 0.0, 0.0], [1.0, 0.7, 0.0]).intersect_aabb(&bounds),
            None
        );
    }

    #[test]
    fn rays_parallel_to_a_face_are_handled_without_nan_trouble() {
        let bounds = unit_box();
        // Parallel to x and z, between the y planes: passes through.
        assert_eq!(
            ray([-4.0, 0.0, 0.0], [1.0, 0.0, 0.0]).intersect_aabb(&bounds),
            Some(3.0)
        );
        // Parallel and exactly on a face plane: grazes, counts as a hit.
        assert_eq!(
            ray([-4.0, 1.0, 0.0], [1.0, 0.0, 0.0]).intersect_aabb(&bounds),
            Some(3.0)
        );
        // Parallel and outside the slab: miss.
        assert_eq!(
            ray([-4.0, 1.001, 0.0], [1.0, 0.0, 0.0]).intersect_aabb(&bounds),
            None
        );
        // A flat box (zero thickness) is still hit head-on.
        let sheet = Aabb::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)).expect("valid");
        assert_eq!(
            ray([0.0, 0.0, -2.0], [0.0, 0.0, 1.0]).intersect_aabb(&sheet),
            Some(2.0)
        );
    }

    #[test]
    fn rays_aimed_inside_a_box_always_hit_it_first_at_the_surface() {
        let mut next = numbers(5);
        let bounds =
            Aabb::new(Vec3::new(-1.0, -2.0, -0.5), Vec3::new(3.0, 1.0, 2.5)).expect("valid");
        for _ in 0..2000 {
            let target =
                bounds.center() + bounds.half_extents() * Vec3::new(next(), next(), next());
            let origin = Vec3::new(next(), next(), next()) * 12.0;
            let Some(r) = Ray::from_points(origin, target) else {
                continue;
            };
            let entry = r.intersect_aabb(&bounds).expect("aimed inside, must hit");
            assert!(
                entry <= origin.distance(target) + 1.0e-3,
                "entered after the target"
            );
            // The entry point is on the box, and just before it is outside
            // (unless the ray started inside).
            let on_box = r.at(entry);
            assert!(bounds.closest_point(on_box).distance(on_box) < 1.0e-3);
            if entry > 1.0e-3 {
                let before = r.at(entry - 1.0e-2);
                assert!(
                    !bounds.contains_point(before)
                        || bounds.closest_point(before).distance(before) < 1.0e-3
                );
            }
        }
    }

    // ---- spheres

    #[test]
    fn a_ray_hits_a_sphere_on_its_near_side() {
        let sphere = BoundingSphere::new(Vec3::new(0.0, 0.0, 10.0), 2.0).expect("valid");
        assert_eq!(
            ray([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]).intersect_sphere(&sphere),
            Some(8.0)
        );
        // Tangent just touches.
        let tangent = ray([2.0, 0.0, 0.0], [0.0, 0.0, 1.0])
            .intersect_sphere(&sphere)
            .expect("tangent");
        assert!((tangent - 10.0).abs() < 1.0e-3);
        assert_eq!(
            ray([2.1, 0.0, 0.0], [0.0, 0.0, 1.0]).intersect_sphere(&sphere),
            None
        );
        assert_eq!(
            ray([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]).intersect_sphere(&sphere),
            None
        );
        assert_eq!(
            ray([0.0, 0.0, 9.0], [1.0, 0.0, 0.0]).intersect_sphere(&sphere),
            Some(0.0)
        );
    }

    #[test]
    fn sphere_hits_land_on_the_surface() {
        let mut next = numbers(9);
        let sphere = BoundingSphere::new(Vec3::new(1.0, -2.0, 3.0), 1.7).expect("valid");
        for _ in 0..1000 {
            let target = sphere.center() + Vec3::new(next(), next(), next()) * 1.2;
            let origin = Vec3::new(next(), next(), next()) * 10.0;
            let Some(r) = Ray::from_points(origin, target) else {
                continue;
            };
            if !sphere.contains_point(target) {
                continue;
            }
            let distance = r.intersect_sphere(&sphere).expect("aimed inside");
            if !sphere.contains_point(origin) {
                assert!(
                    (r.at(distance).distance(sphere.center()) - sphere.radius()).abs() < 1.0e-3
                );
            }
        }
    }

    // ---- triangles

    const A: Vec3 = Vec3::new(-1.0, -1.0, 0.0);
    const B: Vec3 = Vec3::new(1.0, -1.0, 0.0);
    const C: Vec3 = Vec3::new(0.0, 1.0, 0.0);

    #[test]
    fn a_ray_hits_a_triangle_from_the_front() {
        // A, B, C are counter-clockwise seen from +z, so the front faces +z.
        let from_front = ray([0.0, 0.0, 5.0], [0.0, 0.0, -1.0]);
        assert_eq!(
            from_front.intersect_triangle(A, B, C, Cull::Back),
            Some(5.0)
        );
        assert_eq!(
            from_front.intersect_triangle(A, B, C, Cull::None),
            Some(5.0)
        );
    }

    #[test]
    fn back_faces_hit_only_without_culling() {
        let from_behind = ray([0.0, 0.0, -5.0], [0.0, 0.0, 1.0]);
        assert_eq!(from_behind.intersect_triangle(A, B, C, Cull::Back), None);
        assert_eq!(
            from_behind.intersect_triangle(A, B, C, Cull::None),
            Some(5.0)
        );
    }

    #[test]
    fn triangle_misses_are_misses() {
        let r = |x: f32, y: f32| ray([x, y, 5.0], [0.0, 0.0, -1.0]);
        assert_eq!(
            r(2.0, 0.0).intersect_triangle(A, B, C, Cull::None),
            None,
            "beside"
        );
        assert_eq!(
            r(0.0, 1.2).intersect_triangle(A, B, C, Cull::None),
            None,
            "above the apex"
        );
        assert_eq!(
            r(0.9, 0.5).intersect_triangle(A, B, C, Cull::None),
            None,
            "outside the slanted edge"
        );
        let parallel = ray([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        assert_eq!(
            parallel.intersect_triangle(A, B, C, Cull::None),
            None,
            "parallel to the plane"
        );
        let behind = ray([0.0, 0.0, -5.0], [0.0, 0.0, -1.0]);
        assert_eq!(
            behind.intersect_triangle(A, B, C, Cull::None),
            None,
            "pointing away"
        );
        // Inside, near each edge and the apex.
        for (x, y) in [(0.0, -0.99), (0.0, 0.99), (-0.49, 0.0), (0.49, 0.0)] {
            assert!(
                r(x, y).intersect_triangle(A, B, C, Cull::None).is_some(),
                "({x}, {y})"
            );
        }
    }

    // ---- meshes

    fn cube_hit(
        origin: [f32; 3],
        direction: [f32; 3],
        world: &Mat4,
        cull: Cull,
    ) -> Option<MeshHit> {
        ray(origin, direction).intersect_mesh(&Mesh::cube(), world, cull)
    }

    #[test]
    fn a_ray_hits_the_nearest_face_of_a_mesh() {
        // The built-in cube runs from -1 to 1.
        let hit = cube_hit(
            [0.0, 0.0, -5.0],
            [0.0, 0.0, 1.0],
            &Mat4::IDENTITY,
            Cull::Back,
        )
        .expect("hits");
        assert!((hit.distance - 4.0).abs() < 1.0e-4);
        let sideways = cube_hit(
            [5.0, 0.2, 0.3],
            [-1.0, 0.0, 0.0],
            &Mat4::IDENTITY,
            Cull::Back,
        )
        .expect("hits");
        assert!((sideways.distance - 4.0).abs() < 1.0e-4);
        assert_ne!(hit.face, sideways.face, "different faces");
        assert!(
            cube_hit(
                [0.0, 5.0, -5.0],
                [0.0, 0.0, 1.0],
                &Mat4::IDENTITY,
                Cull::Back
            )
            .is_none()
        );
    }

    #[test]
    fn a_ray_from_inside_a_mesh_sees_only_back_faces() {
        let inside = |cull| cube_hit([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], &Mat4::IDENTITY, cull);
        assert!(inside(Cull::Back).is_none(), "the walls face outward");
        let hit = inside(Cull::None).expect("without culling the wall is hit");
        assert!((hit.distance - 1.0).abs() < 1.0e-4);
    }

    #[test]
    fn a_placed_mesh_is_hit_where_the_world_matrix_puts_it() {
        let world = Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 0.5, 1.0),
            glam::Quat::from_rotation_y(0.0),
            Vec3::new(10.0, 0.0, 0.0),
        );
        // x runs 8..12 after scaling by 2 and shifting by 10.
        let hit = cube_hit([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], &world, Cull::Back).expect("hits");
        assert!((hit.distance - 8.0).abs() < 1.0e-4, "{}", hit.distance);
        assert!(cube_hit([0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], &world, Cull::Back).is_none());
        // A matrix that squashes the mesh flat cannot be hit meaningfully.
        let flat = Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0));
        assert!(cube_hit([0.0, 5.0, 0.0], [0.0, -1.0, 0.0], &flat, Cull::None).is_none());
    }

    /// The reference answer: move every vertex to the world and test each
    /// triangle there. Nothing special is needed for a mirrored placement:
    /// the moved triangles already have the reversed winding that is drawn.
    fn world_space_distance(mesh: &Mesh, world: &Mat4, r: &Ray, cull: Cull) -> Option<f32> {
        let vertices: Vec<Vec3> = mesh
            .vertices()
            .iter()
            .map(|v| world.transform_point3(Vec3::from(*v)))
            .collect();
        let mut best: Option<f32> = None;
        for face in mesh.faces() {
            for pair in face.vertices.windows(2).skip(1) {
                let corners = (
                    vertices[face.vertices[0]],
                    vertices[pair[0]],
                    vertices[pair[1]],
                );
                if let Some(d) = r.intersect_triangle(corners.0, corners.1, corners.2, cull) {
                    best = Some(best.map_or(d, |so_far| so_far.min(d)));
                }
            }
        }
        best
    }

    #[test]
    fn mesh_casting_matches_testing_in_world_space() {
        let mut next = numbers(31);
        for mesh in [Mesh::cube(), Mesh::pyramid()] {
            for round in 0..300 {
                let rotation = glam::Quat::from_euler(
                    glam::EulerRot::XYZ,
                    next() * 3.0,
                    next() * 3.0,
                    next() * 3.0,
                );
                let mut scale = Vec3::new(
                    0.5 + next().abs() * 2.0,
                    0.5 + next().abs() * 2.0,
                    0.5 + next().abs() * 2.0,
                );
                if round % 3 == 0 {
                    scale.x = -scale.x; // a mirrored placement
                }
                let world = Mat4::from_scale_rotation_translation(
                    scale,
                    rotation,
                    Vec3::new(next(), next(), next()) * 3.0,
                );
                let origin = Vec3::new(next(), next(), next()) * 8.0;
                let target = Vec3::new(next(), next(), next()) * 2.0;
                let Some(r) = Ray::from_points(origin, target) else {
                    continue;
                };
                for cull in [Cull::Back, Cull::None] {
                    let fast = r
                        .intersect_mesh(&mesh, &world, cull)
                        .map(|hit| hit.distance);
                    let reference = world_space_distance(&mesh, &world, &r, cull);
                    match (fast, reference) {
                        (None, None) => {}
                        (Some(a), Some(b)) => assert!(
                            (a - b).abs() < 1.0e-3,
                            "{a} vs {b} (round {round}, {cull:?})"
                        ),
                        other => panic!("disagreement {other:?} (round {round}, {cull:?})"),
                    }
                }
            }
        }
    }

    /// Every quad face is two triangles, and the face's centre lies exactly on
    /// the diagonal they share. A ray through that point is on the edge of both
    /// triangles; without a tolerance, rounding can make both reject it and the
    /// ray slips through the crack to whatever is behind.
    #[test]
    fn rays_through_a_face_centre_and_a_cube_corner_do_not_leak_through_the_mesh() {
        let mesh = Mesh::cube();
        let mut next = numbers(77);
        for _ in 0..400 {
            let rotation = glam::Quat::from_euler(
                glam::EulerRot::XYZ,
                next() * 3.0,
                next() * 3.0,
                next() * 3.0,
            );
            let scale = Vec3::new(
                0.2 + next().abs() * 2.0,
                0.2 + next().abs() * 2.0,
                0.2 + next().abs() * 2.0,
            );
            let world = Mat4::from_scale_rotation_translation(
                scale,
                rotation,
                Vec3::new(next(), next(), next()) * 4.0,
            );
            let vertex = |index: usize| world.transform_point3(Vec3::from(mesh.vertices()[index]));
            for (face_index, face) in mesh.faces().iter().enumerate() {
                let corners: Vec<Vec3> = face.vertices.iter().map(|&i| vertex(i)).collect();
                let centre = corners.iter().copied().sum::<Vec3>() / corners.len() as f32;
                let outward = (corners[1] - corners[0])
                    .cross(corners[2] - corners[0])
                    .normalize();
                let ray =
                    Ray::from_points(centre + outward * 3.0, centre).expect("distinct points");
                let hit = ray
                    .intersect_mesh(&mesh, &world, Cull::Back)
                    .unwrap_or_else(|| {
                        panic!("the ray through the centre of face {face_index} leaked through")
                    });
                assert!(
                    (hit.distance - 3.0).abs() < 1.0e-3,
                    "{} (face {face_index})",
                    hit.distance
                );
            }
            // Aimed head-on at a corner, where three faces and their diagonals meet.
            for corner in 0..8 {
                let point = vertex(corner);
                let outward = (point - world.transform_point3(Vec3::ZERO)).normalize();
                let ray = Ray::from_points(point + outward * 3.0, point).expect("distinct points");
                assert!(
                    ray.intersect_mesh(&mesh, &world, Cull::Back).is_some(),
                    "the ray at corner {corner} leaked through"
                );
            }
        }
    }

    #[test]
    fn a_mirrored_mesh_is_inside_out_when_culled() {
        let mirrored = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        // Drawn inside-out, so from outside the far inner wall is what shows.
        let culled =
            cube_hit([0.0, 0.0, -5.0], [0.0, 0.0, 1.0], &mirrored, Cull::Back).expect("hits");
        assert!(
            (culled.distance - 6.0).abs() < 1.0e-4,
            "{}",
            culled.distance
        );
        let both =
            cube_hit([0.0, 0.0, -5.0], [0.0, 0.0, 1.0], &mirrored, Cull::None).expect("hits");
        assert!((both.distance - 4.0).abs() < 1.0e-4);
    }
}
