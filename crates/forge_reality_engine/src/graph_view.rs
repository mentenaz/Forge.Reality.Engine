// SPDX-License-Identifier: GPL-3.0-or-later
//! A database schema or a workflow seen as what a renderer needs: boxes, the
//! connections between them, and moves that say what changed.

use std::collections::HashMap;

use glam::{Quat, Vec3};

use crate::{
    Arrow, Camera, Connection, ConnectionBatch, ConnectionPath, ContainerKind, LaneKind, Mesh,
    NodeKind, SchemaScene, ScreenIndex, Transform, Workflow, WorkflowScene,
};

/// How close, in world units, connection curves are followed.
pub(crate) const TOLERANCE: f32 = 0.01;
/// How far above a table's base its connections join it, as a share of the
/// box's half height. A share, because a large graph is scaled down until any
/// fixed distance would leave the connections hanging in the air.
const BASE_CLEARANCE: f32 = 0.08;
/// How far apart, in arrowhead widths, connections joining the same two boxes
/// run, where the boxes are wide enough.
const STRAND_GAP: f32 = 1.25;
/// How much of a box's half width such connections may spread over, each side.
const STRAND_SPREAD: f32 = 0.8;
/// How far a connection from a box to itself swings out past a corner, as
/// shares of the box's half width: at least the first, and up to both added.
const LOOP_REACH: [f32; 2] = [1.0, 2.0];

pub(crate) enum Source {
    Schema(SchemaScene),
    Workflow(WorkflowScene),
}

/// What a move changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    /// Nodes whose transform changed: the moved one and all it contains.
    pub nodes: Vec<usize>,
    /// Connections with an end on one of those nodes, each listed once.
    pub links: Vec<usize>,
}

/// A schema or workflow as numbered boxes and numbered connections. Node
/// numbers are table or workflow node indices; connection numbers are
/// relation or edge indices.
pub struct GraphView {
    pub(crate) source: Source,
    links: Vec<(usize, usize)>,
    /// For each connection, its place among those joining the same two boxes.
    strands: Vec<Strand>,
    /// For each node, the connections that end on it.
    incident: Vec<Vec<usize>>,
    /// One box per color.
    meshes: Vec<Mesh>,
    /// For each node, which of `meshes` it is.
    mesh_of: Vec<usize>,
    arrow: Arrow,
}

/// One of `count` connections joining the same two boxes, in either direction.
#[derive(Clone, Copy)]
struct Strand {
    index: usize,
    count: usize,
}

fn strands(links: &[(usize, usize)]) -> Vec<Strand> {
    let pair = |&(from, to): &(usize, usize)| (from.min(to), from.max(to));
    let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
    let indices: Vec<usize> = links
        .iter()
        .map(|link| {
            let count = counts.entry(pair(link)).or_default();
            *count += 1;
            *count - 1
        })
        .collect();
    links
        .iter()
        .zip(indices)
        .map(|(link, index)| Strand {
            index,
            count: counts.get(&pair(link)).copied().unwrap_or(1),
        })
        .collect()
}

/// How much smaller and larger than the layout made it a box can be made.
const SIZES: [f32; 2] = [0.25, 8.0];

/// Where a line leaves a box's footprint, starting `from` inside it and going
/// `toward`, both horizontal and relative to the box's centre.
fn leaving(transform: Transform, from: Vec3, toward: Vec3) -> Vec3 {
    // Worked out as the box sees it, turned or not.
    let back = Quat::from_rotation_y(-transform.rotation[1]);
    let (own_from, own_toward) = (back * from, back * toward);
    let reach = |from: f32, toward: f32, half: f32| {
        if toward.abs() > 1.0e-6 {
            (half.abs().copysign(toward) - from) / toward
        } else {
            f32::INFINITY
        }
    };
    let along = reach(own_from.x, own_toward.x, transform.scale[0]).min(reach(
        own_from.z,
        own_toward.z,
        transform.scale[2],
    ));
    let along = if along.is_finite() { along } else { 0.0 };
    Vec3::from(transform.translation) + from + toward * along
}

const TABLE: u32 = 0x1f6f8b;

fn node_color(kind: NodeKind, action_type: &str) -> u32 {
    match kind {
        NodeKind::Container(ContainerKind::Foreach) => 0x1d4568,
        NodeKind::Container(ContainerKind::Until) => 0x3a3168,
        NodeKind::Container(ContainerKind::If) => 0x195355,
        NodeKind::Container(ContainerKind::Try) => 0x574124,
        NodeKind::Lane(LaneKind::Then) => 0x256a5e,
        NodeKind::Lane(LaneKind::Else) => 0x6a5625,
        NodeKind::Lane(LaneKind::Try) => 0x255775,
        NodeKind::Lane(LaneKind::Catch) => 0x754225,
        NodeKind::Action => match action_type.to_ascii_lowercase().as_str() {
            "http" => 0x2a95ba,
            "script" => 0x8a68e0,
            "transform" => 0x28a578,
            "log" => 0x667591,
            "notify" | "sendemail" => 0xe09a28,
            "delay" | "waitforport" | "setenv" => 0x4c8cd0,
            _ => 0x5276a8,
        },
    }
}

