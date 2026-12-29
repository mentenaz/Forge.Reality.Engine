// SPDX-License-Identifier: GPL-3.0-or-later
//! Connections between objects: straight lines and curves, optionally with an
//! arrowhead, collected into one batch of line segments.
//!
//! Drawing thousands of connections one by one costs one draw call or path
//! each. A [`ConnectionBatch`] instead holds every segment of every
//! connection in one vertex list (two vertices per segment), which a renderer
//! can draw at once. It also remembers which vertices belong to which
//! connection, so one can be highlighted without rebuilding the rest.
//!
//! ```
//! use forge_reality_engine::{Connection, ConnectionBatch, ConnectionPath};
//! use forge_reality_engine::glam::Vec3;
//!
//! let mut batch = ConnectionBatch::new();
//! let path = ConnectionPath::arched(Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0), 1.0);
//! let index = batch.push(&Connection::new(path, 0x79edff), 0.01).unwrap();
//! assert!(batch.vertices_of(index).len() > 2); // the curve became segments
//! ```

use std::ops::Range;

use glam::Vec3;

use crate::Camera;
use crate::bounds::Aabb;

/// How deep curve subdivision may go: 2^16 segments for one curve at most.
const MAX_SUBDIVISION: u32 = 16;

/// The route a connection takes through space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConnectionPath {
    /// A straight line.
    Line {
        /// Where the line starts.
        from: Vec3,
        /// Where the line ends.
        to: Vec3,
    },
    /// A cubic Bezier curve.
    Cubic {
        /// Where the curve starts.
        from: Vec3,
        /// Pulls the curve as it leaves `from`.
        control1: Vec3,
        /// Pulls the curve as it arrives at `to`.
        control2: Vec3,
        /// Where the curve ends.
        to: Vec3,
    },
}

impl ConnectionPath {
    /// A curve from `from` to `to` that rises `height` along +Y in between:
    /// it leaves each end vertically and its middle is `height` above the
    /// midpoint of the ends.
    pub fn arched(from: Vec3, to: Vec3, height: f32) -> Self {
        // A cubic's midpoint carries three quarters of the controls' lift.
        let lift = Vec3::Y * (height * 4.0 / 3.0);
        Self::Cubic {
            from,
            control1: from + lift,
            control2: to + lift,
            to,
        }
    }

    /// The point a fraction `t` (0 at the start, 1 at the end) along the
    /// path's parameter.
    pub fn point_at(&self, t: f32) -> Vec3 {
        match *self {
            Self::Line { from, to } => from.lerp(to, t),
            Self::Cubic {
                from,
                control1,
                control2,
                to,
            } => {
                let u = 1.0 - t;
                from * (u * u * u)
                    + control1 * (3.0 * u * u * t)
                    + control2 * (3.0 * u * t * t)
                    + to * (t * t * t)
            }
        }
    }

    fn is_finite(&self) -> bool {
        match *self {
            Self::Line { from, to } => from.is_finite() && to.is_finite(),
            Self::Cubic {
                from,
                control1,
                control2,
                to,
            } => [from, control1, control2, to].iter().all(|p| p.is_finite()),
        }
    }

    /// The path as a chain of points that stays within `tolerance` (world
    /// units) of it. The first and last points are the path's exact ends.
    /// `None` for a non-finite path or a tolerance that is not positive.
    pub fn flatten(&self, tolerance: f32) -> Option<Vec<Vec3>> {
        if !(self.is_finite() && tolerance.is_finite() && tolerance > 0.0) {
            return None;
        }
        match *self {
            Self::Line { from, to } => Some(vec![from, to]),
            Self::Cubic {
                from,
                control1,
                control2,
                to,
            } => {
                let mut points = vec![from];
                // Pieces still to be examined, the nearest to `from` on top.
                let mut stack = vec![([from, control1, control2, to], 0)];
                while let Some(([a, b, c, d], depth)) = stack.pop() {
                    // The curve lies inside the hull of its controls, so if
                    // both are close to the chord, so is the whole piece.
                    let flat = distance_to_segment(b, a, d) <= tolerance
                        && distance_to_segment(c, a, d) <= tolerance;
                    if flat || depth >= MAX_SUBDIVISION {
                        points.push(d);
                        continue;
                    }
                    // Split in half (de Casteljau).
                    let (ab, bc, cd) = (a.midpoint(b), b.midpoint(c), c.midpoint(d));
                    let (abc, bcd) = (ab.midpoint(bc), bc.midpoint(cd));
                    let middle = abc.midpoint(bcd);
                    stack.push(([middle, bcd, cd, d], depth + 1));
                    stack.push(([a, ab, abc, middle], depth + 1));
                }
                Some(points)
            }
        }
    }
}

