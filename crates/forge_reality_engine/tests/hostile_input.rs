// SPDX-License-Identifier: GPL-3.0-or-later
//! Files from anyone: oversized ones are refused, and damaged ones end in an
//! error or a scene, never a panic.

use forge_reality_engine::{
    GraphState, GraphView, SchemaError, SchemaScene, Workflow, WorkflowError, WorkflowScene,
    limits, parse_obj, parse_schema, parse_workflow, parse_workflow_layout,
};

const SCHEMA: &str = r#"{"tables":[
  {"name":"a","columns":[{"name":"id","type":"int"},{"name":"b_id","type":"int"}]},
  {"name":"b","columns":[{"name":"id","type":"int"}]}],
 "relations":[{"from_table":"a","from_column":"b_id","to_table":"b","to_column":"id"},
  {"from_table":"b","from_column":"id","to_table":"b","to_column":"id","cardinality":"N:1"}]}"#;
const FLOW: &str = include_str!("../../../examples/workflows/Order_Processing.flow.json");
const LAYOUT: &str = r#"{"positions":{"validate":[10,20],"foreach/normalize":[-5.5,1e3]}}"#;
const OBJ: &str = "o t\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nf -1 -2 -3\n";

/// Pieces dropped into the files: the values parsers tend to trip over.
const PIECES: &[&str] = &[
    "0",
    "-1",
    "1e308",
    "1e39",
    "NaN",
    "null",
    "true",
    "\"\"",
    "{}",
    "[]",
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    "\"",
    "/",
    " ",
    "\n",
    "99999999999999999999",
    "-9223372036854775808",
    "é",
    "\0",
];

/// A small repeatable random number generator (xorshift).
fn random(state: &mut u64, below: usize) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state % below.max(1) as u64) as usize
}

fn damaged(source: &str, state: &mut u64) -> String {
    let mut bytes = source.as_bytes().to_vec();
    for _ in 0..=random(state, 4) {
        let at = random(state, bytes.len() + 1);
        let end = (at + 1 + random(state, 24)).min(bytes.len());
        let piece = PIECES[random(state, PIECES.len())].bytes();
        match random(state, 4) {
            0 => drop(bytes.drain(at..end.max(at))),
            1 => drop(bytes.splice(at..at, piece)),
            2 => drop(bytes.splice(at..end.max(at), piece)),
            _ => {
                let copy = bytes[at..end.max(at)].to_vec();
                let to = random(state, bytes.len() + 1);
                bytes.splice(to..to, copy);
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Everything a viewer does with a graph just after loading it.
fn open(view: GraphView) {
    if let Some(state) = GraphState::new(view) {
        for link in 0..state.view().link_count() {
            assert!(state.view().link_ends(link).is_some());
        }
    }
}

#[test]
fn damaged_files_never_panic() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let flow = parse_workflow(FLOW).expect("the example");
    // How many damaged files still loaded, by kind: enough of each shows that
    // the damage reaches past the JSON parser.
    let mut loaded = [0; 4];
    for _ in 0..1500 {
        if let Ok(schema) = parse_schema(&damaged(SCHEMA, &mut state)) {
            loaded[0] += 1;
            open(GraphView::from_schema(SchemaScene::new(schema)));
        }
        if let Ok(workflow) = parse_workflow(&damaged(FLOW, &mut state)) {
            loaded[1] += 1;
            open(GraphView::from_workflow(WorkflowScene::new(workflow, None)));
        }
        if let Ok(layout) = parse_workflow_layout(&damaged(LAYOUT, &mut state)) {
            loaded[2] += 1;
            let scene = WorkflowScene::new(flow.clone(), Some(&layout));
            for placement in scene.placements() {
                assert!(
                    placement
                        .transform
                        .translation
                        .iter()
                        .all(|c| c.is_finite())
                );
            }
        }
        loaded[3] += usize::from(parse_obj(&damaged(OBJ, &mut state)).is_ok());
    }
    assert!(loaded.iter().all(|&count| count > 10), "{loaded:?}");
}

#[test]
fn files_beyond_the_limits_are_refused() {
    let big = " ".repeat(limits::MAX_JSON_BYTES + 1);
    assert!(matches!(parse_schema(&big), Err(SchemaError::TooLarge(_))));
    assert!(matches!(
        parse_workflow(&big),
        Err(WorkflowError::TooLarge(_))
    ));
    assert!(matches!(
        parse_workflow_layout(&big),
        Err(WorkflowError::TooLarge(_))
    ));

    let tables: Vec<String> = (0..=limits::MAX_TABLES)
        .map(|n| format!(r#"{{"name":"t{n}","columns":[]}}"#))
        .collect();
    let json = format!(r#"{{"tables":[{}]}}"#, tables.join(","));
    assert!(matches!(parse_schema(&json), Err(SchemaError::TooLarge(_))));

    let name = "n".repeat(limits::MAX_NAME_BYTES + 1);
    let json = format!(r#"{{"tables":[{{"name":"{name}","columns":[]}}]}}"#);
    assert!(matches!(parse_schema(&json), Err(SchemaError::TooLarge(_))));
    let json = format!(r#"{{"actions":{{"{name}":{{}}}}}}"#);
    assert!(matches!(
        parse_workflow(&json),
        Err(WorkflowError::TooLarge(_))
    ));

    let actions: Vec<String> = (0..=limits::MAX_NODES)
        .map(|n| format!(r#""a{n}":{{}}"#))
        .collect();
    let json = format!(r#"{{"actions":{{{}}}}}"#, actions.join(","));
    assert!(matches!(
        parse_workflow(&json),
        Err(WorkflowError::TooLarge(_))
    ));

    assert!(parse_workflow_layout(r#"{"positions":{"a":[1e39,0]}}"#).is_err());
    assert!(parse_obj("v 1e30 0 0\n").is_err());
}

#[test]
fn very_deep_nesting_is_refused() {
    let json = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert!(parse_schema(&json).is_err());
    assert!(parse_workflow(&json).is_err());
    assert!(parse_workflow_layout(&json).is_err());
}

/// The most steps allowed, in one chain whose names sort against the order
/// they run in: the worst case for the cycle check and for staging.
#[test]
fn the_longest_chain_is_laid_out_quickly() {
    let count = limits::MAX_NODES;
    let actions: Vec<String> = (0..count)
        .map(|n| match n + 1 < count {
            true => format!(r#""a{n:05}":{{"runAfter":{{"a{:05}":[]}}}}"#, n + 1),
            false => format!(r#""a{n:05}":{{}}"#),
        })
        .collect();
    let json = format!(r#"{{"actions":{{{}}}}}"#, actions.join(","));
    let started = std::time::Instant::now();
    let scene = WorkflowScene::new(parse_workflow(&json).expect("within limits"), None);
    assert_eq!(scene.placements().len(), count);
    // Generous for a slow debug build.
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}

#[test]
fn a_hand_built_workflow_with_a_bad_parent_does_not_panic() {
    let mut workflow: Workflow = parse_workflow(FLOW).expect("the example");
    workflow.nodes[0].parent = Some(usize::MAX);
    workflow.nodes[1].parent = Some(1);
    let count = workflow.nodes.len();
    assert_eq!(WorkflowScene::new(workflow, None).placements().len(), count);
}
