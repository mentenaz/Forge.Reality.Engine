// SPDX-License-Identifier: GPL-3.0-or-later
//! Bounding volumes: an axis-aligned box ([`Aabb`]) and a sphere
//! ([`BoundingSphere`]).
//!
//! A bound is a simple shape that contains an object. Testing a ray, a point
//! or the camera view against the shape first is far cheaper than testing the
//! object itself, so bounds are what picking, culling and "frame this object"
//! are built on.
//!
//! Both shapes can be moved by any [`Mat4`]:
//!
//! * [`Aabb::transformed`] is *exact*: the result is the tightest axis-aligned
//!   box around the moved box.
//! * [`BoundingSphere::transformed`] is exact for moves made of translation,
//!   rotation and uniform scale, and otherwise a safe over-estimate (the sphere
//!   grows by the matrix's largest stretch, so it still contains the moved
//!   shape).
//!
//! Constructors return `None` for NaN or infinite input, so a bad number can
//! never silently poison a scene's bounds.

use glam::{Mat3, Mat4, Vec3};

/// An axis-aligned box: the region between `min` and `max` on every axis.
/// Always finite, with `min <= max` on every axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    min: Vec3,
    max: Vec3,
}

impl Aabb {
    /// The box between two corners. `None` if either is not finite or `min`
    /// is above `max` on any axis.
    pub fn new(min: Vec3, max: Vec3) -> Option<Self> {
        let valid = min.is_finite() && max.is_finite() && min.cmple(max).all();
        valid.then_some(Self { min, max })
    }

    /// The smallest box containing every point. `None` for no points or any
    /// non-finite point.
    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Option<Self> {
        let mut points = points.into_iter();
        let first = points.next()?;
        if !first.is_finite() {
            return None;
        }
        let (mut min, mut max) = (first, first);
        for point in points {
            if !point.is_finite() {
                return None;
            }
            min = min.min(point);
            max = max.max(point);
        }
        Some(Self { min, max })
    }

    /// The corner with the smallest coordinate on every axis.
    pub fn min(&self) -> Vec3 {
        self.min
    }

    /// The corner with the largest coordinate on every axis.
    pub fn max(&self) -> Vec3 {
        self.max
    }

    /// The middle of the box.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// Edge lengths along x, y and z.
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// Half the edge lengths: how far the box reaches from its centre.
    pub fn half_extents(&self) -> Vec3 {
        self.size() * 0.5
    }

    /// The eight corners.
    pub fn corners(&self) -> [Vec3; 8] {
        let (lo, hi) = (self.min, self.max);
        [
            Vec3::new(lo.x, lo.y, lo.z),
            Vec3::new(hi.x, lo.y, lo.z),
            Vec3::new(lo.x, hi.y, lo.z),
            Vec3::new(hi.x, hi.y, lo.z),
            Vec3::new(lo.x, lo.y, hi.z),
            Vec3::new(hi.x, lo.y, hi.z),
            Vec3::new(lo.x, hi.y, hi.z),
            Vec3::new(hi.x, hi.y, hi.z),
        ]
    }

    /// `true` if the point is inside or on the surface.
    pub fn contains_point(&self, point: Vec3) -> bool {
        point.cmpge(self.min).all() && point.cmple(self.max).all()
    }

    /// `true` if `other` lies entirely inside (touching counts).
    pub fn contains_aabb(&self, other: &Aabb) -> bool {
        other.min.cmpge(self.min).all() && other.max.cmple(self.max).all()
    }

    /// `true` if the boxes overlap or touch.
    pub fn intersects(&self, other: &Aabb) -> bool {
        self.min.cmple(other.max).all() && other.min.cmple(self.max).all()
    }