/// Distance from `point` to the segment from `a` to `b`.
fn distance_to_segment(point: Vec3, a: Vec3, b: Vec3) -> f32 {
    let along = b - a;
    let length_squared = along.length_squared();
    if length_squared <= f32::MIN_POSITIVE {
        return point.distance(a);
    }
    let t = ((point - a).dot(along) / length_squared).clamp(0.0, 1.0);
    point.distance(a + along * t)
}

/// An arrowhead at the end of a connection, in world units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrow {
    /// How far the head reaches back from the tip.
    pub length: f32,
    /// How wide the head is at its back.
    pub width: f32,
}

/// One connection to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Connection {
    /// The way the connection goes.
    pub path: ConnectionPath,
    /// 0xRRGGBB.
    pub color: u32,
    /// The arrowhead at the far end, if any.
    pub arrow: Option<Arrow>,
}

impl Connection {
    /// A connection without an arrowhead.
    pub fn new(path: ConnectionPath, color: u32) -> Self {
        Self {
            path,
            color,
            arrow: None,
        }
    }

    /// The same connection with an arrowhead.
    pub fn with_arrow(self, arrow: Arrow) -> Self {
        Self {
            arrow: Some(arrow),
            ..self
        }
    }
}

/// One end of a line segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineVertex {
    /// Where the vertex is, in world space.
    pub position: [f32; 3],
    /// 0xRRGGBB.
    pub color: u32,
    /// Zero for a line. An arrowhead is one segment from the back of the head
    /// to its tip, with the head's width (world units) on both ends; draw it
    /// as a triangle.
    pub head: f32,
}

/// Many connections as one list of line segments: vertices `2n` and `2n + 1`
/// are the ends of segment `n`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConnectionBatch {
    vertices: Vec<LineVertex>,
    /// Where each connection's vertices are, in the order pushed.
    ranges: Vec<Range<usize>>,
}

impl ConnectionBatch {
    /// A batch with no connections.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a connection, flattening curves to within `tolerance`, and
    /// returns its index in the batch. A connection of zero length has no
    /// segments but still gets an index. `None`, adding nothing, for
    /// non-finite input or a tolerance that is not positive.
    pub fn push(&mut self, connection: &Connection, tolerance: f32) -> Option<usize> {
        if let Some(arrow) = connection.arrow
            && !(arrow.length.is_finite()
                && arrow.width.is_finite()
                && arrow.length >= 0.0
                && arrow.width >= 0.0)
        {
            return None;
        }
        let points = connection.path.flatten(tolerance)?;
        let start = self.vertices.len();
        let color = connection.color;
        let mut segment = |a: Vec3, b: Vec3, head: f32| {
            for point in [a, b] {
                self.vertices.push(LineVertex {
                    position: point.to_array(),
                    color,
                    head,
                });
            }
        };
        // The last segment with any length gives the direction of arrival.
        let mut arrival = None;
        for pair in points.windows(2) {
            if let Some(direction) = (pair[1] - pair[0]).try_normalize() {
                segment(pair[0], pair[1], 0.0);
                arrival = Some((pair[1], direction));
            }
        }
        if let (Some(arrow), Some((tip, direction))) = (connection.arrow, arrival)
            && arrow.length > 0.0
            && arrow.width > 0.0
        {
            segment(tip - direction * arrow.length, tip, arrow.width);
        }
        self.ranges.push(start..self.vertices.len());
        Some(self.ranges.len() - 1)
    }

    /// Replaces connection `index`, keeping its number. Returns `Some(true)`
    /// when it took as many vertices as before, so only
    /// [`ConnectionBatch::range`] changed, and `Some(false)` when later
    /// connections had to shift. `None`, changing nothing, for an unknown
    /// index or input [`ConnectionBatch::push`] would reject.
    pub fn replace(
        &mut self,
        index: usize,
        connection: &Connection,
        tolerance: f32,
    ) -> Option<bool> {
        let range = self.range(index)?;
        let mut single = Self::new();
        single.push(connection, tolerance)?;
        let (old, new) = (range.len(), single.vertices.len());
        self.vertices.splice(range.clone(), single.vertices);
        if old == new {
            return Some(true);
        }
        self.ranges[index] = range.start..range.start + new;
        for later in &mut self.ranges[index + 1..] {
            *later = later.start + new - old..later.end + new - old;
        }
        Some(false)
    }

