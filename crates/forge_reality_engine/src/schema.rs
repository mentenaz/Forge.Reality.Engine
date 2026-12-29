// SPDX-License-Identifier: GPL-3.0-or-later
//! Database-schema scene model: tables become boxes, relations become links.
//!
//! This module is presentation-independent. It parses a JSON schema,
//! validates it, lays tables out in world space, and supports picking through
//! the engine camera.

use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use crate::glam::{Quat, Vec3};
use crate::limits::{self, LimitExceeded, check};
use crate::screen_index::bounds_with;
use crate::workflow::field_score;
use crate::{Aabb, Camera, Cull, Mesh, ObjectId, Ray, SceneGraph, ScreenIndex, Transform};

const IDEAL_DISTANCE: f32 = 1.8;
const FOOTPRINT_MARGIN: f32 = 0.7;
/// Groups at least this big spread the repulsion pass across threads.
const PARALLEL_LAYOUT_MIN: usize = 400;
const LAYOUT_ITERATIONS: usize = 250;
const OVERLAP_PASSES: usize = 400;
const GRAVITY: f32 = 0.08;
const COMPONENT_GAP: f32 = 0.6;
const MAX_LAYOUT_RADIUS: f32 = 2.2;
const BASE_HALF_HEIGHT: f32 = 0.08;
const HALF_HEIGHT_PER_COLUMN: f32 = 0.028;
const HALF_WIDTH: f32 = 0.5;
const HALF_DEPTH: f32 = 0.32;

/// A column of a table.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Column {
    /// The column's name.
    pub name: String,
    /// The column's type, as written.
    #[serde(rename = "type")]
    pub data_type: String,
}

/// A table of the schema.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Table {
    /// The table's name.
    pub name: String,
    /// The columns, in order.
    pub columns: Vec<Column>,
}

/// A link between a column of one table and a column of another.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Relation {
    /// The table on the `from` (the "1") side.
    pub from_table: String,
    /// The column on the `from` side.
    pub from_column: String,
    /// The table on the `to` side.
    pub to_table: String,
    /// The column on the `to` side.
    pub to_column: String,
    /// How many rows relate to how many, such as `1:N`.
    #[serde(default = "default_cardinality")]
    pub cardinality: String,
}

fn default_cardinality() -> String {
    "1:N".to_string()
}

/// A database schema.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Schema {
    /// The tables.
    pub tables: Vec<Table>,
    /// How the tables are related.
    #[serde(default)]
    pub relations: Vec<Relation>,
}

/// Why a schema could not be read.
#[derive(Debug)]
pub enum SchemaError {
    /// The text is not JSON of the expected shape.
    Parse(String),
    /// The input is bigger than a limit.
    TooLarge(LimitExceeded),
    /// Two tables have this name.
    DuplicateTable(String),
    /// A relation names a table that does not exist.
    UnknownTable {
        /// Which relation, counting from 0.
        relation_index: usize,
        /// The name it gave.
        table: String,
    },
    /// A relation names a column its table does not have.
    UnknownColumn {
        /// Which relation, counting from 0.
        relation_index: usize,
        /// The table it named.
        table: String,
        /// The column that table does not have.
        column: String,
    },
}

impl std::fmt::Display for SchemaError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(message) => write!(formatter, "invalid schema JSON: {message}"),
            Self::TooLarge(exceeded) => write!(formatter, "schema {exceeded}"),
            Self::DuplicateTable(name) => write!(formatter, "duplicate table `{name}`"),
            Self::UnknownTable {
                relation_index,
                table,
            } => write!(
                formatter,
                "relation {relation_index} references unknown table `{table}`"
            ),
            Self::UnknownColumn {
                relation_index,
                table,
                column,
            } => write!(
                formatter,
                "relation {relation_index} references unknown column `{table}.{column}`"
            ),
        }
    }
}

impl std::error::Error for SchemaError {}

impl From<LimitExceeded> for SchemaError {
    fn from(exceeded: LimitExceeded) -> Self {
        Self::TooLarge(exceeded)
    }
}

/// Parses and validates a schema from JSON.
pub fn parse_schema(json: &str) -> Result<Schema, SchemaError> {
    check(json.len(), limits::MAX_JSON_BYTES, "bytes")?;
    let schema: Schema =
        serde_json::from_str(json).map_err(|error| SchemaError::Parse(error.to_string()))?;
    schema.check_size()?;
    schema.validate()?;
    Ok(schema)
}

impl Schema {
    fn check_size(&self) -> Result<(), LimitExceeded> {
        check(self.tables.len(), limits::MAX_TABLES, "tables")?;
        check(self.relations.len(), limits::MAX_RELATIONS, "relations")?;
        let columns = self.tables.iter().map(|table| table.columns.len()).sum();
        check(columns, limits::MAX_COLUMNS, "columns")?;
        let longest = self
            .tables
            .iter()
            .flat_map(|table| {
                std::iter::once(&table.name)
                    .chain(table.columns.iter().flat_map(|c| [&c.name, &c.data_type]))
            })
            .chain(self.relations.iter().map(|r| &r.cardinality))
            .map(String::len)
            .max()
            .unwrap_or(0);
        check(longest, limits::MAX_NAME_BYTES, "bytes in one name")
    }

