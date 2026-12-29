// SPDX-License-Identifier: GPL-3.0-or-later
//! The parsers on generated input: any text, and files with the right shape
//! but awkward contents. None may panic, and whatever loads must be usable.
//! `hostile_input.rs` covers damaged copies of real files and the size limits.

use forge_reality_engine::{
    GraphState, GraphView, SceneFile, Schema, SchemaScene, Workflow, WorkflowScene, parse_obj,
    parse_schema, parse_workflow, parse_workflow_layout,
};
use proptest::prelude::*;
use serde_json::{Map, Value, json};

/// What a viewer does with a graph just after loading it.
fn open(view: GraphView) {
    let Some(state) = GraphState::new(view) else {
        return;
    };
    for node in 0..state.view().node_count() {
        let transform = state.view().transform(node).expect("a box for every node");
        assert!(
            transform
                .translation
                .iter()
                .chain(&transform.scale)
                .all(|value| value.is_finite()),
            "node {node}: {transform:?}"
        );
        let _ = state.view().describe_node(node);
    }
    for link in 0..state.view().link_count() {
        assert!(state.view().link_ends(link).is_some());
        assert!(state.view().link_title(link).is_some());
        let _ = state.view().describe_link(link);
    }
}

/// A few names, so that they collide and refer to one another, and some that
/// are awkward.
fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        6 => "[a-d]",
        1 => Just(String::new()),
        1 => Just("a/b".to_owned()),
        1 => Just("then".to_owned()),
        1 => "\\PC{0,8}",
    ]
}

/// One end of a relation: a table and column by position, which mostly exist,
/// or by a name, which mostly does not.
fn column_end() -> impl Strategy<Value = (usize, usize, Option<String>)> {
    (
        0..10_usize,
        0..5_usize,
        proptest::option::weighted(0.05, name()),
    )
}

fn schema_json() -> impl Strategy<Value = String> {
    let columns = proptest::collection::vec(name(), 0..4);
    let tables = proptest::collection::vec((name(), columns), 0..8);
    let relations = proptest::collection::vec((column_end(), column_end()), 0..10);
    (tables, relations).prop_map(|(tables, relations)| {
        let end = |(table, column, other): &(usize, usize, Option<String>)| {
            let found = tables.get(table % tables.len().max(1));
            let table = found.map(|(name, _)| name.clone()).unwrap_or_default();
            let column = found
                .and_then(|(_, columns)| columns.get(column % columns.len().max(1)))
                .cloned()
                .unwrap_or_default();
            (other.clone().unwrap_or(table), column)
        };
        let relations: Vec<Value> = relations
            .iter()
            .map(|(from, to)| {
                let (from, to) = (end(from), end(to));
                json!({"from_table": from.0, "from_column": from.1,
                       "to_table": to.0, "to_column": to.1})
            })
            .collect();
        let tables: Vec<Value> = tables
            .iter()
            .map(|(name, columns)| {
                let columns: Vec<Value> = columns
                    .iter()
                    .map(|column| json!({"name": column, "type": "int"}))
                    .collect();
                json!({"name": name, "columns": columns})
            })
            .collect();
        json!({"tables": tables, "relations": relations}).to_string()
    })
}

/// The `actions` of a workflow: steps and, to three levels, containers, with
/// `runAfter` naming earlier, later, the same or no steps.
fn actions() -> impl Strategy<Value = Value> {
    let step = Just(json!({"type": "log", "inputs": {}}));
    let action = step.prop_recursive(3, 24, 4, |inner| {
        (
            prop_oneof![Just("foreach"), Just("until"), Just("if"), Just("try")],
            body(inner.clone()),
            body(inner),
        )
            .prop_map(|(kind, first, second)| {
                json!({"type": kind, "actions": first,
                       "else": {"actions": second.clone()},
                       "catch": {"actions": second}})
            })
    });
    proptest::collection::vec((name(), action, run_after()), 0..6).prop_map(scope)
}