    /// The connection passing nearest a screen pixel, if one comes within
    /// `reach` pixels of it. Segments with an end behind the camera are
    /// skipped. Looks at every segment.
    pub fn pick(
        &self,
        camera: &Camera,
        pixel: [f32; 2],
        width: f32,
        height: f32,
        reach: f32,
    ) -> Option<usize> {
        let at = glam::Vec2::from(pixel);
        if !(at.is_finite() && width > 0.0 && height > 0.0 && reach >= 0.0) {
            return None;
        }
        let projector = camera.projector(width, height);
        let mut best: Option<(f32, usize)> = None;
        for (index, range) in self.ranges.iter().enumerate() {
            for segment in self.vertices[range.clone()].as_chunks::<2>().0 {
                let (Some(a), Some(b)) = (
                    projector.project(segment[0].position),
                    projector.project(segment[1].position),
                ) else {
                    continue;
                };
                let along = b - a;
                let t = if along.length_squared() > 0.0 {
                    ((at - a).dot(along) / along.length_squared()).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let distance = at.distance(a + along * t);
                if distance <= reach && best.is_none_or(|(nearest, _)| distance < nearest) {
                    best = Some((distance, index));
                }
            }
        }
        best.map(|(_, index)| index)
    }

    /// Every vertex, two per segment, in the order pushed.
    pub fn vertices(&self) -> &[LineVertex] {
        &self.vertices
    }

    /// The vertices of one connection; empty for an unknown index.
    pub fn vertices_of(&self, index: usize) -> &[LineVertex] {
        self.range(index)
            .and_then(|range| self.vertices.get(range))
            .unwrap_or_default()
    }

    /// Where one connection's vertices are in [`ConnectionBatch::vertices`],
    /// for drawing it on its own.
    pub fn range(&self, index: usize) -> Option<Range<usize>> {
        self.ranges.get(index).cloned()
    }

    /// Number of connections.
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    /// `true` when the batch holds no connections.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// How many line segments there are in all.
    pub fn segment_count(&self) -> usize {
        self.vertices.len() / 2
    }

    /// Removes everything, keeping the memory for the next frame.
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.ranges.clear();
    }

    /// The box around every vertex; `None` when there are none.
    pub fn bounds(&self) -> Option<Aabb> {
        Aabb::from_points(self.vertices.iter().map(|v| Vec3::from(v.position)))
    }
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

    fn distance_to_chain(point: Vec3, chain: &[Vec3]) -> f32 {
        chain
            .windows(2)
            .map(|pair| distance_to_segment(point, pair[0], pair[1]))
            .fold(f32::INFINITY, f32::min)
    }

    fn line(from: Vec3, to: Vec3) -> Connection {
        Connection::new(ConnectionPath::Line { from, to }, 0xff8800)
    }

    #[test]
    fn replacing_gives_the_batch_that_pushing_would_have() {
        let curve =
            |lift: f32| Connection::new(ConnectionPath::arched(Vec3::ZERO, Vec3::X * 4.0, lift), 7);
        let straight = line(Vec3::Y, Vec3::Z);
        let build = |middle: &Connection| {
            let mut batch = ConnectionBatch::new();
            for connection in [&straight, middle, &curve(0.5)] {
                batch.push(connection, 0.01).expect("valid");
            }
            batch
        };
        let mut batch = build(&straight);
        // Same size, longer, then shorter again.
        let moved = line(Vec3::X, Vec3::ONE);
        assert_eq!(batch.replace(1, &moved, 0.01), Some(true));
        assert_eq!(batch, build(&moved));
        assert_eq!(batch.replace(1, &curve(2.0), 0.01), Some(false));
        assert_eq!(batch, build(&curve(2.0)));
        assert_eq!(batch.replace(1, &straight, 0.01), Some(false));
        assert_eq!(batch, build(&straight));
        assert_eq!(batch.replace(3, &straight, 0.01), None);
        assert_eq!(batch.replace(0, &straight, -1.0), None);
        assert_eq!(batch, build(&straight));
    }

