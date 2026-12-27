// SPDX-License-Identifier: GPL-3.0-or-later
//! The same input must put every box in the same place: run after run,
//! whatever the thread count, and whatever order the input lists things in.

use std::collections::BTreeMap;

use forge_reality_engine::{
    Column, Relation, Schema, SchemaScene, Table, WorkflowLayout, WorkflowScene, parse_workflow,
    parse_workflow_layout,
};

/// Where each box is and how big it is, by the name of what it stands for.
type Boxes = BTreeMap<String, ([f32; 3], [f32; 3])>;

fn schema_boxes(schema: &Schema) -> Boxes {
    let scene = SchemaScene::new(schema.clone());
    let boxes: Boxes = scene
        .nodes()
        .iter()
        .map(|node| {
            let name = scene.schema().tables[node.table_index].name.clone();
            (name, (node.transform.translation, node.transform.scale))
        })
        .collect();
    assert_eq!(boxes.len(), schema.tables.len());
    boxes
}

/// Names every box that differs, so a failure says more than "not equal".
fn assert_same(expected: &Boxes, actual: &Boxes, what: &str) {
    assert_eq!(expected.len(), actual.len(), "{what}: box count");
    let moved: Vec<&str> = expected
        .iter()
        .filter(|(name, place)| actual.get(*name) != Some(*place))
        .map(|(name, _)| name.as_str())
        .collect();
    assert!(
        moved.is_empty(),
        "{what}: {} of {} boxes moved, first {:?}",
        moved.len(),
        expected.len(),
        &moved[..moved.len().min(5)]
    );
}

/// Groups of several shapes: trees (one above the size that lays out on
/// threads), groups of equal size that only their names can order, a ring,
/// a self-relation, a doubled relation and unconnected tables.
fn mixed_schema() -> Schema {
    let mut tables = Vec::new();
    let mut relations = Vec::new();
    let mut table = |name: String, columns: usize| {
        tables.push(Table {
            name,
            columns: (0..columns)
                .map(|column| Column {
                    name: format!("c{column}"),
                    data_type: "int".into(),
                })
                .collect(),
        });
    };
    let mut relate = |from: String, to: String| {
        relations.push(Relation {
            from_table: from,
            from_column: "c0".into(),
            to_table: to,
            to_column: "c0".into(),
            cardinality: "1:N".into(),
        });
    };
    for (prefix, size) in [("big", 300), ("mid", 40), ("twin_a", 6), ("twin_b", 6)] {
        for index in 0..size {
            table(format!("{prefix}{index}"), 1 + index % 4);
            if index > 0 {
                relate(format!("{prefix}{}", index / 3), format!("{prefix}{index}"));
            }
        }
    }
    for index in 0..5 {
        table(format!("ring{index}"), 2);
        relate(format!("ring{index}"), format!("ring{}", (index + 1) % 5));
    }
    relate("ring0".into(), "ring0".into());
    relate("ring0".into(), "ring1".into());
    for index in 0..9 {
        table(format!("lone{index}"), 1);
    }
    Schema { tables, relations }
}

#[test]
fn schema_layout_is_the_same_every_time() {
    let schema = mixed_schema();
    let first = schema_boxes(&schema);
    // Each build makes its own hash maps, which iterate in a new random order.
    for run in 1..8 {
        assert_same(&first, &schema_boxes(&schema), &format!("run {run}"));
    }
}

#[test]
fn schema_layout_does_not_depend_on_the_thread_count() {
    let schema = mixed_schema();
    let on = |threads: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("thread pool")
            .install(|| schema_boxes(&schema))
    };
    let single = on(1);
    for threads in [2, 3, 8] {
        assert_same(&single, &on(threads), &format!("{threads} threads"));
    }
}

#[test]
fn schema_layout_does_not_depend_on_the_order_of_tables() {
    let schema = mixed_schema();
    let mut reordered = schema.clone();
    reordered.tables.reverse();
    reordered.tables.rotate_left(17);
    assert_same(
        &schema_boxes(&schema),
        &schema_boxes(&reordered),
        "reordered tables",
    );
}

#[test]
fn schema_layout_does_not_depend_on_the_order_of_relations() {
    let schema = mixed_schema();
    let mut reordered = schema.clone();
    reordered.relations.reverse();
    reordered.relations.rotate_left(23);
    assert_same(
        &schema_boxes(&schema),
        &schema_boxes(&reordered),
        "reordered relations",
    );
}

const EXAMPLE: &str = include_str!("../../../examples/workflows/Order_Processing.flow.json");
const EXAMPLE_LAYOUT: &str =
    include_str!("../../../examples/workflows/Order_Processing.flow.layout.json");

fn workflow_boxes(json: &str, layout: Option<&WorkflowLayout>) -> Boxes {
    let scene = WorkflowScene::new(parse_workflow(json).expect("valid workflow"), layout);
    let boxes: Boxes = scene
        .placements()
        .iter()
        .map(|placement| {
            let path = scene.workflow().nodes[placement.node].path.clone();
            let transform = placement.transform;
            (path, (transform.translation, transform.scale))
        })
        .collect();
    assert_eq!(boxes.len(), scene.workflow().nodes.len());
    boxes
}

/// The same JSON with the keys of every object written in reverse order.
fn reversed_keys(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            let mut entries: Vec<String> = map
                .iter()
                .map(|(key, value)| {
                    let key = Value::String(key.clone());
                    format!("{key}:{}", reversed_keys(value))
                })
                .collect();
            entries.reverse();
            format!("{{{}}}", entries.join(","))
        }
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(reversed_keys).collect();
            format!("[{}]", items.join(","))
        }
        other => other.to_string(),
    }
}

#[test]
fn workflow_layout_is_the_same_every_time_and_in_any_key_order() {
    let value: serde_json::Value = serde_json::from_str(EXAMPLE).expect("valid JSON");
    let reordered = reversed_keys(&value);
    assert_ne!(reordered, value.to_string(), "nothing was reordered");

    let saved = parse_workflow_layout(EXAMPLE_LAYOUT).expect("valid layout");
    assert!(!saved.is_empty());
    for layout in [None, Some(&saved)] {
        let first = workflow_boxes(EXAMPLE, layout);
        for run in 1..8 {
            assert_same(
                &first,
                &workflow_boxes(EXAMPLE, layout),
                &format!("run {run}"),
            );
        }
        assert_same(
            &first,
            &workflow_boxes(&reordered, layout),
            "reordered keys",
        );
    }
}
