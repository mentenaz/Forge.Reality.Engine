// SPDX-License-Identifier: GPL-3.0-or-later
//! Speed checks for the engine's CPU work on generated inputs, and the
//! comparison CI uses to fail a change that made any of it slower. Times only
//! mean something against other times from the same machine, so there are no
//! fixed budgets: `.github/speed.sh` times the old code and the new in one job.
//!
//! ```text
//! cargo run --release -p forge-reality-generator --example speed [-- --out <file>]
//! cargo run --release -p forge-reality-generator --example speed -- --compare <old> <new> [--limit 1.5]
//! ```
//!
//! `--out` appends one `name<TAB>milliseconds` line per case, so a file can
//! hold several rounds; comparing takes the fastest of each.

use std::collections::BTreeMap;
use std::error::Error;
use std::hint::black_box;
use std::io::Write;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use forge_reality_engine::{
    Camera, GraphView, SchemaScene, WorkflowScene, parse_schema, parse_workflow,
    parse_workflow_layout,
};
use forge_reality_generator::{WorkflowOptions, generate_schema, replicate_workflow};

const WIDTH: f32 = 1200.0;
const HEIGHT: f32 = 800.0;

/// A case is repeated until both are reached; the fastest run counts.
const MIN_RUNS: u32 = 5;
const MIN_TIME: Duration = Duration::from_millis(400);

/// How many times slower a case may be before it counts.
const LIMIT: f64 = 1.5;
/// Differences smaller than this, in milliseconds, are timer noise.
const FLOOR_MS: f64 = 0.2;

type Times = BTreeMap<String, f64>;

/// Times `work` on a fresh `input` each run; making the input is not timed.
fn measure<I, O>(
    times: &mut Times,
    name: &str,
    mut input: impl FnMut() -> I,
    mut work: impl FnMut(I) -> O,
) {
    let started = Instant::now();
    let mut fastest = f64::MAX;
    let mut runs = 0;
    while runs < MIN_RUNS || started.elapsed() < MIN_TIME {
        let value = input();
        let start = Instant::now();
        let output = work(value);
        fastest = fastest.min(start.elapsed().as_secs_f64() * 1000.0);
        black_box(output);
        runs += 1;
    }
    println!("  {name:<28} {fastest:>10.3} ms");
    times.insert(name.to_owned(), fastest);
}

/// The cases every kind of graph has.
fn measure_view(times: &mut Times, kind: &str, view: &GraphView, search: &str) {
    let mut camera = Camera::isometric();
    camera.fit_to_points(&view.corners(), WIDTH, HEIGHT, 0.08);
    let case = |what: &str| format!("{kind} {what}");

    // The quick ones are done several times over, so that a slowdown is well
    // above `FLOOR_MS`.
    measure(
        times,
        &case("names x10"),
        || (),
        |()| {
            for _ in 0..10 {
                black_box(view.labels(&camera, WIDTH, HEIGHT, [8.0, 16.0], 400));
            }
        },
    );
    measure(
        times,
        &case("100 clicks"),
        || (),
        |()| {
            (0..100)
                .filter_map(|i| {
                    let pixel = [(i % 10) as f32 * 120.0, (i / 10) as f32 * 80.0];
                    view.pick_node(&camera, pixel, WIDTH, HEIGHT)
                })
                .count()
        },
    );
    measure(times, &case("search"), || (), |()| view.search(search));
    measure(
        times,
        &case("connections x10"),
        || (),
        |()| {
            for _ in 0..10 {
                black_box(view.batch(|_| 0));
            }
        },
    );
    measure(
        times,
        &case("map x50"),
        || (),
        |()| {
            for _ in 0..50 {
                let Some(map) = view.map([0.0, 0.0, 240.0, 160.0], 8.0) else {
                    return;
                };
                for node in 0..view.node_count() {
                    black_box(map.footprint(view, node, 1.0));
                }
            }
        },
    );
}

fn run() -> Result<Times, Box<dyn Error>> {
    let mut times = Times::new();

    let tables = 2000;
    let json = generate_schema(tables)?.to_string();
    let schema = parse_schema(&json)?;
    measure(&mut times, "schema parse", || (), |()| parse_schema(&json));
    measure(
        &mut times,
        "schema layout",
        || schema.clone(),
        SchemaScene::new,
    );
    let view = GraphView::from_schema(SchemaScene::new(schema.clone()));
    measure_view(&mut times, "schema", &view, "t19");
    measure(
        &mut times,
        "schema move 2000 boxes",
        || GraphView::from_schema(SchemaScene::new(schema.clone())),
        |mut view| {
            for node in 0..tables {
                view.move_node(node, [1.0, 0.0, 1.0]);
            }
            view
        },
    );

    let source = include_str!("../../../examples/workflows/Order_Processing.flow.json");
    let source_layout =
        include_str!("../../../examples/workflows/Order_Processing.flow.layout.json");
    let big = replicate_workflow(
        source,
        Some(source_layout),
        &WorkflowOptions {
            copies: 97,
            lanes: 14,
            ..WorkflowOptions::default()
        },
    )?;
    let json = big.workflow.to_string();
    let layout = parse_workflow_layout(&big.layout.ok_or("no layout generated")?.to_string())?;
    let workflow = parse_workflow(&json)?;
    measure(
        &mut times,
        "workflow parse",
        || (),
        |()| parse_workflow(&json),
    );
    measure(
        &mut times,
        "workflow layout",
        || workflow.clone(),
        |workflow| WorkflowScene::new(workflow, Some(&layout)),
    );
    let view = GraphView::from_workflow(WorkflowScene::new(workflow.clone(), Some(&layout)));
    measure_view(&mut times, "workflow", &view, "order");

    Ok(times)
}

