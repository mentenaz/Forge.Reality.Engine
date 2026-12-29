// SPDX-License-Identifier: GPL-3.0-or-later
//! How far the camera stands from what it looks at, and how near and far it
//! can see.

/// The camera's perspective settings. The default is what the engine has
/// always used, which suits scenes a few units across.
///
/// Screen size at the target is set by [`crate::Camera::zoom`] alone; these
/// settings only change the perspective and what is cut off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    /// From the camera to the target, at zoom 1 and above.
    pub distance: f32,
    /// Nearer than this is not drawn.
    pub near: f32,
    /// Farther than this is not drawn.
    pub far: f32,
    /// When zooming out below 1, move the camera back (and `near` and `far`
    /// with it) in proportion, so the perspective stays the same and a large
    /// scene does not end up behind the camera.
    pub dolly_out: bool,
}

/// The values in force at one zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// How far the camera is from its target.
    pub distance: f32,
    /// Nothing nearer than this is drawn.
    pub near: f32,
    /// Nothing farther than this is drawn.
    pub far: f32,
}

impl Projection {
    /// The settings used unless others are given; suits a scene a few units across.
    pub const DEFAULT: Self = Self {
        distance: 4.5,
        near: 0.1,
        far: 100.0,
        dolly_out: false,
    };

    /// Settings for a scene that fits in a sphere of `radius`: nothing of it
    /// is cut off as too far while the target stays inside it, and zooming out
    /// moves the camera back. An unusable radius gives the default distances.
    pub fn for_scene(radius: f32) -> Self {
        let reach = if radius.is_finite() && radius > 0.0 {
            // From a target anywhere inside, nothing is more than a diameter
            // away from it.
            Self::DEFAULT.distance + radius * 2.2
        } else {
            0.0
        };
        Self {
            far: Self::DEFAULT.far.max(reach),
            dolly_out: true,
            ..Self::DEFAULT
        }
    }

    /// The distances at `zoom`. Settings that make no sense (not finite, not
    /// positive, or `far` not beyond `near`) are replaced by the defaults.
    pub fn at_zoom(&self, zoom: f32) -> Lens {
        let usable = |value: f32| value.is_finite() && value > 0.0;
        let default = Self::DEFAULT;
        let distance = if usable(self.distance) {
            self.distance
        } else {
            default.distance
        };
        let (near, far) = if usable(self.near) && self.far.is_finite() && self.far > self.near {
            (self.near, self.far)
        } else {
            (default.near, default.far)
        };
        let back = if self.dolly_out && usable(zoom) && zoom < 1.0 {
            zoom.recip()
        } else {
            1.0
        };
        Lens {
            distance: distance * back,
            near: near * back,
            far: far * back,
        }
    }
}

impl Default for Projection {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::{Lens, Projection};

    #[test]
    fn the_default_does_not_change_with_zoom() {
        for zoom in [0.01, 0.5, 1.0, 40.0] {
            assert_eq!(
                Projection::default().at_zoom(zoom),
                Lens {
                    distance: 4.5,
                    near: 0.1,
                    far: 100.0,
                }
            );
        }
    }

    #[test]
    fn dolly_out_moves_everything_back_only_below_zoom_one() {
        let projection = Projection::for_scene(300.0);
        assert!(projection.far > 600.0 && projection.dolly_out);
        let near = projection.at_zoom(2.0);
        assert_eq!(near.distance, 4.5);
        let far = projection.at_zoom(0.1);
        assert!((far.distance - 45.0).abs() < 1.0e-3);
        assert!((far.near - 1.0).abs() < 1.0e-5);
        assert!((far.far / near.far - 10.0).abs() < 1.0e-4);
    }

    #[test]
    fn nonsense_settings_fall_back_to_the_defaults() {
        let broken = Projection {
            distance: f32::NAN,
            near: 5.0,
            far: 1.0,
            dolly_out: true,
        };
        assert_eq!(broken.at_zoom(f32::NAN), Projection::DEFAULT.at_zoom(1.0));
        assert_eq!(Projection::for_scene(f32::INFINITY).far, 100.0);
        assert_eq!(Projection::for_scene(2.0).far, 100.0);
    }
}
