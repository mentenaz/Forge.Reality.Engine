// SPDX-License-Identifier: GPL-3.0-or-later
//! What a [`GraphView`] says about itself: names on boxes, details of a
//! selection, connection colors and how closely to look at a node.

use serde_json::Value;

use crate::graph_view::Source;
use crate::{Camera, GraphView, Outcome};

const SUCCESS_LINK: u32 = 0x45b9e0;
const MIXED_LINK: u32 = 0xe0a13a;
const FAILURE_LINK: u32 = 0xe0525e;

/// Most lines a description runs to; panels scroll, so this only guards
/// against absurd inputs.
const MAX_LINES: usize = 2000;
/// How deep nested inputs are laid out before they are shown as written.
const MAX_DEPTH: usize = 6;
/// Most cardinalities placed at once.
const MAX_CAPTIONS: usize = 60;
/// A name needs room for at least this many characters to be shown.
const MIN_CHARACTERS: usize = 4;

/// Adds `name: value` at `indent` spaces. Text with line breaks, such as a
/// script, keeps its lines; objects and lists are laid out one entry a line.
fn push_value(lines: &mut Vec<String>, indent: usize, name: &str, value: &Value, depth: usize) {
    let pad = " ".repeat(indent);
    let nested = depth < MAX_DEPTH;
    match value {
        Value::String(text) if text.trim_end().contains('\n') => {
            lines.push(format!("{pad}{name}:"));
            for line in text.trim_end().lines() {
                lines.push(format!("{pad}  {}", line.replace('\t', "    ")));
            }
        }
        Value::String(text) => lines.push(format!("{pad}{name}: {}", text.trim_end())),
        Value::Object(entries) if nested && !entries.is_empty() => {
            lines.push(format!("{pad}{name}:"));
            for (name, value) in entries {
                push_value(lines, indent + 2, name, value, depth + 1);
            }
        }
        Value::Array(items)
            if nested && items.iter().any(|item| item.is_object() || item.is_array()) =>
        {
            lines.push(format!("{pad}{name}:"));
            for (number, item) in items.iter().enumerate() {
                push_value(lines, indent + 2, &number.to_string(), item, depth + 1);
            }
        }
        other => lines.push(format!("{pad}{name}: {other}")),
    }
}

/// A box's name, placed on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeLabel {
    /// The node being named.
    pub node: usize,
    /// Shortened to fit the box.
    pub text: String,
    /// Top-left corner in pixels.
    pub position: [f32; 2],
}

/// `text` cut to `room` characters, marking a cut with two dots.
fn shorten(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(room.saturating_sub(2)).collect();
    short.push_str("..");
    short
}

impl GraphView {
    /// The color a connection has when nothing marks it: workflows show on
    /// which outcomes the next step runs.
    pub fn link_color(&self, link: usize) -> u32 {
        let Source::Workflow(scene) = &self.source else {
            return SUCCESS_LINK;
        };
        match scene.workflow().edges.get(link) {
            Some(edge) if edge.is_failure_path() => FAILURE_LINK,
            Some(edge) if edge.outcomes.contains(&Outcome::Failed) => MIXED_LINK,
            _ => SUCCESS_LINK,
        }
    }

    /// Whether other nodes sit inside this one.
    pub fn is_container(&self, node: usize) -> bool {
        match &self.source {
            Source::Schema(_) => false,
            Source::Workflow(scene) => scene
                .object_id(node)
                .is_some_and(|id| !scene.graph().children(id).is_empty()),
        }
    }