    #[test]
    fn picking_takes_the_nearest_connection_within_reach() {
        let camera = Camera::front();
        let (width, height) = (800.0, 600.0);
        let mut batch = ConnectionBatch::new();
        for y in [-0.5, 0.5] {
            batch
                .push(&line(Vec3::new(-1.0, y, 0.0), Vec3::new(1.0, y, 0.0)), 0.01)
                .expect("valid");
        }
        let [x, y] = camera.project_point([0.3, 0.5, 0.0], width, height);
        let pick = |pixel| batch.pick(&camera, pixel, width, height, 4.0);
        assert_eq!(pick([x, y + 3.0]), Some(1));
        assert_eq!(pick([x, y + 6.0]), None);
        assert_eq!(pick([f32::NAN, y]), None);
        // Beyond the end of the line.
        let [end, _] = camera.project_point([1.0, 0.5, 0.0], width, height);
        assert_eq!(pick([end + 10.0, y]), None);
        // Behind the camera.
        let mut behind = ConnectionBatch::new();
        behind
            .push(
                &line(Vec3::new(-1.0, 0.0, 9.0), Vec3::new(1.0, 0.0, 9.0)),
                0.01,
            )
            .expect("valid");
        assert_eq!(
            behind.pick(&camera, [400.0, 300.0], width, height, 50.0),
            None
        );
    }