impl GraphView {
    /// The graph of a database schema: tables are nodes, relations are links.
    pub fn from_schema(scene: SchemaScene) -> Self {
        let links = scene.links().to_vec();
        let colors = vec![TABLE; scene.nodes().len()];
        Self::build(Source::Schema(scene), links, &colors)
    }

    /// The graph of a workflow: steps and containers are nodes, `runAfter` dependencies are links.
    pub fn from_workflow(scene: WorkflowScene) -> Self {
        let links = scene
            .workflow()
            .edges
            .iter()
            .map(|edge| (edge.from, edge.to))
            .collect();
        let colors: Vec<u32> = scene
            .workflow()
            .nodes
            .iter()
            .map(|node| node_color(node.kind, &node.action_type))
            .collect();
        Self::build(Source::Workflow(scene), links, &colors)
    }

    /// `colors` has one entry per node.
    fn build(source: Source, links: Vec<(usize, usize)>, colors: &[u32]) -> Self {
        let cube = Mesh::cube();
        let mut palette: Vec<u32> = Vec::new();
        let mut meshes = Vec::new();
        let mesh_of: Vec<usize> = colors
            .iter()
            .map(|&color| {
                palette
                    .iter()
                    .position(|&known| known == color)
                    .unwrap_or_else(|| {
                        palette.push(color);
                        meshes.push(cube.recolored(color));
                        palette.len() - 1
                    })
            })
            .collect();
        let mut incident = vec![Vec::new(); mesh_of.len()];
        for (link, &(from, to)) in links.iter().enumerate() {
            for node in [Some(from), (to != from).then_some(to)]
                .into_iter()
                .flatten()
            {
                if let Some(list) = incident.get_mut(node) {
                    list.push(link);
                }
            }
        }
        let mut view = Self {
            source,
            strands: strands(&links),
            links,
            incident,
            meshes,
            mesh_of,
            arrow: Arrow {
                length: 0.0,
                width: 0.0,
            },
        };
        // Arrowheads sized from a typical box.
        let mut widths: Vec<f32> = (0..view.node_count())
            .filter_map(|node| view.transform(node))
            .map(|transform| transform.scale[0].abs().min(transform.scale[2].abs()))
            .collect();
        widths.sort_by(f32::total_cmp);
        let typical = widths.get(widths.len() / 2).copied().unwrap_or(0.1);
        view.arrow = Arrow {
            length: typical * 0.7,
            width: typical * 0.55,
        };
        view
    }

    /// How many nodes there are.
    pub fn node_count(&self) -> usize {
        self.mesh_of.len()
    }

    /// How many links there are.
    pub fn link_count(&self) -> usize {
        self.links.len()
    }

    /// The two nodes of a connection, from and to.
    pub fn link(&self, link: usize) -> Option<(usize, usize)> {
        self.links.get(link).copied()
    }

    /// The connections that end on `node`.
    pub fn links_of(&self, node: usize) -> &[usize] {
        self.incident.get(node).map_or(&[], Vec::as_slice)
    }

    /// The table or workflow node name.
    pub fn label(&self, node: usize) -> Option<&str> {
        match &self.source {
            Source::Schema(scene) => scene
                .schema()
                .tables
                .get(node)
                .map(|table| table.name.as_str()),
            Source::Workflow(scene) => scene
                .workflow()
                .nodes
                .get(node)
                .map(|node| node.label.as_str()),
        }
    }

    /// The box to draw for `node`, to be placed with its transform.
    pub fn mesh(&self, node: usize) -> Option<&Mesh> {
        self.meshes.get(*self.mesh_of.get(node)?)
    }

    /// Where `node` is, how it is turned and its half extents.
    pub fn transform(&self, node: usize) -> Option<Transform> {
        match &self.source {
            Source::Schema(scene) => scene.nodes().get(node).map(|node| node.transform),
            Source::Workflow(scene) => scene
                .placements()
                .get(node)
                .map(|placement| placement.transform),
        }
    }

    /// Where the layout put a box.
    pub(crate) fn laid_out(&self, node: usize) -> Option<Transform> {
        match &self.source {
            Source::Schema(scene) => scene.laid_out(node),
            Source::Workflow(scene) => scene.laid_out(node),
        }
    }

    /// The corners of every box, for fitting the camera.
    pub fn corners(&self) -> Vec<[f32; 3]> {
        (0..self.node_count())
            .filter_map(|node| Some((self.mesh(node)?, self.transform(node)?)))
            .flat_map(|(mesh, transform)| {
                mesh.vertices()
                    .iter()
                    .map(move |&vertex| transform.transform_point(vertex))
            })
            .collect()
    }