    /// Names for the boxes large enough on screen to carry them, for a font
    /// whose characters are `character` pixels wide and `line` pixels high.
    /// Names never overlap; boxes without contents are served first, and at
    /// most `limit` are returned. A box with another in front of the middle of
    /// its top goes without. A container's name goes along its upper edge, or
    /// where a name is there already, at another place on its rim.
    pub fn labels(
        &self,
        camera: &Camera,
        width: f32,
        height: f32,
        [character, line]: [f32; 2],
        limit: usize,
    ) -> Vec<NodeLabel> {
        if !(width > 0.0 && height > 0.0 && character > 0.0 && line > 0.0) {
            return Vec::new();
        }
        let mut candidates = Vec::new();
        for node in 0..self.node_count() {
            let (Some(transform), Some(name)) = (self.transform(node), self.label(node)) else {
                continue;
            };
            let [x, y, z] = transform.translation;
            let sy = transform.scale[1].abs();
            let top = y + sy;
            if camera.is_behind_near_plane([x, top, z]) {
                continue;
            }
            // The top face on screen.
            let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[dx, dz]| {
                camera.project_point(transform.transform_point([dx, 1.0, dz]), width, height)
            });
            let low = |axis: usize| corners.iter().map(|c| c[axis]).fold(f32::MAX, f32::min);
            let high = |axis: usize| corners.iter().map(|c| c[axis]).fold(f32::MIN, f32::max);
            let (left, right, up, down) = (low(0), high(0), low(1), high(1));
            if right < 0.0 || left > width || down < 0.0 || up > height {
                continue;
            }
            let room = ((right - left) * 0.9 / character) as usize;
            if room < MIN_CHARACTERS.min(name.chars().count()) || down - up < line {
                continue;
            }
            let container = self.is_container(node);
            candidates.push((
                container,
                node,
                name,
                room,
                [left, right, up, down],
                corners,
            ));
        }
        // Plain boxes first, the larger on screen before the smaller.
        candidates.sort_by(|a, b| {
            let area = |bounds: &[f32; 4]| (bounds[1] - bounds[0]) * (bounds[3] - bounds[2]);
            a.0.cmp(&b.0).then(area(&b.4).total_cmp(&area(&a.4)))
        });
        let mut taken: Vec<[f32; 4]> = Vec::new();
        let mut labels = Vec::new();
        // Built when the first name needs it.
        let mut index = None;
        for (container, node, name, room, [left, right, up, down], corners) in candidates {
            if labels.len() >= limit {
                break;
            }
            let text = shorten(name, room);
            let wide = text.chars().count() as f32 * character;
            // Centred on the part of the box that is on screen; a container's
            // name goes along its upper edge, clear of what it holds.
            let middle = (left.max(0.0) + right.min(width)) / 2.0;
            let x = (middle - wide / 2.0).round();
            let y = if container {
                up.max(0.0) + 2.0
            } else {
                (up.max(0.0) + down.min(height) - line) / 2.0
            }
            .round();
            let clear = |[x, y]: &[f32; 2]| {
                let area = [*x, x + wide, *y, y + line];
                !taken.iter().any(|other| {
                    area[0] < other[1]
                        && other[0] < area[1]
                        && area[2] < other[3]
                        && other[2] < area[3]
                })
            };
            let spot = if clear(&[x, y]) {
                Some([x, y])
            } else if container {
                rim_spots(corners, [wide, line], [width, height])
                    .into_iter()
                    .find(clear)
            } else {
                None
            };
            let Some([x, y]) = spot else {
                continue;
            };
            let index = index.get_or_insert_with(|| self.screen_index(camera, width, height));
            if self.is_covered(node, index, camera, width, height) {
                continue;
            }
            taken.push([x, x + wide, y, y + line]);
            labels.push(NodeLabel {
                node,
                text,
                position: [x, y],
            });
        }
        labels
    }

    /// The zoom at which a node takes up a good part of a viewport.
    pub fn focus_zoom(&self, node: usize, width: f32, height: f32) -> Option<f32> {
        let transform = self.transform(node)?;
        let across = transform.scale[0].abs().max(transform.scale[2].abs()) * 2.0;
        let pixels_per_unit = width.min(height) * 0.34;
        let wanted = width.min(height * 1.6) * 0.4;
        (across > 0.0 && pixels_per_unit > 0.0)
            .then(|| (wanted / (across * pixels_per_unit)).clamp(0.05, 20.0))
    }

    /// Everything known about a node, as lines of text.
    pub fn describe_node(&self, node: usize) -> Vec<String> {
        let mut lines = Vec::new();
        match &self.source {
            Source::Schema(scene) => {
                let Some(table) = scene.schema().tables.get(node) else {
                    return lines;
                };
                lines.push("TABLE".to_owned());
                lines.push(table.name.clone());
                lines.push(String::new());
                lines.push(format!("Columns ({})", table.columns.len()));
                let links = scene.column_links(node);
                for column in &table.columns {
                    lines.push(format!("  {}: {}", column.name, column.data_type));
                    for link in links.iter().filter(|link| link.column == column.name) {
                        let arrow = if link.outgoing { "->" } else { "<-" };
                        lines.push(format!(
                            "      {arrow} {}.{}  {}",
                            link.other_table, link.other_column, link.cardinality
                        ));
                    }
                }
            }
            Source::Workflow(scene) => {
                let nodes = &scene.workflow().nodes;
                let Some(info) = nodes.get(node) else {
                    return lines;
                };
                lines.push("NODE".to_owned());
                lines.push(info.label.clone());
                lines.push(format!("Type: {}", info.action_type));
                lines.push(format!("Path: {}", info.path));
                if let Some(parent) = info.parent.and_then(|parent| nodes.get(parent)) {
                    lines.push(format!("Inside: {}", parent.label));
                }
                if let Some(Value::Object(inputs)) = &info.inputs {
                    lines.push(String::new());
                    lines.push("Inputs".to_owned());
                    for (name, value) in inputs {
                        push_value(&mut lines, 2, name, value, 0);
                    }
                }
            }
        }
        // Connections: what leads here, then what it leads to.
        for (heading, outward) in [("From", false), ("To", true)] {
            let others: Vec<String> = self
                .links_of(node)
                .iter()
                .filter_map(|&link| {
                    let (from, to) = self.link(link)?;
                    let (here, there) = if outward { (from, to) } else { (to, from) };
                    (here == node).then(|| format!("  {}", self.label(there).unwrap_or("?")))
                })
                .collect();
            if !others.is_empty() {
                lines.push(String::new());
                lines.push(format!("{heading} ({})", others.len()));
                lines.extend(others);
            }
        }
        if lines.len() > MAX_LINES {
            let hidden = lines.len() - (MAX_LINES - 1);
            lines.truncate(MAX_LINES - 1);
            lines.push(format!("... {hidden} more lines"));
        }
        lines
    }

    /// The cardinality of each of a table's relations, placed on its line on
    /// screen: in the middle, or further along for lines side by side. Empty for workflows.
    pub fn cardinalities(
        &self,
        node: usize,
        camera: &Camera,
        width: f32,
        height: f32,
    ) -> Vec<(String, [f32; 2])> {
        let Source::Schema(scene) = &self.source else {
            return Vec::new();
        };
        self.links_of(node)
            .iter()
            .filter_map(|&link| {
                let middle = self.caption_point(link)?.to_array();
                if camera.is_behind_near_plane(middle) {
                    return None;
                }
                let [x, y] = camera.project_point(middle, width, height);
                let on_screen = (0.0..width).contains(&x) && (0.0..height).contains(&y);
                let relation = scene.schema().relations.get(link)?;
                on_screen.then(|| (relation.cardinality.clone(), [x, y]))
            })
            .take(MAX_CAPTIONS)
            .collect()
    }

    /// What a connection joins, as lines of text.
    pub fn describe_link(&self, link: usize) -> Vec<String> {
        let Some((from, to)) = self.link(link) else {
            return Vec::new();
        };
        let name = |node| self.label(node).unwrap_or("?").to_owned();
        let mut lines = vec![
            "CONNECTION".to_owned(),
            format!("From: {}", name(from)),
            format!("To:   {}", name(to)),
        ];
        match &self.source {
            Source::Schema(scene) => {
                if let Some(relation) = scene.schema().relations.get(link) {
                    lines.push(format!("Columns: {}", relation.from_column));
                    lines.push(format!("      -> {}", relation.to_column));
                    lines.push(format!("Cardinality: {}", relation.cardinality));
                }
            }
            Source::Workflow(scene) => {
                if let Some(edge) = scene.workflow().edges.get(link) {
                    let outcomes: Vec<String> = edge
                        .outcomes
                        .iter()
                        .map(|outcome| format!("{outcome:?}"))
                        .collect();
                    lines.push(format!("Runs after: {}", outcomes.join(", ")));
                }
            }
        }
        lines
    }
}

