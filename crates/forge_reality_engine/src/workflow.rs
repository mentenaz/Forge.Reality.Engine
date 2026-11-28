// SPDX-License-Identifier: GPL-3.0-or-later
//! Workflow model: actions, nested containers and `runAfter` edges.
//!
//! This module is presentation-independent. It parses a `*.flow.json`
//! workflow, optionally reads its `*.flow.layout.json` positions, and places
//! every node in world space: containers are flat slabs, their children sit
//! on top of them, and edges follow `runAfter` dependencies.
//!
//! Path scheme (matches the layout file keys): top-level actions use their
//! key, children of `Foreach`/`Until` use `parent/key`, `If` children use
//! `parent/then/key` and `parent/else/key`, and `Try` children use
//! `parent/try/key` and `parent/catch/key`.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::schema::{footprint_exit, point_in_polygon};
use crate::{Camera, Mesh, ScreenIndex, Transform, box_screen_bounds};

const NODE_WIDTH: f32 = 180.0;
const NODE_HEIGHT: f32 = 70.0;
const PADDING: f32 = 20.0;
const LANE_GAP: f32 = 30.0;
const AUTO_COLUMN_GAP: f32 = 40.0;
const AUTO_ROW_GAP: f32 = 60.0;
const MAX_LAYOUT_RADIUS: f32 = 2.4;
const ACTION_HALF_HEIGHT: f32 = 0.07;
const CONTAINER_HALF_HEIGHT: f32 = 0.02;
const LANE_HALF_HEIGHT: f32 = 0.012;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    Foreach,
    Until,
    If,
    Try,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneKind {
    Then,
    Else,
    Try,
    Catch,
}

impl LaneKind {
    fn key(self) -> &'static str {
        match self {
            Self::Then => "then",
            Self::Else => "else",
            Self::Try => "try",
            Self::Catch => "catch",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Then => "Then",
            Self::Else => "Else",
            Self::Try => "Try",
            Self::Catch => "Catch",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Action,
    Container(ContainerKind),
    /// A branch of an `If` or `Try` container.
    Lane(LaneKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Succeeded,
    Failed,
    Skipped,
    TimedOut,
    Other(String),
}

impl Outcome {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Succeeded => "Succeeded",
            Self::Failed => "Failed",
            Self::Skipped => "Skipped",
            Self::TimedOut => "TimedOut",
            Self::Other(name) => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkflowNode {
    /// Slash-separated path, identical to the layout file key.
    pub path: String,
    pub key: String,
    pub label: String,
    /// The `type` field as written (for lanes: `"lane"`).
    pub action_type: String,
    pub kind: NodeKind,
    pub parent: Option<usize>,
    pub depth: usize,
    pub inputs: Option<Value>,
}

/// `to` runs after `from`, when `from` finishes with one of `outcomes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowEdge {
    pub from: usize,
    pub to: usize,
    pub outcomes: Vec<Outcome>,
}

impl WorkflowEdge {
    /// `true` when the edge only fires on failure-like outcomes.
    pub fn is_failure_path(&self) -> bool {
        !self.outcomes.is_empty()
            && self
                .outcomes
                .iter()
                .all(|outcome| matches!(outcome, Outcome::Failed | Outcome::TimedOut))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub nodes: Vec<WorkflowNode>,
    pub edges: Vec<WorkflowEdge>,
}

/// A search hit: higher scores rank first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchMatch {
    pub node: usize,
    pub score: u32,
}

impl Workflow {
    /// Finds actions and containers matching every whitespace-separated term
    /// of `query` (case-insensitive) in their label, key, type, path or
    /// inputs. Name matches outrank type and path matches, which outrank
    /// matches inside inputs. Branch lanes are not searchable. Results are
    /// sorted best first; an empty query returns nothing.
    pub fn search(&self, query: &str) -> Vec<SearchMatch> {
        let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        for (index, node) in self.nodes.iter().enumerate() {
            if matches!(node.kind, NodeKind::Lane(_)) {
                continue;
            }
            let label = node.label.to_lowercase();
            let key = node.key.to_lowercase();
            let action_type = node.action_type.to_lowercase();
            let path = node.path.to_lowercase();
            let inputs = node
                .inputs
                .as_ref()
                .map(|inputs| inputs.to_string().to_lowercase())
                .unwrap_or_default();

            let mut total = 0;
            let mut every_term_matches = true;
            for term in &terms {
                let best = field_score(&label, term, [100, 80, 60])
                    .max(field_score(&key, term, [90, 70, 55]))
                    .max(field_score(&action_type, term, [50, 45, 40]))
                    .max(if path.contains(term.as_str()) { 35 } else { 0 })
                    .max(if inputs.contains(term.as_str()) {
                        20
                    } else {
                        0
                    });
                if best == 0 {
                    every_term_matches = false;
                    break;
                }
                total += best;
            }
            if every_term_matches {
                matches.push(SearchMatch {
                    node: index,
                    score: total,
                });
            }
        }
        matches.sort_by(|left, right| {
            right
                .score
                .cmp(&left.score)
                .then(left.node.cmp(&right.node))
        });
        matches
    }
}

/// Score for a field: `[exact, prefix, contains]`, or 0 for no match.
/// Distance from `point` to the segment `start`-`end`.
fn distance_to_segment(point: [f32; 2], start: [f32; 2], end: [f32; 2]) -> f32 {
    let segment = [end[0] - start[0], end[1] - start[1]];
    let length_squared = segment[0] * segment[0] + segment[1] * segment[1];
    let t = if length_squared > 1.0e-9 {
        (((point[0] - start[0]) * segment[0] + (point[1] - start[1]) * segment[1]) / length_squared)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    let closest = [start[0] + segment[0] * t, start[1] + segment[1] * t];
    (point[0] - closest[0]).hypot(point[1] - closest[1])
}

pub(crate) fn field_score(field: &str, term: &str, [exact, prefix, contains]: [u32; 3]) -> u32 {
    if field == term {
        exact
    } else if field.starts_with(term) {
        prefix
    } else if field.contains(term) {
        contains
    } else {
        0
    }
}

#[derive(Debug)]
pub enum WorkflowError {
    Parse(String),
    InvalidAction { path: String, reason: String },
    UnknownRunAfter { path: String, missing: String },
    CyclicRunAfter { scope: String },
    InvalidLayout(String),
}

impl std::fmt::Display for WorkflowError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(message) => write!(formatter, "invalid workflow JSON: {message}"),
            Self::InvalidAction { path, reason } => {
                write!(formatter, "invalid action `{path}`: {reason}")
            }
            Self::UnknownRunAfter { path, missing } => {
                write!(
                    formatter,
                    "action `{path}` runs after unknown action `{missing}`"
                )
            }
            Self::CyclicRunAfter { scope } => {
                write!(formatter, "runAfter dependencies form a cycle in `{scope}`")
            }
            Self::InvalidLayout(message) => write!(formatter, "invalid layout JSON: {message}"),
        }
    }
}

