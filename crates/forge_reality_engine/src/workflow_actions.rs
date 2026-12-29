// SPDX-License-Identifier: GPL-3.0-or-later
//! What a viewer can offer for a workflow node, as plain data: the context
//! menu entries, the events a host application (such as Forge) can listen
//! for, and where Forge keeps a node's companion script and HTTP body files.
//!
//! Nothing here draws or touches the file system, so it can be tested alone
//! and reused by any UI.

use std::path::{Path, PathBuf};

use crate::workflow::{NodeKind, Workflow};

/// Most "runs after" / "runs next" jumps listed in a menu.
const MAX_JUMPS: usize = 5;

/// Something the node context menu can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeAction {
    /// Fly the camera to the node.
    FocusHere,
    /// Zoom into a container and dim everything outside it.
    ZoomInto,
    /// Select another node (a step before or after this one).
    GoTo(usize),
    /// Copy the node's path.
    CopyPath,
    /// Copy the node's name (its key).
    CopyId,
    /// Copy the node's inputs.
    CopyInputs,
    /// Requests for the host application; a read-only viewer cannot do these.
    OpenScript,
    /// Ask the host to edit the node's HTTP body.
    EditBody,
    /// Ask the host to show the node in its canvas.
    ShowInCanvas,
}

impl NodeAction {
    /// The event a host should receive for this action, when it is a request
    /// the viewer cannot carry out itself.
    pub fn host_event(&self, path: &str) -> Option<ViewerEvent> {
        let path = path.to_string();
        match self {
            Self::OpenScript => Some(ViewerEvent::OpenScript { path }),
            Self::EditBody => Some(ViewerEvent::EditBody { path }),
            Self::ShowInCanvas => Some(ViewerEvent::ShowInCanvas { path }),
            _ => None,
        }
    }
}

/// One row of a context menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    /// Something that can be chosen.
    Item {
        /// The text of the row.
        label: String,
        /// What choosing it does.
        action: NodeAction,
    },
    /// A dividing line.
    Separator,
}

/// Events a viewer reports to its host. Paths match the workflow layout keys
/// and the validation node paths (`foreach/normalize`, `ifVip/then/logVip`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewerEvent {
    /// Several steps were selected together.
    NodesSelected {
        /// Their paths.
        paths: Vec<String>,
    },
    /// One step was selected.
    NodeSelected {
        /// Its path.
        path: String,
    },
    /// A connection was selected.
    ConnectionSelected {
        /// Path of the step that runs first.
        from: String,
        /// Path of the step that runs after it.
        to: String,
    },
    /// Nothing is selected any more.
    SelectionCleared,
    /// A node's context menu was opened.
    NodeContextMenu {
        /// The node's path.
        path: String,
    },
    /// The user asked to open the step's script.
    OpenScript {
        /// The step's path.
        path: String,
    },
    /// The user asked to edit the step's HTTP body.
    EditBody {
        /// The step's path.
        path: String,
    },
    /// The user asked to see the step in the host's canvas.
    ShowInCanvas {
        /// The step's path.
        path: String,
    },
}

/// The context menu for `node`: navigation, copy helpers, and requests for
/// the host. Empty for an unknown node.
pub fn node_menu(workflow: &Workflow, node: usize) -> Vec<MenuEntry> {
    let Some(info) = workflow.nodes.get(node) else {
        return Vec::new();
    };
    let item = |label: &str, action: NodeAction| MenuEntry::Item {
        label: label.to_string(),
        action,
    };

    let mut focus = vec![item("Focus here", NodeAction::FocusHere)];
    if matches!(info.kind, NodeKind::Container(_) | NodeKind::Lane(_)) {
        focus.push(MenuEntry::Item {
            label: format!("Zoom into {}", info.label),
            action: NodeAction::ZoomInto,
        });
    }

    let outcomes = |edge: &crate::workflow::WorkflowEdge| {
        edge.outcomes
            .iter()
            .map(|outcome| outcome.as_str())
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let mut jumps = Vec::new();
    for edge in workflow
        .edges
        .iter()
        .filter(|edge| edge.to == node)
        .take(MAX_JUMPS)
    {
        jumps.push(MenuEntry::Item {
            label: format!(
                "Runs after: {} ({})",
                workflow.nodes[edge.from].label,
                outcomes(edge)
            ),
            action: NodeAction::GoTo(edge.from),
        });
    }
    for edge in workflow
        .edges
        .iter()
        .filter(|edge| edge.from == node)
        .take(MAX_JUMPS)
    {
        jumps.push(MenuEntry::Item {
            label: format!(
                "Runs next: {} ({})",
                workflow.nodes[edge.to].label,
                outcomes(edge)
            ),
            action: NodeAction::GoTo(edge.to),
        });
    }

    let mut copy = vec![
        item("Copy path", NodeAction::CopyPath),
        item("Copy id", NodeAction::CopyId),
    ];
    if info.inputs.is_some() {
        copy.push(item("Copy inputs as JSON", NodeAction::CopyInputs));
    }

    let mut host = Vec::new();
    match (&info.kind, info.action_type.to_ascii_lowercase().as_str()) {
        (NodeKind::Action, "script") => host.push(item("Open script", NodeAction::OpenScript)),
        (NodeKind::Action, "http") => host.push(item("Edit request body", NodeAction::EditBody)),
        _ => {}
    }
    if !matches!(info.kind, NodeKind::Lane(_)) {
        host.push(item("Show in canvas", NodeAction::ShowInCanvas));
    }

    let mut menu = Vec::new();
    for section in [focus, jumps, copy, host] {
        if section.is_empty() {
            continue;
        }
        if !menu.is_empty() {
            menu.push(MenuEntry::Separator);
        }
        menu.extend(section);
    }
    menu
}

/// Forge's file-name escaping for one path component: lowercase letters,
/// digits and `-` stay, every other byte becomes `%XX` (so `fetchOrder` is
/// `fetch%4Frder`).
pub fn companion_component(component: &str) -> String {
    let mut safe = String::new();
    for byte in component.bytes() {
        if byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' {
            safe.push(byte as char);
        } else {
            safe.push_str(&format!("%{byte:02X}"));
        }
    }
    if safe.is_empty() {
        safe.push_str("%00");
    }
    safe
}