    fn validate(&self) -> Result<(), SchemaError> {
        let mut tables: HashMap<&str, HashSet<&str>> = HashMap::new();
        for table in &self.tables {
            let columns = table.columns.iter().map(|c| c.name.as_str()).collect();
            if tables.insert(table.name.as_str(), columns).is_some() {
                return Err(SchemaError::DuplicateTable(table.name.clone()));
            }
        }
        for (relation_index, relation) in self.relations.iter().enumerate() {
            for (table_name, column_name) in [
                (&relation.from_table, &relation.from_column),
                (&relation.to_table, &relation.to_column),
            ] {
                let table =
                    tables
                        .get(table_name.as_str())
                        .ok_or_else(|| SchemaError::UnknownTable {
                            relation_index,
                            table: table_name.clone(),
                        })?;
                if !table.contains(column_name.as_str()) {
                    return Err(SchemaError::UnknownColumn {
                        relation_index,
                        table: table_name.clone(),
                        column: column_name.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

/// One end of a relation as seen from a particular table's column.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnLink {
    /// Column on the table being inspected.
    pub column: String,
    /// The table at the other end.
    pub other_table: String,
    /// The column at the other end.
    pub other_column: String,
    /// The relation's cardinality, such as `1:N`.
    pub cardinality: String,
    /// `true` when the inspected column is the `from` (the "1") side.
    pub outgoing: bool,
}

/// A search hit: the table, how well it matched, and the column that matched
/// best (when a column, not the table name, was what matched).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaMatch {
    /// Index of the table in the schema.
    pub table: usize,
    /// How good the match is; higher ranks first.
    pub score: u32,
    /// The column that matched best, when the table's name alone did not match.
    pub column: Option<String>,
}

impl Schema {
    /// Finds tables matching every whitespace-separated term of `query`
    /// (case-insensitive) in their name, a column name or a column type.
    /// Table-name matches outrank column-name matches, which outrank type
    /// matches. Results are sorted best first; an empty query returns nothing.
    pub fn search(&self, query: &str) -> Vec<SchemaMatch> {
        let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        for (index, table) in self.tables.iter().enumerate() {
            let name = table.name.to_lowercase();
            let mut total = 0;
            let mut every_term_matches = true;
            let mut best_column: Option<(u32, &str)> = None;
            for term in &terms {
                let mut best = field_score(&name, term, [100, 80, 60]);
                for column in &table.columns {
                    let by_name = field_score(&column.name.to_lowercase(), term, [55, 45, 40]);
                    let by_type = if column.data_type.to_lowercase().contains(term.as_str()) {
                        25
                    } else {
                        0
                    };
                    let column_score = by_name.max(by_type);
                    if column_score > best {
                        best = column_score;
                    }
                    if column_score > 0 && best_column.is_none_or(|(score, _)| column_score > score)
                    {
                        best_column = Some((column_score, column.name.as_str()));
                    }
                }
                if best == 0 {
                    every_term_matches = false;
                    break;
                }
                total += best;
            }
            if every_term_matches {
                // Report a column only when the name alone did not match.
                let name_matches = terms.iter().all(|term| name.contains(term.as_str()));
                matches.push(SchemaMatch {
                    table: index,
                    score: total,
                    column: if name_matches {
                        None
                    } else {
                        best_column.map(|(_, column)| column.to_string())
                    },
                });
            }
        }
        matches.sort_by(|left, right| {
            right
                .score
                .cmp(&left.score)
                .then(left.table.cmp(&right.table))
        });
        matches
    }
}

/// A table placed in world space as a box.
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaNode {
    /// Index of the table in the schema.
    pub table_index: usize,
    /// Where the box is and its half extents.
    pub transform: Transform,
}

/// A schema plus its world-space layout.
#[derive(Clone, Debug)]
pub struct SchemaScene {
    schema: Schema,
    nodes: Vec<SchemaNode>,
    /// The boxes where the layout put them.
    laid_out: Vec<SchemaNode>,
    links: Vec<(usize, usize)>,
    mesh: Mesh,
    /// The same boxes as a scene graph: see [`SchemaScene::graph`].
    graph: SceneGraph<usize>,
    /// Graph id of each table, by table index.
    ids: Vec<Option<ObjectId>>,
}

impl SchemaScene {
    /// Lays the tables out, keeping related ones close.
    pub fn new(schema: Schema) -> Self {
        let index_by_name: HashMap<&str, usize> = schema
            .tables
            .iter()
            .enumerate()
            .map(|(index, table)| (table.name.as_str(), index))
            .collect();
        let links: Vec<(usize, usize)> = schema
            .relations
            .iter()
            .filter_map(|relation| {
                Some((
                    *index_by_name.get(relation.from_table.as_str())?,
                    *index_by_name.get(relation.to_table.as_str())?,
                ))
            })
            .collect();
        let nodes = layout_nodes(&schema, &links);
        let (graph, ids) = build_graph(&nodes);
        Self {
            schema,
            laid_out: nodes.clone(),
            nodes,
            links,
            mesh: Mesh::cube(),
            graph,
            ids,
        }
    }

    /// The tables as a scene graph. Tables do not contain each other, so every
    /// node is a root: its data is the table index, its local transform is the
    /// box's position (no scale), and its bounds are its box. In world space
    /// every box equals the table's [`SchemaNode`].
    pub fn graph(&self) -> &SceneGraph<usize> {
        &self.graph
    }

    /// The table a graph id names, or `None` for an id that is not in the
    /// graph. Ids only mean something to the scene that made them: drop any
    /// you hold when you load another one.
    pub fn table_of(&self, id: ObjectId) -> Option<usize> {
        self.graph.get(id).copied()
    }

    /// The graph id of a table.
    pub fn object_id(&self, table: usize) -> Option<ObjectId> {
        self.ids.get(table).copied().flatten()
    }

    /// The schema that was laid out.
    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// The boxes, one for each table.
    pub fn nodes(&self) -> &[SchemaNode] {
        &self.nodes
    }

    /// Moves a table's box by `offset`. `false`, changing nothing, for an
    /// unknown table or a result that is not finite.
    pub fn move_table(&mut self, table: usize, offset: [f32; 3]) -> bool {
        let (Some(id), Some(node)) = (self.object_id(table), self.nodes.get_mut(table)) else {
            return false;
        };
        let moved = Vec3::from(node.transform.translation) + Vec3::from(offset);
        let Some(mut local) = self.graph.local(id).copied() else {
            return false;
        };
        if !moved.is_finite() {
            return false;
        }
        node.transform.translation = moved.to_array();
        local.translation = moved.to_array();
        self.graph.set_local(id, local);
        self.graph.update();
        true
    }

    /// Sets a table's angle round the upright axis and its half extents.
    /// `false`, changing nothing, for an unknown table.
    pub(crate) fn shape_table(&mut self, table: usize, yaw: f32, half: [f32; 3]) -> bool {
        let (Some(id), Some(node)) = (self.object_id(table), self.nodes.get_mut(table)) else {
            return false;
        };
        let Some(mut local) = self.graph.local(id).copied() else {
            return false;
        };
        // The base stays where it is.
        node.transform.translation[1] += half[1] - node.transform.scale[1];
        node.transform.rotation = [0.0, yaw, 0.0];
        node.transform.scale = half;
        local.translation = node.transform.translation;
        local.rotation = node.transform.rotation;
        self.graph.set_local(id, local);
        let half = Vec3::from(half);
        self.graph.set_bounds(id, Aabb::new(-half, half));
        self.graph.update();
        true
    }

    /// Where the layout put a table.
    pub(crate) fn laid_out(&self, table: usize) -> Option<Transform> {
        self.laid_out.get(table).map(|node| node.transform)
    }

    /// Whether any table is away from where the layout put it.
    pub fn is_moved(&self) -> bool {
        self.nodes != self.laid_out
    }

    /// Puts every table back where the layout put it.
    pub fn restore_layout(&mut self) {
        self.nodes.clone_from(&self.laid_out);
        for node in &self.nodes {
            if let Some(id) = self.ids.get(node.table_index).copied().flatten()
                && let Some(mut local) = self.graph.local(id).copied()
            {
                local.translation = node.transform.translation;
                local.rotation = node.transform.rotation;
                self.graph.set_local(id, local);
                let half = Vec3::from(node.transform.scale).abs();
                self.graph.set_bounds(id, Aabb::new(-half, half));
            }
        }
        self.graph.update();
    }

    /// Box mesh shared by every node; scale it with the node transform.
    pub fn box_mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// Bounding box of every table footprint on the X/Z plane, as `(min, max)`.
    pub fn footprint_bounds(&self) -> Option<([f32; 2], [f32; 2])> {
        if self.nodes.is_empty() {
            return None;
        }
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for node in &self.nodes {
            let t = node.transform;
            let half = footprint_half(t);
            for (axis, source) in [(0, 0), (1, 2)] {
                min[axis] = min[axis].min(t.translation[source] - half[axis]);
                max[axis] = max[axis].max(t.translation[source] + half[axis]);
            }
        }
        Some((min, max))
    }

    /// Table indices for each relation, in relation order.
    pub fn links(&self) -> &[(usize, usize)] {
        &self.links
    }

    /// The middle of a table's box.
    pub fn node_center(&self, table_index: usize) -> Option<[f32; 3]> {
        self.nodes
            .get(table_index)
            .map(|node| node.transform.translation)
    }

    /// Tables directly related to `table_index` (either direction), sorted,
    /// without duplicates and without the table itself.
    pub fn related_tables(&self, table_index: usize) -> Vec<usize> {
        let mut related: Vec<usize> = self
            .links
            .iter()
            .filter_map(|&(from, to)| {
                if from == table_index && to != table_index {
                    Some(to)
                } else if to == table_index && from != table_index {
                    Some(from)
                } else {
                    None
                }
            })
            .collect();
        related.sort_unstable();
        related.dedup();
        related
    }

    /// Where a link leaves the `from` box and enters the `to` box, on the
    /// box footprints along the line between the two centres. The link
    /// direction is `from` -> `to`.
    pub fn link_anchors(&self, link_index: usize) -> Option<([f32; 3], [f32; 3])> {
        let &(from, to) = self.links.get(link_index)?;
        let from = self.nodes.get(from)?.transform;
        let to = self.nodes.get(to)?.transform;
        Some((
            footprint_exit(from, to.translation),
            footprint_exit(to, from.translation),
        ))
    }

    /// Column-level relations that involve `table_index`.
    pub fn column_links(&self, table_index: usize) -> Vec<ColumnLink> {
        let Some(table) = self.schema.tables.get(table_index) else {
            return Vec::new();
        };
        let mut links = Vec::new();
        for relation in &self.schema.relations {
            if relation.from_table == table.name {
                links.push(ColumnLink {
                    column: relation.from_column.clone(),
                    other_table: relation.to_table.clone(),
                    other_column: relation.to_column.clone(),
                    cardinality: relation.cardinality.clone(),
                    outgoing: true,
                });
            }
            if relation.to_table == table.name {
                links.push(ColumnLink {
                    column: relation.to_column.clone(),
                    other_table: relation.from_table.clone(),
                    other_column: relation.from_column.clone(),
                    cardinality: relation.cardinality.clone(),
                    outgoing: false,
                });
            }
        }
        links
    }

    /// Returns the nearest table under the screen point, if any: the camera's
    /// ray through the point is cast at the scene graph and the nearest box
    /// surface wins. Tables behind the camera are ignored.
    pub fn pick(&self, camera: &Camera, x: f32, y: f32, width: f32, height: f32) -> Option<usize> {
        let ray = camera.pixel_ray([x, y], width, height)?;
        let hit = self.graph.raycast(&ray, |_, &table, _| {
            let node = self.node(table)?;
            if camera.is_behind_near_plane(node.transform.translation) {
                return None;
            }
            self.hit_distance(node, &ray)
        })?;
        self.graph.get(hit.id).copied()
    }

    /// Builds a screen-space index for `pick_with_index`. Build it once per
    /// frame, then use it for many picks (for example label occlusion).
    pub fn screen_index(&self, camera: &Camera, width: f32, height: f32) -> ScreenIndex {
        let rotation = camera.view_rotation();
        ScreenIndex::build(
            self.nodes
                .iter()
                .enumerate()
                .filter(|(_, node)| !camera.is_behind_near_plane(node.transform.translation))
                .map(|(index, node)| {
                    (
                        index,
                        bounds_with(&rotation, camera, &node.transform, width, height),
                    )
                }),
            width,
            height,
        )
    }

    /// Like `pick`, but only tests the tables the index lists near the point.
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
            if let Some(node) = self.nodes.get(candidate) {
                self.consider(node, &ray, &mut best);
            }
        }
        best.map(|(_, table)| table)
    }

    /// The node of a table. Nodes are in table order.
    fn node(&self, table: usize) -> Option<&SchemaNode> {
        self.nodes
            .get(table)
            .filter(|node| node.table_index == table)
    }

    /// Keeps the nearer of `best` and the table's surface along `ray`.
    fn consider(&self, node: &SchemaNode, ray: &Ray, best: &mut Option<(f32, usize)>) {
        if let Some(distance) = self.hit_distance(node, ray)
            && best.is_none_or(|(nearest, _)| distance < nearest)
        {
            *best = Some((distance, node.table_index));
        }
    }

    /// Distance along `ray` to the table's box surface.
    fn hit_distance(&self, node: &SchemaNode, ray: &Ray) -> Option<f32> {
        ray.intersect_mesh(&self.mesh, &node.transform.to_matrix(), Cull::Back)
            .map(|hit| hit.distance)
    }
}

/// Mirrors the table boxes as a flat scene graph, in table order.
fn build_graph(nodes: &[SchemaNode]) -> (SceneGraph<usize>, Vec<Option<ObjectId>>) {
    let mut graph = SceneGraph::new();
    let mut ids = vec![None; nodes.len()];
    for node in nodes {
        let local = Transform::new(node.transform.translation, [0.0; 3], [1.0; 3]);
        let id = graph.add(node.table_index, local).ok();
        if let Some(id) = id {
            let half = Vec3::from(node.transform.scale).abs();
            graph.set_bounds(id, Aabb::new(-half, half));
        }
        if let Some(slot) = ids.get_mut(node.table_index) {
            *slot = id;
        }
    }
    graph.update();
    (graph, ids)
}

/// Places tables on the ground plane. Positions are derived only from the
/// data (table names, sizes and relations), so the same schema always gives
/// the same layout and no layout file is needed.
fn layout_nodes(schema: &Schema, links: &[(usize, usize)]) -> Vec<SchemaNode> {
    let count = schema.tables.len();
    if count == 0 {
        return Vec::new();
    }
    let names: Vec<&str> = schema
        .tables
        .iter()
        .map(|table| table.name.as_str())
        .collect();
    let positions = layout_positions(&names, links);
    let extent = positions
        .iter()
        .map(|position| position[0].abs().max(position[1].abs()))
        .fold(0.0_f32, f32::max)
        + HALF_WIDTH;
    let fit = (MAX_LAYOUT_RADIUS / extent).min(1.0);

    schema
        .tables
        .iter()
        .enumerate()
        .zip(positions)
        .map(|((table_index, table), position)| {
            let half_height =
                BASE_HALF_HEIGHT + HALF_HEIGHT_PER_COLUMN * table.columns.len() as f32;
            SchemaNode {
                table_index,
                transform: Transform::new(
                    [position[0] * fit, half_height * fit, position[1] * fit],
                    [0.0; 3],
                    [HALF_WIDTH * fit, half_height * fit, HALF_DEPTH * fit],
                ),
            }
        })
        .collect()
}

/// The `[x, z]` position of every table. The order of the tables and links
/// does not matter: the layout runs on the tables in name order, because the
/// force sums round differently in another order, and hundreds of iterations
/// grow that into visible movement.
fn layout_positions(names: &[&str], links: &[(usize, usize)]) -> Vec<[f32; 2]> {
    let mut by_name: Vec<usize> = (0..names.len()).collect();
    by_name.sort_by(|&left, &right| names[left].cmp(names[right]));
    let mut rank = vec![0; names.len()];
    for (place, &table) in by_name.iter().enumerate() {
        rank[table] = place;
    }
    let sorted_names: Vec<&str> = by_name.iter().map(|&table| names[table]).collect();
    let mut sorted_links: Vec<(usize, usize)> = links
        .iter()
        .map(|&(from, to)| (rank[from], rank[to]))
        .collect();
    sorted_links.sort_unstable();
    let positions = pack_groups(&sorted_names, &sorted_links);
    rank.iter().map(|&place| positions[place]).collect()
}

/// Lays out each connected group of tables on its own, then packs the groups
/// into rows so unrelated groups sit close together instead of drifting
/// apart.
fn pack_groups(names: &[&str], links: &[(usize, usize)]) -> Vec<[f32; 2]> {
    let count = names.len();
    let mut components = connected_components(count, links);
    components.sort_by(|left, right| {
        right
            .len()
            .cmp(&left.len())
            .then_with(|| smallest_name(left, names).cmp(smallest_name(right, names)))
    });

    struct Placed {
        members: Vec<usize>,
        positions: Vec<[f32; 2]>,
        min: [f32; 2],
        size: [f32; 2],
    }
    // Each table's place in its group, and each group's links.
    let mut group_of = vec![(0, 0); count];
    for (group, members) in components.iter().enumerate() {
        for (place, &member) in members.iter().enumerate() {
            group_of[member] = (group, place);
        }
    }
    let mut group_links = vec![Vec::new(); components.len()];
    for &(a, b) in links {
        let ((group, from), (_, to)) = (group_of[a], group_of[b]);
        group_links[group].push((from, to));
    }
    let placed: Vec<Placed> = components
        .into_iter()
        .zip(group_links)
        .map(|(members, local_links)| {
            let local_names: Vec<&str> = members.iter().map(|&index| names[index]).collect();
            let mut positions = layout_component(&local_names, &local_links);
            align_to_x_axis(&mut positions);
            let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
            for position in &positions {
                min[0] = min[0].min(position[0] - HALF_WIDTH);
                max[0] = max[0].max(position[0] + HALF_WIDTH);
                min[1] = min[1].min(position[1] - HALF_DEPTH);
                max[1] = max[1].max(position[1] + HALF_DEPTH);
            }
            Placed {
                members,
                positions,
                min,
                size: [max[0] - min[0], max[1] - min[1]],
            }
        })
        .collect();

    let total_area: f32 = placed.iter().map(|item| item.size[0] * item.size[1]).sum();
    let widest = placed
        .iter()
        .map(|item| item.size[0])
        .fold(0.0_f32, f32::max);
    let row_width = widest.max(total_area.sqrt() * 2.2);

    let mut result = vec![[0.0_f32; 2]; count];
    let (mut x, mut z, mut row_height) = (0.0_f32, 0.0_f32, 0.0_f32);
    for item in &placed {
        if x > 0.0 && x + item.size[0] > row_width {
            x = 0.0;
            z += row_height + COMPONENT_GAP;
            row_height = 0.0;
        }
        for (&member, position) in item.members.iter().zip(&item.positions) {
            result[member] = [position[0] - item.min[0] + x, position[1] - item.min[1] + z];
        }
        x += item.size[0] + COMPONENT_GAP;
        row_height = row_height.max(item.size[1]);
    }

    // Centre the whole layout on its bounding box.
    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for position in &result {
        for axis in 0..2 {
            min[axis] = min[axis].min(position[axis]);
            max[axis] = max[axis].max(position[axis]);
        }
    }
    for position in &mut result {
        for axis in 0..2 {
            position[axis] -= (min[axis] + max[axis]) / 2.0;
        }
    }
    result
}

/// Rotates a group so its longest direction lies along X (principal axis),
/// then re-separates footprints. Keeps groups wide and flat so they pack
/// into rows without leaving tall gaps.
fn align_to_x_axis(positions: &mut [[f32; 2]]) {
    if positions.len() < 2 {
        return;
    }
    let count = positions.len() as f32;
    let mean = positions
        .iter()
        .fold([0.0_f32; 2], |sum, p| [sum[0] + p[0], sum[1] + p[1]]);
    let mean = [mean[0] / count, mean[1] / count];
    let (mut var_x, mut var_z, mut cov) = (0.0_f32, 0.0_f32, 0.0_f32);
    for p in positions.iter() {
        let (dx, dz) = (p[0] - mean[0], p[1] - mean[1]);
        var_x += dx * dx;
        var_z += dz * dz;
        cov += dx * dz;
    }
    let angle = 0.5 * (2.0 * cov).atan2(var_x - var_z);
    let (sin, cos) = (-angle).sin_cos();
    for p in positions.iter_mut() {
        let (dx, dz) = (p[0] - mean[0], p[1] - mean[1]);
        *p = [dx * cos - dz * sin, dx * sin + dz * cos];
    }
    remove_overlaps(positions);
}

fn smallest_name<'a>(component: &[usize], names: &[&'a str]) -> &'a str {
    component
        .iter()
        .map(|&index| names[index])
        .min()
        .unwrap_or_default()
}

