// SPDX-License-Identifier: GPL-3.0-or-later
//! Rules that must hold for any transform and any camera, checked on
//! generated ones. A failure prints the smallest input found that breaks the
//! rule; set `PROPTEST_CASES` to try more than the usual 256.

use forge_reality_engine::{Camera, Projection, Transform, glam::Vec3};
use proptest::prelude::*;

const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 800.0;

fn point(reach: f32) -> impl Strategy<Value = [f32; 3]> {
    [-reach..reach, -reach..reach, -reach..reach]
}

fn transform() -> impl Strategy<Value = Transform> {
    let angles = [-3.1..3.1_f32, -1.5..1.5_f32, -3.1..3.1_f32];
    let scale = [0.01..20.0_f32, 0.01..20.0_f32, 0.01..20.0_f32];
    (point(100.0), angles, scale)
        .prop_map(|(translation, rotation, scale)| Transform::new(translation, rotation, scale))
}

/// Any view the viewers can reach, of a small scene or a large one.
fn camera() -> impl Strategy<Value = Camera> {
    (
        0.0..std::f32::consts::TAU,
        -1.55..1.55_f32,
        0.05..20.0_f32,
        point(5.0),
        prop_oneof![
            Just(Projection::DEFAULT),
            (1.0..500.0_f32).prop_map(Projection::for_scene)
        ],
    )
        .prop_map(|(yaw, pitch, zoom, target, projection)| Camera {
            yaw,
            pitch,
            zoom,
            target,
            projection,
            ..Camera::front()
        })
}

/// Whether `point` is far enough in front of the camera for its place on
/// screen to be steady: close to the near plane it races off to infinity.
fn well_in_front(camera: &Camera, point: [f32; 3]) -> bool {
    let seen = camera.view_matrix().transform_point3(point.into());
    let lens = camera.lens();
    lens.distance - seen.z > lens.distance * 0.3
}

/// Equal up to the rounding that grows with the size of the numbers.
fn close(a: [f32; 3], b: [f32; 3], size: f32) -> bool {
    Vec3::from(a).distance(b.into()) <= 1.0e-4 * (1.0 + size)
}

fn magnitude(transform: &Transform, local: [f32; 3]) -> f32 {
    (Vec3::from(local) * Vec3::from(transform.scale)).length()
        + Vec3::from(transform.translation).length()
}

proptest! {
    // Views that cannot be tested are thrown out; a long run throws out many.
    #![proptest_config(ProptestConfig {
        max_global_rejects: ProptestConfig::default().cases * 4,
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_transform_and_its_matrix_move_a_point_the_same_way(
        transform in transform(),
        local in point(10.0),
    ) {
        let direct = transform.transform_point(local);
        let by_matrix = transform.to_matrix().transform_point3(local.into()).to_array();
        prop_assert!(
            close(direct, by_matrix, magnitude(&transform, local)),
            "{direct:?} and {by_matrix:?}"
        );
    }

    #[test]
    fn a_transform_survives_the_trip_through_a_matrix(
        transform in transform(),
        local in point(10.0),
    ) {
        let back = Transform::from_matrix(transform.to_matrix());
        let (before, after) = (transform.transform_point(local), back.transform_point(local));
        // Splitting a matrix apart loses more than applying it.
        prop_assert!(
            close(before, after, 10.0 * magnitude(&transform, local)),
            "{before:?} and {after:?} by {back:?}"
        );
    }

    #[test]
    fn a_point_lies_on_the_ray_through_its_pixel(
        camera in camera(),
        offset in point(3.0),
    ) {
        let point = (Vec3::from(camera.target) + Vec3::from(offset)).to_array();
        prop_assume!(well_in_front(&camera, point));
        let pixel = camera.project_point(point, WIDTH, HEIGHT);
        let ray = camera.pixel_ray(pixel, WIDTH, HEIGHT).expect("a ray");
        let origin = ray.origin();
        let direction = ray.direction().normalize();
        let to_point = Vec3::from(point) - origin;
        let off = (to_point - direction * to_point.dot(direction)).length();
        prop_assert!(off <= 1.0e-3 * to_point.length().max(1.0), "{off} off the ray");
    }

    #[test]
    fn unprojecting_a_pixel_to_its_own_height_finds_the_point(
        camera in camera(),
        offset in point(3.0),
    ) {
        let point = (Vec3::from(camera.target) + Vec3::from(offset)).to_array();
        prop_assume!(well_in_front(&camera, point));
        // A plane seen nearly edge-on fixes no point.
        let toward = Vec3::from(point) - Vec3::from(camera.position());
        prop_assume!(toward.normalize().y.abs() > 0.1);
        let pixel = camera.project_point(point, WIDTH, HEIGHT);
        let found = camera
            .unproject_to_plane(pixel, WIDTH, HEIGHT, point[1])
            .expect("the plane is ahead");
        prop_assert!(
            close(found, point, 20.0 * toward.length()),
            "{found:?} is not {point:?}"
        );
    }

    #[test]
    fn panning_moves_what_is_at_the_target_with_the_pointer(
        camera in camera(),
        delta in [-300.0..300.0_f32, -300.0..300.0_f32],
    ) {
        let at_target = camera.target;
        let before = camera.project_point(at_target, WIDTH, HEIGHT);
        let mut panned = camera;
        panned.pan_pixels(delta[0], delta[1], WIDTH, HEIGHT);
        let after = panned.project_point(at_target, WIDTH, HEIGHT);
        for axis in 0..2 {
            let moved = after[axis] - before[axis];
            prop_assert!((moved - delta[axis]).abs() < 0.5, "moved {moved}, not {}", delta[axis]);
        }
    }

    #[test]
    fn orbiting_and_zooming_stay_within_their_limits(
        camera in camera(),
        turns in proptest::collection::vec(
            (-1.0e3..1.0e3_f32, -1.0e3..1.0e3_f32, 1.0e-3..1.0e3_f32),
            1..20,
        ),
    ) {
        let mut moved = camera;
        for (horizontal, vertical, factor) in turns {
            moved.orbit(horizontal, vertical);
            moved.zoom_by(factor);
            prop_assert!(moved.pitch.abs() <= 1.55);
            prop_assert!((0.0..6.3).contains(&moved.yaw));
            prop_assert!((0.005..=200.0).contains(&moved.zoom));
            moved.orbit_above_floor(horizontal, vertical);
            prop_assert!(moved.pitch > 0.0);
        }
    }

    #[test]
    fn fitting_puts_every_point_on_screen(
        camera in camera(),
        points in proptest::collection::vec(point(20.0), 2..30),
    ) {
        let spread = points.iter().any(|&p| Vec3::from(p).distance(points[0].into()) > 0.5);
        prop_assume!(spread);
        // As the viewers do: perspective settings sized to what is shown.
        let mut fitted = Camera {
            projection: Projection::for_scene(40.0),
            zoom: 1.0,
            ..camera
        };
        fitted.fit_to_points(&points, WIDTH, HEIGHT, 0.1);
        for &point in &points {
            prop_assert!(!fitted.is_behind_near_plane(point), "{point:?} is behind");
            let [x, y] = fitted.project_point(point, WIDTH, HEIGHT);
            prop_assert!(
                (-1.0..=WIDTH + 1.0).contains(&x) && (-1.0..=HEIGHT + 1.0).contains(&y),
                "{point:?} is at {x}, {y}"
            );
        }
    }
}