    /// Where a connection starts and ends: on the sides of its boxes. In a
    /// schema, whose tables are tall, on the bottom edges, so that it runs
    /// along the ground and the tables hide it where it passes behind them. In
    /// a workflow, whose steps are flat and stand close, halfway up, so that
    /// an arrow meets the middle of the side it points at. Connections joining the same two boxes run
    /// side by side.
    pub fn link_ends(&self, link: usize) -> Option<(Vec3, Vec3)> {
        let path = self.link_path(link)?;
        Some((path.point_at(0.0), path.point_at(1.0)))
    }

    /// The line a connection follows: straight between two boxes, a loop off
    /// one corner from a box to itself.
    pub fn link_path(&self, link: usize) -> Option<ConnectionPath> {
        let (first, second) = self.link(link)?;
        if first == second {
            return self.self_loop(link, first);
        }
        let (from, to) = match &self.source {
            Source::Schema(scene) => scene.link_anchors(link)?,
            Source::Workflow(scene) => scene.edge_anchors(link)?,
        };
        let (first, second) = self.link(link)?;
        let (from, to) = self
            .side_by_side(link)
            .unwrap_or((Vec3::from(from), Vec3::from(to)));
        let at_height = |anchor: Vec3, node: usize| {
            let height = self.link_height(self.transform(node)?);
            Some(Vec3::new(anchor.x, height, anchor.z))
        };
        Some(ConnectionPath::Line {
            from: at_height(from, first)?,
            to: at_height(to, second)?,
        })
    }

    /// The height at which connections join a box.
    fn link_height(&self, transform: Transform) -> f32 {
        let share = match self.source {
            Source::Schema(_) => BASE_CLEARANCE - 1.0,
            Source::Workflow(_) => 0.0,
        };
        transform.translation[1] + transform.scale[1].abs() * share
    }

    /// A curve leaving the `+X` side of a box, swinging round its corner and
    /// arriving on the `+Z` side. Several on one box nest inside each other.
    fn self_loop(&self, link: usize, node: usize) -> Option<ConnectionPath> {
        let strand = self.strands.get(link)?;
        let transform = self.transform(node)?;
        let centre = Vec3::from(transform.translation);
        let (half_x, half_z) = (transform.scale[0].abs(), transform.scale[2].abs());
        let place = (strand.index + 1) as f32 / (strand.count + 1) as f32;
        // Outer loops start farther from the corner.
        let inset = 1.0 - place;
        let outward = (strand.index + 1) as f32 / strand.count as f32;
        let reach = half_x.min(half_z) * (LOOP_REACH[0] + LOOP_REACH[1] * outward);
        let height = self.link_height(transform);
        let turned = Quat::from_rotation_y(transform.rotation[1]);
        let place = |x: f32, z: f32| {
            let offset = turned * Vec3::new(x, 0.0, z);
            Vec3::new(centre.x, height, centre.z) + offset
        };
        Some(ConnectionPath::Cubic {
            from: place(half_x, half_z * inset),
            control1: place(half_x + reach, half_z * inset),
            control2: place(half_x * inset, half_z + reach),
            to: place(half_x * inset, half_z),
        })
    }

    /// How closely curves are followed: finer in a graph of small boxes.
    pub(crate) fn tolerance(&self) -> f32 {
        TOLERANCE.min(self.arrow.width * 0.01).max(f32::EPSILON)
    }

    /// The ends of a connection that shares its two boxes with others, moved
    /// sideways into its own place. `None` for a connection on its own, or
    /// boxes stacked so that there is no sideways.
    fn side_by_side(&self, link: usize) -> Option<(Vec3, Vec3)> {
        let strand = self.strands.get(link).filter(|strand| strand.count > 1)?;
        let (first, second) = self.link(link)?;
        // Measured the same way for both directions, so that each connection
        // keeps its own side.
        let low = self.transform(first.min(second))?;
        let high = self.transform(first.max(second))?;
        let between = Vec3::from(high.translation) - Vec3::from(low.translation);
        let along = Vec3::new(between.x, 0.0, between.z).try_normalize()?;
        let room = [low, high]
            .iter()
            .map(|t| t.scale[0].abs().min(t.scale[2].abs()))
            .fold(f32::INFINITY, f32::min);
        let others = (strand.count - 1) as f32;
        let gap = (self.arrow.width * STRAND_GAP).min(2.0 * STRAND_SPREAD * room / others);
        let offset = Vec3::new(-along.z, 0.0, along.x) * (strand.index as f32 - others / 2.0) * gap;
        let end = |node: usize| {
            let toward = if node == first.min(second) {
                along
            } else {
                -along
            };
            Some(leaving(self.transform(node)?, offset, toward))
        };
        Some((end(first)?, end(second)?))
    }

    /// Where along a connection its caption goes, from 0 at its lower numbered
    /// box to 1: connections side by side take turns, so that captions do not
    /// land on each other.
    pub(crate) fn caption_point(&self, link: usize) -> Option<Vec3> {
        let path = self.link_path(link)?;
        let (first, second) = self.link(link)?;
        let strand = self.strands.get(link)?;
        let at = (strand.index + 1) as f32 / (strand.count + 1) as f32;
        Some(path.point_at(if first <= second { at } else { 1.0 - at }))
    }