impl std::error::Error for WorkflowError {}

/// Parses and validates a workflow from JSON.
pub fn parse_workflow(json: &str) -> Result<Workflow, WorkflowError> {
    let root: Value =
        serde_json::from_str(json).map_err(|error| WorkflowError::Parse(error.to_string()))?;
    let object = root
        .as_object()
        .ok_or_else(|| WorkflowError::Parse("workflow must be a JSON object".into()))?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .map_or_else(|| id.clone(), str::to_string);

    let mut builder = Builder::default();
    if let Some(actions) = object.get("actions") {
        let actions = actions
            .as_object()
            .ok_or_else(|| WorkflowError::InvalidAction {
                path: String::new(),
                reason: "`actions` must be an object".into(),
            })?;
        builder.add_scope(actions, None, "", 0)?;
    }
    Ok(Workflow {
        id,
        name,
        nodes: builder.nodes,
        edges: builder.edges,
    })
}

#[derive(Default)]
struct Builder {
    nodes: Vec<WorkflowNode>,
    edges: Vec<WorkflowEdge>,
}

impl Builder {
    fn add_scope(
        &mut self,
        actions: &Map<String, Value>,
        parent: Option<usize>,
        prefix: &str,
        depth: usize,
    ) -> Result<(), WorkflowError> {
        let mut keys: Vec<&String> = actions.keys().collect();
        keys.sort();

        let mut created: Vec<(usize, &Map<String, Value>)> = Vec::new();
        let mut index_by_key: HashMap<&str, usize> = HashMap::new();
        for key in keys {
            let path = join_path(prefix, key);
            let object = actions[key]
                .as_object()
                .ok_or_else(|| WorkflowError::InvalidAction {
                    path: path.clone(),
                    reason: "action must be an object".into(),
                })?;
            let action_type = object
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let kind = match container_kind(&action_type) {
                Some(container) => NodeKind::Container(container),
                None => NodeKind::Action,
            };
            let index = self.nodes.len();
            self.nodes.push(WorkflowNode {
                path,
                key: key.clone(),
                label: object
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or(key)
                    .to_string(),
                action_type,
                kind,
                parent,
                depth,
                inputs: object.get("inputs").cloned(),
            });
            index_by_key.insert(key.as_str(), index);
            created.push((index, object));
        }

        for &(index, object) in &created {
            self.add_children(index, object, depth)?;
        }

        let edge_start = self.edges.len();
        for &(index, object) in &created {
            let Some(run_after) = object.get("runAfter").and_then(Value::as_object) else {
                continue;
            };
            let mut dependencies: Vec<(&String, &Value)> = run_after.iter().collect();
            dependencies.sort_by(|left, right| left.0.cmp(right.0));
            for (dependency, outcomes) in dependencies {
                let from = *index_by_key.get(dependency.as_str()).ok_or_else(|| {
                    WorkflowError::UnknownRunAfter {
                        path: self.nodes[index].path.clone(),
                        missing: dependency.clone(),
                    }
                })?;
                self.edges.push(WorkflowEdge {
                    from,
                    to: index,
                    outcomes: parse_outcomes(outcomes),
                });
            }
        }

        let scope: Vec<usize> = created.iter().map(|(index, _)| *index).collect();
        if has_cycle(&scope, &self.edges[edge_start..]) {
            return Err(WorkflowError::CyclicRunAfter {
                scope: if prefix.is_empty() {
                    "<root>".into()
                } else {
                    prefix.into()
                },
            });
        }
        Ok(())
    }