/// `<flow>.flow-<kind>` beside the flow file, then one escaped directory per
/// scope component of the node path. Returns the directory and the escaped
/// file stem of the node, or `None` when `flow_path` isn't a `.flow.json`.
fn companion_location(flow_path: &Path, node_path: &str, kind: &str) -> Option<(PathBuf, String)> {
    let file_name = flow_path.file_name()?.to_str()?;
    let flow_name = file_name
        .len()
        .checked_sub(".flow.json".len())
        .filter(|&start| file_name[start..].eq_ignore_ascii_case(".flow.json"))
        .map(|start| &file_name[..start])?;
    let mut components: Vec<&str> = node_path
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let id = components.pop()?;
    let directory = components.iter().fold(
        flow_path.with_file_name(format!("{flow_name}.flow-{kind}")),
        |path, component| path.join(companion_component(component)),
    );
    Some((directory, companion_component(id)))
}

/// Directory and file stem of a script node's companion file. The extension
/// depends on the script runtime, so the caller looks for a file with that
/// stem.
pub fn script_companion_location(flow_path: &Path, node_path: &str) -> Option<(PathBuf, String)> {
    companion_location(flow_path, node_path, "scripts")
}

/// Path of an HTTP node's request-body companion file.
pub fn http_body_companion_path(flow_path: &Path, node_path: &str) -> Option<PathBuf> {
    let (directory, stem) = companion_location(flow_path, node_path, "http")?;
    Some(directory.join(format!("{stem}.body.json")))
}

