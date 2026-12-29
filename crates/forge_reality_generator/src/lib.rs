// SPDX-License-Identifier: GPL-3.0-or-later
//! Generators for large test inputs.
//!
//! * [`replicate_workflow`] copies a real workflow many times and chains the
//!   copies in parallel lanes. When the source has a layout file, every copy
//!   keeps the hand-arranged positions and the copies sit in a grid of cells,
//!   so a 3000-node test looks like the original, repeated, not recalculated.
//! * [`generate_schema`] builds a database schema of any size.
//!
//! Everything returned has already been accepted by the engine's own parsers.

use std::collections::BTreeSet;
use std::fmt;

use forge_reality_engine::{
    NodeKind, WorkflowLayoutConfig, WorkflowScene, parse_schema, parse_workflow,
    parse_workflow_layout,
};
use serde_json::{Map, Value, json};

/// Gap between copies in the grid, in layout pixels, unless overridden.
pub const DEFAULT_CELL_GAP: f32 = 400.0;

/// Why something could not be generated, in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateError(pub String);

impl fmt::Display for GenerateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for GenerateError {}

fn fail<T>(message: impl Into<String>) -> Result<T, GenerateError> {
    Err(GenerateError(message.into()))
}

/// How [`replicate_workflow`] copies and arranges the source workflow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkflowOptions {
    /// Number of copies (at least 1).
    pub copies: usize,
    /// Copies run in this many parallel chains; copy `i` starts after copy
    /// `i - lanes` finishes. Also the number of columns in the layout grid.
    pub lanes: usize,
    /// Space between neighbouring copies in the layout grid, in layout pixels.
    pub cell_gap: f32,
}

impl Default for WorkflowOptions {
    fn default() -> Self {
        Self {
            copies: 10,
            lanes: 10,
            cell_gap: DEFAULT_CELL_GAP,
        }
    }
}

/// The generated files, as JSON values ready to be written.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedWorkflow {
    /// The `*.flow.json` contents.
    pub workflow: Value,
    /// Present when the source had a layout file.
    pub layout: Option<Value>,
    /// How many nodes the workflow has.
    pub nodes: usize,
    /// How many connections it has.
    pub edges: usize,
}

/// Copies `source` (a `*.flow.json` text) `options.copies` times.
///
/// Every action in copy `i` is renamed with the suffix `_i`, labels get a
/// ` #i` tag, and references inside expressions follow the new names. The
/// first steps of copy `i` (top-level actions that run after nothing) run
/// after the last steps of copy `i - lanes` (top-level actions nothing else
/// runs after).
pub fn replicate_workflow(
    source: &str,
    source_layout: Option<&str>,
    options: &WorkflowOptions,
) -> Result<GeneratedWorkflow, GenerateError> {
    if options.copies == 0 {
        return fail("copies must be at least 1");
    }
    if options.lanes == 0 {
        return fail("lanes must be at least 1");
    }
    if !(options.cell_gap.is_finite() && options.cell_gap >= 0.0) {
        return fail("gap must be a non-negative number");
    }
    parse_workflow(source).map_err(|error| GenerateError(format!("source workflow: {error}")))?;
    let root: Value = serde_json::from_str(source)
        .map_err(|error| GenerateError(format!("source workflow: {error}")))?;
    let Some(source_actions) = root.get("actions").and_then(Value::as_object) else {
        return fail("source workflow has no \"actions\" object");
    };

    let mut names = BTreeSet::new();
    collect_names(source_actions, &mut names);
    let (entries, terminals) = entries_and_terminals(source_actions);
    let lanes = options.lanes.min(options.copies);

    let mut actions = Map::new();
    for copy in 0..options.copies {
        let suffix = format!("_{copy}");
        let mut renamed = rename_actions(source_actions, &suffix, &format!("#{copy}"), &names);
        if copy >= lanes {
            let previous = format!("_{}", copy - lanes);
            for entry in &entries {
                let after: Map<String, Value> = terminals
                    .iter()
                    .map(|terminal| (format!("{terminal}{previous}"), json!(["Succeeded"])))
                    .collect();
                if let Some(Value::Object(action)) = renamed.get_mut(&format!("{entry}{suffix}")) {
                    action.insert("runAfter".into(), Value::Object(after));
                }
            }
        }
        actions.extend(renamed);
    }

    let mut workflow = root.clone();
    if let Some(object) = workflow.as_object_mut() {
        object.insert("actions".into(), Value::Object(actions));
        let tag = |key: &str, joiner: &str| {
            let base = root.get(key).and_then(Value::as_str).unwrap_or("workflow");
            Value::String(format!("{base}{joiner}{}", options.copies))
        };
        object.insert("id".into(), tag("id", "-x"));
        object.insert("name".into(), tag("name", " x"));
    }

    let layout = match source_layout {
        Some(text) => Some(replicate_layout(source, text, &names, lanes, options)?),
        None => None,
    };

    // The engine must accept what was generated, and every saved position
    // must belong to a real node.
    let text =
        serde_json::to_string(&workflow).map_err(|error| GenerateError(error.to_string()))?;
    let parsed = parse_workflow(&text)
        .map_err(|error| GenerateError(format!("generated workflow is invalid: {error}")))?;
    if let Some(layout) = &layout {
        let layout_text =
            serde_json::to_string(layout).map_err(|error| GenerateError(error.to_string()))?;
        let parsed_layout = parse_workflow_layout(&layout_text)
            .map_err(|error| GenerateError(format!("generated layout is invalid: {error}")))?;
        let placed = parsed
            .nodes
            .iter()
            .filter(|node| parsed_layout.position(&node.path).is_some())
            .count();
        let saved = layout["positions"].as_object().map_or(0, Map::len);
        if placed != saved {
            return fail(format!(
                "{} generated layout positions match no node",
                saved - placed
            ));
        }
    }
    Ok(GeneratedWorkflow {
        nodes: parsed.nodes.len(),
        edges: parsed.edges.len(),
        workflow,
        layout,
    })
}

