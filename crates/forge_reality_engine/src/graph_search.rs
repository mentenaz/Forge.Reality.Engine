// SPDX-License-Identifier: GPL-3.0-or-later
//! Finding nodes in a [`GraphView`] by typing: the matches, which one is
//! chosen, and what a panel should show. Drawing and key handling stay with
//! the viewer.

use crate::GraphView;
use crate::graph_view::Source;

/// Panel lines above the first result.
const HEADER_LINES: usize = 4;
/// Panel lines below the last result.
const FOOTER_LINES: usize = 2;
/// A query longer than this stops growing.
const MAX_QUERY: usize = 80;

/// One node a search found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    /// The node that was found.
    pub node: usize,
    /// The name, with what matched or what kind of node it is.
    pub text: String,
}

impl GraphView {
    /// Nodes matching every word of `query`, best first, ignoring case.
    /// Tables match by name, column name or column type; workflow nodes by
    /// name, key, type, path or inputs. An empty query finds nothing.
    pub fn search(&self, query: &str) -> Vec<SearchHit> {
        match &self.source {
            Source::Schema(scene) => scene
                .schema()
                .search(query)
                .into_iter()
                .filter_map(|found| {
                    let name = self.label(found.table)?;
                    let text = match found.column {
                        Some(column) => format!("{name}  (column {column})"),
                        None => name.to_owned(),
                    };
                    Some(SearchHit {
                        node: found.table,
                        text,
                    })
                })
                .collect(),
            Source::Workflow(scene) => scene
                .workflow()
                .search(query)
                .into_iter()
                .filter_map(|found| {
                    let node = scene.workflow().nodes.get(found.node)?;
                    Some(SearchHit {
                        node: found.node,
                        text: format!("{}  ({})", node.label, node.action_type),
                    })
                })
                .collect(),
        }
    }
}

/// A search being typed.
#[derive(Clone, Debug, Default)]
pub struct SearchBox {
    query: String,
    hits: Vec<SearchHit>,
    cursor: usize,
}

impl SearchBox {
    /// An empty search.
    pub fn new() -> Self {
        Self::default()
    }

    /// What has been typed so far.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The nodes that match, best first.
    pub fn hits(&self) -> &[SearchHit] {
        &self.hits
    }

    /// The chosen result.
    pub fn chosen(&self) -> Option<&SearchHit> {
        self.hits.get(self.cursor)
    }

    /// Adds typed text, ignoring control characters, and searches again.
    pub fn type_text(&mut self, view: &GraphView, text: &str) {
        let before = self.query.len();
        let room = MAX_QUERY.saturating_sub(self.query.chars().count());
        self.query
            .extend(text.chars().filter(|c| !c.is_control()).take(room));
        if self.query.len() != before {
            self.refresh(view);
        }
    }

