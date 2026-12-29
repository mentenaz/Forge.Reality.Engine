// SPDX-License-Identifier: GPL-3.0-or-later
//! The right-click menu of a [`GraphView`]: what a node or the empty
//! background offers, and which row is chosen. Drawing the menu and carrying
//! actions out stay with the viewer.

use crate::graph_view::Source;
use crate::{GraphView, MenuEntry, NodeAction, ViewerEvent, node_menu};

/// Most connected tables listed for jumping to, in each direction.
const MAX_JUMPS: usize = 5;

/// Something a menu row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// Bring the node to the middle, as closely as the view already is.
    Focus(usize),
    /// Fly close enough that the node, and what it holds, fills the view.
    ZoomInto(usize),
    /// Select another node and fly to it.
    GoTo(usize),
    /// Put `text` on the clipboard; `what` names it for the user.
    Copy {
        /// What is being copied, to tell the user.
        what: &'static str,
        /// The text for the clipboard.
        text: String,
    },
    /// A request only the hosting application can carry out.
    Host(ViewerEvent),
    /// Fit the whole graph in the view.
    WholeGraph,
    /// Look from the front.
    FrontView,
    /// Look from above.
    TopView,
    /// Look from the isometric angle.
    IsometricView,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    label: String,
    /// `None` for a separator.
    action: Option<MenuAction>,
}

/// An open menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    rows: Vec<Row>,
    cursor: usize,
}

impl Menu {
    fn new(rows: Vec<Row>) -> Self {
        let cursor = rows
            .iter()
            .position(|row| row.action.is_some())
            .unwrap_or(0);
        Self { rows, cursor }
    }

    /// `true` when the menu has no rows.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The rows' text; separators are empty strings.
    pub fn labels(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.label.clone()).collect()
    }

    /// The highlighted row.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// What the highlighted row does.
    pub fn chosen(&self) -> Option<&MenuAction> {
        self.rows.get(self.cursor)?.action.as_ref()
    }

    /// Highlights `row`. `false`, changing nothing, for a separator or an
    /// unknown row.
    pub fn choose(&mut self, row: usize) -> bool {
        let usable = self.rows.get(row).is_some_and(|row| row.action.is_some());
        if usable {
            self.cursor = row;
        }
        usable
    }

    /// Moves the highlight to the next row that does something, or the
    /// previous one, going round at the ends.
    pub fn step(&mut self, forward: bool) {
        let count = self.rows.len();
        let mut row = self.cursor;
        for _ in 0..count {
            row = (row + if forward { 1 } else { count - 1 }) % count;
            if self.choose(row) {
                return;
            }
        }
    }
}

fn row(label: impl Into<String>, action: MenuAction) -> Row {
    Row {
        label: label.into(),
        action: Some(action),
    }
}

fn separator() -> Row {
    Row {
        label: String::new(),
        action: None,
    }
}