/// Every action name at any depth.
fn collect_names(actions: &Map<String, Value>, names: &mut BTreeSet<String>) {
    for (name, action) in actions {
        names.insert(name.clone());
        collect_nested(action, names);
    }
}

fn collect_nested(value: &Value, names: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                match (key.as_str(), inner) {
                    ("actions", Value::Object(children)) => collect_names(children, names),
                    _ => collect_nested(inner, names),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_nested(item, names)),
        _ => {}
    }
}

/// Top-level actions that run after nothing (first steps), and those that run
/// after something but have nothing after them (last steps).
fn entries_and_terminals(actions: &Map<String, Value>) -> (Vec<String>, Vec<String>) {
    let runs_after = |action: &Value| {
        action
            .get("runAfter")
            .and_then(Value::as_object)
            .map(|after| after.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let depended_on: BTreeSet<String> = actions.values().flat_map(runs_after).collect();
    let entries = actions
        .iter()
        .filter(|(_, action)| runs_after(action).is_empty())
        .map(|(name, _)| name.clone())
        .collect();
    // An action with nothing before and nothing after it is a first step only:
    // waiting on it would not mean the copy has finished.
    let terminals: Vec<String> = actions
        .iter()
        .filter(|(name, action)| !depended_on.contains(*name) && !runs_after(action).is_empty())
        .map(|(name, _)| name.clone())
        .collect();
    (entries, terminals)
}

fn rename_actions(
    actions: &Map<String, Value>,
    suffix: &str,
    tag: &str,
    names: &BTreeSet<String>,
) -> Map<String, Value> {
    actions
        .iter()
        .map(|(name, action)| {
            (
                format!("{name}{suffix}"),
                rename_action(action, suffix, tag, names),
            )
        })
        .collect()
}

/// An action: its label, its `runAfter` keys and everything inside it.
fn rename_action(action: &Value, suffix: &str, tag: &str, names: &BTreeSet<String>) -> Value {
    let Value::Object(map) = action else {
        return action.clone();
    };
    let mut renamed = Map::new();
    for (key, value) in map {
        let new_value = match (key.as_str(), value) {
            ("label", Value::String(label)) => Value::String(format!("{label} {tag}")),
            ("runAfter", Value::Object(after)) => Value::Object(
                after
                    .iter()
                    .map(|(name, outcomes)| (format!("{name}{suffix}"), outcomes.clone()))
                    .collect(),
            ),
            ("actions", Value::Object(children)) => {
                Value::Object(rename_actions(children, suffix, tag, names))
            }
            _ => rename_value(value, suffix, tag, names),
        };
        renamed.insert(key.clone(), new_value);
    }
    Value::Object(renamed)
}

/// Anything else: nested `actions` maps are renamed as actions, and
/// `{"var": "name.path"}` references follow the renamed action.
fn rename_value(value: &Value, suffix: &str, tag: &str, names: &BTreeSet<String>) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, inner)| {
                    let renamed = match (key.as_str(), inner) {
                        ("var", Value::String(text)) => {
                            Value::String(rename_reference(text, suffix, names))
                        }
                        ("actions", Value::Object(children)) => {
                            Value::Object(rename_actions(children, suffix, tag, names))
                        }
                        _ => rename_value(inner, suffix, tag, names),
                    };
                    (key.clone(), renamed)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| rename_value(item, suffix, tag, names))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn rename_reference(text: &str, suffix: &str, names: &BTreeSet<String>) -> String {
    let (head, rest) = text.split_once('.').unwrap_or((text, ""));
    if !names.contains(head) {
        return text.to_string();
    }
    if rest.is_empty() {
        format!("{head}{suffix}")
    } else {
        format!("{head}{suffix}.{rest}")
    }
}

/// A saved-layout path such as `ifVip/then/logVip` with every action segment
/// renamed (lane segments like `then` are not actions).
fn rename_path(path: &str, suffix: &str, names: &BTreeSet<String>) -> String {
    path.split('/')
        .map(|part| {
            if names.contains(part) {
                format!("{part}{suffix}")
            } else {
                part.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Positions for every copy: nested nodes keep their position relative to
/// their container, top-level nodes move into the copy's grid cell.
fn replicate_layout(
    source: &str,
    layout_text: &str,
    names: &BTreeSet<String>,
    columns: usize,
    options: &WorkflowOptions,
) -> Result<Value, GenerateError> {
    let layout: Value = serde_json::from_str(layout_text)
        .map_err(|error| GenerateError(format!("source layout: {error}")))?;
    let Some(positions) = layout.get("positions").and_then(Value::as_object) else {
        return fail("source layout has no \"positions\" object");
    };
    let [cell_width, cell_height] = measure_copy(source, layout_text)?;
    let (cell_width, cell_height) = (
        cell_width + options.cell_gap,
        cell_height + options.cell_gap,
    );

    let mut generated = Map::new();
    for copy in 0..options.copies {
        let suffix = format!("_{copy}");
        let (column, row) = (copy % columns, copy / columns);
        let offset = [column as f32 * cell_width, row as f32 * cell_height];
        for (path, position) in positions {
            let Some([x, y]) = position
                .as_array()
                .filter(|pair| pair.len() == 2)
                .and_then(|pair| Some([pair[0].as_f64()?, pair[1].as_f64()?]))
            else {
                return fail(format!("layout position of {path} is not [x, y]"));
            };
            let moved = if path.contains('/') {
                [x, y]
            } else {
                [x + f64::from(offset[0]), y + f64::from(offset[1])]
            };
            generated.insert(rename_path(path, &suffix, names), json!(moved));
        }
    }
    Ok(json!({ "positions": generated }))
}

/// Footprint of one laid-out copy in layout pixels, measured with the engine.
fn measure_copy(source: &str, layout_text: &str) -> Result<[f32; 2], GenerateError> {
    let workflow = parse_workflow(source)
        .map_err(|error| GenerateError(format!("source workflow: {error}")))?;
    let layout = parse_workflow_layout(layout_text)
        .map_err(|error| GenerateError(format!("source layout: {error}")))?;
    let scene = WorkflowScene::new(workflow, Some(&layout));
    let nodes = &scene.workflow().nodes;
    let Some(action_half_width) = scene
        .placements()
        .iter()
        .find(|placement| matches!(nodes[placement.node].kind, NodeKind::Action))
        .map(|placement| placement.transform.scale[0])
    else {
        return fail("source workflow has no action nodes");
    };
    let Some((min, max)) = scene.footprint_bounds() else {
        return fail("source workflow has no nodes");
    };
    // An action is `node_width` layout pixels wide.
    let pixels_per_unit = WorkflowLayoutConfig::default().node_width / 2.0 / action_half_width;
    Ok([
        (max[0] - min[0]) * pixels_per_unit,
        (max[1] - min[1]) * pixels_per_unit,
    ])
}

/// A schema with `tables` tables (`t0`, `t1`, ...) of 5 to 15 columns each.
/// Table `n` is related to table `n / 3`, which makes one connected tree.
pub fn generate_schema(tables: usize) -> Result<Value, GenerateError> {
    if tables == 0 {
        return fail("tables must be at least 1");
    }
    let table_list: Vec<Value> = (0..tables)
        .map(|table| {
            let columns: Vec<Value> = (0..5 + table % 11)
                .map(|column| json!({ "name": format!("c{column}"), "type": "text" }))
                .collect();
            json!({ "name": format!("t{table}"), "columns": columns })
        })
        .collect();
    let relations: Vec<Value> = (1..tables)
        .map(|table| {
            json!({
                "from_table": format!("t{}", table / 3),
                "from_column": "c0",
                "to_table": format!("t{table}"),
                "to_column": "c1",
            })
        })
        .collect();
    let schema = json!({ "tables": table_list, "relations": relations });
    let text = serde_json::to_string(&schema).map_err(|error| GenerateError(error.to_string()))?;
    parse_schema(&text)
        .map_err(|error| GenerateError(format!("generated schema is invalid: {error}")))?;
    Ok(schema)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: &str = include_str!("../../../examples/workflows/Order_Processing.flow.json");
    const ORDER_LAYOUT: &str =
        include_str!("../../../examples/workflows/Order_Processing.flow.layout.json");

    fn options(copies: usize, lanes: usize) -> WorkflowOptions {
        WorkflowOptions {
            copies,
            lanes,
            ..WorkflowOptions::default()
        }
    }

    #[test]
    fn one_copy_is_the_original_flow() {
        let original = parse_workflow(ORDER).expect("sample parses");
        let one = replicate_workflow(ORDER, None, &options(1, 1)).expect("generates");
        assert_eq!(one.nodes, original.nodes.len());
        assert_eq!(one.edges, original.edges.len());
        assert!(one.layout.is_none());
    }

    #[test]
    fn copies_multiply_nodes_and_chain_through_lanes() {
        let original = parse_workflow(ORDER).expect("sample parses");
        // Order Processing has 2 first steps (Wait For API, Set Region) and 3
        // last steps (Email Ops Team, Notify Customer, Log Completion), so
        // each chain link adds 2 x 3 connections. With 6 copies in 2 lanes,
        // copies 2..6 are chained.
        let generated = replicate_workflow(ORDER, None, &options(6, 2)).expect("generates");
        assert_eq!(generated.nodes, original.nodes.len() * 6);
        assert_eq!(generated.edges, original.edges.len() * 6 + 4 * 2 * 3);
        assert_eq!(generated.workflow["name"], "Order Processing x6");
    }

    #[test]
    fn expression_references_follow_the_renamed_actions() {
        let generated = replicate_workflow(ORDER, None, &options(2, 2)).expect("generates");
        let text = generated.workflow.to_string();
        assert!(text.contains("fetchOrder_1.outputs.items"));
        assert!(text.contains("validate_1.outputs.error"));
        // A loop variable is not an action and must stay as it was.
        assert!(text.contains("$item"));
        assert!(!text.contains("fetchOrder.outputs"));
    }

    #[test]
    fn actions_inside_containers_are_renamed_too() {
        let generated = replicate_workflow(ORDER, None, &options(3, 3)).expect("generates");
        let workflow = parse_workflow(&generated.workflow.to_string()).expect("parses");
        let paths: Vec<&str> = workflow
            .nodes
            .iter()
            .map(|node| node.path.as_str())
            .collect();
        for wanted in [
            "until_2/pollStatus_2",
            "foreach_1/tryCharge_1/try/chargeItem_1",
            "ifVip_0/else/logStandard_0",
        ] {
            assert!(paths.contains(&wanted), "missing {wanted}");
        }
        // No bare name survives: every copy's nodes carry their suffix.
        assert!(!paths.iter().any(|path| path.ends_with("/pollStatus")));
    }

    #[test]
    fn layout_matches_every_node_and_copies_do_not_overlap() {
        let generated =
            replicate_workflow(ORDER, Some(ORDER_LAYOUT), &options(6, 3)).expect("generates");
        let layout = generated.layout.expect("layout generated");
        // 27 saved positions per copy.
        assert_eq!(layout["positions"].as_object().map(Map::len), Some(27 * 6));

        let workflow =
            parse_workflow(&generated.workflow.to_string()).expect("generated workflow parses");
        let layout = parse_workflow_layout(&layout.to_string()).expect("generated layout parses");
        let scene = WorkflowScene::new(workflow, Some(&layout));
        let placements = scene.placements();
        for (i, left) in placements.iter().enumerate() {
            for (j, right) in placements.iter().enumerate().skip(i + 1) {
                if scene.is_within(i, j) || scene.is_within(j, i) {
                    continue;
                }
                let (l, r) = (left.transform, right.transform);
                let apart_x =
                    (l.translation[0] - r.translation[0]).abs() >= l.scale[0] + r.scale[0] - 1e-5;
                let apart_z =
                    (l.translation[2] - r.translation[2]).abs() >= l.scale[2] + r.scale[2] - 1e-5;
                assert!(apart_x || apart_z, "node {i} overlaps node {j}");
            }
        }
    }

    #[test]
    fn bad_options_and_sources_are_reported_not_panicked() {
        assert!(replicate_workflow(ORDER, None, &options(0, 1)).is_err());
        assert!(replicate_workflow(ORDER, None, &options(1, 0)).is_err());
        assert!(replicate_workflow("not json", None, &options(1, 1)).is_err());
        assert!(replicate_workflow(ORDER, Some("{}"), &options(1, 1)).is_err());
        let negative = WorkflowOptions {
            cell_gap: -1.0,
            ..options(1, 1)
        };
        assert!(replicate_workflow(ORDER, None, &negative).is_err());
    }

    #[test]
    fn schemas_have_the_requested_size_and_are_connected() {
        let schema = generate_schema(120).expect("generates");
        assert_eq!(schema["tables"].as_array().map(Vec::len), Some(120));
        assert_eq!(schema["relations"].as_array().map(Vec::len), Some(119));
        assert!(generate_schema(0).is_err());
        assert!(generate_schema(1).is_ok());
    }
}