    /// A connection as a straight arrow. Straight lines always take the same
    /// number of segments, so moving one can be done in place.
    pub fn connection(&self, link: usize, color: u32) -> Option<Connection> {
        Some(Connection::new(self.link_path(link)?, color).with_arrow(self.arrow))
    }

    /// Every connection, numbered as here. `color` picks each one's color.
    /// `None` if a connection has a position that is not finite.
    pub fn batch(&self, color: impl Fn(usize) -> u32) -> Option<ConnectionBatch> {
        let mut batch = ConnectionBatch::new();
        for link in 0..self.link_count() {
            batch.push(&self.connection(link, color(link))?, self.tolerance())?;
        }
        Some(batch)
    }

    /// Rewrites the listed connections of a batch made by
    /// [`GraphView::batch`].
    pub fn refresh(
        &self,
        batch: &mut ConnectionBatch,
        links: &[usize],
        color: impl Fn(usize) -> u32,
    ) {
        for &link in links {
            if let Some(connection) = self.connection(link, color(link)) {
                batch.replace(link, &connection, self.tolerance());
            }
        }
    }

    /// The node under a screen pixel.
    pub fn pick_node(
        &self,
        camera: &Camera,
        pixel: [f32; 2],
        width: f32,
        height: f32,
    ) -> Option<usize> {
        let [x, y] = pixel;
        match &self.source {
            Source::Schema(scene) => scene.pick(camera, x, y, width, height),
            Source::Workflow(scene) => scene.pick(camera, x, y, width, height),
        }
    }

    /// Where each box is on screen, for picking many points of one view.
    pub(crate) fn screen_index(&self, camera: &Camera, width: f32, height: f32) -> ScreenIndex {
        match &self.source {
            Source::Schema(scene) => scene.screen_index(camera, width, height),
            Source::Workflow(scene) => scene.screen_index(camera, width, height),
        }
    }

    /// Whether a box that is not inside `node` is in front of the middle of
    /// `node`'s top. `index` is [`Self::screen_index`] of the same view.
    pub(crate) fn is_covered(
        &self,
        node: usize,
        index: &ScreenIndex,
        camera: &Camera,
        width: f32,
        height: f32,
    ) -> bool {
        let Some(transform) = self.transform(node) else {
            return false;
        };
        let [x, y] =
            camera.project_point(transform.transform_point([0.0, 1.0, 0.0]), width, height);
        let hit = match &self.source {
            Source::Schema(scene) => scene.pick_with_index(index, camera, x, y, width, height),
            Source::Workflow(scene) => scene.pick_with_index(index, camera, x, y, width, height),
        };
        let Some(mut at) = hit else {
            return false;
        };
        // Up from the box in front: covered unless that leads to `node`.
        while at != node {
            match self.parent(at) {
                Some(parent) => at = parent,
                None => return true,
            }
        }
        false
    }

    /// The boxes wholly inside a rectangle of the screen, given as any two
    /// opposite corners `[x0, y0, x1, y1]`: all of a box's corners must be in
    /// it, so a container is only taken when it is enclosed with all it holds.
    /// The branches of conditions are not steps and are left out.
    pub fn nodes_inside(
        &self,
        camera: &Camera,
        [x0, y0, x1, y1]: [f32; 4],
        width: f32,
        height: f32,
    ) -> Vec<usize> {
        let (across, down) = (x0.min(x1)..=x0.max(x1), y0.min(y1)..=y0.max(y1));
        (0..self.node_count())
            .filter(|&node| !self.is_lane(node))
            .filter(|&node| {
                self.screen_bounds(node, camera, width, height).is_some_and(
                    |[left, top, right, bottom]| {
                        across.contains(&left)
                            && across.contains(&right)
                            && down.contains(&top)
                            && down.contains(&bottom)
                    },
                )
            })
            .collect()
    }

    /// The rectangle of the screen a box covers, as `[left, top, right,
    /// bottom]`. `None` for an unknown node, or one reaching behind the camera.
    pub fn screen_bounds(
        &self,
        node: usize,
        camera: &Camera,
        width: f32,
        height: f32,
    ) -> Option<[f32; 4]> {
        let (mesh, transform) = (self.mesh(node)?, self.transform(node)?);
        let empty = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        mesh.vertices()
            .iter()
            .try_fold(empty, |[left, top, right, bottom], &vertex| {
                let corner = transform.transform_point(vertex);
                if camera.is_behind_near_plane(corner) {
                    return None;
                }
                let [x, y] = camera.project_point(corner, width, height);
                Some([left.min(x), top.min(y), right.max(x), bottom.max(y)])
            })
    }

    /// Whether `node` is `ancestor` or nested anywhere inside it.
    pub fn is_within(&self, node: usize, ancestor: usize) -> bool {
        match &self.source {
            Source::Schema(_) => node == ancestor,
            Source::Workflow(scene) => scene.is_within(node, ancestor),
        }
    }

    /// The container a node sits in.
    pub fn parent(&self, node: usize) -> Option<usize> {
        self.workflow()?.nodes.get(node)?.parent
    }