/// Other places for the name of a container whose top has these corners on
/// screen, going round: the middles of its edges, the upper ones first, then
/// near each corner. A name is `[wide, line]` pixels; places whose middle is
/// off the screen are left out.
fn rim_spots(
    corners: [[f32; 2]; 4],
    [wide, line]: [f32; 2],
    [width, height]: [f32; 2],
) -> Vec<[f32; 2]> {
    let between = |a: [f32; 2], b: [f32; 2], part: f32| {
        [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]
    };
    let centre = between(
        between(corners[0], corners[2], 0.5),
        between(corners[1], corners[3], 0.5),
        0.5,
    );
    let mut spots: Vec<[f32; 2]> = (0..4)
        .map(|at| between(corners[at], corners[(at + 1) % 4], 0.5))
        .collect();
    spots.sort_by(|a, b| a[1].total_cmp(&b[1]));
    spots.extend(corners.map(|corner| between(corner, centre, 0.15)));
    spots
        .into_iter()
        .filter(|&[x, y]| x >= 0.0 && x <= width && y >= 0.0 && y <= height)
        .map(|[x, y]| [(x - wide / 2.0).round(), (y - line / 2.0).round()])
        .collect()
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

    fn schema() -> GraphView {
        let json = r#"{"tables":[
            {"name":"customers","columns":[{"name":"id","type":"uuid"},{"name":"email","type":"text"}]},
            {"name":"orders","columns":[{"name":"customer_id","type":"uuid"}]}],
          "relations":[{"from_table":"customers","from_column":"id",
                        "to_table":"orders","to_column":"customer_id"}]}"#;
        GraphView::from_schema(SchemaScene::new(parse_schema(json).expect("schema")))
    }

    fn all_boxes(view: &GraphView, width: f32, height: f32) -> Camera {
        let mut camera = Camera::top();
        camera.fit_to_points(&view.corners(), width, height, 0.05);
        camera
    }

    #[test]
    fn containers_keep_their_names_as_the_view_turns() {
        let layout = include_str!("../../../examples/workflows/Order_Processing.flow.layout.json");
        let json = include_str!("../../../examples/workflows/Order_Processing.flow.json");
        let view = GraphView::from_workflow(WorkflowScene::new(
            parse_workflow(json).expect("workflow"),
            Some(&crate::parse_workflow_layout(layout).expect("layout")),
        ));
        let state = crate::GraphState::new(view).expect("drawable");
        let (width, height) = (1278.0, 768.0);
        for step in 0..32 {
            let mut camera = state.fitted(Camera::isometric(), width, height);
            camera.orbit(0.2 * step as f32, 0.0);
            let labels = state
                .view()
                .labels(&camera, width, height, [7.0, 16.0], 150);
            for name in ["If VIP Customer", "Foreach Line Item", "Until Confirmed"] {
                assert!(
                    labels.iter().any(|label| label.text == name),
                    "{name} has no name turned {step} steps"
                );
            }
        }
    }

    #[test]
    fn a_box_behind_another_has_no_name() {
        let mut state = crate::GraphState::new(schema()).expect("drawable");
        let (width, height) = (1200.0, 800.0);
        let camera = all_boxes(state.view(), width, height);
        let named = |view: &GraphView| -> Vec<usize> {
            let labels = view.labels(&camera, width, height, [7.0, 16.0], 100);
            let mut nodes: Vec<usize> = labels.iter().map(|label| label.node).collect();
            nodes.sort_unstable();
            nodes
        };
        assert_eq!(named(state.view()), [0, 1]);
        // The second table lifted to just above the first, seen from the top.
        let under = state.view().transform(0).expect("placed").translation;
        let over = state.view().transform(1).expect("placed").translation;
        let lift = [under[0] - over[0], 1.0, under[2] - over[2]];
        state.move_node(1, lift).expect("moved");
        let index = state.view().screen_index(&camera, width, height);
        assert!(state.view().is_covered(0, &index, &camera, width, height));
        assert!(!state.view().is_covered(1, &index, &camera, width, height));
        assert_eq!(named(state.view()), [1]);
    }

    #[test]
    fn what_a_container_holds_does_not_cover_it() {
        let view = workflow();
        let (width, height) = (1600.0, 1000.0);
        let camera = all_boxes(&view, width, height);
        let index = view.screen_index(&camera, width, height);
        for node in 0..view.node_count() {
            if view.is_container(node) {
                assert!(
                    !view.is_covered(node, &index, &camera, width, height),
                    "{node}"
                );
            }
        }
    }

    #[test]
    fn tables_are_described_with_columns_and_relations() {
        let view = schema();
        let lines = view.describe_node(0);
        for expected in [
            "customers",
            "Columns (2)",
            "  email: text",
            "To (1)",
            "  orders",
        ] {
            assert!(
                lines.iter().any(|line| line == expected),
                "{expected}: {lines:?}"
            );
        }
        assert!(view.describe_node(1).iter().any(|line| line == "From (1)"));
        let link = view.describe_link(0);
        assert!(
            link.iter().any(|line| line == "Cardinality: 1:N"),
            "{link:?}"
        );
        assert!(view.describe_node(7).is_empty() && view.describe_link(7).is_empty());
    }

    #[test]
    fn columns_list_what_they_link_to_and_lines_their_cardinality() {
        let view = schema();
        let customers = view.describe_node(0);
        let id = customers
            .iter()
            .position(|l| l == "  id: uuid")
            .expect("column");
        assert_eq!(customers[id + 1], "      -> orders.customer_id  1:N");
        // The unlinked column is followed by nothing of the kind.
        let email = customers
            .iter()
            .position(|l| l == "  email: text")
            .expect("column");
        assert!(!customers[email + 1].starts_with("      "));
        assert!(
            view.describe_node(1)
                .iter()
                .any(|l| l == "      <- customers.id  1:N")
        );
        let camera = all_boxes(&view, 800.0, 600.0);
        let captions = view.cardinalities(0, &camera, 800.0, 600.0);
        assert_eq!(captions.len(), 1);
        assert_eq!(captions[0].0, "1:N");
        let (from, to) = view.link_ends(0).expect("ends");
        let at = camera.project_point(from.midpoint(to).to_array(), 800.0, 600.0);
        assert_eq!(captions[0].1, at);
        assert!(
            workflow()
                .cardinalities(0, &camera, 800.0, 600.0)
                .is_empty()
        );
    }

    #[test]
    fn workflow_nodes_and_connections_say_what_they_are() {
        let view = workflow();
        let with_inputs = (0..view.node_count())
            .map(|node| view.describe_node(node))
            .find(|lines| lines.iter().any(|line| line == "Inputs"))
            .expect("some action has inputs");
        assert!(with_inputs.iter().any(|line| line.starts_with("Type: ")));
        assert!(
            view.describe_link(0)
                .iter()
                .any(|l| l.starts_with("Runs after: "))
        );
        let colors: Vec<u32> = (0..view.link_count()).map(|l| view.link_color(l)).collect();
        assert!(colors.contains(&FAILURE_LINK) && colors.contains(&SUCCESS_LINK));
    }

    #[test]
    fn labels_fit_their_boxes_and_do_not_overlap() {
        let view = workflow();
        let (width, height) = (1600.0, 1000.0);
        let mut camera = all_boxes(&view, width, height);
        camera.zoom_by(2.0);
        let font = [8.0, 10.0];
        let labels = view.labels(&camera, width, height, font, 500);
        assert!(labels.len() > 5, "{}", labels.len());
        for (number, label) in labels.iter().enumerate() {
            let wide = label.text.chars().count() as f32 * font[0];
            for other in &labels[number + 1..] {
                let other_wide = other.text.chars().count() as f32 * font[0];
                let apart = label.position[0] + wide <= other.position[0]
                    || other.position[0] + other_wide <= label.position[0]
                    || label.position[1] + font[1] <= other.position[1]
                    || other.position[1] + font[1] <= label.position[1];
                assert!(apart, "{label:?} overlaps {other:?}");
            }
        }
        assert_eq!(view.labels(&camera, width, height, font, 3).len(), 3);
        // From far away nothing is large enough to name.
        camera.zoom_by(0.01);
        assert!(view.labels(&camera, width, height, font, 500).is_empty());
    }

    #[test]
    fn focusing_zooms_in_further_on_smaller_boxes() {
        let view = workflow();
        let zoom = |node| view.focus_zoom(node, 1280.0, 800.0).expect("known node");
        let container = (0..view.node_count())
            .find(|&node| view.is_container(node))
            .expect("a container");
        let leaf = (0..view.node_count())
            .find(|&node| !view.is_container(node))
            .expect("an action");
        assert!(zoom(leaf) > zoom(container));
        // The box ends up a good part of the window wide.
        let transform = view.transform(leaf).expect("leaf");
        let wide = transform.scale[0].max(transform.scale[2]) * 2.0 * 800.0 * 0.34 * zoom(leaf);
        assert!((wide - 512.0).abs() < 1.0, "{wide}");
        assert_eq!(view.focus_zoom(view.node_count(), 1280.0, 800.0), None);
    }

    #[test]
    fn scripts_keep_their_lines_and_nested_inputs_are_laid_out() {
        let value: Value = serde_json::from_str(
            r#"{"code":"import json\n\tprint(1)\n","empty":{},"retries":3,
                "steps":[{"name":"x"}],"tags":["a","b"]}"#,
        )
        .expect("json");
        let mut lines = Vec::new();
        push_value(&mut lines, 0, "source", &value, 0);
        assert_eq!(
            lines,
            [
                "source:",
                "  code:",
                "    import json",
                "        print(1)",
                "  empty: {}",
                "  retries: 3",
                "  steps:",
                "    0:",
                "      name: x",
                "  tags: [\"a\",\"b\"]",
            ]
        );
    }

    #[test]
    fn long_names_are_cut_with_a_mark() {
        assert_eq!(shorten("orders", 10), "orders");
        assert_eq!(shorten("customer_addresses", 8), "custom..");
    }
}
