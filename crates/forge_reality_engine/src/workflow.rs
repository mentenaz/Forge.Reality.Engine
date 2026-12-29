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

use crate::glam::{Quat, Vec3};
use crate::limits::{self, LimitExceeded, check};
use crate::schema::{footprint_exit, footprint_half};
use crate::screen_index::bounds_with;
use crate::{Aabb, Camera, Cull, Mesh, ObjectId, Ray, SceneGraph, ScreenIndex, Transform};

const NODE_WIDTH: f32 = 180.0;
const NODE_HEIGHT: f32 = 100.0;
const PADDING: f32 = 20.0;
const LANE_GAP: f32 = 60.0;
const AUTO_COLUMN_GAP: f32 = 90.0;
const AUTO_ROW_GAP: f32 = 120.0;
const MAX_LAYOUT_RADIUS: f32 = 2.4;
/// Layout half-extent (px) up to which box heights keep their full size.
const HEIGHT_REFERENCE_EXTENT: f32 = 1000.0;

/// Which way the flow runs across the ground plane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlowDirection {
    /// Later stages are further along +Z (the original look).
    #[default]
    Down,
    /// Later stages are further along +X: a left-to-right flow.
    Right,
}

/// Spacing and size rules for the automatic layout, in layout pixels (one
/// node is `node_width` wide). Positions from a layout file are never changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkflowLayoutConfig {
    /// Width of a node along the ground.
    pub node_width: f32,
    /// Footprint depth of a node (its extent along the other ground axis).
    pub node_depth: f32,
    /// Half the box height of an action, container and lane (world units).
    pub action_half_height: f32,
    /// Half the box height of a container (world units).
    pub container_half_height: f32,
    /// Half the box height of a branch lane (world units).
    pub lane_half_height: f32,
    /// Space between a container's edge and what it holds.
    pub group_padding: f32,
    /// Gap between consecutive dependency stages (along the flow).
    pub stage_gap: f32,
    /// Gap between siblings in the same stage (across the flow). Also the
    /// clearance connections get between neighbouring nodes.
    pub sibling_gap: f32,
    /// Gap between the branches of an If / Try.
    pub branch_gap: f32,
    /// Which way the steps run.
    pub direction: FlowDirection,
}

impl Default for WorkflowLayoutConfig {
    fn default() -> Self {
        Self {
            node_width: NODE_WIDTH,
            node_depth: NODE_HEIGHT,
            action_half_height: ACTION_HALF_HEIGHT,
            container_half_height: CONTAINER_HALF_HEIGHT,
            lane_half_height: LANE_HALF_HEIGHT,
            group_padding: PADDING,
            stage_gap: AUTO_ROW_GAP,
            sibling_gap: AUTO_COLUMN_GAP,
            branch_gap: LANE_GAP,
            direction: FlowDirection::Down,
        }
    }
}
const ACTION_HALF_HEIGHT: f32 = 0.045;
const CONTAINER_HALF_HEIGHT: f32 = 0.02;
const LANE_HALF_HEIGHT: f32 = 0.012;

/// A step that holds other steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    /// Repeats its steps for each item.
    Foreach,
    /// Repeats its steps until a condition holds.
    Until,
    /// Has a `Then` and an `Else` branch.
    If,
    /// Has a `Try` and a `Catch` branch.
    Try,
}

/// One branch of an `If` or a `Try`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneKind {
    /// Run when an `If` condition holds.
    Then,
    /// Run when an `If` condition does not hold.
    Else,
    /// The steps a `Try` attempts.
    Try,
    /// Run when the `Try` steps fail.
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

/// What a node of a workflow is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// A single step.
    Action,
    /// A step that holds others.
    Container(ContainerKind),
    /// A branch of an `If` or `Try` container.
    Lane(LaneKind),
}

/// How a step can end, as named in `runAfter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It worked.
    Succeeded,
    /// It failed.
    Failed,
    /// It was not run.
    Skipped,
    /// It took too long.
    TimedOut,
    /// Any other name.
    Other(String),
}

impl Outcome {
    /// The name as written in `runAfter`.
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

/// A step, container or branch of a workflow.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkflowNode {
    /// Slash-separated path, identical to the layout file key.
    pub path: String,
    /// The name the step has in its `actions` object.
    pub key: String,
    /// The name to show.
    pub label: String,
    /// The `type` field as written (for lanes: `"lane"`).
    pub action_type: String,
    /// Whether it is a step, a container or a branch.
    pub kind: NodeKind,
    /// Index of the node that holds this one, if any.
    pub parent: Option<usize>,
    /// How many nodes hold this one.
    pub depth: usize,
    /// The step's `inputs`, if it has any.
    pub inputs: Option<Value>,
}

/// `to` runs after `from`, when `from` finishes with one of `outcomes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowEdge {
    /// Index of the node that runs first.
    pub from: usize,
    /// Index of the node that runs after it.
    pub to: usize,
    /// The endings of `from` that lead on to `to`.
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

/// A parsed workflow.
#[derive(Clone, Debug, PartialEq)]
pub struct Workflow {
    /// The workflow's `id`.
    pub id: String,
    /// The workflow's name.
    pub name: String,
    /// Every step, container and branch.
    pub nodes: Vec<WorkflowNode>,
    /// Which node runs after which.
    pub edges: Vec<WorkflowEdge>,
}

/// A search hit: higher scores rank first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchMatch {
    /// Index of the node found.
    pub node: usize,
    /// How good the match is.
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

/// Why a workflow or layout could not be read.
#[derive(Debug)]
pub enum WorkflowError {
    /// The text is not JSON of the expected shape.
    Parse(String),
    /// The input is bigger than a limit.
    TooLarge(LimitExceeded),
    /// An action is not usable.
    InvalidAction {
        /// Where the action is.
        path: String,
        /// What is wrong with it.
        reason: String,
    },
    /// A `runAfter` names a step that does not exist.
    UnknownRunAfter {
        /// The action with the `runAfter`.
        path: String,
        /// The name that was not found.
        missing: String,
    },
    /// The `runAfter` entries of a scope go round in a circle.
    CyclicRunAfter {
        /// Where the circle is.
        scope: String,
    },
    /// The layout file is not usable.
    InvalidLayout(String),
}

impl std::fmt::Display for WorkflowError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(message) => write!(formatter, "invalid workflow JSON: {message}"),
            Self::TooLarge(exceeded) => write!(formatter, "workflow {exceeded}"),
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

impl From<LimitExceeded> for WorkflowError {
    fn from(exceeded: LimitExceeded) -> Self {
        Self::TooLarge(exceeded)
    }
}