/// The fastest time of each case in the text of a results file.
fn parse_times(text: &str) -> Times {
    let mut times = Times::new();
    for line in text.lines() {
        let Some((name, value)) = line.split_once('\t') else {
            continue;
        };
        let Ok(value) = value.trim().parse::<f64>() else {
            continue;
        };
        let fastest = times.entry(name.to_owned()).or_insert(value);
        *fastest = fastest.min(value);
    }
    times
}

fn too_slow(old: f64, new: f64, limit: f64) -> bool {
    new > old * limit && new - old > FLOOR_MS
}

/// A table of the cases, and the names of those that got too slow.
fn compare(old: &Times, new: &Times, limit: f64) -> (String, Vec<String>) {
    let mut table = format!(
        "{:<28} {:>10} {:>10} {:>7}\n",
        "case", "old ms", "new ms", "ratio"
    );
    let mut slower = Vec::new();
    for (name, &new) in new {
        let Some(&old) = old.get(name) else {
            table += &format!("{name:<28} {:>10} {new:>10.3}     new\n", "-");
            continue;
        };
        let mark = if too_slow(old, new, limit) {
            slower.push(name.clone());
            "  SLOWER"
        } else {
            ""
        };
        table += &format!(
            "{name:<28} {old:>10.3} {new:>10.3} {:>7.2}{mark}\n",
            new / old
        );
    }
    for name in old.keys().filter(|name| !new.contains_key(*name)) {
        table += &format!("{name:<28} no longer measured\n");
    }
    (table, slower)
}

fn main_with(arguments: &[String]) -> Result<bool, Box<dyn Error>> {
    let mut out = None;
    let mut files = None;
    let mut limit = LIMIT;
    let mut rest = arguments.iter();
    let next = |rest: &mut std::slice::Iter<'_, String>| {
        rest.next().cloned().ok_or("an option is missing its value")
    };
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--out" => out = Some(next(&mut rest)?),
            "--compare" => files = Some((next(&mut rest)?, next(&mut rest)?)),
            "--limit" => limit = next(&mut rest)?.parse()?,
            other => return Err(format!("unknown argument {other:?}").into()),
        }
    }

    if let Some((old, new)) = files {
        let old = parse_times(&std::fs::read_to_string(old)?);
        let new = parse_times(&std::fs::read_to_string(new)?);
        if new.is_empty() || !new.keys().any(|name| old.contains_key(name)) {
            return Err("the two files have no case in common".into());
        }
        let (table, slower) = compare(&old, &new, limit);
        print!("{table}");
        if slower.is_empty() {
            println!("No case is more than {limit} times slower.");
        } else {
            println!(
                "More than {limit} times slower: {}. If that is intended, put [slower] in a \
                 commit message.",
                slower.join(", ")
            );
        }
        return Ok(slower.is_empty());
    }

    let times = run()?;
    if let Some(path) = out {
        let mut file = std::fs::File::options()
            .create(true)
            .append(true)
            .open(path)?;
        for (name, time) in &times {
            writeln!(file, "{name}\t{time}")?;
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match main_with(&arguments) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(cases: &[(&str, f64)]) -> Times {
        cases
            .iter()
            .map(|&(name, time)| (name.to_owned(), time))
            .collect()
    }

    #[test]
    fn the_fastest_round_of_each_case_counts() {
        let read = parse_times("a\t3\nb\t5\na\t2\nnot a result\na\t4\n");
        assert_eq!(read, times(&[("a", 2.0), ("b", 5.0)]));
    }

    #[test]
    fn only_a_clear_slowdown_counts() {
        assert!(too_slow(10.0, 16.0, 1.5));
        assert!(!too_slow(10.0, 14.0, 1.5));
        // Three times slower, but by less than the timer can be trusted for.
        assert!(!too_slow(0.05, 0.15, 1.5));
    }

    #[test]
    fn cases_on_one_side_only_are_listed_and_do_not_fail() {
        let old = times(&[("gone", 1.0), ("kept", 1.0)]);
        let new = times(&[("kept", 9.0), ("added", 1.0)]);
        let (table, slower) = compare(&old, &new, 1.5);
        assert_eq!(slower, ["kept"]);
        assert!(table.contains("added") && table.contains("no longer measured"));
    }
}