    /// The smallest box containing both.
    pub fn union(&self, other: &Aabb) -> Aabb {
        Aabb {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// The smallest box containing this one and `point`; unchanged if the
    /// point is not finite.
    pub fn expanded_to(&self, point: Vec3) -> Aabb {
        if !point.is_finite() {
            return *self;
        }
        Aabb {
            min: self.min.min(point),
            max: self.max.max(point),
        }
    }

    /// The point of the box nearest to `point` (the point itself if inside).
    pub fn closest_point(&self, point: Vec3) -> Vec3 {
        point.clamp(self.min, self.max)
    }

    /// The tightest axis-aligned box around this box after `matrix` moves it.
    /// `matrix` must be finite.
    pub fn transformed(&self, matrix: &Mat4) -> Aabb {
        // Each axis of the result reaches as far as the sum of the box's
        // half-extents, each stretched by the matching matrix entries taken
        // as positive (Arvo's method): exact for any affine matrix.
        let linear = Mat3::from_mat4(*matrix);
        let absolute = Mat3::from_cols(
            linear.x_axis.abs(),
            linear.y_axis.abs(),
            linear.z_axis.abs(),
        );
        let center = matrix.transform_point3(self.center());
        let half = absolute * self.half_extents();
        Aabb {
            min: center - half,
            max: center + half,
        }
    }
}

/// A sphere: every point within `radius` of `center`. Always finite, with a
/// non-negative radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundingSphere {
    center: Vec3,
    radius: f32,
}

impl BoundingSphere {
    /// `None` if the centre or radius is not finite, or the radius is negative.
    pub fn new(center: Vec3, radius: f32) -> Option<Self> {
        let valid = center.is_finite() && radius.is_finite() && radius >= 0.0;
        valid.then_some(Self { center, radius })
    }

    /// A sphere containing every point: centred on the points' box, as large
    /// as the farthest point needs. Not the smallest possible sphere, but
    /// always a correct one. `None` for no points or any non-finite point.
    pub fn from_points(points: &[Vec3]) -> Option<Self> {
        let bounds = Aabb::from_points(points.iter().copied())?;
        let center = bounds.center();
        let radius = points
            .iter()
            .map(|point| point.distance(center))
            .fold(0.0_f32, f32::max);
        Some(Self { center, radius })
    }

    /// The sphere through the box's corners.
    pub fn from_aabb(bounds: &Aabb) -> Self {
        Self {
            center: bounds.center(),
            radius: bounds.half_extents().length(),
        }
    }

    /// The middle of the sphere.
    pub fn center(&self) -> Vec3 {
        self.center
    }

    /// The distance from the middle to the surface.
    pub fn radius(&self) -> f32 {
        self.radius
    }

    /// `true` if the point is inside or on the surface.
    pub fn contains_point(&self, point: Vec3) -> bool {
        point.distance_squared(self.center) <= self.radius * self.radius
    }

    /// `true` if the spheres overlap or touch.
    pub fn intersects_sphere(&self, other: &BoundingSphere) -> bool {
        let reach = self.radius + other.radius;
        self.center.distance_squared(other.center) <= reach * reach
    }

    /// `true` if the sphere overlaps or touches the box.
    pub fn intersects_aabb(&self, bounds: &Aabb) -> bool {
        let nearest = bounds.closest_point(self.center);
        nearest.distance_squared(self.center) <= self.radius * self.radius
    }

    /// The sphere after `matrix` moves it: the centre moves, and the radius
    /// grows by the matrix's largest stretch (see the module notes).
    /// `matrix` must be finite.
    pub fn transformed(&self, matrix: &Mat4) -> BoundingSphere {
        BoundingSphere {
            center: matrix.transform_point3(self.center),
            radius: self.radius * largest_stretch(&Mat3::from_mat4(*matrix)),
        }
    }
}

/// The most `matrix` can lengthen any vector: its largest singular value.
fn largest_stretch(matrix: &Mat3) -> f32 {
    // The square of that is the largest eigenvalue of the symmetric matrix
    // A = M^T M. For a 3x3 symmetric matrix it has a closed form (the
    // trigonometric solution of the characteristic cubic).
    let a = matrix.transpose() * *matrix;
    let (a00, a11, a22) = (a.x_axis.x, a.y_axis.y, a.z_axis.z);
    let (a01, a02, a12) = (a.y_axis.x, a.z_axis.x, a.z_axis.y);
    let off_diagonal = a01 * a01 + a02 * a02 + a12 * a12;
    let largest = if off_diagonal <= f32::MIN_POSITIVE {
        a00.max(a11).max(a22)
    } else {
        let mean = (a00 + a11 + a22) / 3.0;
        let spread =
            (a00 - mean).powi(2) + (a11 - mean).powi(2) + (a22 - mean).powi(2) + 2.0 * off_diagonal;
        let scale = (spread / 6.0).sqrt();
        let shifted = (a - Mat3::from_diagonal(Vec3::splat(mean))) * (1.0 / scale);
        let half_det = (shifted.determinant() * 0.5).clamp(-1.0, 1.0);
        mean + 2.0 * scale * (half_det.acos() / 3.0).cos()
    };
    largest.max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A deterministic stream of numbers in `[-1, 1)`.
    fn numbers(seed: u64) -> impl FnMut() -> f32 {
        let mut state = seed;
        move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((state >> 40) as f32 / (1_u64 << 24) as f32) * 2.0 - 1.0
        }
    }