    /// Replaces the query, as a host with its own text field does, and
    /// searches again if it changed. Control characters are dropped and a
    /// query that is too long is cut.
    pub fn set_query(&mut self, view: &GraphView, text: &str) {
        let query: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_QUERY)
            .collect();
        if query != self.query {
            self.query = query;
            self.refresh(view);
        }
    }

    /// Removes the last character typed and searches again.
    pub fn backspace(&mut self, view: &GraphView) {
        if self.query.pop().is_some() {
            self.refresh(view);
        }
    }

    fn refresh(&mut self, view: &GraphView) {
        self.hits = view.search(&self.query);
        self.cursor = 0;
    }

    /// Moves the choice by `by` results, stopping at either end.
    pub fn step(&mut self, by: isize) {
        let last = self.hits.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    /// Moves to the next result, or the previous one, going round at the
    /// ends, and returns it.
    pub fn cycle(&mut self, forward: bool) -> Option<&SearchHit> {
        let count = self.hits.len();
        if count > 0 {
            self.cursor = (self.cursor + if forward { 1 } else { count - 1 }) % count;
        }
        self.chosen()
    }

    /// Chooses a result by its number. `false` if there is no such result.
    pub fn choose(&mut self, result: usize) -> bool {
        let known = result < self.hits.len();
        if known {
            self.cursor = result;
        }
        known
    }

    /// The first result shown in a panel of `rows` lines: the list scrolls
    /// only as far as it must to keep the choice in sight.
    fn first_shown(&self, rows: usize) -> usize {
        let room = rows.saturating_sub(HEADER_LINES + FOOTER_LINES).max(1);
        (self.cursor + 1).saturating_sub(room)
    }

    /// The panel's text for room for `rows` lines.
    pub fn lines(&self, rows: usize) -> Vec<String> {
        let room = rows.saturating_sub(HEADER_LINES + FOOTER_LINES).max(1);
        let found = match (self.query.trim().is_empty(), self.hits.len()) {
            (true, _) => "Type a name, a column or a type".to_owned(),
            (false, 0) => "No matches".to_owned(),
            (false, count) => format!("{} of {count}", self.cursor + 1),
        };
        let mut lines = vec![
            "SEARCH".to_owned(),
            format!("Find: {}_", self.query),
            found,
            String::new(),
        ];
        let first = self.first_shown(rows);
        for (number, hit) in self.hits.iter().enumerate().skip(first).take(room) {
            let mark = if number == self.cursor { "> " } else { "  " };
            lines.push(format!("{mark}{}", hit.text));
        }
        lines.push(String::new());
        lines.push("Enter: go  Up/Down: choose  Esc: close".to_owned());
        lines
    }

    /// The result on panel line `line` of [`SearchBox::lines`] with the same
    /// `rows`.
    pub fn result_at(&self, line: usize, rows: usize) -> Option<usize> {
        let room = rows.saturating_sub(HEADER_LINES + FOOTER_LINES).max(1);
        let offset = line.checked_sub(HEADER_LINES)?;
        let result = self.first_shown(rows) + offset;
        (offset < room && result < self.hits.len()).then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SchemaScene, WorkflowScene, parse_schema, parse_workflow};

    fn schema() -> GraphView {
        let tables: Vec<String> = (0..60)
            .map(|index| {
                format!(r#"{{"name":"order_{index}","columns":[{{"name":"id","type":"uuid"}}]}}"#)
            })
            .chain([
                r#"{"name":"customers","columns":[{"name":"email","type":"text"}]}"#.to_owned(),
            ])
            .collect();
        let json = format!(r#"{{"tables":[{}],"relations":[]}}"#, tables.join(","));
        GraphView::from_schema(SchemaScene::new(parse_schema(&json).expect("schema")))
    }

    fn typed(view: &GraphView, text: &str) -> SearchBox {
        let mut search = SearchBox::new();
        search.type_text(view, text);
        search
    }

    #[test]
    fn tables_are_found_by_name_and_by_column() {
        let view = schema();
        let by_name = typed(&view, "CUSTOM");
        assert_eq!(by_name.chosen().expect("found").text, "customers");
        let by_column = typed(&view, "email");
        assert_eq!(
            by_column.chosen().expect("found").text,
            "customers  (column email)"
        );
        assert_eq!(
            view.label(by_column.chosen().expect("found").node),
            Some("customers")
        );
        assert!(typed(&view, "nothing like this").hits().is_empty());
        assert!(typed(&view, "   ").hits().is_empty());
    }

    #[test]
    fn workflow_nodes_are_found_with_their_type() {
        let json = include_str!("../../../examples/workflows/Order_Processing.flow.json");
        let view = GraphView::from_workflow(WorkflowScene::new(
            parse_workflow(json).expect("workflow"),
            None,
        ));
        let search = typed(&view, "fetch order");
        let hit = search.chosen().expect("found");
        assert_eq!(view.label(hit.node), Some("Fetch Order"));
        assert!(hit.text.ends_with("(http)"), "{}", hit.text);
    }

    #[test]
    fn typing_and_erasing_search_again_and_ignore_control_characters() {
        let view = schema();
        let mut search = typed(&view, "order_1");
        let narrow = search.hits().len();
        search.step(3);
        search.backspace(&view);
        assert!(search.hits().len() > narrow);
        assert_eq!(search.query(), "order_");
        // A new search starts at the best match again.
        assert_eq!(search.cursor, 0);
        search.type_text(&view, "\u{8}\r\t");
        assert_eq!(search.query(), "order_");
        search.type_text(&view, &"x".repeat(500));
        assert_eq!(search.query().chars().count(), MAX_QUERY);
    }

    #[test]
    fn a_whole_query_can_be_set_and_the_choice_stays_while_it_is_unchanged() {
        let view = schema();
        let mut search = SearchBox::new();
        search.set_query(&view, "ord\ner");
        assert_eq!(search.query(), "order");
        assert_eq!(search.hits().len(), 60);
        search.step(3);
        search.set_query(&view, "order");
        assert_eq!(search.cursor, 3);
        search.set_query(&view, "custom");
        assert_eq!(search.cursor, 0);
        assert_eq!(search.chosen().expect("found").text, "customers");
        search.set_query(&view, &"x".repeat(500));
        assert_eq!(search.query().chars().count(), MAX_QUERY);
    }

    #[test]
    fn the_choice_stops_at_the_ends_when_stepping_and_goes_round_when_cycling() {
        let view = schema();
        let mut search = typed(&view, "order");
        search.step(-5);
        assert_eq!(search.cursor, 0);
        search.step(1000);
        assert_eq!(search.cursor, 59);
        let first = search.hits()[0].clone();
        assert_eq!(search.cycle(true), Some(&first));
        assert_eq!(
            search.cycle(false).map(|hit| hit.node),
            Some(search.hits[59].node)
        );
        let mut empty = SearchBox::new();
        empty.step(1);
        assert_eq!(empty.cycle(true), None);
        assert!(!empty.choose(0));
    }

    #[test]
    fn the_list_scrolls_with_the_choice_and_lines_map_back_to_results() {
        let view = schema();
        let mut search = typed(&view, "order");
        let rows = 16;
        for target in [0, 5, 9, 10, 37, 59] {
            assert!(search.choose(target));
            let lines = search.lines(rows);
            assert!(lines.len() <= rows, "{}", lines.len());
            let chosen = lines
                .iter()
                .position(|line| line.starts_with("> order"))
                .expect("the choice is in sight");
            assert_eq!(search.result_at(chosen, rows), Some(target));
        }
        // Headings, footer and beyond are not results.
        for line in [0, 3, 14, 15, 99] {
            assert_eq!(search.result_at(line, rows), None, "line {line}");
        }
        assert!(
            search.lines(2).len() > 2,
            "a tiny panel still shows the choice"
        );
    }
}
