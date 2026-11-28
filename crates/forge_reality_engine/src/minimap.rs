// SPDX-License-Identifier: GPL-3.0-or-later
//! Top-down mapping between world X/Z coordinates and a small panel, for
//! overview maps. Presentation-independent.

/// Maps a world-space rectangle (X/Z plane) into a panel of a given size,
/// preserving aspect ratio and centring the content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Minimap {
    world_min: [f32; 2],
    scale: f32,
    offset: [f32; 2],
}

impl Minimap {
    /// Fits `world_min..world_max` into a `width` x `height` panel, leaving
    /// `padding` pixels on every side. Returns `None` for non-finite bounds,
    /// inverted bounds, or a panel too small for the padding.
    pub fn fit(
        world_min: [f32; 2],
        world_max: [f32; 2],
        width: f32,
        height: f32,
        padding: f32,
    ) -> Option<Self> {
        let finite = world_min
            .iter()
            .chain(&world_max)
            .chain([&width, &height, &padding])
            .all(|value| value.is_finite());
        let usable = [width - 2.0 * padding, height - 2.0 * padding];
        if !finite
            || world_max[0] < world_min[0]
            || world_max[1] < world_min[1]
            || usable[0] <= 0.0
            || usable[1] <= 0.0
        {
            return None;
        }
        let size = [
            (world_max[0] - world_min[0]).max(1.0e-3),
            (world_max[1] - world_min[1]).max(1.0e-3),
        ];
        let scale = (usable[0] / size[0]).min(usable[1] / size[1]);
        Some(Self {
            world_min,
            scale,
            offset: [
                padding + (usable[0] - size[0] * scale) / 2.0,
                padding + (usable[1] - size[1] * scale) / 2.0,
            ],
        })
    }

    /// Panel pixels per world unit.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// World `[x, z]` to panel `[x, y]`; +Z runs down the panel.
    pub fn to_panel(&self, world: [f32; 2]) -> [f32; 2] {
        [
            self.offset[0] + (world[0] - self.world_min[0]) * self.scale,
            self.offset[1] + (world[1] - self.world_min[1]) * self.scale,
        ]
    }

    /// Panel `[x, y]` back to world `[x, z]`.
    pub fn to_world(&self, panel: [f32; 2]) -> [f32; 2] {
        [
            self.world_min[0] + (panel[0] - self.offset[0]) / self.scale,
            self.world_min[1] + (panel[1] - self.offset[1]) / self.scale,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::Minimap;

    #[test]
    fn maps_bounds_inside_the_panel_and_round_trips() {
        let map = Minimap::fit([-2.0, -4.0], [2.0, 4.0], 190.0, 300.0, 8.0).expect("valid");
        for corner in [[-2.0, -4.0], [2.0, -4.0], [2.0, 4.0], [-2.0, 4.0]] {
            let [x, y] = map.to_panel(corner);
            assert!((8.0 - 1.0e-3..=182.0 + 1.0e-3).contains(&x), "x = {x}");
            assert!((8.0 - 1.0e-3..=292.0 + 1.0e-3).contains(&y), "y = {y}");
            let back = map.to_world([x, y]);
            assert!((back[0] - corner[0]).abs() < 1.0e-3 && (back[1] - corner[1]).abs() < 1.0e-3);
        }
        // +Z runs down the panel.
        assert!(map.to_panel([0.0, 1.0])[1] > map.to_panel([0.0, -1.0])[1]);
    }

    #[test]
    fn keeps_aspect_ratio_and_centres_the_content() {
        // A wide world in a tall panel is limited by width and centred vertically.
        let map = Minimap::fit([0.0, 0.0], [10.0, 2.0], 100.0, 200.0, 0.0).expect("valid");
        assert!((map.scale() - 10.0).abs() < 1.0e-4);
        let top = map.to_panel([0.0, 0.0])[1];
        let bottom = map.to_panel([0.0, 2.0])[1];
        assert!((top - (200.0 - bottom)).abs() < 1.0e-3);
    }

    #[test]
    fn rejects_invalid_input_and_handles_a_single_point() {
        assert!(Minimap::fit([f32::NAN, 0.0], [1.0, 1.0], 100.0, 100.0, 0.0).is_none());
        assert!(Minimap::fit([1.0, 0.0], [0.0, 1.0], 100.0, 100.0, 0.0).is_none());
        assert!(Minimap::fit([0.0, 0.0], [1.0, 1.0], 10.0, 100.0, 8.0).is_none());
        let point = Minimap::fit([3.0, 3.0], [3.0, 3.0], 100.0, 100.0, 8.0).expect("valid");
        assert!(
            point
                .to_panel([3.0, 3.0])
                .iter()
                .all(|value| value.is_finite())
        );
    }
}