    fn add_children(
        &mut self,
        index: usize,
        object: &Map<String, Value>,
        depth: usize,
    ) -> Result<(), WorkflowError> {
        let NodeKind::Container(container) = self.nodes[index].kind else {
            return Ok(());
        };
        let path = self.nodes[index].path.clone();
        let actions_of = |value: Option<&Value>| value.and_then(Value::as_object).cloned();
        match container {
            ContainerKind::Foreach | ContainerKind::Until => {
                if let Some(actions) = actions_of(object.get("actions")) {
                    self.add_scope(&actions, Some(index), &path, depth + 1)?;
                }
            }
            ContainerKind::If => {
                if let Some(actions) = actions_of(object.get("actions")) {
                    self.add_lane(index, LaneKind::Then, &actions, &path, depth)?;
                }
                let else_actions = actions_of(object.get("else").and_then(|e| e.get("actions")));
                if let Some(actions) = else_actions {
                    self.add_lane(index, LaneKind::Else, &actions, &path, depth)?;
                }
            }
            ContainerKind::Try => {
                if let Some(actions) = actions_of(object.get("actions")) {
                    self.add_lane(index, LaneKind::Try, &actions, &path, depth)?;
                }
                let catch_actions = actions_of(object.get("catch").and_then(|c| c.get("actions")));
                if let Some(actions) = catch_actions {
                    self.add_lane(index, LaneKind::Catch, &actions, &path, depth)?;
                }
            }
        }
        Ok(())
    }

    fn add_lane(
        &mut self,
        parent: usize,
        lane: LaneKind,
        actions: &Map<String, Value>,
        parent_path: &str,
        depth: usize,
    ) -> Result<(), WorkflowError> {
        let path = join_path(parent_path, lane.key());
        let index = self.nodes.len();
        self.nodes.push(WorkflowNode {
            path: path.clone(),
            key: lane.key().to_string(),
            label: lane.label().to_string(),
            action_type: "lane".to_string(),
            kind: NodeKind::Lane(lane),
            parent: Some(parent),
            depth: depth + 1,
            inputs: None,
        });
        self.add_scope(actions, Some(index), &path, depth + 2)
    }
}

fn join_path(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_string()
    } else {
        format!("{prefix}/{key}")
    }
}

fn container_kind(action_type: &str) -> Option<ContainerKind> {
    match action_type.to_ascii_lowercase().as_str() {
        "foreach" => Some(ContainerKind::Foreach),
        "until" => Some(ContainerKind::Until),
        "if" => Some(ContainerKind::If),
        "try" => Some(ContainerKind::Try),
        _ => None,
    }
}

