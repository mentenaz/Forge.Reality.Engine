// SPDX-License-Identifier: GPL-3.0-or-later
//! `forge-reality-generate`: writes large workflow and schema test inputs.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use forge_reality_generator::{
    DEFAULT_CELL_GAP, GenerateError, WorkflowOptions, generate_schema, replicate_workflow,
};

const USAGE: &str = "\
Usage:
  forge-reality-generate workflow <source.flow.json> --copies <N> --out <out.flow.json>
                         [--lanes <L>] [--gap <px>]
  forge-reality-generate schema --tables <N> --out <out.schema.json>

workflow  Copies a workflow N times and chains the copies in L parallel lanes
          (default 10). If <source>.flow.layout.json exists, a matching
          layout is written next to the output so every copy keeps the
          hand-arranged positions, and the copies sit in a grid.
          --gap sets the space between copies in layout pixels (default 400).
schema    Writes a schema with N tables (5-15 columns each) in one tree of
          relations.
";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("error: {message}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run(arguments: &[String]) -> Result<String, String> {
    match arguments.first().map(String::as_str) {
        Some("workflow") => run_workflow(&arguments[1..]),
        Some("schema") => run_schema(&arguments[1..]),
        _ => Err("expected a command: workflow or schema".into()),
    }
}

/// The value after `--name`, if the flag is present.
fn flag<'a>(arguments: &'a [String], name: &str) -> Result<Option<&'a str>, String> {
    match arguments.iter().position(|argument| argument == name) {
        None => Ok(None),
        Some(at) => arguments
            .get(at + 1)
            .map(|value| Some(value.as_str()))
            .ok_or_else(|| format!("{name} needs a value")),
    }
}

fn number<T: std::str::FromStr>(
    arguments: &[String],
    name: &str,
    default: Option<T>,
) -> Result<T, String> {
    match flag(arguments, name)? {
        Some(text) => text
            .parse()
            .map_err(|_| format!("{name} expects a number, got \"{text}\"")),
        None => default.ok_or_else(|| format!("{name} is required")),
    }
}

fn write(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn describe(error: GenerateError) -> String {
    error.to_string()
}

fn run_workflow(arguments: &[String]) -> Result<String, String> {
    let source = arguments
        .first()
        .filter(|argument| !argument.starts_with("--"))
        .ok_or("workflow needs a source file")?;
    let out = flag(arguments, "--out")?.ok_or("--out is required")?;
    let options = WorkflowOptions {
        copies: number(arguments, "--copies", None)?,
        lanes: number(arguments, "--lanes", Some(WorkflowOptions::default().lanes))?,
        cell_gap: number(arguments, "--gap", Some(DEFAULT_CELL_GAP))?,
    };
    let out_layout = out
        .strip_suffix(".flow.json")
        .map(|stem| PathBuf::from(format!("{stem}.flow.layout.json")))
        .ok_or("--out must end with .flow.json")?;

    let source_text = std::fs::read_to_string(source)
        .map_err(|error| format!("cannot read {source}: {error}"))?;
    let layout_path = source
        .strip_suffix(".flow.json")
        .map(|stem| PathBuf::from(format!("{stem}.flow.layout.json")))
        .filter(|path| path.exists());
    let layout_text = match &layout_path {
        Some(path) => Some(
            std::fs::read_to_string(path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?,
        ),
        None => None,
    };

    let generated =
        replicate_workflow(&source_text, layout_text.as_deref(), &options).map_err(describe)?;
    write(Path::new(out), &generated.workflow)?;
    let mut summary = format!(
        "wrote {out}: {} copies in {} lanes, {} nodes, {} connections",
        options.copies,
        options.lanes.min(options.copies),
        generated.nodes,
        generated.edges
    );
    match &generated.layout {
        Some(layout) => {
            write(&out_layout, layout)?;
            summary += &format!("\nwrote {}", out_layout.display());
        }
        None => {
            summary += "\nno source layout file found: the viewer will calculate the layout";
        }
    }
    Ok(summary)
}

fn run_schema(arguments: &[String]) -> Result<String, String> {
    let out = flag(arguments, "--out")?.ok_or("--out is required")?;
    let tables: usize = number(arguments, "--tables", None)?;
    let schema = generate_schema(tables).map_err(describe)?;
    write(Path::new(out), &schema)?;
    Ok(format!(
        "wrote {out}: {tables} tables, {} relations",
        tables.saturating_sub(1)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn flags_are_read_and_validated() {
        let given = args("--copies 5 --lanes x");
        assert_eq!(number::<usize>(&given, "--copies", None), Ok(5));
        assert!(number::<usize>(&given, "--lanes", None).is_err());
        assert_eq!(number::<usize>(&given, "--gap", Some(7)), Ok(7));
        assert!(number::<usize>(&given, "--gap", None).is_err());
        assert!(flag(&args("--out"), "--out").is_err());
    }

    #[test]
    fn unknown_commands_and_missing_files_are_errors() {
        assert!(run(&[]).is_err());
        assert!(run(&args("frobnicate")).is_err());
        assert!(run(&args("workflow --out x.flow.json --copies 2")).is_err());
        assert!(
            run(&args(
                "workflow missing.flow.json --copies 2 --out x.flow.json"
            ))
            .is_err()
        );
        assert!(run(&args("workflow a.json --copies 2 --out x.json")).is_err());
    }
}