    /// A matrix with rotation, uneven scale, a second rotation (so shear) and
    /// a translation: the general affine case.
    fn sheared(next: &mut impl FnMut() -> f32) -> Mat4 {
        let rotate = |next: &mut dyn FnMut() -> f32| {
            glam::Quat::from_euler(
                glam::EulerRot::XYZ,
                next() * 3.0,
                next() * 3.0,
                next() * 3.0,
            )
        };
        let first = Mat4::from_quat(rotate(next));
        let scale = Mat4::from_scale(Vec3::new(
            0.3 + next().abs() * 3.0,
            0.3 + next().abs() * 3.0,
            0.3 + next().abs() * 3.0,
        ));
        let second = Mat4::from_quat(rotate(next));
        let shift = Mat4::from_translation(Vec3::new(next() * 5.0, next() * 5.0, next() * 5.0));
        shift * second * scale * first
    }

    fn unit_box() -> Aabb {
        Aabb::new(Vec3::new(-1.0, -2.0, -3.0), Vec3::new(1.0, 2.0, 3.0)).expect("valid box")
    }

    // ---- Aabb

    #[test]
    fn a_box_reports_its_centre_and_size() {
        let bounds = Aabb::new(Vec3::new(1.0, 2.0, 3.0), Vec3::new(3.0, 6.0, 4.0)).expect("valid");
        assert_eq!(bounds.center(), Vec3::new(2.0, 4.0, 3.5));
        assert_eq!(bounds.size(), Vec3::new(2.0, 4.0, 1.0));
        assert_eq!(bounds.half_extents(), Vec3::new(1.0, 2.0, 0.5));
        assert_eq!(bounds.corners().len(), 8);
        assert!(
            bounds
                .corners()
                .iter()
                .all(|corner| bounds.contains_point(*corner))
        );
    }

    #[test]
    fn bad_input_gives_no_bounds() {
        let (lo, hi) = (Vec3::ZERO, Vec3::ONE);
        assert!(Aabb::new(hi, lo).is_none(), "min above max");
        assert!(Aabb::new(Vec3::new(f32::NAN, 0.0, 0.0), hi).is_none());
        assert!(Aabb::new(lo, Vec3::new(1.0, f32::INFINITY, 1.0)).is_none());
        assert!(Aabb::from_points([]).is_none());
        assert!(Aabb::from_points([lo, Vec3::new(0.0, f32::NAN, 0.0)]).is_none());
        assert!(BoundingSphere::new(lo, -1.0).is_none());
        assert!(BoundingSphere::new(Vec3::new(f32::NAN, 0.0, 0.0), 1.0).is_none());
        assert!(BoundingSphere::new(lo, f32::INFINITY).is_none());
        assert!(BoundingSphere::from_points(&[]).is_none());
        // A single point is a valid, empty-volume box.
        assert_eq!(Aabb::from_points([hi]).map(|b| b.size()), Some(Vec3::ZERO));
    }

    #[test]
    fn from_points_is_the_tightest_box() {
        let points = [
            Vec3::new(1.0, 5.0, -2.0),
            Vec3::new(-3.0, 0.0, 4.0),
            Vec3::new(2.0, 7.0, 0.0),
        ];
        let bounds = Aabb::from_points(points).expect("points");
        assert_eq!(bounds.min(), Vec3::new(-3.0, 0.0, -2.0));
        assert_eq!(bounds.max(), Vec3::new(2.0, 7.0, 4.0));
        assert!(points.iter().all(|point| bounds.contains_point(*point)));
    }