/// What one container holds.
fn body(action: BoxedStrategy<Value>) -> impl Strategy<Value = Value> {
    proptest::collection::vec((name(), action, run_after()), 0..4).prop_map(scope)
}

fn run_after() -> impl Strategy<Value = Vec<String>> {
    proptest::collection::vec("[a-d]", 0..2)
}

/// The actions under their names. Most `runAfter` entries that would name a
/// missing or later step are dropped, so that enough workflows load.
fn scope(entries: Vec<(String, Value, Vec<String>)>) -> Value {
    let mut map = Map::new();
    let names: Vec<String> = entries.iter().map(|(name, ..)| name.clone()).collect();
    for (name, mut action, after) in entries {
        let after: Map<String, Value> = after
            .into_iter()
            .filter(|other| names.contains(other) && (*other < name || name.len() != 1))
            .map(|other| (other, json!(["Succeeded"])))
            .collect();
        if let Some(object) = action.as_object_mut() {
            object.insert("runAfter".into(), Value::Object(after));
        }
        map.insert(name, action);
    }
    Value::Object(map)
}

/// Four good vertices, so that faces have something to name, then a mix in
/// which now and then a line is wrong.
fn obj_text() -> impl Strategy<Value = String> {
    let number = prop_oneof![
        60 => (-10.0..10.0_f32).prop_map(|value| value.to_string()),
        1 => Just("nan".to_owned()),
        1 => Just("1e30".to_owned()),
        1 => Just("x".to_owned()),
    ];
    let count = prop_oneof![30 => Just(3..5_usize), 1 => Just(1..3_usize)];
    let vertex = count
        .prop_flat_map(move |count| proptest::collection::vec(number.clone(), count))
        .prop_map(|numbers| format!("v {}", numbers.join(" ")));
    let index = prop_oneof![
        30 => (-4..5_i64).prop_filter("not zero", |&i| i != 0).prop_map(|i| i.to_string()),
        4 => (1..5_i64).prop_map(|index| format!("{index}/1/1")),
        1 => (-9..10_i64).prop_map(|index| index.to_string()),
        1 => Just("9223372036854775807".to_owned()),
        1 => Just("-9223372036854775808".to_owned()),
    ];
    let face = proptest::collection::vec(index, 3..6)
        .prop_map(|indices| format!("f {}", indices.join(" ")));
    let other = prop_oneof![
        Just("o shape".to_owned()),
        Just("# note".to_owned()),
        Just("f 1 2".to_owned()),
        "\\PC{0,20}",
    ];
    proptest::collection::vec(prop_oneof![4 => vertex, 3 => face, 1 => other], 0..12).prop_map(
        |lines| {
            let corners = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 1";
            format!("{corners}\n{}", lines.join("\n"))
        },
    )
}

fn open_schema(schema: Schema) {
    let scene = SchemaScene::new(schema);
    // Tables never sit on one another.
    let nodes = scene.nodes();
    for (index, left) in nodes.iter().enumerate() {
        for right in &nodes[index + 1..] {
            let apart = |axis: usize| {
                let gap = left.transform.translation[axis] - right.transform.translation[axis];
                gap.abs() >= left.transform.scale[axis] + right.transform.scale[axis] - 1.0e-4
            };
            assert!(apart(0) || apart(2), "{left:?} overlaps {right:?}");
        }
    }
    open(GraphView::from_schema(scene));
}

fn open_workflow(workflow: Workflow) {
    let count = workflow.nodes.len();
    let scene = WorkflowScene::new(workflow, None);
    assert_eq!(scene.placements().len(), count);
    open(GraphView::from_workflow(scene));
}

