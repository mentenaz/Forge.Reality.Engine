// SPDX-License-Identifier: GPL-3.0-or-later
//! The overview map of a [`GraphView`]: the whole graph seen from above in a
//! corner of the window, with the part the camera sees outlined on it.

use crate::{Camera, GraphView, Minimap};

/// Boxes never shrink below this many pixels on the map.
const MIN_BOX: f32 = 2.0;

/// A graph's ground plan fitted into a rectangle of the window. All pixel
/// positions are window positions; rectangles are left, top, right, bottom.
#[derive(Clone, Copy, Debug)]
pub struct GraphMap {
    map: Minimap,
    area: [f32; 4],
    /// The graph's extent on the ground: `[x, z]`.
    low: [f32; 2],
    high: [f32; 2],
}

impl GraphView {
    /// The map of this graph in `area`, leaving `padding` pixels inside it.
    /// `None` for an empty graph or an area too small for the padding.
    pub fn map(&self, area: [f32; 4], padding: f32) -> Option<GraphMap> {
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for transform in (0..self.node_count()).filter_map(|node| self.transform(node)) {
            for (axis, source) in [(0, 0), (1, 2)] {
                let (middle, half) = (transform.translation[source], transform.scale[source].abs());
                low[axis] = low[axis].min(middle - half);
                high[axis] = high[axis].max(middle + half);
            }
        }
        let [left, top, right, bottom] = area;
        let map = Minimap::fit(low, high, right - left, bottom - top, padding)?;
        Some(GraphMap {
            map,
            area,
            low,
            high,
        })
    }
}

impl GraphMap {
    /// The screen rectangle the map is drawn in, as `[left, top, right, bottom]`.
    pub fn area(&self) -> [f32; 4] {
        self.area
    }

    /// `true` when the screen pixel is on the map.
    pub fn contains(&self, [x, y]: [f32; 2]) -> bool {
        let [left, top, right, bottom] = self.area;
        (left..right).contains(&x) && (top..bottom).contains(&y)
    }

    /// Where a ground position `[x, z]` is on the map.
    pub fn to_window(&self, ground: [f32; 2]) -> [f32; 2] {
        let [x, y] = self.map.to_panel(ground);
        [self.area[0] + x, self.area[1] + y]
    }

    /// The corners of a node's box on the map, turned as the box is, each way
    /// at least `smallest` pixels (and never less than two) long.
    pub fn footprint(&self, view: &GraphView, node: usize, smallest: f32) -> Option<[[f32; 2]; 4]> {
        let transform = view.transform(node)?;
        let [x, _, z] = transform.translation;
        let [sx, _, sz] = transform.scale.map(f32::abs);
        let pixels_per_unit = self.to_window([x + 1.0, z])[0] - self.to_window([x, z])[0];
        let least = smallest.max(MIN_BOX) / 2.0 / pixels_per_unit;
        let (sx, sz) = (sx.max(least), sz.max(least));
        let (sin, cos) = transform.rotation[1].sin_cos();
        Some(
            [[-sx, -sz], [sx, -sz], [sx, sz], [-sx, sz]]
                .map(|[dx, dz]| self.to_window([x + dx * cos + dz * sin, z - dx * sin + dz * cos])),
        )
    }

    /// The ground position a press on the map asks to look at, kept within
    /// the graph. `None` outside the map.
    pub fn ground_at(&self, pixel: [f32; 2]) -> Option<[f32; 2]> {
        self.contains(pixel).then(|| self.nearest_ground(pixel))
    }

    /// Like [`GraphMap::ground_at`] for a pointer that may have been dragged
    /// off the map.
    pub fn nearest_ground(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [gx, gz] = self.map.to_world([x - self.area[0], y - self.area[1]]);
        [
            gx.clamp(self.low[0], self.high[0]),
            gz.clamp(self.low[1], self.high[1]),
        ]
    }

    /// The outline of what a camera sees of the ground, at the height of its
    /// target, cut to the map. Empty when the view reaches the horizon, or
    /// when none of it is on the map.
    pub fn view_outline(&self, camera: &Camera, width: f32, height: f32) -> Vec<[f32; 2]> {
        let corners = [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]];
        let mut outline = Vec::with_capacity(corners.len());
        for corner in corners {
            let Some([x, _, z]) =
                camera.unproject_to_plane(corner, width, height, camera.target[1])
            else {
                return Vec::new();
            };
            outline.push(self.to_window([x, z]));
        }
        clip(outline, self.area)
    }
}

