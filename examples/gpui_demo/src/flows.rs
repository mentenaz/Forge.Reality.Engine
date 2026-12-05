// SPDX-License-Identifier: GPL-3.0-or-later
//! The workflow files a path offers and how they are laid out, shared by the
//! GPUI programs.

use std::path::{Path, PathBuf};

use forge_reality_engine::{FlowDirection, WorkflowLayoutConfig};

/// The direction a `FORGE_FLOW_DIRECTION` value asks for: `right` runs flows
/// left to right, anything else from the top down.
pub(crate) fn direction(value: Option<&str>) -> FlowDirection {
    if value.is_some_and(|value| value.eq_ignore_ascii_case("right")) {
        FlowDirection::Right
    } else {
        FlowDirection::Down
    }
}

/// Layout rules, with the direction taken from `FORGE_FLOW_DIRECTION`.
pub(crate) fn layout_config() -> WorkflowLayoutConfig {
    WorkflowLayoutConfig {
        direction: direction(std::env::var("FORGE_FLOW_DIRECTION").ok().as_deref()),
        ..WorkflowLayoutConfig::default()
    }
}

/// A workflow file the viewer can open.
pub(crate) struct FlowEntry {
    pub(crate) path: PathBuf,
    /// The file name without `.flow.json`.
    pub(crate) name: String,
}

/// Every `*.flow.json` directly inside `dir`, sorted by name.
pub(crate) fn list_flows(dir: &Path) -> Vec<FlowEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut flows: Vec<FlowEntry> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter_map(|path| {
            let name = path
                .file_name()?
                .to_str()?
                .strip_suffix(".flow.json")?
                .to_string();
            Some(FlowEntry { path, name })
        })
        .collect();
    flows.sort_by_key(|entry| entry.name.to_lowercase());
    flows
}

/// Works out which flows to offer and which file to start on. A directory
/// offers all its flows; a file offers the flows beside it, starting on it.
/// The boolean is `true` when a bad flow may be skipped at startup.
pub(crate) fn offer(path: PathBuf) -> Result<(Vec<FlowEntry>, usize, bool), String> {
    if path.is_dir() {
        let flows = list_flows(&path);
        if flows.is_empty() {
            return Err(format!("no .flow.json files in {}", path.display()));
        }
        return Ok((flows, 0, true));
    }
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut flows = list_flows(directory);
    let index = match flows
        .iter()
        .position(|entry| entry.path.file_name() == path.file_name())
    {
        Some(index) => index,
        None => {
            // Not listed (for example a missing file): keep it so opening it
            // reports a proper error.
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("workflow")
                .trim_end_matches(".json")
                .trim_end_matches(".flow")
                .to_string();
            flows.push(FlowEntry {
                path: path.clone(),
                name,
            });
            flows.len() - 1
        }
    };
    Ok((flows, index, false))
}
