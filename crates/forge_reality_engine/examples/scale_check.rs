// SPDX-License-Identifier: GPL-3.0-or-later
//! Scale check: times the engine-side work behind the workflow and schema
//! viewers on generated inputs. Run in release mode:
//!
//! `cargo run --release -p forge-reality-engine --example scale_check`
//!
//! Pass `--write <dir>` to also write the generated inputs there (large
//! `*.flow.json` workflows and `*.schema.json` schemas) so the viewers can be
//! tried on them.
//!
//! It measures engine work only (parsing, placement, projection, picking,
//! search). GPUI painting cost is not measured here.

use std::time::Instant;

use forge_reality_engine::{Camera, SchemaScene, WorkflowScene, parse_schema, parse_workflow};

const WIDTH: f32 = 1200.0;
const HEIGHT: f32 = 800.0;

/// `containers` Foreach containers chained one after another, each holding
/// `children` chained transform actions.
fn generate_workflow(containers: usize, children: usize) -> String {
    let mut actions = Vec::new();
    for c in 0..containers {
        let mut inner = Vec::new();
        for k in 0..children {
            let run_after = if k == 0 {
                String::new()
            } else {
                format!(r#","runAfter":{{"step{}":["Succeeded"]}}"#, k - 1)
            };
            inner.push(format!(
                r#""step{k}":{{"type":"transform","label":"Step {c}.{k}","inputs":{{"expression":{{"var":"item{k}"}}}}{run_after}}}"#
            ));
        }
        let run_after = if c == 0 {
            String::new()
        } else {
            format!(r#","runAfter":{{"group{}":["Succeeded","Failed"]}}"#, c - 1)
        };
        actions.push(format!(
            r#""group{c}":{{"type":"Foreach","label":"Group {c}","actions":{{{}}}{run_after}}}"#,
            inner.join(",")
        ));
    }
    format!(
        r#"{{"id":"big","name":"Big","actions":{{{}}}}}"#,
        actions.join(",")
    )
}

/// `tables` tables, each related to an earlier one (a tree of relations).
fn generate_schema(tables: usize) -> String {
    let mut table_json = Vec::new();
    for t in 0..tables {
        let columns = 5 + t % 11;
        let cols: Vec<String> = (0..columns)
            .map(|c| format!(r#"{{"name":"c{c}","type":"text"}}"#))
            .collect();
        table_json.push(format!(
            r#"{{"name":"t{t}","columns":[{}]}}"#,
            cols.join(",")
        ));
    }
    let relations: Vec<String> = (1..tables)
        .map(|t| {
            format!(
                r#"{{"from_table":"t{}","from_column":"c0","to_table":"t{t}","to_column":"c1"}}"#,
                t / 3
            )
        })
        .collect();
    format!(
        r#"{{"tables":[{}],"relations":[{}]}}"#,
        table_json.join(","),
        relations.join(",")
    )
}

fn time<T>(label: &str, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = work();
    println!(
        "  {label:<34} {:>9.2} ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    result
}

fn main() {
    if let Some(position) = std::env::args().position(|arg| arg == "--write") {
        let dir = std::env::args()
            .nth(position + 1)
            .expect("--write needs a directory");
        std::fs::create_dir_all(&dir).expect("create directory");
        for (containers, children) in [(30, 9), (100, 9), (300, 9)] {
            let name = format!("{dir}/big-{}.flow.json", containers * (children + 1));
            std::fs::write(&name, generate_workflow(containers, children)).expect("write workflow");
            println!("wrote {name}");
        }
        for tables in [100, 300, 1000, 5000] {
            let name = format!("{dir}/big-{tables}.schema.json");
            std::fs::write(&name, generate_schema(tables)).expect("write schema");
            println!("wrote {name}");
        }
        return;
    }
    let camera = Camera::isometric();
    println!("== workflow ==");
    for (containers, children) in [(10, 9), (30, 9), (100, 9), (300, 9)] {
        let json = generate_workflow(containers, children);
        let workflow = time(
            &format!("parse ({} nodes)", containers * (children + 1)),
            || parse_workflow(&json).expect("generated workflow is valid"),
        );
        let nodes = workflow.nodes.len();
        let scene = time("place (auto layout)", || {
            WorkflowScene::new(workflow.clone(), None)
        });
        time("project every node (1 frame)", || {
            scene
                .placements()
                .iter()
                .map(|p| {
                    scene
                        .box_mesh()
                        .project(&camera, &p.transform, WIDTH, HEIGHT)
                        .faces
                        .len()
                })
                .sum::<usize>()
        });
        time("pick, one click", || {
            scene.pick(&camera, WIDTH / 2.0, HEIGHT / 2.0, WIDTH, HEIGHT)
        });
        time("pick x nodes (label occlusion pass)", || {
            for _ in 0..nodes {
                std::hint::black_box(scene.pick(&camera, WIDTH / 2.0, HEIGHT / 2.0, WIDTH, HEIGHT));
            }
        });
        let index = time("build screen index (1 frame)", || {
            scene.screen_index(&camera, WIDTH, HEIGHT)
        });
        time("indexed pick x nodes (label pass)", || {
            for _ in 0..nodes {
                std::hint::black_box(scene.pick_with_index(
                    &index,
                    &camera,
                    WIDTH / 2.0,
                    HEIGHT / 2.0,
                    WIDTH,
                    HEIGHT,
                ));
            }
        });
        time("pick x 60 (labels actually on screen)", || {
            for _ in 0..60 {
                std::hint::black_box(scene.pick(&camera, WIDTH / 2.0, HEIGHT / 2.0, WIDTH, HEIGHT));
            }
        });
        time("search \"step\"", || workflow.search("step").len());
        time("edge anchors (all)", || {
            (0..workflow.edges.len())
                .filter_map(|i| scene.edge_anchors(i))
                .count()
        });
        println!();
    }

    println!("== schema ==");
    for tables in [100, 300, 1000, 5000] {
        let json = generate_schema(tables);
        let schema = time(&format!("parse ({tables} tables)"), || {
            parse_schema(&json).expect("generated schema is valid")
        });
        let scene = time("layout (force-directed)", || SchemaScene::new(schema));
        time("project every table (1 frame)", || {
            scene
                .nodes()
                .iter()
                .map(|n| {
                    scene
                        .box_mesh()
                        .project(&camera, &n.transform, WIDTH, HEIGHT)
                        .faces
                        .len()
                })
                .sum::<usize>()
        });
        time("pick, one click", || {
            scene.pick(&camera, WIDTH / 2.0, HEIGHT / 2.0, WIDTH, HEIGHT)
        });
        let index = time("build screen index (1 frame)", || {
            scene.screen_index(&camera, WIDTH, HEIGHT)
        });
        time("indexed pick x tables (label pass)", || {
            for _ in 0..tables {
                std::hint::black_box(scene.pick_with_index(
                    &index,
                    &camera,
                    WIDTH / 2.0,
                    HEIGHT / 2.0,
                    WIDTH,
                    HEIGHT,
                ));
            }
        });
        time("pick x tables (label pass)", || {
            for _ in 0..tables {
                std::hint::black_box(scene.pick(&camera, WIDTH / 2.0, HEIGHT / 2.0, WIDTH, HEIGHT));
            }
        });
        println!();
    }
}