/// The first `max_lines` lines of `text`, each cut to `max_chars` characters
/// with an ellipsis, plus a final "... N more lines" row when text was left
/// out. Used for inspector previews of scripts and request bodies.
pub fn preview_lines(text: &str, max_lines: usize, max_chars: usize) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .take(max_lines)
        .map(|line| {
            if line.chars().count() > max_chars {
                let mut cut: String = line.chars().take(max_chars.saturating_sub(1)).collect();
                cut.push('…');
                cut
            } else {
                line.to_string()
            }
        })
        .collect();
    let total = text.lines().count();
    if total > max_lines {
        lines.push(format!("… {} more lines", total - max_lines));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow::parse_workflow;

    const ORDER_PROCESSING: &str =
        include_str!("../../../examples/workflows/Order_Processing.flow.json");

    fn index(workflow: &Workflow, path: &str) -> usize {
        workflow
            .nodes
            .iter()
            .position(|node| node.path == path)
            .unwrap_or_else(|| panic!("missing node `{path}`"))
    }

    fn actions(menu: &[MenuEntry]) -> Vec<NodeAction> {
        menu.iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { action, .. } => Some(*action),
                MenuEntry::Separator => None,
            })
            .collect()
    }

    #[test]
    fn container_menus_offer_zoom_and_actions_do_not() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let container = node_menu(&workflow, index(&workflow, "foreach"));
        assert!(actions(&container).contains(&NodeAction::ZoomInto));
        let action = node_menu(&workflow, index(&workflow, "fetchOrder"));
        assert!(!actions(&action).contains(&NodeAction::ZoomInto));
        assert!(actions(&action).contains(&NodeAction::FocusHere));
    }

    #[test]
    fn menus_list_the_steps_before_and_after() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let validate = index(&workflow, "validate");
        let menu = node_menu(&workflow, validate);
        let labels: Vec<&str> = menu
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { label, .. } => Some(label.as_str()),
                MenuEntry::Separator => None,
            })
            .collect();
        assert!(labels.contains(&"Runs after: Fetch Order (Failed)"));
        assert!(labels.contains(&"Runs after: Fetch Customer (Succeeded)"));
        assert!(
            labels
                .iter()
                .any(|label| label.starts_with("Runs next: Email Ops Team"))
        );
        let jumps = actions(&menu)
            .into_iter()
            .filter(|action| matches!(action, NodeAction::GoTo(_)))
            .count();
        assert_eq!(jumps, 4);
    }

    #[test]
    fn script_and_http_nodes_offer_host_requests() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        let script = actions(&node_menu(&workflow, index(&workflow, "validate")));
        assert!(script.contains(&NodeAction::OpenScript));
        assert!(!script.contains(&NodeAction::EditBody));
        let http = actions(&node_menu(&workflow, index(&workflow, "fetchOrder")));
        assert!(http.contains(&NodeAction::EditBody));
        let log = actions(&node_menu(&workflow, index(&workflow, "logFinal")));
        assert!(!log.contains(&NodeAction::OpenScript) && !log.contains(&NodeAction::EditBody));
        assert!(log.contains(&NodeAction::ShowInCanvas));
        // Branch lanes are not real steps, so they cannot be shown in the canvas.
        let lane = actions(&node_menu(&workflow, index(&workflow, "ifVip/then")));
        assert!(!lane.contains(&NodeAction::ShowInCanvas));
        assert!(lane.contains(&NodeAction::ZoomInto));
    }

    #[test]
    fn menus_have_no_leading_trailing_or_doubled_separators() {
        let workflow = parse_workflow(ORDER_PROCESSING).expect("fixture is valid");
        for node in 0..workflow.nodes.len() {
            let menu = node_menu(&workflow, node);
            assert!(!menu.is_empty());
            assert!(!matches!(menu.first(), Some(MenuEntry::Separator)));
            assert!(!matches!(menu.last(), Some(MenuEntry::Separator)));
            assert!(
                !menu
                    .windows(2)
                    .any(|pair| pair[0] == MenuEntry::Separator && pair[1] == MenuEntry::Separator)
            );
        }
        assert!(node_menu(&workflow, 999).is_empty());
    }

    #[test]
    fn host_requests_become_events() {
        assert_eq!(
            NodeAction::OpenScript.host_event("validate"),
            Some(ViewerEvent::OpenScript {
                path: "validate".into()
            })
        );
        assert_eq!(
            NodeAction::ShowInCanvas.host_event("a/b"),
            Some(ViewerEvent::ShowInCanvas { path: "a/b".into() })
        );
        assert_eq!(NodeAction::FocusHere.host_event("x"), None);
        assert_eq!(NodeAction::GoTo(3).host_event("x"), None);
    }

    #[test]
    fn companion_names_match_forges_escaping() {
        assert_eq!(companion_component("fetchOrder"), "fetch%4Frder");
        assert_eq!(companion_component("validate"), "validate");
        assert_eq!(companion_component("a_b"), "a%5Fb");
        assert_eq!(companion_component(""), "%00");
        let flow = Path::new("flows/Order_Processing.flow.json");
        assert_eq!(
            http_body_companion_path(flow, "fetchOrder"),
            Some(PathBuf::from(
                "flows/Order_Processing.flow-http/fetch%4Frder.body.json"
            ))
        );
        assert_eq!(
            http_body_companion_path(flow, "foreach/tryCharge/try/chargeItem"),
            Some(PathBuf::from(
                "flows/Order_Processing.flow-http/foreach/try%43harge/try/charge%49tem.body.json"
            ))
        );
        let (directory, stem) = script_companion_location(flow, "validate").expect("flow path");
        assert_eq!(
            directory,
            PathBuf::from("flows/Order_Processing.flow-scripts")
        );
        assert_eq!(stem, "validate");
        assert!(script_companion_location(Path::new("flows/notes.json"), "a").is_none());
        assert!(script_companion_location(flow, "").is_none());
    }

    #[test]
    fn previews_cut_long_lines_and_long_texts() {
        let text = "one\ntwo\nthree\nfour";
        assert_eq!(
            preview_lines(text, 10, 80),
            vec!["one", "two", "three", "four"]
        );
        assert_eq!(
            preview_lines(text, 2, 80),
            vec!["one", "two", "… 2 more lines"]
        );
        assert_eq!(preview_lines("abcdefghij", 5, 5), vec!["abcd…"]);
        assert!(preview_lines("", 5, 5).is_empty());
    }
}
