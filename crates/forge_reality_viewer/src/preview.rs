// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading a workflow step's companion files (its script or HTTP request
//! body) for an inspector, shared by the GPUI programs. Files are only read,
//! and only their first part.

use std::path::Path;

use forge_reality_engine::{
    Workflow, http_body_companion_path, preview_lines, script_companion_location,
};

/// Sections shown under the inspector for the selected node: a script's
/// source or an HTTP request body, from Forge's companion file when it exists
/// and otherwise from the flow's own inputs.
pub(crate) fn load_preview(
    flow_path: &Path,
    workflow: &Workflow,
    node: usize,
    [max_lines, max_chars]: [usize; 2],
) -> Vec<(String, Vec<String>)> {
    const MAX_FILE_BYTES: u64 = 64 * 1024;
    let read_limited = |path: &Path| -> Option<String> {
        use std::io::Read as _;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(MAX_FILE_BYTES)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let Some(info) = workflow.nodes.get(node) else {
        return Vec::new();
    };
    let mut sections = Vec::new();
    match info.action_type.to_ascii_lowercase().as_str() {
        "script" => {
            let from_file =
                script_companion_location(flow_path, &info.path).and_then(|(dir, stem)| {
                    let entry = std::fs::read_dir(dir)
                        .ok()?
                        .filter_map(Result::ok)
                        .map(|entry| entry.path())
                        .find(|path| {
                            path.is_file()
                                && path.file_stem().and_then(|name| name.to_str())
                                    == Some(stem.as_str())
                        })?;
                    let text = read_limited(&entry)?;
                    let name = entry.file_name()?.to_string_lossy().into_owned();
                    Some((format!("Script - {name}"), text))
                });
            let inline = || {
                let code = info
                    .inputs
                    .as_ref()?
                    .get("source")?
                    .get("code")?
                    .as_str()?
                    .to_string();
                Some(("Script - inline".to_string(), code))
            };
            if let Some((title, text)) = from_file.or_else(inline) {
                sections.push((title, preview_lines(&text, max_lines, max_chars)));
            }
        }
        "http" => {
            let from_file = http_body_companion_path(flow_path, &info.path).and_then(|path| {
                let text = read_limited(&path)?;
                let name = path.file_name()?.to_string_lossy().into_owned();
                Some((format!("Request body - {name}"), text))
            });
            let inline = || {
                let body = info.inputs.as_ref()?.get("body")?;
                let text = serde_json::to_string_pretty(body).ok()?;
                Some(("Request body - inline".to_string(), text))
            };
            if let Some((title, text)) = from_file.or_else(inline) {
                sections.push((title, preview_lines(&text, max_lines, max_chars)));
            }
        }
        _ => {}
    }
    sections
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use forge_reality_engine::parse_workflow;

    const SIZE: [usize; 2] = [24, 70];

    fn order_processing() -> (PathBuf, Workflow) {
        let path = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/workflows/Order_Processing.flow.json"
        ));
        let text = std::fs::read_to_string(&path).expect("fixture exists");
        (path, parse_workflow(&text).expect("fixture is valid"))
    }

    fn node_index(workflow: &Workflow, path: &str) -> usize {
        workflow
            .nodes
            .iter()
            .position(|node| node.path == path)
            .expect("node exists")
    }

    #[test]
    fn script_and_http_steps_preview_their_companion_files() {
        let (path, workflow) = order_processing();
        for (step, title) in [("validate", "Script"), ("fetchOrder", "Request body")] {
            let sections = load_preview(&path, &workflow, node_index(&workflow, step), SIZE);
            assert_eq!(sections.len(), 1);
            assert!(sections[0].0.starts_with(title), "{}", sections[0].0);
            assert!(!sections[0].1.is_empty());
        }
    }

    #[test]
    fn other_steps_have_none_and_a_missing_file_falls_back_to_the_inputs() {
        let (path, workflow) = order_processing();
        let quiet = node_index(&workflow, "logFinal");
        assert!(load_preview(&path, &workflow, quiet, SIZE).is_empty());
        let elsewhere = std::env::temp_dir().join("nowhere.flow.json");
        let script = node_index(&workflow, "validate");
        let sections = load_preview(&elsewhere, &workflow, script, SIZE);
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].0, "Script - inline");
        assert!(load_preview(&path, &workflow, 9999, SIZE).is_empty());
    }
}
