// SPDX-License-Identifier: GPL-3.0-or-later
//! Screen-space bounds and a coarse grid index, so picking and label
//! occlusion do not have to test every box. Presentation-independent.

use crate::{Camera, Transform};

const CELL: f32 = 96.0;

/// Screen-space bounding box `[min_x, min_y, max_x, max_y]`, in pixels, of
/// the unit box mesh (vertices at +/-1) under `transform`.
pub fn box_screen_bounds(
    camera: &Camera,
    transform: &Transform,
    width: f32,
    height: f32,
) -> [f32; 4] {
    bounds_with(&camera.view_rotation(), camera, transform, width, height)
}

/// [`box_screen_bounds`] with the camera's rotation already built, for loops
/// over many boxes.
pub(crate) fn bounds_with(
    rotation: &crate::glam::Mat3,
    camera: &Camera,
    transform: &Transform,
    width: f32,
    height: f32,
) -> [f32; 4] {
    let place = transform.placer();
    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for corner in 0..8_u8 {
        let sign = |bit: u8| if corner & bit == 0 { -1.0 } else { 1.0 };
        let world = place(crate::glam::Vec3::new(sign(1), sign(2), sign(4)));
        let view = camera.view_with(rotation, world);
        let [x, y] = camera.project_view_point(view.to_array(), width, height);
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x), max[1].max(y)];
    }
    [min[0], min[1], max[0], max[1]]
}

/// A uniform grid over the viewport. Each cell lists the boxes whose screen
/// bounds overlap it, so a point query only looks at nearby boxes. Boxes
/// entirely outside the viewport are left out.
#[derive(Clone, Debug)]
pub struct ScreenIndex {
    columns: usize,
    rows: usize,
    cells: Vec<Vec<(usize, [f32; 4])>>,
}

impl ScreenIndex {
    /// Builds an index from `(id, [min_x, min_y, max_x, max_y])` boxes for a
    /// viewport of `width` x `height` pixels. Ids appear in each cell in the
    /// order given.
    pub fn build(
        boxes: impl IntoIterator<Item = (usize, [f32; 4])>,
        width: f32,
        height: f32,
    ) -> Self {
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            return Self {
                columns: 1,
                rows: 1,
                cells: vec![Vec::new()],
            };
        }
        let columns = ((width / CELL).ceil() as usize).max(1);
        let rows = ((height / CELL).ceil() as usize).max(1);
        let mut cells = vec![Vec::new(); columns * rows];
        for (id, [x0, y0, x1, y1]) in boxes {
            let finite = [x0, y0, x1, y1].iter().all(|value| value.is_finite());
            if !finite || x1 < 0.0 || y1 < 0.0 || x0 > width || y0 > height {
                continue;
            }
            let first_column = ((x0.max(0.0) / CELL) as usize).min(columns - 1);
            let last_column = ((x1.max(0.0) / CELL) as usize).min(columns - 1);
            let first_row = ((y0.max(0.0) / CELL) as usize).min(rows - 1);
            let last_row = ((y1.max(0.0) / CELL) as usize).min(rows - 1);
            for row in first_row..=last_row {
                for column in first_column..=last_column {
                    cells[row * columns + column].push((id, [x0, y0, x1, y1]));
                }
            }
        }
        Self {
            columns,
            rows,
            cells,
        }
    }

    /// Ids of the boxes whose screen bounds contain the point (within one
    /// pixel), in the order they were added. Empty outside the viewport.
    pub fn candidates(&self, x: f32, y: f32) -> impl Iterator<Item = usize> + '_ {
        let cell = if x >= 0.0 && y >= 0.0 {
            let (column, row) = ((x / CELL) as usize, (y / CELL) as usize);
            (column < self.columns && row < self.rows)
                .then(|| self.cells[row * self.columns + column].as_slice())
        } else {
            None
        };
        cell.unwrap_or(&[])
            .iter()
            .filter(move |(_, [x0, y0, x1, y1])| {
                x >= x0 - 1.0 && x <= x1 + 1.0 && y >= y0 - 1.0 && y <= y1 + 1.0
            })
            .map(|(id, _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_contain_every_projected_corner() {
        let camera = Camera::isometric();
        let transform = Transform::new([0.4, 0.1, -0.3], [0.0; 3], [0.5, 0.1, 0.3]);
        let [x0, y0, x1, y1] = box_screen_bounds(&camera, &transform, 800.0, 600.0);
        for corner in 0..8_u8 {
            let sign = |bit: u8| if corner & bit == 0 { -1.0 } else { 1.0 };
            let world = transform.transform_point([sign(1), sign(2), sign(4)]);
            let [x, y] = camera.project_point(world, 800.0, 600.0);
            assert!(x >= x0 - 1.0e-3 && x <= x1 + 1.0e-3);
            assert!(y >= y0 - 1.0e-3 && y <= y1 + 1.0e-3);
        }
    }

    #[test]
    fn index_returns_only_nearby_boxes_and_skips_offscreen_ones() {
        let index = ScreenIndex::build(
            [
                (0, [10.0, 10.0, 50.0, 50.0]),
                (1, [500.0, 400.0, 560.0, 440.0]),
                (2, [-300.0, -300.0, -200.0, -200.0]),
                (3, [0.0, 0.0, 800.0, 600.0]),
                (4, [f32::NAN, 0.0, 1.0, 1.0]),
            ],
            800.0,
            600.0,
        );
        assert_eq!(index.candidates(20.0, 20.0).collect::<Vec<_>>(), [0, 3]);
        assert_eq!(index.candidates(520.0, 420.0).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(index.candidates(300.0, 300.0).collect::<Vec<_>>(), [3]);
        // Same cell as box 0 but outside its bounds.
        assert_eq!(index.candidates(80.0, 80.0).collect::<Vec<_>>(), [3]);
        assert!(index.candidates(-5.0, 20.0).next().is_none());
        assert!(index.candidates(900.0, 20.0).next().is_none());
        assert!(index.candidates(f32::NAN, 20.0).next().is_none());
        assert!(
            ScreenIndex::build([(0, [0.0, 0.0, 1.0, 1.0])], 0.0, 600.0)
                .candidates(0.5, 0.5)
                .next()
                .is_none()
        );
    }
}