proptest! {
    // Workflows with no steps are thrown out; a long run throws out many.
    #![proptest_config(ProptestConfig {
        max_global_rejects: ProptestConfig::default().cases * 4,
        ..ProptestConfig::default()
    })]

    #[test]
    fn any_text_is_read_or_refused(text in "\\PC{0,200}") {
        let _ = parse_schema(&text);
        let _ = parse_workflow(&text);
        let _ = parse_workflow_layout(&text);
        let _ = parse_obj(&text);
        let _ = SceneFile::parse(&text);
    }

    #[test]
    fn a_scene_with_any_numbers_is_refused_or_usable(
        parent in 0usize..4,
        mesh in 0usize..3,
        corner in 0usize..5,
        value in prop_oneof![any::<f64>(), -10.0..10.0],
    ) {
        let text = format!(
            r#"{{"format":"forge-reality-scene","version":1,
                "meshes":[{{"vertices":[[0,0,0],[1,0,0],[0,{value},0]],
                           "faces":[{{"vertices":[0,1,{corner}],"color":1}}]}}],
                "objects":[{{"name":"a","translation":[0,0,0],"rotation":[0,0,0],"scale":[1,1,1]}},
                           {{"name":"b","mesh":{mesh},"translation":[{value},0,0],
                            "rotation":[0,0,0],"scale":[1,1,1],"parent":{parent}}}]}}"#
        );
        if let Ok(scene) = SceneFile::parse(&text) {
            prop_assert!(scene.graph().is_ok());
            prop_assert!(scene.to_json().is_ok());
        }
    }

    #[test]
    fn a_generated_schema_is_refused_or_shown(json in schema_json()) {
        if let Ok(schema) = parse_schema(&json) {
            open_schema(schema);
        }
    }

    #[test]
    fn a_generated_workflow_is_refused_or_shown(actions in actions()) {
        let json = json!({"id": "f", "actions": actions}).to_string();
        if let Ok(workflow) = parse_workflow(&json) {
            open_workflow(workflow);
        }
    }

    #[test]
    fn a_generated_workflow_with_saved_positions_is_shown(
        actions in actions(),
        saved in proptest::collection::vec(
            (0..32_usize, -1.0e7..1.0e7_f64, -1.0e7..1.0e7_f64),
            0..12,
        ),
    ) {
        let json = json!({"actions": actions}).to_string();
        let Ok(workflow) = parse_workflow(&json) else {
            return Ok(());
        };
        prop_assume!(!workflow.nodes.is_empty());
        let positions: Map<String, Value> = saved
            .iter()
            .map(|&(node, x, y)| {
                let node = &workflow.nodes[node % workflow.nodes.len()];
                (node.path.clone(), json!([x, y]))
            })
            .collect();
        let layout = parse_workflow_layout(&json!({"positions": positions}).to_string())
            .expect("positions within the limits");
        let count = workflow.nodes.len();
        let scene = WorkflowScene::new(workflow, Some(&layout));
        prop_assert_eq!(scene.placements().len(), count);
        open(GraphView::from_workflow(scene));
    }

    #[test]
    fn generated_obj_text_is_refused_or_a_sound_mesh(text in obj_text()) {
        if let Ok((_, mesh)) = parse_obj(&text) {
            let count = mesh.vertices().len();
            prop_assert!(!mesh.faces().is_empty());
            prop_assert!(mesh
                .faces()
                .iter()
                .all(|face| face.vertices.iter().all(|&index| index < count)));
        }
    }
}

/// The generators must reach past the parsers' checks, or the tests above
/// would only be testing that files are refused.
#[test]
fn enough_generated_files_load() {
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let mut loaded = [0; 3];
    for _ in 0..300 {
        let mut take = |strategy: BoxedStrategy<String>| {
            strategy.new_tree(&mut runner).expect("a value").current()
        };
        let schema = take(schema_json().boxed());
        let flow = take(
            actions()
                .prop_map(|actions| json!({"actions": actions}).to_string())
                .boxed(),
        );
        let obj = take(obj_text().boxed());
        loaded[0] += usize::from(parse_schema(&schema).is_ok_and(|s| !s.relations.is_empty()));
        loaded[1] += usize::from(parse_workflow(&flow).is_ok_and(|w| !w.edges.is_empty()));
        loaded[2] += usize::from(parse_obj(&obj).is_ok());
    }
    assert!(loaded.iter().all(|&count| count >= 15), "{loaded:?}");
}