/// Connected groups of tables (union-find); each group is sorted by index.
fn connected_components(count: usize, links: &[(usize, usize)]) -> Vec<Vec<usize>> {
    fn root(parents: &mut [usize], mut index: usize) -> usize {
        while parents[index] != index {
            parents[index] = parents[parents[index]];
            index = parents[index];
        }
        index
    }
    let mut parents: Vec<usize> = (0..count).collect();
    for &(a, b) in links {
        let (root_a, root_b) = (root(&mut parents, a), root(&mut parents, b));
        if root_a != root_b {
            parents[root_a.max(root_b)] = root_a.min(root_b);
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for index in 0..count {
        let group_root = root(&mut parents, index);
        groups.entry(group_root).or_default().push(index);
    }
    groups.into_values().collect()
}

/// Force-directed (Fruchterman-Reingold style) layout of one connected
/// group in the X/Z plane, followed by an overlap-removal pass. Returns
/// unscaled `[x, z]` positions (not centred).
fn layout_component(names: &[&str], links: &[(usize, usize)]) -> Vec<[f32; 2]> {
    let count = names.len();
    let mut positions: Vec<[f32; 2]> = names
        .iter()
        .map(|name| initial_position(name, count))
        .collect();
    let k = IDEAL_DISTANCE;
    let mut temperature = k;

    // Big groups cost O(n^2) per iteration, so use fewer (with faster
    // cooling to end at the same temperature).
    let iterations = if count <= 200 {
        LAYOUT_ITERATIONS
    } else {
        (LAYOUT_ITERATIONS * 200 / count).clamp(40, LAYOUT_ITERATIONS)
    };
    let cooling = 0.97_f32.powf(LAYOUT_ITERATIONS as f32 / iterations as f32);
    for _ in 0..iterations {
        let mut displacement = repulsion_displacements(&positions, k * k);
        for &(a, b) in links {
            if a == b {
                continue;
            }
            let (direction, distance) = separation(positions[a], positions[b], a, b);
            let force = distance * distance / k;
            for axis in 0..2 {
                displacement[a][axis] -= direction[axis] * force;
                displacement[b][axis] += direction[axis] * force;
            }
        }
        for (position, displacement) in positions.iter_mut().zip(&mut displacement) {
            for axis in 0..2 {
                displacement[axis] -= position[axis] * GRAVITY;
            }
            let length = displacement[0].hypot(displacement[1]);
            if length > 0.0 {
                let step = length.min(temperature) / length;
                position[0] += displacement[0] * step;
                position[1] += displacement[1] * step;
            }
        }
        temperature *= cooling;
    }

    remove_overlaps(&mut positions);
    positions
}

/// Repulsion on every table from all the others. Each table's sum runs over
/// the other tables in index order, so the result is the same whatever the
/// thread count; big groups run on rayon's persistent thread pool (spawning
/// fresh threads every iteration costs more than it saves on Windows).
fn repulsion_displacements(positions: &[[f32; 2]], k_squared: f32) -> Vec<[f32; 2]> {
    if positions.len() < PARALLEL_LAYOUT_MIN {
        (0..positions.len())
            .map(|i| repulsion_on(positions, i, k_squared))
            .collect()
    } else {
        (0..positions.len())
            .into_par_iter()
            .map(|i| repulsion_on(positions, i, k_squared))
            .collect()
    }
}

/// Repulsion `k^2 / d` on table `i`: along the unit direction this equals
/// `delta * k^2 / d^2`, which avoids a square root per pair (the hot loop).
fn repulsion_on(positions: &[[f32; 2]], i: usize, k_squared: f32) -> [f32; 2] {
    let here = positions[i];
    let mut sum = [0.0_f32; 2];
    for (j, other) in positions.iter().enumerate() {
        if j == i {
            continue;
        }
        let dx = here[0] - other[0];
        let dy = here[1] - other[1];
        let distance_squared = dx * dx + dy * dy;
        if distance_squared < 1.0e-8 {
            // Coincident points: a deterministic nudge, opposite for the pair.
            let (low, high) = (i.min(j), i.max(j));
            let (direction, distance) = separation(positions[low], positions[high], low, high);
            let force = k_squared / distance;
            let sign = if i < j { 1.0 } else { -1.0 };
            sum[0] += sign * direction[0] * force;
            sum[1] += sign * direction[1] * force;
        } else {
            let scale = k_squared / distance_squared;
            sum[0] += dx * scale;
            sum[1] += dy * scale;
        }
    }
    sum
}

/// Unit direction from `b` to `a` and their distance, with a deterministic
/// nudge when the points coincide.
fn separation(a: [f32; 2], b: [f32; 2], index_a: usize, index_b: usize) -> ([f32; 2], f32) {
    let mut delta = [a[0] - b[0], a[1] - b[1]];
    let mut distance = delta[0].hypot(delta[1]);
    if distance < 1.0e-4 {
        delta = [1.0e-3 * (1 + index_a) as f32, 1.0e-3 * (1 + index_b) as f32];
        distance = delta[0].hypot(delta[1]);
    }
    ([delta[0] / distance, delta[1] / distance], distance)
}

/// Starting position derived from the table name, so it does not depend on
/// table order.
fn initial_position(name: &str, count: usize) -> [f32; 2] {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let angle = (hash & 0xffff) as f32 / 65535.0 * std::f32::consts::TAU;
    let spread = ((hash >> 16) & 0xffff) as f32 / 65535.0;
    let radius = IDEAL_DISTANCE * (count as f32).sqrt() * (0.3 + 0.5 * spread);
    [angle.cos() * radius, angle.sin() * radius]
}

/// Pushes apart any table footprints that overlap (plus a small margin).
/// Each pass sorts by X and only compares tables that are close in X, so it
/// stays fast for large schemas.
fn remove_overlaps(positions: &mut [[f32; 2]]) {
    let need_x = 2.0 * HALF_WIDTH + FOOTPRINT_MARGIN;
    let need_z = 2.0 * HALF_DEPTH + FOOTPRINT_MARGIN;
    let mut order: Vec<usize> = (0..positions.len()).collect();
    for _ in 0..OVERLAP_PASSES {
        order.sort_by(|a, b| positions[*a][0].total_cmp(&positions[*b][0]));
        let mut moved = false;
        for position in 0..order.len() {
            let i = order[position];
            for &j in &order[position + 1..] {
                let dx = positions[j][0] - positions[i][0];
                if dx >= need_x {
                    break;
                }
                let dz = positions[j][1] - positions[i][1];
                let overlap_x = need_x - dx.abs();
                let overlap_z = need_z - dz.abs();
                if overlap_x <= 0.0 || overlap_z <= 0.0 {
                    continue;
                }
                moved = true;
                // Resolve along the axis needing the smaller push.
                if overlap_x <= overlap_z {
                    let push = overlap_x / 2.0 + 1.0e-3;
                    let sign = if dx >= 0.0 { 1.0 } else { -1.0 };
                    positions[i][0] -= sign * push;
                    positions[j][0] += sign * push;
                } else {
                    let push = overlap_z / 2.0 + 1.0e-3;
                    let sign = if dz >= 0.0 { 1.0 } else { -1.0 };
                    positions[i][1] -= sign * push;
                    positions[j][1] += sign * push;
                }
            }
        }
        if !moved {
            break;
        }
    }
}

/// Half the width (x) and depth (z) a box takes up on the ground, turned or
/// not.
pub(crate) fn footprint_half(transform: Transform) -> [f32; 2] {
    let (sin, cos) = transform.rotation[1].sin_cos();
    let [x, _, z] = transform.scale.map(f32::abs);
    [x * cos.abs() + z * sin.abs(), x * sin.abs() + z * cos.abs()]
}

/// Point where the line from a box's centre toward `toward` leaves the box
/// footprint, at the box's mid-height.
pub(crate) fn footprint_exit(transform: Transform, toward: [f32; 3]) -> [f32; 3] {
    let center = transform.translation;
    let dx = toward[0] - center[0];
    let dz = toward[2] - center[2];
    // The same direction as the box sees it, turned or not.
    let own = Quat::from_rotation_y(-transform.rotation[1]) * Vec3::new(dx, 0.0, dz);
    let scale_x = if own.x.abs() > 1.0e-6 {
        transform.scale[0] / own.x.abs()
    } else {
        f32::INFINITY
    };
    let scale_z = if own.z.abs() > 1.0e-6 {
        transform.scale[2] / own.z.abs()
    } else {
        f32::INFINITY
    };
    let t = scale_x.min(scale_z);
    if !t.is_finite() {
        return center;
    }
    [center[0] + dx * t, center[1], center[2] + dz * t]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "tables": [
            {"name": "a", "columns": [{"name": "id", "type": "uuid"}]},
            {"name": "b", "columns": [{"name": "id", "type": "uuid"}, {"name": "a_id", "type": "uuid"}]}
        ],
        "relations": [
            {"from_table": "a", "from_column": "id", "to_table": "b", "to_column": "a_id"}
        ]
    }"#;

    #[test]
    fn parses_valid_schema_with_default_cardinality() {
        let schema = parse_schema(SAMPLE).expect("sample schema is valid");
        assert_eq!(schema.tables.len(), 2);
        assert_eq!(schema.relations[0].cardinality, "1:N");
    }

    #[test]
    fn rejects_invalid_schemas() {
        assert!(matches!(parse_schema("{"), Err(SchemaError::Parse(_))));
        let duplicate = SAMPLE.replace("\"name\": \"b\"", "\"name\": \"a\"");
        assert!(matches!(
            parse_schema(&duplicate),
            Err(SchemaError::DuplicateTable(_))
        ));
        let unknown_table = SAMPLE.replace("\"to_table\": \"b\"", "\"to_table\": \"zzz\"");
        assert!(matches!(
            parse_schema(&unknown_table),
            Err(SchemaError::UnknownTable { .. })
        ));
        let unknown_column = SAMPLE.replace("\"a_id\", \"type\"", "\"x\", \"type\"");
        assert!(matches!(
            parse_schema(&unknown_column),
            Err(SchemaError::UnknownColumn { .. })
        ));
    }

    #[test]
    fn layout_is_finite_distinct_and_bounded() {
        let schema = parse_schema(SAMPLE).expect("sample schema is valid");
        let scene = SchemaScene::new(schema);
        assert_eq!(scene.nodes().len(), 2);
        assert_eq!(scene.links(), &[(0, 1)]);
        assert_ne!(
            scene.nodes()[0].transform.translation,
            scene.nodes()[1].transform.translation
        );
        for node in scene.nodes() {
            assert!(node.transform.translation.iter().all(|c| c.is_finite()));
            assert!(node.transform.translation[0].abs() <= MAX_LAYOUT_RADIUS);
        }
    }

    #[test]
    fn large_schemas_are_scaled_to_fit() {
        let tables = (0..30)
            .map(|index| Table {
                name: format!("t{index}"),
                columns: vec![Column {
                    name: "id".into(),
                    data_type: "uuid".into(),
                }],
            })
            .collect();
        let scene = SchemaScene::new(Schema {
            tables,
            relations: Vec::new(),
        });
        for node in scene.nodes() {
            assert!(node.transform.translation[0].abs() <= MAX_LAYOUT_RADIUS);
            assert!(node.transform.translation[2].abs() <= MAX_LAYOUT_RADIUS);
        }
    }

    #[test]
    fn picks_table_at_its_center_and_misses_empty_space() {
        let schema = parse_schema(SAMPLE).expect("sample schema is valid");
        let scene = SchemaScene::new(schema);
        let camera = Camera::isometric();
        let center = scene.node_center(1).expect("table exists");
        let [x, y] = camera.project_point(center, 800.0, 600.0);
        assert_eq!(scene.pick(&camera, x, y, 800.0, 600.0), Some(1));
        assert_eq!(scene.pick(&camera, 2.0, 2.0, 800.0, 600.0), None);
        assert_eq!(scene.pick(&camera, f32::NAN, 0.0, 800.0, 600.0), None);
        assert_eq!(scene.pick(&camera, 1.0, 1.0, 0.0, 600.0), None);
    }

    #[test]
    fn tables_behind_the_camera_are_neither_picked_nor_indexed() {
        let schema = parse_schema(SAMPLE).expect("sample schema is valid");
        let scene = SchemaScene::new(schema);
        let mut camera = Camera::front();
        let center = scene.node_center(1).expect("table exists");
        let [x, y] = camera.project_point(center, 800.0, 600.0);
        assert!(!camera.is_behind_near_plane(center));
        assert_eq!(scene.pick(&camera, x, y, 800.0, 600.0), Some(1));

        // Move the camera target far in front of the table, so the table
        // ends up behind the camera plane.
        camera.target = [center[0], center[1], center[2] - 8.0];
        assert!(camera.is_behind_near_plane(center));
        let [x, y] = camera.project_point(center, 800.0, 600.0);
        assert_eq!(scene.pick(&camera, x, y, 800.0, 600.0), None);
        let index = scene.screen_index(&camera, 800.0, 600.0);
        assert_eq!(
            scene.pick_with_index(&index, &camera, x, y, 800.0, 600.0),
            None
        );
    }

    #[test]
    fn large_group_layout_is_deterministic_across_threads() {
        // Above PARALLEL_LAYOUT_MIN the repulsion pass runs on several
        // threads; the result must not depend on how the work was split.
        let tables: Vec<String> = (0..600)
            .map(|t| format!(r#"{{"name":"t{t}","columns":[{{"name":"id","type":"int"}}]}}"#))
            .collect();
        let relations: Vec<String> = (1..600)
            .map(|t| {
                format!(
                    r#"{{"from_table":"t{}","from_column":"id","to_table":"t{t}","to_column":"id"}}"#,
                    t / 3
                )
            })
            .collect();
        let json = format!(
            r#"{{"tables":[{}],"relations":[{}]}}"#,
            tables.join(","),
            relations.join(",")
        );
        let layout = || {
            SchemaScene::new(parse_schema(&json).expect("valid schema"))
                .nodes()
                .iter()
                .map(|node| node.transform.translation)
                .collect::<Vec<_>>()
        };
        let first = layout();
        assert_eq!(first.len(), 600);
        assert!(first.iter().flatten().all(|value| value.is_finite()));
        assert_eq!(first, layout());
    }

    #[test]
    fn empty_schema_has_no_nodes() {
        let scene = SchemaScene::new(Schema {
            tables: Vec::new(),
            relations: Vec::new(),
        });
        assert!(scene.nodes().is_empty());
        assert_eq!(
            scene.pick(&Camera::default(), 10.0, 10.0, 100.0, 100.0),
            None
        );
    }

    fn table(name: &str) -> Table {
        Table {
            name: name.to_string(),
            columns: vec![Column {
                name: "id".into(),
                data_type: "uuid".into(),
            }],
        }
    }

    fn link(from: &str, to: &str) -> Relation {
        Relation {
            from_table: from.into(),
            from_column: "id".into(),
            to_table: to.into(),
            to_column: "id".into(),
            cardinality: "1:N".into(),
        }
    }

    fn clustered_schema() -> Schema {
        let names = ["a1", "a2", "a3", "b1", "b2", "b3", "lone"];
        Schema {
            tables: names.iter().map(|name| table(name)).collect(),
            relations: vec![
                link("a1", "a2"),
                link("a2", "a3"),
                link("b1", "b2"),
                link("b2", "b3"),
            ],
        }
    }

    fn distance(scene: &SchemaScene, a: &str, b: &str) -> f32 {
        let index = |name: &str| {
            scene
                .schema()
                .tables
                .iter()
                .position(|table| table.name == name)
                .expect("table exists")
        };
        let a = scene.node_center(index(a)).expect("node exists");
        let b = scene.node_center(index(b)).expect("node exists");
        (a[0] - b[0]).hypot(a[2] - b[2])
    }

    #[test]
    fn related_tables_are_closer_than_unrelated_ones_on_average() {
        let scene = SchemaScene::new(clustered_schema());
        let related = [("a1", "a2"), ("a2", "a3"), ("b1", "b2"), ("b2", "b3")];
        let unrelated = [
            ("a1", "b1"),
            ("a2", "b2"),
            ("a3", "b3"),
            ("a1", "b3"),
            ("a1", "lone"),
            ("b2", "lone"),
        ];
        let mean = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(a, b)| distance(&scene, a, b))
                .sum::<f32>()
                / pairs.len() as f32
        };
        assert!(mean(&related) < mean(&unrelated));
    }

    #[test]
    fn layout_is_deterministic_and_independent_of_table_order() {
        let first = SchemaScene::new(clustered_schema());
        let second = SchemaScene::new(clustered_schema());
        assert_eq!(first.nodes(), second.nodes());

        let mut reversed = clustered_schema();
        reversed.tables.reverse();
        let reversed = SchemaScene::new(reversed);
        for name in ["a1", "b2", "lone"] {
            assert!(
                (distance(&first, name, "a3") - distance(&reversed, name, "a3")).abs() < 0.05,
                "{name} moved when table order changed"
            );
        }
    }

    #[test]
    fn table_footprints_never_overlap() {
        let tables = (0..40).map(|index| table(&format!("t{index}"))).collect();
        let relations = (1..40)
            .map(|index| link(&format!("t{}", index / 3), &format!("t{index}")))
            .collect();
        let scene = SchemaScene::new(Schema { tables, relations });
        let nodes = scene.nodes();
        for (i, left) in nodes.iter().enumerate() {
            for right in &nodes[i + 1..] {
                let dx = (left.transform.translation[0] - right.transform.translation[0]).abs();
                let dz = (left.transform.translation[2] - right.transform.translation[2]).abs();
                let width = left.transform.scale[0] + right.transform.scale[0];
                let depth = left.transform.scale[2] + right.transform.scale[2];
                assert!(
                    dx >= width - 1.0e-4 || dz >= depth - 1.0e-4,
                    "tables {} and {} overlap",
                    left.table_index,
                    right.table_index
                );
            }
        }
    }

    #[test]
    fn self_relations_and_coincident_names_lay_out_finitely() {
        let scene = SchemaScene::new(Schema {
            tables: vec![table("a"), table("b")],
            relations: vec![link("a", "a")],
        });
        for node in scene.nodes() {
            assert!(node.transform.translation.iter().all(|c| c.is_finite()));
        }
    }

    #[test]
    fn related_tables_lists_neighbours_once() {
        let scene = SchemaScene::new(clustered_schema());
        let index = |name: &str| {
            scene
                .schema()
                .tables
                .iter()
                .position(|table| table.name == name)
                .expect("table exists")
        };
        assert_eq!(scene.related_tables(index("a2")), {
            let mut expected = vec![index("a1"), index("a3")];
            expected.sort_unstable();
            expected
        });
        assert!(scene.related_tables(index("lone")).is_empty());
        assert!(scene.related_tables(999).is_empty());
    }

    #[test]
    fn link_anchors_sit_on_box_footprints_between_centres() {
        let schema = parse_schema(SAMPLE).expect("sample schema is valid");
        let scene = SchemaScene::new(schema);
        let (from_anchor, to_anchor) = scene.link_anchors(0).expect("link exists");
        for (anchor, node) in [(from_anchor, 0), (to_anchor, 1)] {
            let transform = scene.nodes()[node].transform;
            let dx = (anchor[0] - transform.translation[0]).abs();
            let dz = (anchor[2] - transform.translation[2]).abs();
            assert!(dx <= transform.scale[0] + 1.0e-4 && dz <= transform.scale[2] + 1.0e-4);
            assert!(
                (dx - transform.scale[0]).abs() < 1.0e-4
                    || (dz - transform.scale[2]).abs() < 1.0e-4,
                "anchor should be on the footprint boundary"
            );
        }
        assert!(scene.link_anchors(5).is_none());
    }

    #[test]
    fn column_links_report_both_directions() {
        let schema = parse_schema(SAMPLE).expect("sample schema is valid");
        let scene = SchemaScene::new(schema);
        let from = scene.column_links(0);
        assert_eq!(from.len(), 1);
        assert_eq!(from[0].column, "id");
        assert_eq!(from[0].other_table, "b");
        assert_eq!(from[0].other_column, "a_id");
        assert!(from[0].outgoing);
        let to = scene.column_links(1);
        assert_eq!(to[0].column, "a_id");
        assert_eq!(to[0].other_table, "a");
        assert!(!to[0].outgoing);
        assert!(scene.column_links(9).is_empty());
    }

    #[test]
    fn unrelated_groups_are_packed_compactly() {
        let scene = SchemaScene::new(clustered_schema());
        // Every table should sit within a few box widths of the layout centre.
        for node in scene.nodes() {
            let t = node.transform.translation;
            assert!(t[0].hypot(t[2]) < 3.2, "table drifted away: {t:?}");
        }
    }

    #[test]
    fn connected_components_group_related_tables() {
        let mut components = connected_components(5, &[(0, 1), (1, 2), (3, 3)]);
        components.sort();
        assert_eq!(components, vec![vec![0, 1, 2], vec![3], vec![4]]);
    }

    #[test]
    fn the_scene_graph_mirrors_every_table_box() {
        let tables = (0..450).map(|index| table(&format!("t{index}"))).collect();
        let relations = (1..450)
            .map(|index| link(&format!("t{}", index / 3), &format!("t{index}")))
            .collect();
        let scene = SchemaScene::new(Schema { tables, relations });
        let graph = scene.graph();
        assert_eq!(graph.len(), scene.nodes().len());
        for (position, node) in scene.nodes().iter().enumerate() {
            assert_eq!(node.table_index, position, "nodes are in table order");
            let id = scene
                .object_id(position)
                .expect("every table is in the graph");
            assert_eq!(graph.get(id), Some(&position));
            assert_eq!(graph.parent(id), None);
            let world = graph.world_bounds(id).expect("every table has a box");
            let centre = Vec3::from(node.transform.translation);
            let half = Vec3::from(node.transform.scale);
            assert!(
                (world.center() - centre).length() < 1.0e-5,
                "table {position}"
            );
            assert!(
                (world.half_extents() - half).length() < 1.0e-5,
                "table {position}"
            );
        }
        assert_eq!(scene.object_id(scene.nodes().len()), None);
        // The graph's overall box is the schema's footprint.
        let all = graph.scene_bounds().expect("boxes");
        let (min, max) = scene.footprint_bounds().expect("tables");
        assert!((all.min().x - min[0]).abs() < 1.0e-4 && (all.max().x - max[0]).abs() < 1.0e-4);
        assert!((all.min().z - min[1]).abs() < 1.0e-4 && (all.max().z - max[1]).abs() < 1.0e-4);
    }

    #[test]
    fn graph_ids_lead_back_to_their_tables() {
        let tables = (0..40).map(|index| table(&format!("t{index}"))).collect();
        let scene = SchemaScene::new(Schema {
            tables,
            relations: Vec::new(),
        });
        for index in 0..40 {
            let id = scene.object_id(index).expect("in the graph");
            assert_eq!(scene.table_of(id), Some(index));
        }
        let unknown = crate::ObjectId::from_bits((7 << 32) | 5000).expect("generation 7");
        assert_eq!(scene.table_of(unknown), None);
    }

    #[test]
    fn indexed_picking_matches_brute_force() {
        let tables = (0..60).map(|index| table(&format!("t{index}"))).collect();
        let relations = (1..60)
            .map(|index| link(&format!("t{}", index / 3), &format!("t{index}")))
            .collect();
        let scene = SchemaScene::new(Schema { tables, relations });
        for camera in [Camera::top(), Camera::isometric(), Camera::front()] {
            let index = scene.screen_index(&camera, 1200.0, 800.0);
            for gx in 0..32 {
                for gy in 0..22 {
                    let (x, y) = (gx as f32 * 37.0 + 3.0, gy as f32 * 37.0 + 5.0);
                    let ray = camera
                        .pixel_ray([x, y], 1200.0, 800.0)
                        .expect("a valid pixel and viewport");
                    let mut brute: Option<(f32, usize)> = None;
                    for node in scene.nodes() {
                        scene.consider(node, &ray, &mut brute);
                    }
                    let expected = brute.map(|(_, index)| index);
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
    fn search_finds_tables_columns_and_types() {
        let schema = parse_schema(SAMPLE).expect("sample schema is valid");
        // Table name: best score, no column reported.
        let by_table = schema.search("a");
        assert_eq!(by_table[0].table, 0);
        assert_eq!(by_table[0].column, None);
        // Column name: finds the table that owns it and reports the column.
        let by_column = schema.search("a_id");
        assert_eq!(by_column.len(), 1);
        assert_eq!(
            (by_column[0].table, by_column[0].column.as_deref()),
            (1, Some("a_id"))
        );
        // Column type: every table has a uuid column.
        let by_type = schema.search("UUID");
        assert_eq!(by_type.len(), 2);
        // Every term must match.
        assert_eq!(schema.search("uuid a_id").len(), 1);
        assert!(schema.search("uuid nope").is_empty());
        assert!(schema.search("   ").is_empty());
        assert!(schema.search("").is_empty());
    }

    #[test]
    fn footprint_bounds_cover_every_table() {
        let scene = SchemaScene::new(clustered_schema());
        let (min, max) = scene.footprint_bounds().expect("not empty");
        for node in scene.nodes() {
            let t = node.transform;
            assert!(t.translation[0] - t.scale[0] >= min[0] - 1.0e-4);
            assert!(t.translation[0] + t.scale[0] <= max[0] + 1.0e-4);
            assert!(t.translation[2] - t.scale[2] >= min[1] - 1.0e-4);
            assert!(t.translation[2] + t.scale[2] <= max[1] + 1.0e-4);
        }
        let empty = SchemaScene::new(Schema {
            tables: Vec::new(),
            relations: Vec::new(),
        });
        assert!(empty.footprint_bounds().is_none());
    }
}