    /// Whether both ends of connection `link` are somewhere inside `node`, so
    /// that the connection is drawn on top of it.
    pub(crate) fn link_is_inside(&self, link: usize, node: usize) -> bool {
        let inside = |mut at: usize| {
            while let Some(parent) = self.parent(at) {
                if parent == node {
                    return true;
                }
                at = parent;
            }
            false
        };
        self.link(link)
            .is_some_and(|(from, to)| inside(from) && inside(to))
    }

    /// The two ends of a connection, as `from → to`.
    pub fn link_title(&self, link: usize) -> Option<String> {
        let (from, to) = self.link(link)?;
        Some(format!("{} → {}", self.label(from)?, self.label(to)?))
    }

    /// Whether `node` is a branch of a condition, which is not a step.
    pub fn is_lane(&self, node: usize) -> bool {
        self.workflow()
            .and_then(|workflow| workflow.nodes.get(node))
            .is_some_and(|node| matches!(node.kind, NodeKind::Lane(_)))
    }

    /// The workflow shown, if it is one.
    pub fn workflow(&self) -> Option<&Workflow> {
        match &self.source {
            Source::Schema(_) => None,
            Source::Workflow(scene) => Some(scene.workflow()),
        }
    }

    /// Puts everything back where the layout put it and reports what that
    /// changed. `None` if nothing had been moved.
    pub fn restore_layout(&mut self) -> Option<Moved> {
        let moved = match &self.source {
            Source::Schema(scene) => scene.is_moved(),
            Source::Workflow(scene) => scene.is_moved(),
        };
        if !moved {
            return None;
        }
        let before: Vec<_> = (0..self.node_count())
            .map(|node| self.transform(node))
            .collect();
        match &mut self.source {
            Source::Schema(scene) => scene.restore_layout(),
            Source::Workflow(scene) => scene.restore_layout(),
        }
        let nodes: Vec<usize> = (0..self.node_count())
            .filter(|&node| self.transform(node) != before[node])
            .collect();
        let links = self.links_touching(&nodes);
        Some(Moved { nodes, links })
    }

    /// The connections that end on any of `nodes`, each listed once.
    fn links_touching(&self, nodes: &[usize]) -> Vec<usize> {
        let mut links: Vec<usize> = nodes
            .iter()
            .flat_map(|&node| self.links_of(node).iter().copied())
            .collect();
        links.sort_unstable();
        links.dedup();
        links
    }

    /// Moves a node, with everything it contains, by `offset` and reports
    /// what changed. `None`, changing nothing, for an unknown node or an
    /// offset that is not finite.
    pub fn move_node(&mut self, node: usize, offset: [f32; 3]) -> Option<Moved> {
        let nodes = match &mut self.source {
            Source::Schema(scene) => {
                if !scene.move_table(node, offset) {
                    return None;
                }
                vec![node]
            }
            Source::Workflow(scene) => {
                if !scene.move_node(node, offset) {
                    return None;
                }
                let graph = scene.graph();
                let mut stack: Vec<_> = scene.object_id(node).into_iter().collect();
                let mut within = Vec::new();
                while let Some(id) = stack.pop() {
                    within.extend(scene.node_of(id));
                    stack.extend_from_slice(graph.children(id));
                }
                within.sort_unstable();
                within
            }
        };
        let links = self.links_touching(&nodes);
        Some(Moved { nodes, links })
    }

    /// Turns a node to `yaw` radians round the upright axis, with everything it
    /// contains, and reports what changed. `None`, changing nothing, for an
    /// unknown node or an angle that is not finite.
    pub fn turn_node(&mut self, node: usize, yaw: f32) -> Option<Moved> {
        let half = self.transform(node)?.scale;
        yaw.is_finite().then(|| self.shape(node, yaw, half))?
    }

    /// Gives a node the half extents `half`, kept between a quarter and eight
    /// times what the layout made it. Its base stays where it is, and what it
    /// contains stays on its top. `None`, changing nothing, for an unknown
    /// node or a size that is not finite.
    pub fn resize_node(&mut self, node: usize, half: [f32; 3]) -> Option<Moved> {
        let yaw = self.transform(node)?.rotation[1];
        let laid_out = match &self.source {
            Source::Schema(scene) => scene.laid_out(node)?.scale,
            Source::Workflow(scene) => scene.laid_out(node)?.scale,
        };
        if !half.iter().all(|value| value.is_finite()) {
            return None;
        }
        let half = std::array::from_fn(|axis| {
            half[axis].clamp(laid_out[axis] * SIZES[0], laid_out[axis] * SIZES[1])
        });
        self.shape(node, yaw, half)
    }

    fn shape(&mut self, node: usize, yaw: f32, half: [f32; 3]) -> Option<Moved> {
        let shaped = match &mut self.source {
            Source::Schema(scene) => scene.shape_table(node, yaw, half),
            Source::Workflow(scene) => scene.shape_node(node, yaw, half),
        };
        // Moving by nothing reports the node, all it holds and their lines.
        shaped.then(|| self.move_node(node, [0.0; 3]))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_schema, parse_workflow};