/// Cuts a polygon to a rectangle (Sutherland-Hodgman), keeping the true
/// shape of what lies inside.
fn clip(mut polygon: Vec<[f32; 2]>, [left, top, right, bottom]: [f32; 4]) -> Vec<[f32; 2]> {
    // Each side: the axis, the limit, and whether larger values are inside.
    for (axis, limit, above) in [
        (0, left, true),
        (0, right, false),
        (1, top, true),
        (1, bottom, false),
    ] {
        let inside = |p: [f32; 2]| {
            if above {
                p[axis] >= limit
            } else {
                p[axis] <= limit
            }
        };
        let mut kept = Vec::with_capacity(polygon.len() + 1);
        for (number, &here) in polygon.iter().enumerate() {
            let before = polygon[(number + polygon.len() - 1) % polygon.len()];
            if inside(here) != inside(before) {
                let t = (limit - before[axis]) / (here[axis] - before[axis]);
                kept.push([
                    before[0] + (here[0] - before[0]) * t,
                    before[1] + (here[1] - before[1]) * t,
                ]);
            }
            if inside(here) {
                kept.push(here);
            }
        }
        polygon = kept;
    }
    polygon
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Projection, WorkflowScene, parse_workflow};

    const AREA: [f32; 4] = [12.0, 600.0, 232.0, 788.0];

    fn workflow() -> GraphView {
        let json = include_str!("../../../examples/workflows/Order_Processing.flow.json");
        GraphView::from_workflow(WorkflowScene::new(
            parse_workflow(json).expect("workflow"),
            None,
        ))
    }

    fn within(point: [f32; 2], [left, top, right, bottom]: [f32; 4]) -> bool {
        (left - 0.01..=right + 0.01).contains(&point[0])
            && (top - 0.01..=bottom + 0.01).contains(&point[1])
    }

    #[test]
    fn every_box_lies_on_the_map() {
        let view = workflow();
        let map = view.map(AREA, 8.0).expect("map");
        let span = |corners: [[f32; 2]; 4], axis: usize| {
            let values = corners.map(|corner| corner[axis]);
            values.into_iter().fold(f32::MIN, f32::max)
                - values.into_iter().fold(f32::MAX, f32::min)
        };
        for node in 0..view.node_count() {
            let corners = map.footprint(&view, node, 0.0).expect("node");
            assert!(corners.iter().all(|&corner| within(corner, AREA)));
            assert!(span(corners, 0) >= MIN_BOX - 0.01 && span(corners, 1) >= MIN_BOX - 0.01);
            let large = map.footprint(&view, node, 6.0).expect("node");
            assert!(span(large, 0) >= 5.99);
        }
        assert!(map.footprint(&view, view.node_count(), 0.0).is_none());
        assert!(view.map([0.0, 0.0, 10.0, 10.0], 8.0).is_none());
    }

    #[test]
    fn a_turned_box_is_turned_on_the_map() {
        let mut view = workflow();
        let straight = view.map(AREA, 8.0).expect("map").footprint(&view, 0, 0.0);
        let [a, b, ..] = straight.expect("node");
        assert!((a[1] - b[1]).abs() < 0.01 && b[0] > a[0]);
        view.turn_node(0, std::f32::consts::FRAC_PI_2)
            .expect("turned");
        let turned = view.map(AREA, 8.0).expect("map").footprint(&view, 0, 0.0);
        // The first side now runs up the map.
        let [a, b, ..] = turned.expect("node");
        assert!((a[0] - b[0]).abs() < 0.01 && b[1] < a[1]);
    }

    #[test]
    fn pressing_on_a_box_asks_to_look_at_it() {
        let view = workflow();
        let map = view.map(AREA, 8.0).expect("map");
        for node in 0..view.node_count() {
            let at = view.transform(node).expect("node").translation;
            let [x, z] = map
                .ground_at(map.to_window([at[0], at[2]]))
                .expect("on the map");
            assert!((x - at[0]).abs() < 0.01 && (z - at[2]).abs() < 0.01);
        }
        assert_eq!(map.ground_at([500.0, 100.0]), None);
        // Dragged far off, the view stops at the edge of the graph.
        let [x, z] = map.nearest_ground([-10_000.0, 10_000.0]);
        assert_eq!([x, z], [map.low[0], map.high[1]]);
    }

    #[test]
    fn the_view_outline_shrinks_with_zoom_and_stays_on_the_map() {
        let view = workflow();
        let map = view.map(AREA, 8.0).expect("map");
        let area = |outline: &[[f32; 2]]| {
            (0..outline.len())
                .map(|i| {
                    let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
                    a[0] * b[1] - b[0] * a[1]
                })
                .sum::<f32>()
                .abs()
                / 2.0
        };
        let mut sizes = Vec::new();
        for zoom in [0.05, 0.5, 2.0, 8.0] {
            let camera = Camera {
                zoom,
                target: [
                    (map.low[0] + map.high[0]) / 2.0,
                    0.0,
                    (map.low[1] + map.high[1]) / 2.0,
                ],
                projection: Projection::for_scene(100.0),
                ..Camera::top()
            };
            let outline = map.view_outline(&camera, 1280.0, 800.0);
            assert!(outline.len() >= 3, "zoom {zoom}");
            assert!(outline.iter().all(|&p| within(p, AREA)));
            sizes.push(area(&outline));
        }
        assert!(
            sizes.windows(2).all(|pair| pair[1] <= pair[0] + 0.01),
            "{sizes:?}"
        );
        assert!(sizes[3] < sizes[0] / 10.0, "{sizes:?}");
        // Level with the ground, there is no outline to draw.
        assert!(map.view_outline(&Camera::front(), 1280.0, 800.0).is_empty());
    }

    #[test]
    fn clipping_keeps_the_part_inside() {
        let square = vec![[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]];
        let cut = clip(square.clone(), [0.0, 0.0, 10.0, 10.0]);
        assert_eq!(cut.len(), 4);
        assert!(cut.iter().all(|p| within(*p, [0.0, 0.0, 5.0, 5.0])));
        assert!(clip(square, [20.0, 20.0, 30.0, 30.0]).is_empty());
    }
}