fn parse_outcomes(value: &Value) -> Vec<Outcome> {
    value
        .as_array()
        .map(|outcomes| {
            outcomes
                .iter()
                .filter_map(Value::as_str)
                .map(|outcome| match outcome.to_ascii_lowercase().as_str() {
                    "succeeded" => Outcome::Succeeded,
                    "failed" => Outcome::Failed,
                    "skipped" => Outcome::Skipped,
                    "timedout" => Outcome::TimedOut,
                    _ => Outcome::Other(outcome.to_string()),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Kahn's algorithm over the edges whose endpoints are all in `scope`.
fn has_cycle(scope: &[usize], edges: &[WorkflowEdge]) -> bool {
    let mut in_degree: HashMap<usize, usize> = scope.iter().map(|&index| (index, 0)).collect();
    for edge in edges {
        if let Some(degree) = in_degree.get_mut(&edge.to) {
            *degree += 1;
        }
    }
    let mut ready: Vec<usize> = in_degree
        .iter()
        .filter(|(_, degree)| **degree == 0)
        .map(|(index, _)| *index)
        .collect();
    let mut visited = 0;
    while let Some(index) = ready.pop() {
        visited += 1;
        for edge in edges.iter().filter(|edge| edge.from == index) {
            if let Some(degree) = in_degree.get_mut(&edge.to) {
                *degree -= 1;
                if *degree == 0 {
                    ready.push(edge.to);
                }
            }
        }
    }
    visited != scope.len()
}

/// Saved 2D node positions, keyed by node path. Child positions are relative
/// to their parent container (or branch lane); top-level positions are
/// absolute.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkflowLayout {
    positions: HashMap<String, [f32; 2]>,
}

impl WorkflowLayout {
    pub fn position(&self, path: &str) -> Option<[f32; 2]> {
        self.positions.get(path).copied()
    }

    pub fn len(&self) -> usize {
        self.positions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.positions.keys().map(String::as_str)
    }
}

/// Parses a `*.flow.layout.json` file. Non-finite positions are rejected.
pub fn parse_workflow_layout(json: &str) -> Result<WorkflowLayout, WorkflowError> {
    let root: Value = serde_json::from_str(json)
        .map_err(|error| WorkflowError::InvalidLayout(error.to_string()))?;
    let mut layout = WorkflowLayout::default();
    let Some(positions) = root.get("positions") else {
        return Ok(layout);
    };
    let positions = positions
        .as_object()
        .ok_or_else(|| WorkflowError::InvalidLayout("`positions` must be an object".into()))?;
    for (path, value) in positions {
        let coordinates = value
            .as_array()
            .filter(|array| array.len() == 2)
            .and_then(|array| Some([array[0].as_f64()?, array[1].as_f64()?]))
            .filter(|pair| pair.iter().all(|coordinate| coordinate.is_finite()))
            .ok_or_else(|| {
                WorkflowError::InvalidLayout(format!("`{path}` must be two finite numbers"))
            })?;
        layout
            .positions
            .insert(path.clone(), [coordinates[0] as f32, coordinates[1] as f32]);
    }
    Ok(layout)
}

/// A node placed in world space as a box (scale holds the half extents).
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub node: usize,
    pub transform: Transform,
}

/// A workflow plus its world-space placement.
#[derive(Clone, Debug)]
pub struct WorkflowScene {
    workflow: Workflow,
    placements: Vec<Placement>,
    mesh: Mesh,
}

impl WorkflowScene {
    pub fn new(workflow: Workflow, layout: Option<&WorkflowLayout>) -> Self {
        let placements = place_nodes(&workflow, layout);
        Self {
            workflow,
            placements,
            mesh: Mesh::cube(),
        }
    }

    pub fn workflow(&self) -> &Workflow {
        &self.workflow
    }

    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    /// Box mesh shared by every node; scale it with the placement transform.
    pub fn box_mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// Bounding box of every node footprint on the X/Z plane, as `(min, max)`.
    pub fn footprint_bounds(&self) -> Option<([f32; 2], [f32; 2])> {
        if self.placements.is_empty() {
            return None;
        }
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for placement in &self.placements {
            let t = placement.transform;
            for (axis, scale_axis) in [(0, 0), (1, 2)] {
                let center = t.translation[if axis == 0 { 0 } else { 2 }];
                min[axis] = min[axis].min(center - t.scale[scale_axis]);
                max[axis] = max[axis].max(center + t.scale[scale_axis]);
            }
        }
        Some((min, max))
    }

    /// `true` when `node` is `ancestor` itself or nested anywhere inside it.
    pub fn is_within(&self, node: usize, ancestor: usize) -> bool {
        let mut current = Some(node);
        while let Some(index) = current {
            if index == ancestor {
                return true;
            }
            current = self.workflow.nodes.get(index).and_then(|node| node.parent);
        }
        false
    }

    /// Returns the nearest node under the screen point, if any. Children sit
    /// above their containers, so a child wins over the slab beneath it.
    pub fn pick(&self, camera: &Camera, x: f32, y: f32, width: f32, height: f32) -> Option<usize> {
        if !(x.is_finite() && y.is_finite() && width > 0.0 && height > 0.0) {
            return None;
        }
        let mut best: Option<(f32, usize)> = None;
        for placement in &self.placements {
            // Cheap screen-bounds test before projecting the whole mesh.
            let [x0, y0, x1, y1] = box_screen_bounds(camera, &placement.transform, width, height);
            if x < x0 - 1.0 || x > x1 + 1.0 || y < y0 - 1.0 || y > y1 + 1.0 {
                continue;
            }
            self.consider(placement, camera, [x, y], [width, height], &mut best);
        }
        best.map(|(_, node)| node)
    }

    /// Builds a screen-space index for `pick_with_index`. Build it once per
    /// frame, then use it for many picks (for example label occlusion).
    pub fn screen_index(&self, camera: &Camera, width: f32, height: f32) -> ScreenIndex {
        ScreenIndex::build(
            self.placements
                .iter()
                .enumerate()
                .map(|(index, placement)| {
                    (
                        index,
                        box_screen_bounds(camera, &placement.transform, width, height),
                    )
                }),
            width,
            height,
        )
    }

    /// Like `pick`, but only tests the nodes the index lists near the point.
    pub fn pick_with_index(
        &self,
        index: &ScreenIndex,
        camera: &Camera,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) -> Option<usize> {
        if !(x.is_finite() && y.is_finite() && width > 0.0 && height > 0.0) {
            return None;
        }
        let mut best: Option<(f32, usize)> = None;
        for candidate in index.candidates(x, y) {
            if let Some(placement) = self.placements.get(candidate) {
                self.consider(placement, camera, [x, y], [width, height], &mut best);
            }
        }
        best.map(|(_, node)| node)
    }

    fn consider(
        &self,
        placement: &Placement,
        camera: &Camera,
        point: [f32; 2],
        viewport: [f32; 2],
        best: &mut Option<(f32, usize)>,
    ) {
        let projected = self
            .mesh
            .project(camera, &placement.transform, viewport[0], viewport[1]);
        for face in projected.faces.iter().filter(|face| face.visible) {
            if point_in_polygon(point, &face.points)
                && best.is_none_or(|(depth, _)| face.depth > depth)
            {
                *best = Some((face.depth, placement.node));
            }
        }
    }

    /// Returns the connection nearest the screen point, if one passes within
    /// `tolerance` pixels of it.
    pub fn pick_edge(
        &self,
        camera: &Camera,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        tolerance: f32,
    ) -> Option<usize> {
        if !(x.is_finite() && y.is_finite() && width > 0.0 && height > 0.0 && tolerance >= 0.0) {
            return None;
        }
        let mut best: Option<(f32, usize)> = None;
        for edge_index in 0..self.workflow.edges.len() {
            let Some((start, end)) = self.edge_anchors(edge_index) else {
                continue;
            };
            let start = camera.project_point(start, width, height);
            let end = camera.project_point(end, width, height);
            let distance = distance_to_segment([x, y], start, end);
            if distance <= tolerance && best.is_none_or(|(nearest, _)| distance < nearest) {
                best = Some((distance, edge_index));
            }
        }
        best.map(|(_, edge_index)| edge_index)
    }

    /// Where an edge leaves its source box and enters its target box.
    pub fn edge_anchors(&self, edge_index: usize) -> Option<([f32; 3], [f32; 3])> {
        let edge = self.workflow.edges.get(edge_index)?;
        let from = self.placements.get(edge.from)?.transform;
        let to = self.placements.get(edge.to)?.transform;
        Some((
            footprint_exit(from, to.translation),
            footprint_exit(to, from.translation),
        ))
    }
}

fn place_nodes(workflow: &Workflow, layout: Option<&WorkflowLayout>) -> Vec<Placement> {
    let count = workflow.nodes.len();
    if count == 0 {
        return Vec::new();
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut roots = Vec::new();
    for (index, node) in workflow.nodes.iter().enumerate() {
        match node.parent {
            Some(parent) => children[parent].push(index),
            None => roots.push(index),
        }
    }

    // Parents are created before their children, so walking the indices in
    // reverse measures children before the containers that hold them.
    let mut size = vec![[NODE_WIDTH, NODE_HEIGHT]; count];
    let mut relative = vec![[0.0_f32; 2]; count];
    for index in (0..count).rev() {
        let members = &children[index];
        if members.is_empty() {
            if !matches!(workflow.nodes[index].kind, NodeKind::Action) {
                size[index] = [NODE_WIDTH + 2.0 * PADDING, NODE_HEIGHT + 2.0 * PADDING];
            }
            continue;
        }
        let is_branching = matches!(
            workflow.nodes[index].kind,
            NodeKind::Container(ContainerKind::If | ContainerKind::Try)
        );
        if is_branching {
            let mut x = PADDING;
            let mut tallest = 0.0_f32;
            for &lane in members {
                relative[lane] = [x, PADDING];
                x += size[lane][0] + LANE_GAP;
                tallest = tallest.max(size[lane][1]);
            }
            size[index] = [x - LANE_GAP + PADDING, PADDING + tallest + PADDING];
        } else {
            let positions = group_positions(members, workflow, layout, false);
            let (mut right, mut bottom) = (0.0_f32, 0.0_f32);
            for (&member, position) in members.iter().zip(&positions) {
                relative[member] = *position;
                right = right.max(position[0] + size[member][0]);
                bottom = bottom.max(position[1] + size[member][1]);
            }
            size[index] = [right + PADDING, bottom + PADDING];
        }
    }
    for (&root, position) in roots
        .iter()
        .zip(group_positions(&roots, workflow, layout, true))
    {
        relative[root] = position;
    }

    // Absolute pixel-space top-left corners, parents first.
    let mut absolute = vec![[0.0_f32; 2]; count];
    for index in 0..count {
        absolute[index] = match workflow.nodes[index].parent {
            Some(parent) => [
                absolute[parent][0] + relative[index][0],
                absolute[parent][1] + relative[index][1],
            ],
            None => relative[index],
        };
    }

    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for index in 0..count {
        for axis in 0..2 {
            min[axis] = min[axis].min(absolute[index][axis]);
            max[axis] = max[axis].max(absolute[index][axis] + size[index][axis]);
        }
    }
    let center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    let extent = ((max[0] - min[0]).max(max[1] - min[1]) / 2.0).max(1.0);
    let scale = (MAX_LAYOUT_RADIUS / extent).min(1.0 / NODE_WIDTH);

    let mut tops = vec![0.0_f32; count];
    let mut placements = Vec::with_capacity(count);
    for index in 0..count {
        let node = &workflow.nodes[index];
        let half_height = match node.kind {
            NodeKind::Action => ACTION_HALF_HEIGHT,
            NodeKind::Container(_) => CONTAINER_HALF_HEIGHT,
            NodeKind::Lane(_) => LANE_HALF_HEIGHT,
        };
        let base = node.parent.map_or(0.0, |parent| tops[parent]);
        let y = base + half_height;
        tops[index] = y + half_height;
        placements.push(Placement {
            node: index,
            transform: Transform::new(
                [
                    (absolute[index][0] + size[index][0] / 2.0 - center[0]) * scale,
                    y,
                    (absolute[index][1] + size[index][1] / 2.0 - center[1]) * scale,
                ],
                [0.0; 3],
                [
                    size[index][0] * scale / 2.0,
                    half_height,
                    size[index][1] * scale / 2.0,
                ],
            ),
        });
    }
    placements
}

/// Positions for sibling nodes: the layout file when it has an entry, and
/// otherwise a layered placement following `runAfter` order (flow runs down).
fn group_positions(
    members: &[usize],
    workflow: &Workflow,
    layout: Option<&WorkflowLayout>,
    is_root: bool,
) -> Vec<[f32; 2]> {
    let local: HashMap<usize, usize> = members
        .iter()
        .enumerate()
        .map(|(position, &index)| (index, position))
        .collect();
    // Only the edges between these siblings matter for layering.
    let group_edges: Vec<(usize, usize)> = workflow
        .edges
        .iter()
        .filter_map(|edge| Some((*local.get(&edge.from)?, *local.get(&edge.to)?)))
        .collect();
    let mut layer = vec![0_usize; members.len()];
    for _ in 0..members.len() {
        let mut changed = false;
        for &(from, to) in &group_edges {
            if layer[to] < layer[from] + 1 {
                layer[to] = layer[from] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let mut next_column: HashMap<usize, usize> = HashMap::new();
    let mut positions: Vec<[f32; 2]> = members
        .iter()
        .enumerate()
        .map(|(position, &index)| {
            let saved = layout.and_then(|layout| layout.position(&workflow.nodes[index].path));
            saved.unwrap_or_else(|| {
                let column = next_column.entry(layer[position]).or_insert(0);
                let at = [
                    PADDING + *column as f32 * (NODE_WIDTH + AUTO_COLUMN_GAP),
                    PADDING + layer[position] as f32 * (NODE_HEIGHT + AUTO_ROW_GAP),
                ];
                *column += 1;
                at
            })
        })
        .collect();

    // Keep children inside their container's padding.
    if !is_root && !positions.is_empty() {
        let min_x = positions.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        let min_y = positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let shift = [(PADDING - min_x).max(0.0), (PADDING - min_y).max(0.0)];
        for position in &mut positions {
            position[0] += shift[0];
            position[1] += shift[1];
        }
    }
    positions
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER_PROCESSING: &str =
        include_str!("../../../examples/workflows/Order_Processing.flow.json");
    const ORDER_LAYOUT: &str =
        include_str!("../../../examples/workflows/Order_Processing.flow.layout.json");

    fn node_index(workflow: &Workflow, path: &str) -> usize {
        workflow
            .nodes
            .iter()
            .position(|node| node.path == path)
            .unwrap_or_else(|| panic!("missing node `{path}`"))
    }

    #[test]
    fn parses_order_processing_nodes_and_edges() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        assert_eq!(workflow.name, "Order Processing");
        assert_eq!(workflow.nodes.len(), 31);
        assert_eq!(workflow.edges.len(), 18);
        assert_eq!(
            workflow.nodes.iter().filter(|n| n.parent.is_none()).count(),
            11
        );
    }

    #[test]
    fn failure_paths_are_identified() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let edge = |from: &str, to: &str| {
            let (from, to) = (node_index(&workflow, from), node_index(&workflow, to));
            workflow
                .edges
                .iter()
                .find(|edge| edge.from == from && edge.to == to)
                .unwrap_or_else(|| panic!("missing edge"))
        };
        assert!(edge("fetchOrder", "validate").is_failure_path());
        assert!(edge("validate", "handleError").is_failure_path());
        assert!(!edge("fetchCustomer", "validate").is_failure_path());
        // Mixed outcomes are not a pure failure path.
        assert!(!edge("waitForApi", "fetchOrder").is_failure_path());
    }

    #[test]
    fn containers_and_branch_lanes_use_layout_paths() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        for path in [
            "foreach/normalize",
            "foreach/tryCharge/try/chargeItem",
            "foreach/tryCharge/catch/logChargeFailure",
            "until/pollStatus",
            "ifVip/then/applyDiscount",
            "ifVip/else/standardPricing",
        ] {
            node_index(&workflow, path);
        }
        let lane = &workflow.nodes[node_index(&workflow, "ifVip/else")];
        assert_eq!(lane.kind, NodeKind::Lane(LaneKind::Else));
        assert_eq!(lane.parent, Some(node_index(&workflow, "ifVip")));
    }

    #[test]
    fn every_layout_key_maps_to_a_node() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let layout = parse_workflow_layout(ORDER_LAYOUT).expect("layout is valid");
        assert_eq!(layout.len(), 27);
        for path in layout.paths() {
            node_index(&workflow, path);
        }
    }

    #[test]
    fn children_sit_inside_and_above_their_parents() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let layout = parse_workflow_layout(ORDER_LAYOUT).expect("layout is valid");
        let scene = WorkflowScene::new(workflow, Some(&layout));
        for placement in scene.placements() {
            let node = &scene.workflow().nodes[placement.node];
            let Some(parent) = node.parent else { continue };
            let parent = &scene.placements()[parent].transform;
            let child = &placement.transform;
            for axis in [0, 2] {
                let offset = (child.translation[axis] - parent.translation[axis]).abs();
                assert!(
                    offset + child.scale[axis] <= parent.scale[axis] + 1.0e-4,
                    "`{}` leaves its parent on axis {axis}",
                    node.path
                );
            }
            assert!(
                child.translation[1] - child.scale[1]
                    >= parent.translation[1] + parent.scale[1] - 1.0e-6
            );
        }
    }

    #[test]
    fn placement_is_finite_and_bounded() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let layout = parse_workflow_layout(ORDER_LAYOUT).expect("layout is valid");
        let scene = WorkflowScene::new(workflow, Some(&layout));
        for placement in scene.placements() {
            assert!(
                placement
                    .transform
                    .translation
                    .iter()
                    .all(|c| c.is_finite())
            );
            assert!(placement.transform.translation[0].abs() <= MAX_LAYOUT_RADIUS + 1.0e-3);
            assert!(placement.transform.translation[2].abs() <= MAX_LAYOUT_RADIUS + 1.0e-3);
        }
        assert!(scene.edge_anchors(0).is_some());
        assert!(scene.edge_anchors(999).is_none());
    }

    #[test]
    fn missing_layout_falls_back_to_flow_order() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let scene = WorkflowScene::new(workflow, None);
        let z = |path: &str| {
            let index = node_index(scene.workflow(), path);
            scene.placements()[index].transform.translation[2]
        };
        // The flow runs along +Z: each step is below the one it follows.
        assert!(z("waitForApi") < z("fetchOrder"));
        assert!(z("fetchOrder") < z("validate"));
        assert!(z("validate") < z("foreach"));
    }

    #[test]
    fn rejects_invalid_workflows_and_layouts() {
        assert!(matches!(parse_workflow("{"), Err(WorkflowError::Parse(_))));
        assert!(matches!(parse_workflow("[]"), Err(WorkflowError::Parse(_))));
        let unknown = r#"{"actions":{"a":{"type":"log","runAfter":{"nope":["Succeeded"]}}}}"#;
        assert!(matches!(
            parse_workflow(unknown),
            Err(WorkflowError::UnknownRunAfter { .. })
        ));
        let cycle = r#"{"actions":{
            "a":{"type":"log","runAfter":{"b":["Succeeded"]}},
            "b":{"type":"log","runAfter":{"a":["Succeeded"]}}}}"#;
        assert!(matches!(
            parse_workflow(cycle),
            Err(WorkflowError::CyclicRunAfter { .. })
        ));
        let selfish = r#"{"actions":{"a":{"type":"log","runAfter":{"a":["Succeeded"]}}}}"#;
        assert!(matches!(
            parse_workflow(selfish),
            Err(WorkflowError::CyclicRunAfter { .. })
        ));
        let not_object = r#"{"actions":{"a":5}}"#;
        assert!(matches!(
            parse_workflow(not_object),
            Err(WorkflowError::InvalidAction { .. })
        ));
        assert!(matches!(
            parse_workflow_layout(r#"{"positions":{"a":[1]}}"#),
            Err(WorkflowError::InvalidLayout(_))
        ));
        assert!(matches!(
            parse_workflow_layout(r#"{"positions":{"a":["x",2]}}"#),
            Err(WorkflowError::InvalidLayout(_))
        ));
    }

    #[test]
    fn empty_workflow_and_layout_are_fine() {
        let workflow = parse_workflow(r#"{"id":"x","actions":{}}"#).expect("valid");
        assert!(workflow.nodes.is_empty());
        assert!(WorkflowScene::new(workflow, None).placements().is_empty());
        assert!(parse_workflow_layout("{}").expect("valid").is_empty());
    }

    #[test]
    fn picking_prefers_children_over_their_container() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let layout = parse_workflow_layout(ORDER_LAYOUT).expect("layout is valid");
        let scene = WorkflowScene::new(workflow, Some(&layout));
        let child = node_index(scene.workflow(), "foreach/normalize");
        let container = node_index(scene.workflow(), "foreach");
        let top = scene.placements()[child].transform;
        let above = [
            top.translation[0],
            top.translation[1] + top.scale[1],
            top.translation[2],
        ];
        let from_above = [Camera::top(), Camera::isometric()];
        for camera in from_above {
            let [x, y] = camera.project_point(above, 800.0, 600.0);
            assert_eq!(scene.pick(&camera, x, y, 800.0, 600.0), Some(child));
        }
        assert!(scene.is_within(child, container));
        assert!(scene.is_within(container, container));
        assert!(!scene.is_within(container, child));
        assert_eq!(scene.pick(&from_above[0], 1.0, 1.0, 800.0, 600.0), None);
        assert_eq!(
            scene.pick(&Camera::top(), f32::NAN, 1.0, 800.0, 600.0),
            None
        );
    }

    #[test]
    fn search_ranks_names_above_inputs_and_requires_every_term() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let paths = |query: &str| -> Vec<String> {
            workflow
                .search(query)
                .iter()
                .map(|hit| workflow.nodes[hit.node].path.clone())
                .collect()
        };

        // An exact key match comes first; other hits only mention it in inputs.
        assert_eq!(paths("validate")[0], "validate");
        // Case-insensitive.
        assert_eq!(paths("VALIDATE")[0], "validate");
        // Both terms are required: name/type first, inputs-only hits after.
        let both = paths("http charge");
        assert_eq!(both[0], "foreach/tryCharge/try/chargeItem");
        assert!(!both.contains(&"fetchOrder".to_string()));
        // Path searches find everything inside a container.
        let inside = paths("foreach/");
        assert!(inside.contains(&"foreach/normalize".to_string()));
        assert!(!inside.contains(&"foreach".to_string()));
        // Matches inside inputs are found.
        assert_eq!(
            paths("api.forge.dev/v1/charge"),
            vec!["foreach/tryCharge/try/chargeItem".to_string()]
        );
        // The http type matches every http action.
        assert!(paths("http").len() >= 4);
    }

    #[test]
    fn search_ignores_lanes_and_empty_or_missing_queries() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        assert!(workflow.search("").is_empty());
        assert!(workflow.search("   ").is_empty());
        assert!(workflow.search("zzz-not-here").is_empty());
        for hit in workflow.search("else") {
            assert!(!matches!(workflow.nodes[hit.node].kind, NodeKind::Lane(_)));
        }
    }

    #[test]
    fn footprint_bounds_cover_every_node() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let layout = parse_workflow_layout(ORDER_LAYOUT).expect("layout is valid");
        let scene = WorkflowScene::new(workflow, Some(&layout));
        let (min, max) = scene.footprint_bounds().expect("scene is not empty");
        for placement in scene.placements() {
            let t = placement.transform;
            assert!(t.translation[0] - t.scale[0] >= min[0] - 1.0e-4);
            assert!(t.translation[0] + t.scale[0] <= max[0] + 1.0e-4);
            assert!(t.translation[2] - t.scale[2] >= min[1] - 1.0e-4);
            assert!(t.translation[2] + t.scale[2] <= max[1] + 1.0e-4);
        }
        // The flow runs down the page, so it is taller than it is wide.
        assert!(max[1] - min[1] > max[0] - min[0]);
        let empty = parse_workflow(r#"{"actions":{}}"#).expect("valid");
        assert!(WorkflowScene::new(empty, None).footprint_bounds().is_none());
    }

    #[test]
    fn indexed_picking_matches_brute_force() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let layout = parse_workflow_layout(ORDER_LAYOUT).expect("layout is valid");
        let scene = WorkflowScene::new(workflow, Some(&layout));
        for camera in [Camera::top(), Camera::isometric(), Camera::front()] {
            let index = scene.screen_index(&camera, 1200.0, 800.0);
            for gx in 0..32 {
                for gy in 0..22 {
                    let (x, y) = (gx as f32 * 37.0 + 3.0, gy as f32 * 37.0 + 5.0);
                    let mut brute: Option<(f32, usize)> = None;
                    for placement in scene.placements() {
                        scene.consider(placement, &camera, [x, y], [1200.0, 800.0], &mut brute);
                    }
                    let expected = brute.map(|(_, node)| node);
                    assert_eq!(scene.pick(&camera, x, y, 1200.0, 800.0), expected);
                    assert_eq!(
                        scene.pick_with_index(&index, &camera, x, y, 1200.0, 800.0),
                        expected
                    );
                }
            }
        }
    }

    #[test]
    fn picking_connections_finds_the_nearest_within_tolerance() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let layout = parse_workflow_layout(ORDER_LAYOUT).expect("layout is valid");
        let scene = WorkflowScene::new(workflow, Some(&layout));
        let camera = Camera::isometric();
        for edge_index in 0..scene.workflow().edges.len() {
            let (start, end) = scene.edge_anchors(edge_index).expect("edge exists");
            let a = camera.project_point(start, 1200.0, 800.0);
            let b = camera.project_point(end, 1200.0, 800.0);
            let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let picked = scene.pick_edge(&camera, middle[0], middle[1], 1200.0, 800.0, 3.0);
            let picked = picked.expect("the middle of an edge is on that edge");
            // Edges can cross, so accept any edge through the same point.
            let (ps, pe) = scene.edge_anchors(picked).expect("edge exists");
            let pa = camera.project_point(ps, 1200.0, 800.0);
            let pb = camera.project_point(pe, 1200.0, 800.0);
            assert!(distance_to_segment(middle, pa, pb) <= 3.0);
        }
        assert_eq!(scene.pick_edge(&camera, 1.0, 1.0, 1200.0, 800.0, 3.0), None);
        assert_eq!(
            scene.pick_edge(&camera, f32::NAN, 1.0, 1200.0, 800.0, 3.0),
            None
        );
        assert_eq!(scene.pick_edge(&camera, 1.0, 1.0, 0.0, 800.0, 3.0), None);
    }

    #[test]
    fn segment_distance_handles_ends_and_zero_length() {
        assert!((distance_to_segment([5.0, 3.0], [0.0, 0.0], [10.0, 0.0]) - 3.0).abs() < 1.0e-5);
        assert!((distance_to_segment([13.0, 4.0], [0.0, 0.0], [10.0, 0.0]) - 5.0).abs() < 1.0e-5);
        assert!((distance_to_segment([3.0, 4.0], [0.0, 0.0], [0.0, 0.0]) - 5.0).abs() < 1.0e-5);
    }
}