    #[test]
    fn a_line_is_one_segment_with_exact_ends() {
        let mut batch = ConnectionBatch::new();
        let (a, b) = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(-4.0, 0.0, 9.0));
        let index = batch.push(&line(a, b), 0.01).expect("valid");
        assert_eq!(batch.segment_count(), 1);
        let ends = batch.vertices_of(index);
        assert_eq!(
            (ends[0].position, ends[1].position),
            (a.to_array(), b.to_array())
        );
        assert!(ends.iter().all(|vertex| vertex.color == 0xff8800));
    }

    #[test]
    fn flattened_curves_stay_within_the_tolerance() {
        let mut next = numbers(41);
        for _ in 0..200 {
            let mut point = || Vec3::new(next(), next(), next()) * 5.0;
            let path = ConnectionPath::Cubic {
                from: point(),
                control1: point(),
                control2: point(),
                to: point(),
            };
            for tolerance in [0.1, 0.01] {
                let chain = path.flatten(tolerance).expect("finite");
                assert_eq!(chain.first(), Some(&path.point_at(0.0)));
                assert_eq!(chain.last(), Some(&path.point_at(1.0)));
                for step in 0..=400 {
                    let on_curve = path.point_at(step as f32 / 400.0);
                    let off = distance_to_chain(on_curve, &chain);
                    assert!(off <= tolerance * 1.01, "{off} > {tolerance} for {path:?}");
                }
            }
        }
    }

    #[test]
    fn a_finer_tolerance_uses_more_segments_and_a_straight_curve_one() {
        let arch = ConnectionPath::arched(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), 3.0);
        let coarse = arch.flatten(0.2).expect("finite").len();
        let fine = arch.flatten(0.002).expect("finite").len();
        assert!(coarse > 2 && fine > coarse * 3, "{coarse} then {fine}");
        let straight = ConnectionPath::Cubic {
            from: Vec3::ZERO,
            control1: Vec3::new(1.0, 0.0, 0.0),
            control2: Vec3::new(2.0, 0.0, 0.0),
            to: Vec3::new(3.0, 0.0, 0.0),
        };
        assert_eq!(straight.flatten(0.001).expect("finite").len(), 2);
    }

    #[test]
    fn a_curve_that_overshoots_its_ends_along_a_line_is_followed() {
        // All four points on one line, with the controls beyond the ends: a
        // test against the infinite line would call this flat and cut it short.
        let path = ConnectionPath::Cubic {
            from: Vec3::ZERO,
            control1: Vec3::new(-6.0, 0.0, 0.0),
            control2: Vec3::new(9.0, 0.0, 0.0),
            to: Vec3::new(3.0, 0.0, 0.0),
        };
        let chain = path.flatten(0.01).expect("finite");
        let low = chain.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let high = chain.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        assert!(low < -0.5 && high > 3.5, "{low}..{high}");
    }

    #[test]
    fn an_arch_rises_by_its_height() {
        let (a, b) = (Vec3::new(0.0, 1.0, 0.0), Vec3::new(8.0, 1.0, 2.0));
        let arch = ConnectionPath::arched(a, b, 2.5);
        let middle = arch.point_at(0.5);
        assert!(
            (middle - (a.midpoint(b) + Vec3::Y * 2.5)).length() < 1.0e-5,
            "{middle}"
        );
        assert_eq!((arch.point_at(0.0), arch.point_at(1.0)), (a, b));
    }

    #[test]
    fn an_arrowhead_is_one_segment_from_its_back_to_the_tip() {
        let arrow = Arrow {
            length: 0.5,
            width: 0.4,
        };
        // Including straight up and down.
        for direction in [
            Vec3::X,
            Vec3::Y,
            -Vec3::Y,
            Vec3::new(1.0, 2.0, -3.0).normalize(),
        ] {
            let tip = direction * 4.0;
            let mut batch = ConnectionBatch::new();
            batch
                .push(&line(Vec3::ZERO, tip).with_arrow(arrow), 0.01)
                .expect("valid");
            assert_eq!(batch.segment_count(), 2);
            let [from, to, back, point] = batch.vertices() else {
                panic!("a line and a head");
            };
            assert_eq!((from.head, to.head), (0.0, 0.0));
            assert_eq!((back.head, point.head), (0.4, 0.4));
            assert_eq!(point.position, tip.to_array());
            assert!(Vec3::from(back.position).distance(tip - direction * 0.5) < 1.0e-5);
        }
        // A head without size is left out.
        let mut batch = ConnectionBatch::new();
        let flat = Arrow {
            length: 0.0,
            width: 0.4,
        };
        batch
            .push(&line(Vec3::ZERO, Vec3::X).with_arrow(flat), 0.01)
            .expect("valid");
        assert_eq!(batch.segment_count(), 1);
    }

    #[test]
    fn the_batch_keeps_each_connection_s_vertices_apart() {
        let mut batch = ConnectionBatch::new();
        let mut next = numbers(8);
        for number in 0..500_u32 {
            let mut point = || Vec3::new(next(), next(), next()) * 20.0;
            let path = if number % 2 == 0 {
                ConnectionPath::Line {
                    from: point(),
                    to: point(),
                }
            } else {
                ConnectionPath::arched(point(), point(), 2.0)
            };
            let index = batch
                .push(&Connection::new(path, number), 0.05)
                .expect("valid");
            assert_eq!(index, number as usize);
        }
        assert_eq!(batch.len(), 500);
        let mut expected_start = 0;
        for index in 0..batch.len() {
            let range = batch.range(index).expect("pushed");
            assert_eq!(range.start, expected_start, "no gaps or overlaps");
            assert!(range.len() >= 2 && range.len().is_multiple_of(2));
            assert!(
                batch
                    .vertices_of(index)
                    .iter()
                    .all(|v| v.color as usize == index)
            );
            expected_start = range.end;
        }
        assert_eq!(expected_start, batch.vertices().len());
        let bounds = batch.bounds().expect("vertices");
        assert!(
            batch
                .vertices()
                .iter()
                .all(|v| bounds.contains_point(v.position.into()))
        );
        assert_eq!(batch.range(500), None);
        assert!(batch.vertices_of(500).is_empty());
        batch.clear();
        assert!(batch.is_empty() && batch.bounds().is_none());
    }

    #[test]
    fn zero_length_and_bad_input_add_no_segments() {
        let mut batch = ConnectionBatch::new();
        let arrow = Arrow {
            length: 0.5,
            width: 0.4,
        };
        let index = batch
            .push(&line(Vec3::ONE, Vec3::ONE).with_arrow(arrow), 0.01)
            .expect("a zero-length connection keeps its place");
        assert!(batch.vertices_of(index).is_empty());
        let nan = Vec3::new(f32::NAN, 0.0, 0.0);
        assert_eq!(batch.push(&line(nan, Vec3::ONE), 0.01), None);
        assert_eq!(batch.push(&line(Vec3::ZERO, Vec3::ONE), 0.0), None);
        assert_eq!(batch.push(&line(Vec3::ZERO, Vec3::ONE), f32::NAN), None);
        let bad = Arrow {
            length: -1.0,
            width: 0.4,
        };
        assert_eq!(
            batch.push(&line(Vec3::ZERO, Vec3::ONE).with_arrow(bad), 0.01),
            None
        );
        assert_eq!((batch.len(), batch.segment_count()), (1, 0));
    }

    #[test]
    fn subdivision_is_bounded_even_for_an_absurd_tolerance() {
        let wild = ConnectionPath::Cubic {
            from: Vec3::ZERO,
            control1: Vec3::splat(1.0e6),
            control2: Vec3::splat(-1.0e6),
            to: Vec3::X,
        };
        let chain = wild.flatten(1.0e-12).expect("finite");
        assert!(chain.len() <= (1 << MAX_SUBDIVISION) + 1);
    }
}