    fn schema() -> GraphView {
        let json = r#"{"tables":[
            {"name":"a","columns":[{"name":"id","type":"int"}]},
            {"name":"b","columns":[{"name":"id","type":"int"}]},
            {"name":"c","columns":[{"name":"id","type":"int"}]}],
          "relations":[
            {"from_table":"a","from_column":"id","to_table":"b","to_column":"id"},
            {"from_table":"b","from_column":"id","to_table":"c","to_column":"id"},
            {"from_table":"c","from_column":"id","to_table":"c","to_column":"id"}]}"#;
        GraphView::from_schema(SchemaScene::new(parse_schema(json).expect("schema")))
    }

    fn workflow() -> GraphView {
        let json = include_str!("../../../examples/workflows/Order_Processing.flow.json");
        GraphView::from_workflow(WorkflowScene::new(
            parse_workflow(json).expect("workflow"),
            None,
        ))
    }

    fn blue(_: usize) -> u32 {
        0x4ab8d8
    }

    #[test]
    fn connections_are_listed_on_both_their_ends_once() {
        let view = schema();
        assert_eq!((view.node_count(), view.link_count()), (3, 3));
        assert_eq!(view.links_of(0), [0]);
        assert_eq!(view.links_of(1), [0, 1]);
        // The table that refers to itself lists that relation once.
        assert_eq!(view.links_of(2), [1, 2]);
        assert_eq!(view.label(2), Some("c"));
    }

    #[test]
    fn a_connection_from_a_box_to_itself_loops_round_its_corner() {
        let mut view = schema();
        for _ in 0..2 {
            let table = view.transform(2).expect("table");
            let corner = [
                table.translation[0] + table.scale[0],
                table.translation[2] + table.scale[2],
            ];
            let path = view.link_path(2).expect("path");
            let middle = path.point_at(0.5);
            assert!(middle.x > corner[0] && middle.z > corner[1]);
            let (from, to) = view.link_ends(2).expect("ends");
            assert!((from.x - corner[0]).abs() < 1.0e-4 && from.z < corner[1]);
            assert!((to.z - corner[1]).abs() < 1.0e-4 && to.x < corner[0]);
            // Drawn as a curve, and it follows its table.
            let batch = view.batch(blue).expect("finite");
            assert!(batch.vertices_of(2).len() > 8);
            view.move_node(2, [1.0, 0.0, 1.0]).expect("moves");
        }
    }

    #[test]
    fn moving_and_refreshing_equals_building_from_scratch() {
        for mut view in [schema(), workflow()] {
            let mut batch = view.batch(blue).expect("finite");
            assert_eq!(batch.len(), view.link_count());
            for step in 0..view.node_count() {
                let node = step * 7 % view.node_count();
                let before: Vec<_> = (0..view.node_count()).map(|n| view.transform(n)).collect();
                let moved = view
                    .move_node(node, [0.7, 0.1 * step as f32, -0.4])
                    .expect("valid move");
                assert!(moved.nodes.contains(&node));
                // Exactly the reported nodes changed.
                for (other, old) in before.iter().enumerate() {
                    assert_eq!(view.transform(other) != *old, moved.nodes.contains(&other));
                }
                view.refresh(&mut batch, &moved.links, blue);
                assert_eq!(batch, view.batch(blue).expect("finite"), "node {node}");
            }
        }
    }

    /// Three relations between `a` and `b`, one of them the other way, and
    /// one from `a` to `c`.
    fn doubled() -> GraphView {
        let table = |name: &str| {
            format!(
                r#"{{"name":"{name}","columns":[{{"name":"id","type":"uuid"}},{{"name":"x","type":"uuid"}},{{"name":"y","type":"uuid"}}]}}"#
            )
        };
        let relation = |from: &str, column: &str, to: &str| {
            format!(
                r#"{{"from_table":"{from}","from_column":"{column}","to_table":"{to}","to_column":"id"}}"#
            )
        };
        let json = format!(
            r#"{{"tables":[{},{},{}],"relations":[{},{},{},{}]}}"#,
            table("a"),
            table("b"),
            table("c"),
            relation("a", "x", "b"),
            relation("a", "y", "b"),
            relation("b", "x", "a"),
            relation("a", "id", "c"),
        );
        GraphView::from_schema(SchemaScene::new(
            crate::parse_schema(&json).expect("valid schema"),
        ))
    }

    #[test]
    fn connections_between_the_same_boxes_run_side_by_side() {
        let mut view = doubled();
        for moved in [None, Some([2.5, 0.0, -1.5])] {
            if let Some(offset) = moved {
                view.move_node(1, offset).expect("moves");
            }
            let middles: Vec<Vec3> = (0..3)
                .map(|link| {
                    let (from, to) = view.link_ends(link).expect("ends");
                    // Both ends stay on the edge of their box.
                    for (point, node) in [
                        (from, view.link(link).unwrap().0),
                        (to, view.link(link).unwrap().1),
                    ] {
                        let t = view.transform(node).expect("node");
                        let x = (point.x - t.translation[0]).abs() / t.scale[0];
                        let z = (point.z - t.translation[2]).abs() / t.scale[2];
                        assert!((x.max(z) - 1.0).abs() < 1.0e-4, "{x} {z}");
                    }
                    from.midpoint(to)
                })
                .collect();
            let (a, b) = (view.transform(0).unwrap(), view.transform(1).unwrap());
            let between = Vec3::from(b.translation) - Vec3::from(a.translation);
            let along = Vec3::new(between.x, 0.0, between.z).normalize();
            let sideways = Vec3::new(-along.z, 0.0, along.x);
            let mut places: Vec<f32> = middles.iter().map(|m| m.dot(sideways)).collect();
            places.sort_by(f32::total_cmp);
            for pair in places.windows(2) {
                assert!(pair[1] - pair[0] > view.arrow.width, "{places:?}");
            }
        }
    }

    #[test]
    fn a_connection_on_its_own_runs_between_the_box_centres() {
        let view = doubled();
        let (from, to) = view.link_ends(3).expect("ends");
        let (a, c) = (view.transform(0).unwrap(), view.transform(2).unwrap());
        let between = Vec3::from(c.translation) - Vec3::from(a.translation);
        let line = to - from;
        assert!((between.x * line.z - between.z * line.x).abs() < 1.0e-4);
        assert_eq!(view.caption_point(3), Some(from.lerp(to, 0.5)));
        // Those side by side put their captions at different distances.
        let along = |link: usize| {
            let (from, to) = view.link_ends(link).expect("ends");
            let at = view.caption_point(link).expect("caption");
            let part = (at - from).length() / (to - from).length();
            if view.link(link).unwrap().0 == 0 {
                part
            } else {
                1.0 - part
            }
        };
        for (link, expected) in [(0, 0.25), (1, 0.5), (2, 0.75)] {
            assert!((along(link) - expected).abs() < 1.0e-4, "{link}");
        }
    }

    #[test]
    fn connections_stay_on_the_boxes_of_a_large_schema() {
        let table = |index: usize| {
            format!(r#"{{"name":"t{index}","columns":[{{"name":"id","type":"uuid"}}]}}"#)
        };
        let tables: Vec<String> = (0..1500).map(table).collect();
        let relations: Vec<String> = (1..1500)
            .map(|index| {
                format!(
                    r#"{{"from_table":"t{}","from_column":"id","to_table":"t{index}","to_column":"id"}}"#,
                    index / 3
                )
            })
            .collect();
        let json = format!(
            r#"{{"tables":[{}],"relations":[{}]}}"#,
            tables.join(","),
            relations.join(",")
        );
        let view = GraphView::from_schema(SchemaScene::new(
            crate::parse_schema(&json).expect("valid schema"),
        ));
        let (from, _) = view.link_ends(0).expect("ends");
        let t = view.transform(view.link(0).expect("link").0).expect("node");
        // The boxes are tiny here; the gap above their base is tinier still.
        let above = from.y - (t.translation[1] - t.scale[1]);
        assert!(
            above > 0.0 && above < t.scale[0] * 0.1,
            "{above} {:?}",
            t.scale
        );
    }

    #[test]
    fn connections_join_tables_at_the_bottom_and_steps_halfway_up() {
        for (view, side) in [(schema(), BASE_CLEARANCE - 1.0), (workflow(), 0.0)] {
            for link in 0..view.link_count() {
                let (from, to) = view.link(link).expect("link");
                let (start, end) = view.link_ends(link).expect("ends");
                for (point, node) in [(start, from), (end, to)] {
                    let t = view.transform(node).expect("node");
                    let off = point.y - (t.translation[1] + t.scale[1] * side);
                    assert!(off.abs() < 1.0e-6, "{off}");
                    assert!((point.x - t.translation[0]).abs() <= t.scale[0] + 1.0e-4);
                    assert!((point.z - t.translation[2]).abs() <= t.scale[2] + 1.0e-4);
                }
            }
        }
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        Vec3::from(a).distance(Vec3::from(b)) < 1.0e-4
    }

    #[test]
    fn turning_a_container_turns_its_contents_and_keeps_connections_on_the_sides() {
        let mut view = workflow();
        let container = (0..view.node_count())
            .find(|&node| view.parent(node).is_none() && view.is_container(node))
            .expect("container");
        let child = (0..view.node_count())
            .find(|&node| view.parent(node) == Some(container))
            .expect("child");
        let at = |view: &GraphView, node: usize| view.transform(node).expect("node");
        let (middle, before) = (at(&view, container), at(&view, child));
        let quarter = std::f32::consts::FRAC_PI_2;
        let moved = view.turn_node(container, quarter).expect("turned");
        assert!(moved.nodes.contains(&child));
        let after = at(&view, child);
        let offset = Vec3::from(before.translation) - Vec3::from(middle.translation);
        let turned = Vec3::from(middle.translation) + Quat::from_rotation_y(quarter) * offset;
        assert!(close(after.translation, turned.to_array()), "{after:?}");
        assert!((after.rotation[1] - quarter).abs() < 1.0e-4);
        // A move is still the world's, inside a turned container.
        view.move_node(child, [0.5, 0.0, 0.0]).expect("moved");
        let shifted = [turned.x + 0.5, turned.y, turned.z];
        assert!(close(at(&view, child).translation, shifted));
        // Every end is on its box's side, as the box now stands.
        for link in 0..view.link_count() {
            let (from, to) = view.link(link).expect("link");
            let (start, end) = view.link_ends(link).expect("ends");
            for (point, node) in [(start, from), (end, to)] {
                let t = at(&view, node);
                let own =
                    Quat::from_rotation_y(-t.rotation[1]) * (point - Vec3::from(t.translation));
                let out = (own.x.abs() / t.scale[0]).max(own.z.abs() / t.scale[2]);
                assert!((out - 1.0).abs() < 1.0e-3, "{out}");
            }
        }
    }

    #[test]
    fn resizing_keeps_the_base_and_what_stands_on_top() {
        let mut view = workflow();
        let container = (0..view.node_count())
            .find(|&node| view.parent(node).is_none() && view.is_container(node))
            .expect("container");
        let child = (0..view.node_count())
            .find(|&node| view.parent(node) == Some(container))
            .expect("child");
        let at = |view: &GraphView, node: usize| view.transform(node).expect("node");
        let (old, held) = (at(&view, container), at(&view, child));
        let [x, y, z] = old.scale;
        view.resize_node(container, [x * 2.0, y * 3.0, z])
            .expect("resized");
        let new = at(&view, container);
        assert_eq!(new.scale, [x * 2.0, y * 3.0, z]);
        let base = |t: Transform| t.translation[1] - t.scale[1];
        assert!((base(new) - base(old)).abs() < 1.0e-5);
        let gap = |parent: Transform, child: Transform| {
            base(child) - (parent.translation[1] + parent.scale[1])
        };
        assert!((gap(new, at(&view, child)) - gap(old, held)).abs() < 1.0e-5);
        // Sizes stay sensible.
        view.resize_node(container, [0.0, -1.0, 1.0e9])
            .expect("clamped");
        let small = at(&view, container).scale;
        assert_eq!(small, [x * SIZES[0], y * SIZES[0], z * SIZES[1]]);
        assert!(view.resize_node(container, [f32::NAN, 1.0, 1.0]).is_none());
        assert!(view.turn_node(view.node_count(), 1.0).is_none());
    }

    #[test]
    fn restoring_undoes_turning_and_resizing() {
        for mut view in [schema(), workflow()] {
            let original: Vec<_> = (0..view.node_count()).map(|n| view.transform(n)).collect();
            view.turn_node(0, 1.0).expect("turned");
            let [x, y, z] = view.transform(0).expect("node").scale;
            view.resize_node(0, [x * 2.0, y * 2.0, z]).expect("resized");
            view.restore_layout().expect("something had changed");
            for (node, before) in original.iter().enumerate() {
                assert_eq!(view.transform(node), *before);
            }
            assert_eq!(view.restore_layout(), None);
        }
    }

    #[test]
    fn restoring_undoes_every_move_and_says_what_it_changed() {
        for mut view in [schema(), workflow()] {
            assert_eq!(view.restore_layout(), None);
            let original: Vec<_> = (0..view.node_count()).map(|n| view.transform(n)).collect();
            let plain = view.batch(blue).expect("finite");
            let mut batch = plain.clone();
            for node in [0, view.node_count() - 1] {
                let moved = view.move_node(node, [1.5, 0.25, -2.0]).expect("known");
                view.refresh(&mut batch, &moved.links, blue);
            }
            let restored = view.restore_layout().expect("something had moved");
            for (node, before) in original.iter().enumerate() {
                assert_eq!(view.transform(node), *before);
            }
            assert!(restored.nodes.contains(&0));
            view.refresh(&mut batch, &restored.links, blue);
            assert_eq!(batch, plain);
            assert_eq!(view.restore_layout(), None);
        }
    }

    #[test]
    fn a_container_takes_its_contents_along() {
        let mut view = workflow();
        let sizes: Vec<usize> = (0..view.node_count())
            .map(|node| {
                view.move_node(node, [0.0, 0.0, 0.0])
                    .expect("known node")
                    .nodes
                    .len()
            })
            .collect();
        assert!(sizes.iter().any(|&count| count > 1), "{sizes:?}");
        assert!(view.move_node(view.node_count(), [1.0; 3]).is_none());
        assert!(view.move_node(0, [f32::NAN, 0.0, 0.0]).is_none());
    }

    #[test]
    fn a_moved_table_is_picked_where_it_now_is() {
        let mut view = schema();
        let camera = Camera::top();
        view.move_node(0, [0.0, 3.0, 0.0]).expect("valid move");
        let centre = view.transform(0).expect("table").translation;
        let at = camera.project_point(centre, 800.0, 600.0);
        assert_eq!(view.pick_node(&camera, at, 800.0, 600.0), Some(0));
    }
}