/// Parses and validates a workflow from JSON.
pub fn parse_workflow(json: &str) -> Result<Workflow, WorkflowError> {
    check(json.len(), limits::MAX_JSON_BYTES, "bytes")?;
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
        let count = self.nodes.len() + actions.len();
        check(count, limits::MAX_NODES, "nodes")?;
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
            let label = object.get("label").and_then(Value::as_str);
            let longest = key.len().max(action_type.len());
            let longest = longest.max(label.map_or(0, str::len));
            check(longest, limits::MAX_NAME_BYTES, "bytes in one name")?;
            let kind = match container_kind(&action_type) {
                Some(container) => NodeKind::Container(container),
                None => NodeKind::Action,
            };
            let index = self.nodes.len();
            self.nodes.push(WorkflowNode {
                path,
                key: key.clone(),
                label: label.unwrap_or(key).to_string(),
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
                check(self.edges.len() + 1, limits::MAX_EDGES, "connections")?;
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
        fn actions_of(value: Option<&Value>) -> Option<&Map<String, Value>> {
            value.and_then(Value::as_object)
        }
        match container {
            ContainerKind::Foreach | ContainerKind::Until => {
                if let Some(actions) = actions_of(object.get("actions")) {
                    self.add_scope(actions, Some(index), &path, depth + 1)?;
                }
            }
            ContainerKind::If => {
                if let Some(actions) = actions_of(object.get("actions")) {
                    self.add_lane(index, LaneKind::Then, actions, &path, depth)?;
                }
                let else_actions = actions_of(object.get("else").and_then(|e| e.get("actions")));
                if let Some(actions) = else_actions {
                    self.add_lane(index, LaneKind::Else, actions, &path, depth)?;
                }
            }
            ContainerKind::Try => {
                if let Some(actions) = actions_of(object.get("actions")) {
                    self.add_lane(index, LaneKind::Try, actions, &path, depth)?;
                }
                let catch_actions = actions_of(object.get("catch").and_then(|c| c.get("actions")));
                if let Some(actions) = catch_actions {
                    self.add_lane(index, LaneKind::Catch, actions, &path, depth)?;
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
        check(self.nodes.len() + 1, limits::MAX_NODES, "nodes")?;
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
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    for edge in edges {
        next.entry(edge.from).or_default().push(edge.to);
    }
    let mut ready: Vec<usize> = in_degree
        .iter()
        .filter(|(_, degree)| **degree == 0)
        .map(|(index, _)| *index)
        .collect();
    let mut visited = 0;
    while let Some(index) = ready.pop() {
        visited += 1;
        for &to in next.get(&index).into_iter().flatten() {
            if let Some(degree) = in_degree.get_mut(&to) {
                *degree -= 1;
                if *degree == 0 {
                    ready.push(to);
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
    /// The hand-arranged position of the node at `path`, in layout pixels.
    pub fn position(&self, path: &str) -> Option<[f32; 2]> {
        self.positions.get(path).copied()
    }

    /// How many nodes have a position.
    pub fn len(&self) -> usize {
        self.positions.len()
    }

    /// `true` when no node has a position.
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// The paths that have a position.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.positions.keys().map(String::as_str)
    }
}

/// Parses a `*.flow.layout.json` file. Non-finite positions are rejected.
pub fn parse_workflow_layout(json: &str) -> Result<WorkflowLayout, WorkflowError> {
    check(json.len(), limits::MAX_JSON_BYTES, "bytes")?;
    let root: Value = serde_json::from_str(json)
        .map_err(|error| WorkflowError::InvalidLayout(error.to_string()))?;
    let mut layout = WorkflowLayout::default();
    let Some(positions) = root.get("positions") else {
        return Ok(layout);
    };
    let positions = positions
        .as_object()
        .ok_or_else(|| WorkflowError::InvalidLayout("`positions` must be an object".into()))?;
    check(positions.len(), limits::MAX_NODES, "positions")?;
    for (path, value) in positions {
        let coordinates = value
            .as_array()
            .filter(|array| array.len() == 2)
            .and_then(|array| Some([array[0].as_f64()?, array[1].as_f64()?]))
            .filter(|pair| {
                pair.iter()
                    .all(|c| c.abs() <= limits::MAX_LAYOUT_COORDINATE)
            })
            .ok_or_else(|| {
                WorkflowError::InvalidLayout(format!(
                    "`{path}` must be two numbers of a sensible size"
                ))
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
    /// Index of the node in the workflow.
    pub node: usize,
    /// Where the box is and its half extents.
    pub transform: Transform,
}

/// A workflow plus its world-space placement.
#[derive(Clone, Debug)]
pub struct WorkflowScene {
    workflow: Workflow,
    placements: Vec<Placement>,
    mesh: Mesh,
    /// The same boxes as a hierarchy: see [`WorkflowScene::graph`].
    graph: SceneGraph<usize>,
    /// Graph id of each workflow node, by node index.
    ids: Vec<Option<ObjectId>>,
    /// The placements as laid out, before any node was moved.
    laid_out: Vec<Placement>,
}

impl WorkflowScene {
    /// Places the workflow with the default rules, using positions from `layout` where it has them.
    pub fn new(workflow: Workflow, layout: Option<&WorkflowLayout>) -> Self {
        Self::with_config(workflow, layout, &WorkflowLayoutConfig::default())
    }

    /// Like `new`, with explicit spacing and direction rules.
    pub fn with_config(
        workflow: Workflow,
        layout: Option<&WorkflowLayout>,
        config: &WorkflowLayoutConfig,
    ) -> Self {
        let mut workflow = workflow;
        // Parsed workflows list parents before children. A hand-built one
        // that does not would index out of bounds below.
        for (index, node) in workflow.nodes.iter_mut().enumerate() {
            node.parent = node.parent.filter(|&parent| parent < index);
        }
        let placements = place_nodes(&workflow, layout, config);
        let (graph, ids) = build_graph(&workflow, &placements);
        Self {
            workflow,
            laid_out: placements.clone(),
            placements,
            mesh: Mesh::cube(),
            graph,
            ids,
        }
    }

    /// The nodes as a scene graph with the workflow's nesting, which decides
    /// where everything is ([`WorkflowScene::move_node`]): a node's data
    /// is its workflow node index, its parent is its container, its local
    /// transform is its position relative to that container (no scale, so a
    /// container's size never stretches what it holds), and its bounds are
    /// its box. In world space every box equals the node's [`Placement`].
    pub fn graph(&self) -> &SceneGraph<usize> {
        &self.graph
    }

    /// Moves a node by `offset` (world units). Everything it holds moves with
    /// it, because the nodes form a [`SceneGraph`]; the placements, picking,
    /// connections and footprint all follow. Only the view changes: the
    /// workflow and its layout file are not touched, and a container does not
    /// resize to keep a moved child inside. Returns `false`, changing
    /// nothing, for an unknown node or a non-finite offset.
    pub fn move_node(&mut self, node: usize, offset: [f32; 3]) -> bool {
        let Some(id) = self.object_id(node) else {
            return false;
        };
        let Some(mut local) = self.graph.local(id).copied() else {
            return false;
        };
        // The offset is the world's; inside a turned container the node's
        // position is measured along the container's own sides.
        let turned = self.workflow.nodes[node]
            .parent
            .and_then(|parent| self.placements.get(parent))
            .map_or(0.0, |parent| parent.transform.rotation[1]);
        let offset = if turned == 0.0 {
            Vec3::from(offset)
        } else {
            Quat::from_rotation_y(-turned) * Vec3::from(offset)
        };
        let moved = Vec3::from(local.translation) + offset;
        if !moved.is_finite() {
            return false;
        }
        local.translation = moved.to_array();
        self.graph.set_local(id, local);
        self.graph.update();
        self.follow_graph(id);
        true
    }

    /// Turns a node to `yaw` radians round the upright axis, taking what it
    /// holds with it, and gives it the half extents `half`, keeping its base
    /// where it is and what it holds on its top. `false`, changing nothing,
    /// for an unknown node.
    pub(crate) fn shape_node(&mut self, node: usize, yaw: f32, half: [f32; 3]) -> bool {
        let (Some(id), Some(placement)) = (self.object_id(node), self.placements.get(node)) else {
            return false;
        };
        let now = placement.transform;
        let Some(mut local) = self.graph.local(id).copied() else {
            return false;
        };
        let taller = half[1] - now.scale[1];
        local.translation[1] += taller;
        local.rotation[1] += yaw - now.rotation[1];
        self.graph.set_local(id, local);
        for child in self.graph.children(id).to_vec() {
            if let Some(mut local) = self.graph.local(child).copied() {
                local.translation[1] += taller;
                self.graph.set_local(child, local);
            }
        }
        let extent = Vec3::from(half);
        self.graph.set_bounds(id, Aabb::new(-extent, extent));
        if let Some(placement) = self.placements.get_mut(node) {
            placement.transform.scale = half;
        }
        self.graph.update();
        self.follow_graph(id);
        true
    }

    /// Where the layout put a node.
    pub(crate) fn laid_out(&self, node: usize) -> Option<Transform> {
        self.laid_out.get(node).map(|placement| placement.transform)
    }

    /// Puts every node back where the layout placed it. Graph ids are kept.
    pub fn restore_layout(&mut self) {
        for (node, placement) in self.laid_out.iter().enumerate() {
            let Some(id) = self.ids.get(node).copied().flatten() else {
                continue;
            };
            let parent = self.workflow.nodes[node].parent;
            let origin = parent.map_or(Vec3::ZERO, |parent| {
                Vec3::from(self.laid_out[parent].transform.translation)
            });
            let offset = Vec3::from(placement.transform.translation) - origin;
            self.graph
                .set_local(id, Transform::new(offset.to_array(), [0.0; 3], [1.0; 3]));
            let half = Vec3::from(placement.transform.scale).abs();
            self.graph.set_bounds(id, Aabb::new(-half, half));
        }
        self.graph.update();
        self.placements.clone_from(&self.laid_out);
    }

    /// `true` if any node has been moved since the layout.
    pub fn is_moved(&self) -> bool {
        self.placements != self.laid_out
    }

    /// Rewrites the placements of `id` and everything below it from the graph.
    fn follow_graph(&mut self, id: ObjectId) {
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            if let (Some(&node), Some(world)) =
                (self.graph.get(current), self.graph.world_matrix(current))
                && let Some(placement) = self.placements.get_mut(node)
            {
                placement.transform.translation = world.w_axis.truncate().to_array();
                // Nodes only ever turn round the upright axis.
                let yaw = (-world.x_axis.z).atan2(world.x_axis.x);
                placement.transform.rotation = [0.0, yaw, 0.0];
            }
            stack.extend_from_slice(self.graph.children(current));
        }
    }

    /// The workflow node a graph id names, or `None` for an id that is not in the
    /// graph. Ids only mean something to the scene that made them: drop any
    /// you hold when you load another one.
    pub fn node_of(&self, id: ObjectId) -> Option<usize> {
        self.graph.get(id).copied()
    }

    /// The graph id of a workflow node.
    pub fn object_id(&self, node: usize) -> Option<ObjectId> {
        self.ids.get(node).copied().flatten()
    }

    /// The workflow that was placed.
    pub fn workflow(&self) -> &Workflow {
        &self.workflow
    }

    /// The boxes, one for each node.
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
            let half = footprint_half(t);
            for axis in 0..2 {
                let center = t.translation[if axis == 0 { 0 } else { 2 }];
                min[axis] = min[axis].min(center - half[axis]);
                max[axis] = max[axis].max(center + half[axis]);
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

    /// Returns the nearest node under the screen point, if any.
    ///
    /// The camera's ray through the point is cast at every node's box and the
    /// nearest surface wins, so a child sitting on a container is picked where
    /// it is visible and the container only around it. (Comparing the depth at
    /// each face's centre, as this once did, picked the container over the
    /// child for about a quarter of the pixels of a child in the isometric
    /// view.) Nodes behind the camera are ignored.
    pub fn pick(&self, camera: &Camera, x: f32, y: f32, width: f32, height: f32) -> Option<usize> {
        let ray = camera.pixel_ray([x, y], width, height)?;
        let hit = self.graph.raycast(&ray, |_, &node, _| {
            let placement = self.placements.get(node)?;
            if camera.is_behind_near_plane(placement.transform.translation) {
                return None;
            }
            self.hit_distance(placement, &ray)
        })?;
        self.graph.get(hit.id).copied()
    }

    /// Builds a screen-space index for `pick_with_index`. Build it once per
    /// frame, then use it for many picks (for example label occlusion).
    pub fn screen_index(&self, camera: &Camera, width: f32, height: f32) -> ScreenIndex {
        let rotation = camera.view_rotation();
        ScreenIndex::build(
            self.placements
                .iter()
                .enumerate()
                .filter(|(_, placement)| {
                    !camera.is_behind_near_plane(placement.transform.translation)
                })
                .map(|(index, placement)| {
                    (
                        index,
                        bounds_with(&rotation, camera, &placement.transform, width, height),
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
        let ray = camera.pixel_ray([x, y], width, height)?;
        let mut best: Option<(f32, usize)> = None;
        for candidate in index.candidates(x, y) {
            if let Some(placement) = self.placements.get(candidate) {
                self.consider(placement, &ray, &mut best);
            }
        }
        best.map(|(_, node)| node)
    }

    /// Keeps the nearer of `best` and the node's surface along `ray`.
    fn consider(&self, placement: &Placement, ray: &Ray, best: &mut Option<(f32, usize)>) {
        if let Some(distance) = self.hit_distance(placement, ray)
            && best.is_none_or(|(nearest, _)| distance < nearest)
        {
            *best = Some((distance, placement.node));
        }
    }

    /// Distance along `ray` to the node's box surface.
    fn hit_distance(&self, placement: &Placement, ray: &Ray) -> Option<f32> {
        let world = placement.transform.to_matrix();
        ray.intersect_mesh(&self.mesh, &world, Cull::Back)
            .map(|hit| hit.distance)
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

/// Mirrors the placements as a scene graph following the workflow's nesting.
/// Parents come before their children in node order.
fn build_graph(
    workflow: &Workflow,
    placements: &[Placement],
) -> (SceneGraph<usize>, Vec<Option<ObjectId>>) {
    let mut graph = SceneGraph::new();
    let mut ids: Vec<Option<ObjectId>> = Vec::with_capacity(placements.len());
    for (node, placement) in placements.iter().enumerate() {
        let centre = Vec3::from(placement.transform.translation);
        let parent = workflow.nodes[node]
            .parent
            .and_then(|parent| Some((ids.get(parent).copied().flatten()?, parent)));
        let origin = parent.map_or(Vec3::ZERO, |(_, parent)| {
            Vec3::from(placements[parent].transform.translation)
        });
        let local = Transform::new((centre - origin).to_array(), [0.0; 3], [1.0; 3]);
        let id = match parent {
            Some((parent, _)) => graph.add_child(parent, node, local),
            None => graph.add(node, local),
        }
        .ok();
        if let Some(id) = id {
            let half = Vec3::from(placement.transform.scale).abs();
            graph.set_bounds(id, Aabb::new(-half, half));
        }
        ids.push(id);
    }
    graph.update();
    (graph, ids)
}

fn place_nodes(
    workflow: &Workflow,
    layout: Option<&WorkflowLayout>,
    config: &WorkflowLayoutConfig,
) -> Vec<Placement> {
    let (node_width, node_depth, padding) =
        (config.node_width, config.node_depth, config.group_padding);
    let count = workflow.nodes.len();
    if count == 0 {
        return Vec::new();
    }
    // The connections between siblings, by the container they are in.
    let mut within: HashMap<Option<usize>, Vec<(usize, usize)>> = HashMap::new();
    for edge in &workflow.edges {
        let ends = (workflow.nodes.get(edge.from), workflow.nodes.get(edge.to));
        if let (Some(from), Some(to)) = ends
            && from.parent == to.parent
        {
            let group = within.entry(from.parent).or_default();
            group.push((edge.from, edge.to));
        }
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
    let mut size = vec![[node_width, node_depth]; count];
    let mut relative = vec![[0.0_f32; 2]; count];
    for index in (0..count).rev() {
        let members = &children[index];
        if members.is_empty() {
            if !matches!(workflow.nodes[index].kind, NodeKind::Action) {
                size[index] = [node_width + 2.0 * padding, node_depth + 2.0 * padding];
            }
            continue;
        }
        let is_branching = matches!(
            workflow.nodes[index].kind,
            NodeKind::Container(ContainerKind::If | ContainerKind::Try)
        );
        if is_branching {
            let mut x = padding;
            let mut tallest = 0.0_f32;
            for &lane in members {
                relative[lane] = [x, padding];
                x += size[lane][0] + config.branch_gap;
                tallest = tallest.max(size[lane][1]);
            }
            size[index] = [x - config.branch_gap + padding, padding + tallest + padding];
        } else {
            let edges = within.get(&Some(index)).map_or(&[][..], Vec::as_slice);
            let positions = group_positions(members, &size, workflow, edges, layout, false, config);
            let (mut right, mut bottom) = (0.0_f32, 0.0_f32);
            for (&member, position) in members.iter().zip(&positions) {
                relative[member] = *position;
                right = right.max(position[0] + size[member][0]);
                bottom = bottom.max(position[1] + size[member][1]);
            }
            size[index] = [right + padding, bottom + padding];
        }
    }
    let edges = within.get(&None).map_or(&[][..], Vec::as_slice);
    let placed = group_positions(&roots, &size, workflow, edges, layout, true, config);
    for (&root, position) in roots.iter().zip(placed) {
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
    let scale = (MAX_LAYOUT_RADIUS / extent).min(1.0 / node_width);
    // Footprints shrink to fit the layout radius but heights are fixed, so a
    // big flow would turn into towers. Past a reference size, heights shrink
    // in step with the footprints; flows up to it are unchanged.
    let height_factor = (HEIGHT_REFERENCE_EXTENT / extent).min(1.0);

    let mut tops = vec![0.0_f32; count];
    let mut placements = Vec::with_capacity(count);
    for index in 0..count {
        let node = &workflow.nodes[index];
        let half_height = height_factor
            * match node.kind {
                NodeKind::Action => config.action_half_height,
                NodeKind::Container(_) => config.container_half_height,
                NodeKind::Lane(_) => config.lane_half_height,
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

/// Column of every member inside its layer, plus each layer's member count.
/// Members start in declaration order and are then reordered by the average
/// column of their neighbours in the adjacent layer (down, then up), the usual
/// barycentre pass: it untangles crossings so connections run between
/// neighbouring nodes instead of through unrelated ones. Deterministic.
fn order_within_layers(layer: &[usize], edges: &[(usize, usize)]) -> (Vec<usize>, Vec<usize>) {
    let layers = layer.iter().copied().max().map_or(0, |deepest| deepest + 1);
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); layers];
    for (member, &at) in layer.iter().enumerate() {
        rows[at].push(member);
    }
    let mut column = vec![0_usize; layer.len()];
    for row in &rows {
        for (rank, &member) in row.iter().enumerate() {
            column[member] = rank;
        }
    }
    let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); layer.len()];
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); layer.len()];
    for &(from, to) in edges {
        incoming[to].push(from);
        outgoing[from].push(to);
    }
    let reorder = |row: &mut Vec<usize>, column: &mut Vec<usize>, neighbours: &[Vec<usize>]| {
        let mut keyed: Vec<(f32, usize, usize)> = row
            .iter()
            .map(|&member| {
                let near = &neighbours[member];
                let key = if near.is_empty() {
                    column[member] as f32
                } else {
                    near.iter().map(|&other| column[other] as f32).sum::<f32>() / near.len() as f32
                };
                (key, column[member], member)
            })
            .collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (rank, (_, _, member)) in keyed.iter().enumerate() {
            column[*member] = rank;
        }
        *row = keyed.into_iter().map(|(_, _, member)| member).collect();
    };
    for _ in 0..2 {
        // Down: each layer after the first follows the layer above it.
        for row in rows.iter_mut().skip(1) {
            reorder(row, &mut column, &incoming);
        }
        // Up: each layer except the last follows the layer below it.
        for row in rows.iter_mut().rev().skip(1) {
            reorder(row, &mut column, &outgoing);
        }
    }
    let counts = rows.iter().map(Vec::len).collect();
    (column, counts)
}

/// Each member's stage: one more than the latest stage it runs after. Taken
/// in running order, so each connection is followed once.
fn layers(count: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut next = vec![Vec::new(); count];
    let mut waiting = vec![0_usize; count];
    for &(from, to) in edges {
        next[from].push(to);
        waiting[to] += 1;
    }
    let mut ready: Vec<usize> = (0..count).filter(|&member| waiting[member] == 0).collect();
    let mut layer = vec![0_usize; count];
    while let Some(member) = ready.pop() {
        for &to in &next[member] {
            layer[to] = layer[to].max(layer[member] + 1);
            waiting[to] -= 1;
            if waiting[to] == 0 {
                ready.push(to);
            }
        }
    }
    layer
}

/// Positions for sibling nodes: the layout file when it has an entry, and
/// otherwise a layered placement following `runAfter` order, spaced by each
/// member's size (`sizes` is indexed by node) so that containers, which are
/// far larger than steps, do not spill over their neighbours. Where the layout
/// file places only some members, the rest make way for those.
fn group_positions(
    members: &[usize],
    sizes: &[[f32; 2]],
    workflow: &Workflow,
    edges: &[(usize, usize)],
    layout: Option<&WorkflowLayout>,
    is_root: bool,
    config: &WorkflowLayoutConfig,
) -> Vec<[f32; 2]> {
    let padding = config.group_padding;
    let local: HashMap<usize, usize> = members
        .iter()
        .enumerate()
        .map(|(position, &index)| (index, position))
        .collect();
    // `edges` are those between these siblings, which decide the layering.
    let group_edges: Vec<(usize, usize)> = edges
        .iter()
        .filter_map(|&(from, to)| Some((*local.get(&from)?, *local.get(&to)?)))
        .collect();
    let layer = layers(members.len(), &group_edges);

    let (column, per_layer) = order_within_layers(&layer, &group_edges);
    // Which of a size's two numbers runs across the flow, and which along it.
    let (across, along) = match config.direction {
        FlowDirection::Down => (0, 1),
        FlowDirection::Right => (1, 0),
    };

    // The members of each stage, in column order.
    let mut stages: Vec<Vec<usize>> = per_layer.iter().map(|&count| vec![0; count]).collect();
    for (position, &stage) in layer.iter().enumerate() {
        stages[stage][column[position]] = position;
    }
    let size = |position: usize| sizes[members[position]];
    let widths: Vec<f32> = stages
        .iter()
        .map(|stage| {
            let boxes: f32 = stage.iter().map(|&position| size(position)[across]).sum();
            boxes + config.sibling_gap * stage.len().saturating_sub(1) as f32
        })
        .collect();
    let widest = widths.iter().copied().fold(0.0_f32, f32::max);

    let mut automatic = vec![[0.0_f32; 2]; members.len()];
    let mut along_at = padding;
    for (stage, width) in stages.iter().zip(&widths) {
        // Each stage is centred on the widest one, so forks and joins read as
        // a diamond instead of hugging one edge.
        let mut across_at = padding + (widest - width) / 2.0;
        let mut depth = 0.0_f32;
        for &position in stage {
            automatic[position][across] = across_at;
            automatic[position][along] = along_at;
            across_at += size(position)[across] + config.sibling_gap;
            depth = depth.max(size(position)[along]);
        }
        along_at += depth + config.stage_gap;
    }

    let saved: Vec<Option<[f32; 2]>> = members
        .iter()
        .map(|&index| layout.and_then(|layout| layout.position(&workflow.nodes[index].path)))
        .collect();
    let mut positions: Vec<[f32; 2]> = saved
        .iter()
        .zip(automatic)
        .map(|(saved, automatic)| saved.unwrap_or(automatic))
        .collect();
    if saved.iter().any(Option::is_some) {
        make_way(&mut positions, &saved, &size, across, config.sibling_gap);
    }

    // Keep children inside their container's padding.
    if !is_root && !positions.is_empty() {
        let min_x = positions.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        let min_y = positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let shift = [(padding - min_x).max(0.0), (padding - min_y).max(0.0)];
        for position in &mut positions {
            position[0] += shift[0];
            position[1] += shift[1];
        }
    }
    positions
}

/// Moves each member without a saved position across the flow until it is clear
/// of the saved ones and of those moved before it, by at least half of `gap`.
fn make_way(
    positions: &mut [[f32; 2]],
    saved: &[Option<[f32; 2]>],
    size: &impl Fn(usize) -> [f32; 2],
    across: usize,
    gap: f32,
) {
    let along = 1 - across;
    let clearance = gap / 2.0;
    let (mut settled, mut waiting): (Vec<usize>, Vec<usize>) =
        (0..positions.len()).partition(|&member| saved[member].is_some());
    waiting.sort_by(|&a, &b| {
        positions[a][along]
            .total_cmp(&positions[b][along])
            .then(positions[a][across].total_cmp(&positions[b][across]))
    });
    for member in waiting {
        let extent = size(member);
        let mut at = positions[member];
        // Whether the member, put at `at`, would crowd `other` on `axis`.
        let crowds = |at: [f32; 2], other: usize, positions: &[[f32; 2]], axis: usize| {
            positions[other][axis] < at[axis] + extent[axis] + clearance
                && at[axis] < positions[other][axis] + size(other)[axis] + clearance
        };
        // Those level with this one, in order across the flow: one pass
        // through them finds the first gap wide enough.
        let mut level: Vec<usize> = settled
            .iter()
            .copied()
            .filter(|&other| crowds(at, other, positions, along))
            .collect();
        level.sort_by(|&a, &b| positions[a][across].total_cmp(&positions[b][across]));
        for other in level {
            if crowds(at, other, positions, across) {
                at[across] = positions[other][across] + size(other)[across] + gap;
            }
        }
        positions[member] = at;
        settled.push(member);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flow of `count` actions that each run after the previous one.
    fn chain(count: usize) -> Workflow {
        let actions: Vec<String> = (0..count)
            .map(|index| {
                let after = if index == 0 {
                    String::new()
                } else {
                    format!(r#","runAfter":{{"a{}":["Succeeded"]}}"#, index - 1)
                };
                format!(r#""a{index}":{{"type":"log","label":"A{index}","inputs":{{}}{after}}}"#)
            })
            .collect();
        parse_workflow(&format!(
            r#"{{"id":"chain","name":"Chain","actions":{{{}}},"outputs":{{}}}}"#,
            actions.join(",")
        ))
        .expect("valid workflow")
    }

    /// A flow of log actions: each `(name, runs_after)` in declaration order.
    fn flow(actions: &[(&str, &[&str])]) -> Workflow {
        let body: Vec<String> = actions
            .iter()
            .map(|(name, after)| {
                let run_after = if after.is_empty() {
                    String::new()
                } else {
                    let parts: Vec<String> = after
                        .iter()
                        .map(|a| format!(r#""{a}":["Succeeded"]"#))
                        .collect();
                    format!(r#","runAfter":{{{}}}"#, parts.join(","))
                };
                format!(r#""{name}":{{"type":"log","label":"{name}","inputs":{{}}{run_after}}}"#)
            })
            .collect();
        parse_workflow(&format!(
            r#"{{"id":"f","name":"F","actions":{{{}}},"outputs":{{}}}}"#,
            body.join(",")
        ))
        .expect("valid workflow")
    }

    fn centre(scene: &WorkflowScene, workflow: &Workflow, path: &str) -> [f32; 3] {
        let node = workflow
            .nodes
            .iter()
            .position(|node| node.path == path)
            .unwrap_or_else(|| panic!("no node {path}"));
        scene.placements()[node].transform.translation
    }

    /// start -> {a, b, c, d, e} -> end
    fn fork_join() -> Workflow {
        flow(&[
            ("start", &[]),
            ("a", &["start"]),
            ("b", &["start"]),
            ("c", &["start"]),
            ("d", &["start"]),
            ("e", &["start"]),
            ("end", &["a", "b", "c", "d", "e"]),
        ])
    }

    #[test]
    fn siblings_in_a_stage_keep_the_configured_clearance() {
        let workflow = fork_join();
        let config = WorkflowLayoutConfig::default();
        let scene = WorkflowScene::with_config(workflow.clone(), None, &config);
        let (a, b) = (
            centre(&scene, &workflow, "a"),
            centre(&scene, &workflow, "b"),
        );
        let half_width = scene.placements()[1].transform.scale[0];
        // Gap between the two footprints, as a fraction of a node's width.
        let gap = ((b[0] - a[0]).abs() - 2.0 * half_width) / (2.0 * half_width);
        let wanted = config.sibling_gap / config.node_width;
        assert!((gap - wanted).abs() < 0.01, "gap {gap} but wanted {wanted}");
    }

    #[test]
    fn spacing_follows_the_config_instead_of_fixed_constants() {
        let workflow = fork_join();
        let tight = WorkflowLayoutConfig {
            sibling_gap: 10.0,
            stage_gap: 10.0,
            ..WorkflowLayoutConfig::default()
        };
        let roomy = WorkflowLayoutConfig {
            sibling_gap: 300.0,
            stage_gap: 300.0,
            ..WorkflowLayoutConfig::default()
        };
        let extent = |config: &WorkflowLayoutConfig| {
            let scene = WorkflowScene::with_config(workflow.clone(), None, config);
            let (min, max) = scene.footprint_bounds().unwrap();
            // Compare in node widths so the radius fit does not hide it.
            let node = scene.placements()[0].transform.scale[0] * 2.0;
            ((max[0] - min[0]) / node, (max[1] - min[1]) / node)
        };
        let (tight_x, tight_z) = extent(&tight);
        let (roomy_x, roomy_z) = extent(&roomy);
        assert!(roomy_x > tight_x + 3.0, "{roomy_x} vs {tight_x}");
        assert!(roomy_z > tight_z + 1.0, "{roomy_z} vs {tight_z}");
    }

    #[test]
    fn left_to_right_flow_advances_along_x() {
        let workflow = flow(&[("a", &[]), ("b", &["a"]), ("c", &["b"])]);
        let config = WorkflowLayoutConfig {
            direction: FlowDirection::Right,
            ..WorkflowLayoutConfig::default()
        };
        let scene = WorkflowScene::with_config(workflow.clone(), None, &config);
        let (a, b, c) = (
            centre(&scene, &workflow, "a"),
            centre(&scene, &workflow, "b"),
            centre(&scene, &workflow, "c"),
        );
        assert!(a[0] < b[0] && b[0] < c[0]);
        assert!((a[2] - b[2]).abs() < 1.0e-4 && (b[2] - c[2]).abs() < 1.0e-4);
        // The default still runs along Z.
        let down = WorkflowScene::new(workflow.clone(), None);
        let (a, b) = (centre(&down, &workflow, "a"), centre(&down, &workflow, "b"));
        assert!(a[2] < b[2] && (a[0] - b[0]).abs() < 1.0e-4);
    }

    #[test]
    fn crossing_connections_are_untangled() {
        // x1 -> y2 and x2 -> y1, with y1 declared first: in declaration order
        // the two connections would cross.
        let workflow = flow(&[("x1", &[]), ("x2", &[]), ("y1", &["x2"]), ("y2", &["x1"])]);
        let scene = WorkflowScene::new(workflow.clone(), None);
        let x = |name: &str| centre(&scene, &workflow, name)[0];
        let (x1_left, y2_left) = (x("x1") < x("x2"), x("y2") < x("y1"));
        assert_eq!(x1_left, y2_left, "y2 must sit under x1");
    }

    #[test]
    fn a_fork_is_centred_on_its_widest_stage() {
        let workflow = fork_join();
        let scene = WorkflowScene::new(workflow.clone(), None);
        let (start, end) = (
            centre(&scene, &workflow, "start")[0],
            centre(&scene, &workflow, "end")[0],
        );
        let (a, e) = (
            centre(&scene, &workflow, "a")[0],
            centre(&scene, &workflow, "e")[0],
        );
        let middle = (a + e) / 2.0;
        assert!((start - middle).abs() < 1.0e-4, "start {start} vs {middle}");
        assert!((end - middle).abs() < 1.0e-4, "end {end} vs {middle}");
    }

    #[test]
    fn layout_is_deterministic_and_never_overlaps() {
        let workflow = fork_join();
        let first = WorkflowScene::new(workflow.clone(), None);
        let second = WorkflowScene::new(workflow, None);
        assert_eq!(first.placements(), second.placements());
        let placements = first.placements();
        for (i, left) in placements.iter().enumerate() {
            for right in &placements[i + 1..] {
                let (l, r) = (left.transform, right.transform);
                let apart_x =
                    (l.translation[0] - r.translation[0]).abs() >= l.scale[0] + r.scale[0];
                let apart_z =
                    (l.translation[2] - r.translation[2]).abs() >= l.scale[2] + r.scale[2];
                assert!(apart_x || apart_z, "{} overlaps {}", left.node, right.node);
            }
        }
    }

    /// Pairs of boxes with the same container whose footprints overlap.
    fn overlapping_siblings(scene: &WorkflowScene) -> Vec<(String, String)> {
        let nodes = &scene.workflow().nodes;
        let mut found = Vec::new();
        for (i, left) in scene.placements().iter().enumerate() {
            for right in &scene.placements()[i + 1..] {
                if nodes[left.node].parent != nodes[right.node].parent {
                    continue;
                }
                let (l, r) = (left.transform, right.transform);
                let apart = |axis: usize| {
                    (l.translation[axis] - r.translation[axis]).abs()
                        >= l.scale[axis] + r.scale[axis]
                };
                if !(apart(0) || apart(2)) {
                    found.push((
                        nodes[left.node].path.clone(),
                        nodes[right.node].path.clone(),
                    ));
                }
            }
        }
        found
    }

    /// A flow with containers of very different sizes side by side, nested.
    fn nested() -> Workflow {
        let step = |name: &str, after: &str| {
            format!(r#""{name}":{{"type":"log","label":"{name}","inputs":{{}}{after}}}"#)
        };
        let run = |names: &[&str]| {
            let list: Vec<String> = names
                .iter()
                .map(|name| format!(r#""{name}":["Succeeded"]"#))
                .collect();
            format!(r#","runAfter":{{{}}}"#, list.join(","))
        };
        let each = |name: &str, body: &[String], after: &str| {
            format!(
                r#""{name}":{{"type":"foreach","label":"{name}","foreach":"x","actions":{{{}}}{after}}}"#,
                body.join(",")
            )
        };
        let wide: Vec<String> = ["p", "q", "r", "s"].iter().map(|n| step(n, "")).collect();
        let tall = vec![
            step("t0", ""),
            step("t1", &run(&["t0"])),
            step("t2", &run(&["t1"])),
        ];
        let deep = vec![each("inner", &wide, ""), step("beside", "")];
        let top = [
            step("start", ""),
            each("wide", &wide, &run(&["start"])),
            each("tall", &tall, &run(&["start"])),
            each("deep", &deep, &run(&["start"])),
            step("small", &run(&["start"])),
            each("next", &tall, &run(&["wide", "small"])),
            step("end", &run(&["tall", "deep", "next"])),
        ];
        parse_workflow(&format!(
            r#"{{"id":"n","name":"N","actions":{{{}}},"outputs":{{}}}}"#,
            top.join(",")
        ))
        .expect("valid workflow")
    }

    #[test]
    fn containers_do_not_spill_over_their_neighbours_either_way_up() {
        let order = include_str!("../../../examples/workflows/Order_Processing.flow.json");
        let flows = [
            nested(),
            parse_workflow(order).expect("example"),
            fork_join(),
        ];
        for workflow in flows {
            for direction in [FlowDirection::Down, FlowDirection::Right] {
                let config = WorkflowLayoutConfig {
                    direction,
                    ..WorkflowLayoutConfig::default()
                };
                let scene = WorkflowScene::with_config(workflow.clone(), None, &config);
                assert_eq!(overlapping_siblings(&scene), [], "{direction:?}");
            }
        }
    }

    #[test]
    fn steps_without_a_saved_position_make_way_for_those_with_one() {
        let workflow = nested();
        let paths: Vec<&str> = workflow.nodes.iter().map(|n| n.path.as_str()).collect();
        let spots = [[24, 24], [200, 160], [420, 420], [24, 700]];
        for direction in [FlowDirection::Down, FlowDirection::Right] {
            let config = WorkflowLayoutConfig {
                direction,
                ..WorkflowLayoutConfig::default()
            };
            for path in &paths {
                for [x, y] in spots {
                    let layout = parse_workflow_layout(&format!(
                        r#"{{"positions":{{"{path}":[{x},{y}]}}}}"#
                    ))
                    .expect("valid layout");
                    let scene =
                        WorkflowScene::with_config(workflow.clone(), Some(&layout), &config);
                    assert_eq!(
                        overlapping_siblings(&scene),
                        [],
                        "{path} at {x},{y} {direction:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn saved_positions_are_kept_while_the_others_make_way() {
        let workflow = nested();
        // Two saved far apart, one of them where the automatic layout starts.
        let layout = parse_workflow_layout(r#"{"positions":{"end":[24,24],"small":[2000,24]}}"#)
            .expect("valid layout");
        let config = WorkflowLayoutConfig::default();
        let scene = WorkflowScene::with_config(workflow.clone(), Some(&layout), &config);
        assert_eq!(overlapping_siblings(&scene), []);
        let transform = |path: &str| {
            let node = workflow.nodes.iter().position(|n| n.path == path);
            scene.placements()[node.expect("node")].transform
        };
        let (end, small) = (transform("end"), transform("small"));
        let pixel = end.scale[0] * 2.0 / config.node_width;
        assert!(((small.translation[0] - end.translation[0]) / pixel - 1976.0).abs() < 0.5);
        assert!((small.translation[2] - end.translation[2]).abs() < 1.0e-5);
    }

    #[test]
    fn stages_leave_the_configured_gap_after_the_deepest_member() {
        let workflow = nested();
        let config = WorkflowLayoutConfig::default();
        let scene = WorkflowScene::with_config(workflow.clone(), None, &config);
        let transform = |path: &str| {
            let node = workflow.nodes.iter().position(|n| n.path == path);
            scene.placements()[node.expect("node")].transform
        };
        // One step's footprint is `node_width` layout pixels.
        let pixel = transform("start").scale[0] * 2.0 / config.node_width;
        let far = |t: Transform| t.translation[2] + t.scale[2];
        let near = |t: Transform| t.translation[2] - t.scale[2];
        let second = ["wide", "tall", "deep", "small"].map(transform);
        let deepest = second.map(far).into_iter().fold(f32::MIN, f32::max);
        let gap = (near(transform("next")) - deepest) / pixel;
        assert!((gap - config.stage_gap).abs() < 0.5, "{gap}");
        // Neighbours in a stage start level, however deep each is.
        for t in &second {
            assert!((near(*t) - near(second[0])).abs() < 1.0e-5);
        }
    }

    #[test]
    fn huge_flows_keep_boxes_proportioned_instead_of_towering() {
        let scene = WorkflowScene::new(chain(600), None);
        for placement in scene.placements() {
            let t = placement.transform;
            assert!(
                t.scale[1] <= t.scale[0] * 0.5,
                "box {} is {} tall but {} wide",
                placement.node,
                t.scale[1],
                t.scale[0]
            );
        }
    }

    #[test]
    fn normal_sized_flows_keep_their_full_box_height() {
        let scene = WorkflowScene::new(chain(5), None);
        let tallest = scene
            .placements()
            .iter()
            .map(|placement| placement.transform.scale[1])
            .fold(0.0_f32, f32::max);
        assert!((tallest - ACTION_HALF_HEIGHT).abs() < 1.0e-6, "{tallest}");
    }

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

    /// Order Processing with its saved layout and the automatic one, and a
    /// long chain whose layout is scaled to fit.
    fn graph_scenes() -> Vec<WorkflowScene> {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let layout = parse_workflow_layout(ORDER_LAYOUT).expect("layout is valid");
        vec![
            WorkflowScene::new(workflow.clone(), Some(&layout)),
            WorkflowScene::new(workflow, None),
            WorkflowScene::new(chain(300), None),
        ]
    }

    #[test]
    fn the_scene_graph_mirrors_the_nesting_and_the_placements() {
        for scene in graph_scenes() {
            let graph = scene.graph();
            assert_eq!(graph.len(), scene.placements().len());
            for placement in scene.placements() {
                let node = placement.node;
                let id = scene.object_id(node).expect("every node is in the graph");
                assert_eq!(graph.get(id), Some(&node));
                assert_eq!(
                    graph.parent(id),
                    scene.workflow().nodes[node]
                        .parent
                        .and_then(|parent| scene.object_id(parent)),
                    "node {node}"
                );
                let world = graph.world_bounds(id).expect("every node has a box");
                let t = placement.transform;
                let centre = Vec3::from(t.translation);
                let half = Vec3::from(t.scale);
                assert!((world.center() - centre).length() < 1.0e-5, "node {node}");
                assert!(
                    (world.half_extents() - half).length() < 1.0e-5,
                    "node {node}"
                );
            }
            assert_eq!(scene.object_id(scene.placements().len()), None);
        }
    }

    #[test]
    fn moving_a_container_in_the_graph_moves_exactly_what_it_holds() {
        let scene = graph_scenes().remove(0);
        let container = scene
            .placements()
            .iter()
            .map(|p| p.node)
            .find(|&node| {
                scene.workflow().nodes[node].parent.is_none()
                    && scene
                        .workflow()
                        .nodes
                        .iter()
                        .any(|n| n.parent == Some(node))
            })
            .expect("Order Processing has containers");
        let mut graph = scene.graph().clone();
        let id = scene.object_id(container).expect("in the graph");
        let mut local = *graph.local(id).expect("live");
        local.translation[0] += 3.0;
        graph.set_local(id, local);
        let mut moved = 0;
        for placement in scene.placements() {
            let other = scene.object_id(placement.node).expect("in the graph");
            let before = scene.graph().world_bounds(other).expect("box").center();
            let after = graph.world_bounds(other).expect("box").center();
            if scene.is_within(placement.node, container) {
                moved += 1;
                assert!((after - before - Vec3::new(3.0, 0.0, 0.0)).length() < 1.0e-5);
            } else {
                assert!((after - before).length() < 1.0e-6);
            }
        }
        assert!(moved > 1, "the container and its contents moved");
    }

    fn first_container(scene: &WorkflowScene) -> usize {
        let nodes = &scene.workflow().nodes;
        (0..nodes.len())
            .find(|&node| {
                nodes[node].parent.is_none() && nodes.iter().any(|n| n.parent == Some(node))
            })
            .expect("Order Processing has containers")
    }

    fn assert_graph_and_placements_agree(scene: &WorkflowScene) {
        for placement in scene.placements() {
            let id = scene.object_id(placement.node).expect("in the graph");
            let world = scene.graph().world_bounds(id).expect("box");
            let centre = Vec3::from(placement.transform.translation);
            assert!(
                (world.center() - centre).length() < 1.0e-5,
                "node {}",
                placement.node
            );
        }
    }

    #[test]
    fn moving_a_container_moves_its_contents_everywhere() {
        let mut scene = graph_scenes().remove(0);
        let before = scene.clone();
        let container = first_container(&scene);
        let offset = [1.5, 0.0, -0.75];
        assert!(!scene.is_moved());
        assert!(scene.move_node(container, offset));
        assert!(scene.is_moved());
        assert_graph_and_placements_agree(&scene);
        let mut moved = 0;
        for (now, then) in scene.placements().iter().zip(before.placements()) {
            let delta =
                Vec3::from(now.transform.translation) - Vec3::from(then.transform.translation);
            if scene.is_within(now.node, container) {
                moved += 1;
                assert!(
                    (delta - Vec3::from(offset)).length() < 1.0e-5,
                    "node {}",
                    now.node
                );
            } else {
                assert_eq!(delta, Vec3::ZERO, "node {}", now.node);
            }
            assert_eq!(now.transform.scale, then.transform.scale);
        }
        assert!(moved > 1);
        // Connections touching the moved nodes follow them.
        let followed = (0..scene.workflow().edges.len())
            .any(|edge| scene.edge_anchors(edge) != before.edge_anchors(edge));
        assert!(followed);
        // Picking finds the container's contents where they are now.
        let camera = Camera::top();
        let child = scene
            .workflow()
            .nodes
            .iter()
            .position(|n| n.parent == Some(container))
            .expect("a child");
        let t = scene.placements()[child].transform;
        let top = [
            t.translation[0],
            t.translation[1] + t.scale[1],
            t.translation[2],
        ];
        let [x, y] = camera.project_point(top, 1200.0, 800.0);
        let hit = scene
            .pick(&camera, x, y, 1200.0, 800.0)
            .expect("something there");
        assert!(
            scene.is_within(hit, child),
            "picked {hit}, expected {child}"
        );
    }

    #[test]
    fn moving_a_child_leaves_its_container_and_siblings_alone() {
        let mut scene = graph_scenes().remove(0);
        let before = scene.placements().to_vec();
        let container = first_container(&scene);
        let child = scene
            .workflow()
            .nodes
            .iter()
            .position(|n| n.parent == Some(container))
            .expect("a child");
        assert!(scene.move_node(child, [0.0, 0.5, 0.0]));
        for (now, then) in scene.placements().iter().zip(&before) {
            assert_eq!(
                now != then,
                scene.is_within(now.node, child),
                "node {}",
                now.node
            );
        }
        assert_graph_and_placements_agree(&scene);
    }

    #[test]
    fn restoring_the_layout_undoes_every_move_and_keeps_ids() {
        for mut scene in graph_scenes() {
            let before = scene.placements().to_vec();
            let ids: Vec<_> = (0..before.len()).map(|n| scene.object_id(n)).collect();
            for step in 0..40 {
                let node = (step * 7) % before.len();
                assert!(scene.move_node(node, [0.1, 0.0, -0.2]));
            }
            assert_graph_and_placements_agree(&scene);
            scene.restore_layout();
            assert_eq!(scene.placements(), before.as_slice());
            assert!(!scene.is_moved());
            assert_graph_and_placements_agree(&scene);
            let after: Vec<_> = (0..before.len()).map(|n| scene.object_id(n)).collect();
            assert_eq!(ids, after);
        }
    }

    #[test]
    fn impossible_moves_change_nothing() {
        let mut scene = graph_scenes().remove(0);
        let before = scene.placements().to_vec();
        assert!(!scene.move_node(before.len(), [1.0, 0.0, 0.0]));
        assert!(!scene.move_node(0, [f32::NAN, 0.0, 0.0]));
        assert!(!scene.move_node(0, [f32::INFINITY, 0.0, 0.0]));
        assert_eq!(scene.placements(), before.as_slice());
    }

    #[test]
    fn graph_ids_lead_back_to_their_nodes_even_after_moves() {
        let mut scene = graph_scenes().remove(0);
        let ids: Vec<_> = (0..scene.placements().len())
            .map(|node| scene.object_id(node).expect("in the graph"))
            .collect();
        assert!(scene.move_node(first_container(&scene), [1.0, 0.0, 1.0]));
        scene.restore_layout();
        for (node, id) in ids.into_iter().enumerate() {
            assert_eq!(scene.node_of(id), Some(node));
        }
        let unknown = crate::ObjectId::from_bits((7 << 32) | 5000).expect("generation 7");
        assert_eq!(scene.node_of(unknown), None);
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
                    let ray = camera
                        .pixel_ray([x, y], 1200.0, 800.0)
                        .expect("a valid pixel and viewport");
                    let mut brute: Option<(f32, usize)> = None;
                    for placement in scene.placements() {
                        scene.consider(placement, &ray, &mut brute);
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