    #[test]
    fn containment_and_overlap_include_touching() {
        let a = Aabb::new(Vec3::ZERO, Vec3::ONE).expect("valid");
        let touching =
            Aabb::new(Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 1.0, 1.0)).expect("valid");
        let apart = Aabb::new(Vec3::new(1.1, 0.0, 0.0), Vec3::new(2.0, 1.0, 1.0)).expect("valid");
        let inside = Aabb::new(Vec3::splat(0.25), Vec3::splat(0.75)).expect("valid");
        assert!(a.intersects(&touching) && touching.intersects(&a));
        assert!(!a.intersects(&apart) && !apart.intersects(&a));
        assert!(a.contains_aabb(&inside) && !inside.contains_aabb(&a));
        assert!(a.contains_aabb(&a));
        assert!(a.contains_point(Vec3::new(1.0, 1.0, 1.0)), "surface counts");
        assert!(!a.contains_point(Vec3::new(1.0, 1.0, 1.01)));
    }

    #[test]
    fn union_and_expansion_grow_the_box() {
        let a = Aabb::new(Vec3::ZERO, Vec3::ONE).expect("valid");
        let b = Aabb::new(Vec3::new(2.0, -1.0, 0.5), Vec3::new(3.0, 0.5, 0.6)).expect("valid");
        let both = a.union(&b);
        assert!(both.contains_aabb(&a) && both.contains_aabb(&b));
        assert_eq!(both.min(), Vec3::new(0.0, -1.0, 0.0));
        assert_eq!(both.max(), Vec3::new(3.0, 1.0, 1.0));
        assert_eq!(a.union(&a), a);
        let grown = a.expanded_to(Vec3::new(-1.0, 0.5, 4.0));
        assert_eq!(
            (grown.min(), grown.max()),
            (Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 4.0))
        );
        assert_eq!(
            a.expanded_to(Vec3::new(f32::NAN, 0.0, 0.0)),
            a,
            "a bad point is ignored"
        );
    }

    #[test]
    fn the_closest_point_is_clamped_into_the_box() {
        let a = Aabb::new(Vec3::ZERO, Vec3::ONE).expect("valid");
        assert_eq!(
            a.closest_point(Vec3::new(2.0, 0.5, -1.0)),
            Vec3::new(1.0, 0.5, 0.0)
        );
        assert_eq!(a.closest_point(Vec3::splat(0.3)), Vec3::splat(0.3));
    }

    /// The reference answer: move all eight corners and box them.
    fn by_corners(bounds: &Aabb, matrix: &Mat4) -> Aabb {
        Aabb::from_points(
            bounds
                .corners()
                .map(|corner| matrix.transform_point3(corner)),
        )
        .expect("finite")
    }

    #[test]
    fn a_transformed_box_is_exactly_the_box_around_the_moved_corners() {
        let mut next = numbers(7);
        let bounds = unit_box();
        for _ in 0..500 {
            let matrix = sheared(&mut next);
            let fast = bounds.transformed(&matrix);
            let reference = by_corners(&bounds, &matrix);
            assert!(
                (fast.min() - reference.min()).abs().max_element() < 1.0e-3
                    && (fast.max() - reference.max()).abs().max_element() < 1.0e-3,
                "{fast:?} vs {reference:?}"
            );
        }
        // And a plain translation just shifts it.
        let moved = bounds.transformed(&Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0)));
        assert_eq!(moved.min(), Vec3::new(4.0, -2.0, -3.0));
        assert_eq!(moved.max(), Vec3::new(6.0, 2.0, 3.0));
    }

    #[test]
    fn a_transformed_box_contains_every_moved_interior_point() {
        let mut next = numbers(11);
        let bounds = unit_box();
        for _ in 0..200 {
            let matrix = sheared(&mut next);
            let moved = bounds.transformed(&matrix);
            for _ in 0..20 {
                let inside =
                    bounds.center() + bounds.half_extents() * Vec3::new(next(), next(), next());
                let image = matrix.transform_point3(inside);
                assert!(
                    moved.expanded_to(image) == moved
                        || (moved.closest_point(image) - image).length() < 1.0e-3,
                    "{image} escaped {moved:?}"
                );
            }
        }
    }

    // ---- BoundingSphere

    #[test]
    fn a_sphere_from_points_contains_them_all() {
        let mut next = numbers(3);
        for _ in 0..100 {
            let points: Vec<Vec3> = (0..30)
                .map(|_| Vec3::new(next(), next(), next()) * 4.0)
                .collect();
            let sphere = BoundingSphere::from_points(&points).expect("points");
            assert!(
                points
                    .iter()
                    .all(|point| sphere.contains_point(*point + Vec3::ZERO)
                        || point.distance(sphere.center()) <= sphere.radius() + 1.0e-4)
            );
        }
        let single = BoundingSphere::from_points(&[Vec3::new(1.0, 2.0, 3.0)]).expect("one point");
        assert_eq!(
            (single.center(), single.radius()),
            (Vec3::new(1.0, 2.0, 3.0), 0.0)
        );
    }

    #[test]
    fn a_sphere_from_a_box_passes_through_its_corners() {
        let bounds = unit_box();
        let sphere = BoundingSphere::from_aabb(&bounds);
        assert_eq!(sphere.center(), bounds.center());
        for corner in bounds.corners() {
            assert!((corner.distance(sphere.center()) - sphere.radius()).abs() < 1.0e-5);
        }
    }

    #[test]
    fn sphere_overlap_tests() {
        let a = BoundingSphere::new(Vec3::ZERO, 1.0).expect("valid");
        let touching = BoundingSphere::new(Vec3::new(3.0, 0.0, 0.0), 2.0).expect("valid");
        let apart = BoundingSphere::new(Vec3::new(3.1, 0.0, 0.0), 2.0).expect("valid");
        assert!(a.intersects_sphere(&touching) && !a.intersects_sphere(&apart));
        let bounds =
            Aabb::new(Vec3::new(2.0, -1.0, -1.0), Vec3::new(4.0, 1.0, 1.0)).expect("valid");
        assert!(!a.intersects_aabb(&bounds));
        let big = BoundingSphere::new(Vec3::ZERO, 2.0).expect("valid");
        assert!(big.intersects_aabb(&bounds), "touching counts");
        let inside_box = BoundingSphere::new(Vec3::new(3.0, 0.0, 0.0), 0.1).expect("valid");
        assert!(
            inside_box.intersects_aabb(&bounds),
            "a sphere inside the box overlaps it"
        );
        assert!(a.contains_point(Vec3::new(1.0, 0.0, 0.0)));
        assert!(!a.contains_point(Vec3::new(1.0, 0.1, 0.0)));
    }

    #[test]
    fn largest_stretch_matches_known_matrices() {
        let close = |a: f32, b: f32| (a - b).abs() < 1.0e-4;
        assert!(close(largest_stretch(&Mat3::IDENTITY), 1.0));
        assert!(close(
            largest_stretch(&Mat3::from_diagonal(Vec3::new(1.0, 3.0, 2.0))),
            3.0
        ));
        assert!(close(
            largest_stretch(&Mat3::from_diagonal(Vec3::new(-4.0, 0.5, 2.0))),
            4.0
        ));
        assert!(close(largest_stretch(&Mat3::from_rotation_y(1.234)), 1.0));
        assert!(close(
            largest_stretch(&(Mat3::from_rotation_x(0.6) * 2.5)),
            2.5
        ));
        assert!(close(largest_stretch(&Mat3::ZERO), 0.0));
        // A shear [[1, 1], [0, 1]] stretches by the golden ratio.
        let shear = Mat3::from_cols(Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Z);
        assert!(close(largest_stretch(&shear), (1.0 + 5.0_f32.sqrt()) / 2.0));
    }

    #[test]
    fn largest_stretch_is_the_most_any_unit_vector_grows() {
        let mut next = numbers(19);
        for _ in 0..50 {
            let matrix = Mat3::from_mat4(sheared(&mut next));
            let claimed = largest_stretch(&matrix);
            let sampled = (0..4000)
                .filter_map(|_| Vec3::new(next(), next(), next()).try_normalize())
                .map(|direction| (matrix * direction).length())
                .fold(0.0_f32, f32::max);
            assert!(
                claimed >= sampled - 1.0e-3,
                "claimed {claimed} below a sampled {sampled}"
            );
            assert!(
                claimed <= sampled * 1.02 + 1.0e-3,
                "claimed {claimed} far above {sampled}"
            );
        }
    }

    #[test]
    fn a_similarity_moves_a_sphere_exactly() {
        let sphere = BoundingSphere::new(Vec3::new(1.0, 2.0, 3.0), 2.0).expect("valid");
        let matrix = Mat4::from_scale_rotation_translation(
            Vec3::splat(1.5),
            glam::Quat::from_rotation_z(0.8),
            Vec3::new(4.0, 0.0, -1.0),
        );
        let moved = sphere.transformed(&matrix);
        assert!((moved.radius() - 3.0).abs() < 1.0e-4);
        assert!(
            moved
                .center()
                .distance(matrix.transform_point3(sphere.center()))
                < 1.0e-5
        );
    }

    #[test]
    fn a_transformed_sphere_still_contains_the_moved_one() {
        let mut next = numbers(23);
        let sphere = BoundingSphere::new(Vec3::new(0.5, -1.0, 2.0), 1.5).expect("valid");
        for _ in 0..200 {
            let matrix = sheared(&mut next);
            let moved = sphere.transformed(&matrix);
            for _ in 0..40 {
                let Some(direction) = Vec3::new(next(), next(), next()).try_normalize() else {
                    continue;
                };
                let on_surface = sphere.center() + direction * sphere.radius();
                let image = matrix.transform_point3(on_surface);
                assert!(
                    image.distance(moved.center()) <= moved.radius() + 1.0e-3,
                    "{image} escaped {moved:?}"
                );
            }
        }
    }
}