impl GraphView {
    /// The menu for a node, or for the background when there is none. An
    /// unknown node has an empty menu.
    pub fn menu(&self, node: Option<usize>) -> Menu {
        let Some(node) = node else {
            return Menu::new(vec![
                row("Fit all", MenuAction::WholeGraph),
                separator(),
                row("Front view", MenuAction::FrontView),
                row("Top view", MenuAction::TopView),
                row("Isometric view", MenuAction::IsometricView),
            ]);
        };
        match &self.source {
            Source::Workflow(scene) => {
                let workflow = scene.workflow();
                let Some(info) = workflow.nodes.get(node) else {
                    return Menu::default();
                };
                let rows = node_menu(workflow, node)
                    .into_iter()
                    .map(|entry| match entry {
                        MenuEntry::Separator => separator(),
                        MenuEntry::Item { label, action } => {
                            let action = match action {
                                NodeAction::FocusHere => MenuAction::Focus(node),
                                NodeAction::ZoomInto => MenuAction::ZoomInto(node),
                                NodeAction::GoTo(other) => MenuAction::GoTo(other),
                                NodeAction::CopyPath => MenuAction::Copy {
                                    what: "path",
                                    text: info.path.clone(),
                                },
                                NodeAction::CopyId => MenuAction::Copy {
                                    what: "id",
                                    text: info.key.clone(),
                                },
                                NodeAction::CopyInputs => MenuAction::Copy {
                                    what: "inputs",
                                    text: info
                                        .inputs
                                        .as_ref()
                                        .and_then(|inputs| {
                                            serde_json::to_string_pretty(inputs).ok()
                                        })
                                        .unwrap_or_default(),
                                },
                                other => match other.host_event(&info.path) {
                                    Some(event) => MenuAction::Host(event),
                                    None => return separator(),
                                },
                            };
                            row(label, action)
                        }
                    })
                    .collect();
                Menu::new(rows)
            }
            Source::Schema(scene) => {
                let Some(table) = scene.schema().tables.get(node) else {
                    return Menu::default();
                };
                let mut rows = vec![row("Focus here", MenuAction::Focus(node))];
                for (heading, incoming) in [("From", true), ("To", false)] {
                    let others = self.links_of(node).iter().filter_map(|&link| {
                        let (from, to) = self.link(link)?;
                        let (here, there) = if incoming { (to, from) } else { (from, to) };
                        (here == node).then_some(there)
                    });
                    for (number, other) in others.take(MAX_JUMPS).enumerate() {
                        if number == 0 && rows.len() == 1 {
                            rows.push(separator());
                        }
                        let name = self.label(other).unwrap_or("?");
                        rows.push(row(format!("{heading}: {name}"), MenuAction::GoTo(other)));
                    }
                }
                let columns: Vec<String> = table
                    .columns
                    .iter()
                    .map(|column| format!("{} {}", column.name, column.data_type))
                    .collect();
                rows.push(separator());
                rows.push(row(
                    "Copy table name",
                    MenuAction::Copy {
                        what: "table name",
                        text: table.name.clone(),
                    },
                ));
                rows.push(row(
                    "Copy columns",
                    MenuAction::Copy {
                        what: "columns",
                        text: columns.join("\n"),
                    },
                ));
                Menu::new(rows)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SchemaScene, WorkflowScene, parse_schema, parse_workflow};

    fn workflow() -> GraphView {
        let json = include_str!("../../../examples/workflows/Order_Processing.flow.json");
        GraphView::from_workflow(WorkflowScene::new(
            parse_workflow(json).expect("workflow"),
            None,
        ))
    }

    fn named(view: &GraphView, name: &str) -> usize {
        (0..view.node_count())
            .find(|&node| view.label(node) == Some(name))
            .unwrap_or_else(|| panic!("no node {name}"))
    }

    fn action(menu: &Menu, label: &str) -> MenuAction {
        menu.rows
            .iter()
            .find(|row| row.label.starts_with(label))
            .and_then(|row| row.action.clone())
            .unwrap_or_else(|| panic!("no row {label}: {:?}", menu.labels()))
    }

    #[test]
    fn a_script_offers_jumps_copies_and_requests() {
        let view = workflow();
        let node = named(&view, "Validate Order");
        let menu = view.menu(Some(node));
        assert_eq!(action(&menu, "Focus here"), MenuAction::Focus(node));
        let fetch = named(&view, "Fetch Order");
        assert_eq!(
            action(&menu, "Runs after: Fetch Order"),
            MenuAction::GoTo(fetch)
        );
        assert_eq!(
            action(&menu, "Copy path"),
            MenuAction::Copy {
                what: "path",
                text: "validate".to_owned()
            }
        );
        let MenuAction::Copy { text, .. } = action(&menu, "Copy inputs") else {
            panic!("inputs are copied");
        };
        assert!(text.contains("\"source\""), "{text}");
        assert!(matches!(
            action(&menu, "Open script"),
            MenuAction::Host(ViewerEvent::OpenScript { .. })
        ));
    }

    #[test]
    fn containers_can_be_zoomed_into() {
        let view = workflow();
        let node = named(&view, "Foreach Line Item");
        assert_eq!(
            action(&view.menu(Some(node)), "Zoom into"),
            MenuAction::ZoomInto(node)
        );
    }

    #[test]
    fn tables_offer_their_neighbours_and_columns() {
        let json = r#"{"tables":[
            {"name":"a","columns":[{"name":"id","type":"uuid"},{"name":"x","type":"int"}]},
            {"name":"b","columns":[{"name":"id","type":"uuid"}]}],
          "relations":[{"from_table":"a","from_column":"id","to_table":"b","to_column":"id"}]}"#;
        let view = GraphView::from_schema(SchemaScene::new(parse_schema(json).expect("schema")));
        let menu = view.menu(Some(0));
        assert_eq!(action(&menu, "To: b"), MenuAction::GoTo(1));
        assert_eq!(action(&view.menu(Some(1)), "From: a"), MenuAction::GoTo(0));
        assert_eq!(
            action(&menu, "Copy columns"),
            MenuAction::Copy {
                what: "columns",
                text: "id uuid\nx int".to_owned()
            }
        );
        assert!(view.menu(Some(9)).is_empty());
    }

    #[test]
    fn the_highlight_skips_separators_and_goes_round() {
        let mut menu = workflow().menu(None);
        assert_eq!(menu.chosen(), Some(&MenuAction::WholeGraph));
        menu.step(true);
        assert_eq!(menu.chosen(), Some(&MenuAction::FrontView));
        menu.step(false);
        menu.step(false);
        assert_eq!(menu.chosen(), Some(&MenuAction::IsometricView));
        assert!(!menu.choose(1), "a separator");
        assert!(!menu.choose(99));
        assert_eq!(menu.chosen(), Some(&MenuAction::IsometricView));
        let mut empty = Menu::default();
        empty.step(true);
        assert_eq!(empty.chosen(), None);
    }
}
