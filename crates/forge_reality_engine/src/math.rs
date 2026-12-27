// SPDX-License-Identifier: GPL-3.0-or-later
//! Quaternion and matrix forms of the engine's Euler rotations.
//!
//! The engine stores rotations as `[pitch, yaw, roll]` in radians and rotates
//! a point by yaw about Y first, then pitch about X, then roll about Z. That is
//! the matrix `Rz(roll) * Rx(pitch) * Ry(yaw)`. These helpers express the same
//! rotation as a [`Quat`] (and back), so the Euler API can stay as a
//! compatibility layer while new code uses quaternions and matrices.
//!
//! The types come from [`glam`], re-exported from the crate root so every user
//! of the engine shares one version.

use glam::{Mat3, Quat};

/// The quaternion for `[pitch, yaw, roll]`, rotating exactly like the
/// engine's Euler rotation does.
pub fn euler_to_quat([pitch, yaw, roll]: [f32; 3]) -> Quat {
    Quat::from_rotation_z(roll) * Quat::from_rotation_x(pitch) * Quat::from_rotation_y(yaw)
}

/// The `[pitch, yaw, roll]` that [`euler_to_quat`] maps to `rotation`.
///
/// Euler angles are not unique: the result has pitch in `[-pi/2, pi/2]`, and
/// at exactly +-pi/2 (gimbal lock) yaw and roll can only be told apart by
/// their sum. The rotation is always reproduced exactly; the three numbers
/// are only guaranteed to match the originals away from that limit.
pub fn quat_to_euler(rotation: Quat) -> [f32; 3] {
    let matrix = Mat3::from_quat(rotation.normalize());
    let (top, middle, bottom) = (matrix.row(0), matrix.row(1), matrix.row(2));
    let yaw = (-bottom.x).atan2(bottom.z);
    let (sin, cos) = yaw.sin_cos();
    // Undoing that yaw leaves roll after pitch, from which both read off
    // accurately. Near gimbal lock the yaw itself is poorly known, but roll
    // and pitch are then taken to match whichever one was picked. (An arc
    // sine for the pitch would be wrong by a few tenths of a degree there.)
    let roll = (middle.x * cos + middle.z * sin).atan2(top.x * cos + top.z * sin);
    let pitch = bottom.y.atan2(bottom.z * cos - bottom.x * sin);
    [pitch, yaw, roll]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use glam::Vec3;

    /// The Euler rotation written out with sines and cosines: yaw about Y,
    /// then pitch about X, then roll about Z. The engine itself now rotates
    /// with quaternions, so this is the independent reference for them.
    pub(crate) fn euler_formula([x, y, z]: [f32; 3], [pitch, yaw, roll]: [f32; 3]) -> Vec3 {
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sin_pitch, cos_pitch) = pitch.sin_cos();
        let (sin_roll, cos_roll) = roll.sin_cos();
        let yawed_x = x * cos_yaw + z * sin_yaw;
        let yawed_z = -x * sin_yaw + z * cos_yaw;
        let pitched_y = y * cos_pitch - yawed_z * sin_pitch;
        let pitched_z = y * sin_pitch + yawed_z * cos_pitch;
        Vec3::new(
            yawed_x * cos_roll - pitched_y * sin_roll,
            yawed_x * sin_roll + pitched_y * cos_roll,
            pitched_z,
        )
    }

    /// The reference, plus a check that `Transform` agrees with it.
    fn engine_rotate(point: [f32; 3], rotation: [f32; 3]) -> Vec3 {
        let expected = euler_formula(point, rotation);
        let rotated = crate::Transform::new([0.0; 3], rotation, [1.0; 3]).transform_point(point);
        assert!(
            (Vec3::from(rotated) - expected).length() < 1.0e-5,
            "Transform disagrees with the formula for {rotation:?}"
        );
        expected
    }

    /// Angles that include zero, negatives, and values past a right angle.
    const ANGLES: [f32; 7] = [-2.8, -1.2, -0.4, 0.0, 0.5, 1.3, 2.9];

    const POINTS: [[f32; 3]; 4] = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.7, -1.3, 2.1],
    ];

    #[test]
    fn the_quaternion_rotates_exactly_like_the_euler_rotation() {
        for pitch in ANGLES {
            for yaw in ANGLES {
                for roll in ANGLES {
                    let rotation = [pitch, yaw, roll];
                    let quat = euler_to_quat(rotation);
                    for point in POINTS {
                        let expected = engine_rotate(point, rotation);
                        let actual = quat * Vec3::from(point);
                        assert!(
                            (expected - actual).length() < 1.0e-4,
                            "{rotation:?} on {point:?}: {expected} vs {actual}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn quat_to_euler_round_trips_away_from_gimbal_lock() {
        // Pitch must stay inside (-pi/2, pi/2); yaw and roll inside (-pi, pi).
        for pitch in [-1.4_f32, -0.6, 0.0, 0.9, 1.45] {
            for yaw in [-2.9_f32, -1.0, 0.0, 1.7, 3.0] {
                for roll in [-3.0_f32, -0.2, 0.0, 2.2] {
                    let back = quat_to_euler(euler_to_quat([pitch, yaw, roll]));
                    for (got, want) in back.iter().zip([pitch, yaw, roll]) {
                        assert!(
                            (got - want).abs() < 1.0e-3,
                            "{:?} -> {back:?}",
                            [pitch, yaw, roll]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn at_gimbal_lock_the_rotation_is_still_reproduced() {
        let half_pi = std::f32::consts::FRAC_PI_2;
        for (yaw, roll) in [(0.4_f32, 0.9_f32), (-1.1, 0.3)] {
            for pitch in [half_pi, -half_pi] {
                let original = [pitch, yaw, roll];
                let rebuilt = euler_to_quat(quat_to_euler(euler_to_quat(original)));
                for point in POINTS {
                    let expected = engine_rotate(point, original);
                    assert!((expected - rebuilt * Vec3::from(point)).length() < 1.0e-3);
                }
            }
        }
    }

    #[test]
    fn close_to_gimbal_lock_the_rotation_is_still_reproduced() {
        let half_pi = std::f32::consts::FRAC_PI_2;
        for short in [1.0e-2_f32, 1.0e-3, 1.0e-4, 5.0e-6, 1.0e-7] {
            for pitch in [half_pi - short, short - half_pi] {
                for yaw in ANGLES {
                    for roll in ANGLES {
                        let original = euler_to_quat([pitch, yaw, roll]);
                        let rebuilt = euler_to_quat(quat_to_euler(original));
                        let off = original.angle_between(rebuilt);
                        // `angle_between` itself is only good to about 1e-3.
                        let moved = POINTS.map(|point| {
                            (original * Vec3::from(point) - rebuilt * Vec3::from(point)).length()
                        });
                        assert!(
                            moved.iter().all(|&distance| distance < 1.0e-5),
                            "{:?}: {off} rad, {moved:?}",
                            [pitch, yaw, roll]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn zero_rotation_is_the_identity() {
        assert!(euler_to_quat([0.0; 3]).abs_diff_eq(Quat::IDENTITY, 1.0e-6));
        assert_eq!(quat_to_euler(Quat::IDENTITY), [0.0; 3]);
    }
}
