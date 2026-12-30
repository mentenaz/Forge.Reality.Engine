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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "forge-reality-flows-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn touch(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, r#"{"id":"x","actions":{}}"#).expect("write file");
        path
    }

    #[test]
    fn lists_only_flow_files_sorted_case_insensitively() {
        let dir = temp_dir("list");
        touch(&dir, "b.flow.json");
        touch(&dir, "A.flow.json");
        touch(&dir, "A.flow.layout.json");
        touch(&dir, "notes.json");
        let names: Vec<String> = list_flows(&dir).into_iter().map(|f| f.name).collect();
        assert_eq!(names, vec!["A", "b"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_offers_its_siblings_and_starts_on_it() {
        let dir = temp_dir("file");
        touch(&dir, "a.flow.json");
        let second = touch(&dir, "b.flow.json");
        let (flows, start, may_skip) = offer(second).expect("offers");
        assert_eq!(flows.len(), 2);
        assert_eq!(flows[start].name, "b");
        assert!(!may_skip);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_offers_all_flows_and_may_skip_bad_ones() {
        let dir = temp_dir("dir");
        touch(&dir, "a.flow.json");
        let (flows, start, may_skip) = offer(dir.clone()).expect("offers");
        assert_eq!((flows.len(), start, may_skip), (1, 0, true));
        let empty = temp_dir("empty");
        assert!(offer(empty.clone()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn a_missing_file_is_kept_so_loading_reports_the_error() {
        let dir = temp_dir("missing");
        let (flows, start, _) = offer(dir.join("gone.flow.json")).expect("offers");
        assert_eq!(flows[start].name, "gone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
