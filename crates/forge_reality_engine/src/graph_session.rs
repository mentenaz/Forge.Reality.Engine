// SPDX-License-Identifier: GPL-3.0-or-later
//! A [`GraphView`] being looked at: what is selected, what is dimmed around
//! it, how its connections are colored, moves, and where the camera should
//! go. A host draws it and is told what changed.

use glam::Vec3;

use crate::{Arrangement, Camera, ConnectionBatch, GraphView, HandleChange, Moved, Projection};

/// The color of connections that belong to the selected node.
pub const MARKED_LINK_COLOR: u32 = 0xffc71f;
/// How much of its color a connection keeps when it leads to something dimmed.
const DIMMED_LINK: f32 = 0.3;
/// How strongly connections show in a graph with more than `DENSE_LINKS`.
const DENSE_STRENGTH: f32 = 0.5;
const DENSE_LINKS: usize = 3000;

/// The colors a graph is drawn in that depend on what is behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphTheme {
    /// What the picture is drawn over and dimmed things fade into (0xRRGGBB).
    pub background: u32,
    /// The color of what belongs to the selection.
    pub marked: u32,
    /// The color mixed into the faces of selected boxes. On a pale background
    /// lines must be darker than this to show.
    pub selected_face: u32,
    /// How much of their brightness connections keep, so they stand out from a
    /// pale background.
    pub link_shade: f32,
}

impl GraphTheme {
    /// Colors for a dark background.
    pub const DARK: Self = Self {
        background: 0x07111f,
        marked: MARKED_LINK_COLOR,
        selected_face: MARKED_LINK_COLOR,
        link_shade: 1.0,
    };
    /// Colors for a light background.
    pub const LIGHT: Self = Self {
        background: 0xe9eef5,
        marked: 0xd9720a,
        selected_face: MARKED_LINK_COLOR,
        link_shade: 0.65,
    };
}

/// What is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// A box, by its number in the graph.
    Node(usize),
    /// A connection, by its number in the graph.
    Link(usize),
}

/// A graph being looked at: its view plus what the user has selected, searched for and zoomed into,
/// and the colors that follow from that.
pub struct GraphState {
    view: GraphView,
    batch: ConnectionBatch,
    selection: Option<Selection>,
    /// Two or more boxes selected together, in order; then `selection` is
    /// `None`.
    group: Vec<usize>,
    /// For each node, whether it is in the group or inside one that is, and
    /// whether something inside it is.
    grouped: Vec<bool>,
    holds_group: Vec<bool>,
    /// The container zoomed into.
    scope: Option<usize>,
    /// The chosen search result and, for each node, whether it or something
    /// inside it was found.
    matches: Option<(usize, Vec<bool>)>,
    /// For each node, whether it is drawn dimmed.
    dimmed: Vec<bool>,
    theme: GraphTheme,
}

/// `color` faded toward the background, keeping `share` of it.
fn faded(color: u32, background: u32, share: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |mixed, shift| {
        let from = ((background >> shift) & 0xff) as f32;
        let to = ((color >> shift) & 0xff) as f32;
        mixed | ((from + (to - from) * share).round() as u32) << shift
    })
}

impl GraphState {
    /// `None` for an empty graph, or one with a connection whose position is
    /// not finite.
    pub fn new(view: GraphView) -> Option<Self> {
        if view.node_count() == 0 {
            return None;
        }
        let batch = view.batch(|link| view.link_color(link))?;
        let dimmed = vec![false; view.node_count()];
        Some(Self {
            view,
            batch,
            selection: None,
            group: Vec::new(),
            grouped: Vec::new(),
            holds_group: Vec::new(),
            scope: None,
            matches: None,
            dimmed,
            theme: GraphTheme::DARK,
        })
    }

    /// The graph itself.
    pub fn view(&self) -> &GraphView {
        &self.view
    }

    /// Every connection as currently colored; connection numbers are the
    /// view's.
    pub fn batch(&self) -> &ConnectionBatch {
        &self.batch
    }

    /// The single box or connection selected, if any.
    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    /// The selected box, when the selection is one box.
    pub fn selected_node(&self) -> Option<usize> {
        match self.selection {
            Some(Selection::Node(node)) => Some(node),
            _ => None,
        }
    }

    /// The selected connection, when the selection is one.
    pub fn selected_link(&self) -> Option<usize> {
        match self.selection {
            Some(Selection::Link(link)) => Some(link),
            _ => None,
        }
    }

    /// The boxes selected together, two or more, or none.
    pub fn group(&self) -> &[usize] {
        &self.group
    }

    /// Whether anything is selected: one box, a connection or a group.
    pub fn has_selection(&self) -> bool {
        self.selection.is_some() || !self.group.is_empty()
    }

    /// Whether `node` is selected with the group, itself or by what holds it.
    pub fn is_grouped(&self, node: usize) -> bool {
        self.grouped.get(node).copied().unwrap_or(false)
    }

    /// The container zoomed into.
    pub fn scope(&self) -> Option<usize> {
        self.scope
    }

    /// For each node, whether it should be drawn dimmed.
    pub fn dimmed(&self) -> &[bool] {
        &self.dimmed
    }

    /// `true` when the node is drawn faded because it is outside what is being looked for or at.
    pub fn is_dimmed(&self, node: usize) -> bool {
        self.dimmed.get(node).copied().unwrap_or(false)
    }

    /// Whether a node stands back: it is outside the container zoomed into,
    /// or, in this order of precedence, a search did not find it or it has
    /// nothing to do with the selection.
    fn stands_back(&self, node: usize) -> bool {
        let view = &self.view;
        let nested = |a, b| view.is_within(a, b) || view.is_within(b, a);
        if self.scope.is_some_and(|scope| !nested(node, scope)) {
            return true;
        }
        if let Some((current, found)) = &self.matches {
            return node != *current && !found.get(node).copied().unwrap_or(false);
        }
        if !self.group.is_empty() {
            return !self.is_grouped(node) && !self.holds_group.get(node).copied().unwrap_or(false);
        }
        match self.selection {
            None => false,
            Some(Selection::Link(link)) => view
                .link(link)
                .is_some_and(|(from, to)| node != from && node != to),
            Some(Selection::Node(selected)) => {
                // The selection, what holds it, what it holds and what its
                // connections lead to stay.
                !nested(node, selected)
                    && !view.links_of(selected).iter().any(|&link| {
                        view.link(link)
                            .is_some_and(|(from, to)| from == node || to == node)
                    })
            }
        }
    }

    /// The colors in use.
    pub fn theme(&self) -> GraphTheme {
        self.theme
    }

    /// Draws for another background and returns the connections recolored.
    pub fn set_theme(&mut self, theme: GraphTheme) -> Vec<usize> {
        self.theme = theme;
        self.restyle()
    }

    fn color(&self, link: usize) -> u32 {
        // Toward black by the theme's shade.
        let plain = faded(self.view.link_color(link), 0, self.theme.link_shade);
        let Some((from, to)) = self.view.link(link) else {
            return plain;
        };
        if self.is_grouped(from) && self.is_grouped(to) {
            return self.theme.marked;
        }
        match self.selection {
            Some(Selection::Node(node)) if from == node || to == node => self.theme.marked,
            _ if self.is_dimmed(from) || self.is_dimmed(to) => {
                faded(plain, self.theme.background, DIMMED_LINK)
            }
            _ => plain,
        }
    }

    fn refresh(&mut self, links: &[usize]) {
        let colors: Vec<(usize, u32)> =
            links.iter().map(|&link| (link, self.color(link))).collect();
        for (link, color) in colors {
            if let Some(connection) = self.view.connection(link, color) {
                self.batch.replace(link, &connection, self.view.tolerance());
            }
        }
    }

    /// Works out what is dimmed now and returns the connections whose color
    /// that changed, already recolored.
    fn restyle(&mut self) -> Vec<usize> {
        self.mark_group();
        self.dimmed = (0..self.view.node_count())
            .map(|node| self.stands_back(node))
            .collect();
        let changed: Vec<usize> = (0..self.view.link_count())
            .filter(|&link| {
                self.batch
                    .vertices_of(link)
                    .first()
                    .is_some_and(|vertex| vertex.color != self.color(link))
            })
            .collect();
        self.refresh(&changed);
        changed
    }

    /// Changes the selection and returns the connections recolored by it. A
    /// node or connection that does not exist selects nothing.
    pub fn select(&mut self, selection: Option<Selection>) -> Vec<usize> {
        self.group.clear();
        self.selection = selection.filter(|&choice| match choice {
            Selection::Node(node) => node < self.view.node_count(),
            Selection::Link(link) => link < self.view.link_count(),
        });
        self.restyle()
    }

    /// Selects these boxes together and returns the connections recolored.
    /// Unknown nodes and the branches of conditions are left out; one box
    /// left is selected on its own, and none selects nothing.
    pub fn select_group(&mut self, nodes: &[usize]) -> Vec<usize> {
        let mut group: Vec<usize> = nodes
            .iter()
            .copied()
            .filter(|&node| node < self.view.node_count() && !self.view.is_lane(node))
            .collect();
        group.sort_unstable();
        group.dedup();
        match group[..] {
            [] => self.select(None),
            [node] => self.select(Some(Selection::Node(node))),
            _ => {
                self.selection = None;
                self.group = group;
                self.restyle()
            }
        }
    }

    /// The boxes selected now, whether one or a group.
    pub fn selected_boxes(&self) -> Vec<usize> {
        match self.selected_node() {
            Some(node) => vec![node],
            None => self.group.clone(),
        }
    }

    /// Adds a box to those selected, or takes it out, and returns the
    /// connections recolored. A selected connection is dropped.
    pub fn toggle(&mut self, node: usize) -> Vec<usize> {
        let mut nodes = self.selected_boxes();
        match nodes.iter().position(|&selected| selected == node) {
            Some(at) => {
                nodes.remove(at);
            }
            None => nodes.push(node),
        }
        self.select_group(&nodes)
    }

    fn mark_group(&mut self) {
        let count = self.view.node_count();
        let mut member = vec![false; count];
        for &node in &self.group {
            member[node] = true;
        }
        self.grouped = (0..count)
            .map(|node| {
                let mut at = Some(node);
                while let Some(index) = at {
                    if member[index] {
                        return true;
                    }
                    at = self.view.parent(index);
                }
                false
            })
            .collect();
        self.holds_group = vec![false; count];
        for &node in &self.group {
            // Up from each member, stopping where an earlier one has been.
            let mut at = self.view.parent(node);
            while let Some(index) = at {
                if std::mem::replace(&mut self.holds_group[index], true) {
                    break;
                }
                at = self.view.parent(index);
            }
        }
    }

    /// Zooms into a container, dimming all that is outside it, or leaves it.
    /// Returns the connections recolored.
    pub fn set_scope(&mut self, scope: Option<usize>) -> Vec<usize> {
        self.scope = scope.filter(|&node| node < self.view.node_count());
        self.restyle()
    }

    /// While a search is open, `Some` with the chosen result and every result:
    /// all else is dimmed, though not the containers around a result. Returns
    /// the connections recolored.
    pub fn set_matches(&mut self, matches: Option<(usize, &[usize])>) -> Vec<usize> {
        self.matches = matches.map(|(current, results)| {
            let mut found = vec![false; self.view.node_count()];
            // Up from each result, stopping where an earlier one has been:
            // there can be thousands of results.
            for &result in results {
                let mut node = Some(result);
                while let Some(index) = node {
                    match found.get_mut(index) {
                        Some(flag) if !*flag => *flag = true,
                        _ => break,
                    }
                    node = self.view.parent(index);
                }
            }
            (current, found)
        });
        self.restyle()
    }

    /// The node after the selected one, or before it, in order and going
    /// round, passing over the branches of conditions. The first when nothing
    /// is selected.
    pub fn neighbouring_node(&self, forward: bool) -> Option<usize> {
        let count = self.view.node_count();
        let steps: Vec<usize> = (0..count)
            .filter(|&node| !self.view.is_lane(node))
            .collect();
        let here = self
            .selected_node()
            .and_then(|node| steps.iter().position(|&step| step == node));
        let next = match here {
            Some(at) => (at + if forward { 1 } else { steps.len() - 1 }) % steps.len(),
            None if forward => 0,
            None => steps.len().checked_sub(1)?,
        };
        steps.get(next).copied()
    }

    /// The move along the ground that shifts `node` by `delta` pixels on
    /// screen, no further than `limit` world units. Views level with the
    /// ground, where the screen cannot be mapped onto it, move along the axes.
    pub fn screen_offset(
        &self,
        camera: &Camera,
        node: usize,
        delta: [f32; 2],
        width: f32,
        height: f32,
        limit: f32,
    ) -> Option<[f32; 3]> {
        let centre = self.view.transform(node)?.translation;
        let from = camera.project_point(centre, width, height);
        let ground = |at| camera.unproject_to_plane(at, width, height, centre[1]);
        let along_ground = ground(from)
            .zip(ground([from[0] + delta[0], from[1] + delta[1]]))
            .map(|(a, b)| [b[0] - a[0], 0.0, b[2] - a[2]])
            .filter(|offset| offset[0].hypot(offset[2]) <= limit);
        Some(along_ground.unwrap_or_else(|| {
            let step = limit / 4.0 / delta[0].hypot(delta[1]).max(1.0);
            [delta[0] * step, 0.0, delta[1] * step]
        }))
    }

    /// Moves a node with all it contains, keeping the connections attached.
    pub fn move_node(&mut self, node: usize, offset: [f32; 3]) -> Option<Moved> {
        let moved = self.view.move_node(node, offset)?;
        self.refresh(&moved.links);
        Some(moved)
    }

    /// Does what dragging a handle of `node` asks, keeping the connections
    /// attached.
    pub fn drag_handle(&mut self, node: usize, change: HandleChange) -> Option<Moved> {
        let moved = match change {
            HandleChange::MoveTo(to) => {
                let from = self.view.transform(node)?.translation;
                let offset = std::array::from_fn(|axis| to[axis] - from[axis]);
                self.view.move_node(node, offset)?
            }
            HandleChange::TurnTo(yaw) => self.view.turn_node(node, yaw)?,
            HandleChange::SizeTo(half) => self.view.resize_node(node, half)?,
        };
        self.refresh(&moved.links);
        Some(moved)
    }

    /// Applies a saved arrangement (see [`GraphView::arrange`]), keeping the
    /// connections attached, and says how many of its boxes are gone.
    pub fn arrange(&mut self, arrangement: &Arrangement) -> usize {
        let gone = self.view.arrange(arrangement);
        let links: Vec<usize> = (0..self.view.link_count()).collect();
        self.refresh(&links);
        gone
    }

    /// Moves every box of the group by `offset`; what is inside a member
    /// that moves goes with it, once. `None` without a group, or for an offset
    /// that is not finite.
    pub fn move_group(&mut self, offset: [f32; 3]) -> Option<Moved> {
        let outermost: Vec<usize> = self
            .group
            .iter()
            .copied()
            .filter(|&node| {
                self.view
                    .parent(node)
                    .is_none_or(|parent| !self.is_grouped(parent))
            })
            .collect();
        let mut all = Moved {
            nodes: Vec::new(),
            links: Vec::new(),
        };
        for node in outermost {
            let moved = self.view.move_node(node, offset)?;
            all.nodes.extend(moved.nodes);
            all.links.extend(moved.links);
        }
        if all.nodes.is_empty() {
            return None;
        }
        all.nodes.sort_unstable();
        all.nodes.dedup();
        all.links.sort_unstable();
        all.links.dedup();
        self.refresh(&all.links);
        Some(all)
    }

    /// Puts everything back where the layout put it. `None` if nothing had
    /// been moved.
    pub fn restore_layout(&mut self) -> Option<Moved> {
        let moved = self.view.restore_layout()?;
        self.refresh(&moved.links);
        Some(moved)
    }

    /// How strongly connections should be drawn, those in
    /// [`MARKED_LINK_COLOR`] excepted.
    pub fn link_strength(&self) -> f32 {
        if self.view.link_count() > DENSE_LINKS {
            DENSE_STRENGTH
        } else {
            1.0
        }
    }

    /// What is under a pixel: a node, or a connection within `reach` pixels.
    /// A node wins, except over a connection drawn on it because both its ends
    /// are inside it.
    pub fn pick(
        &self,
        camera: &Camera,
        pixel: [f32; 2],
        width: f32,
        height: f32,
        reach: f32,
    ) -> Option<Selection> {
        let node = self.view.pick_node(camera, pixel, width, height);
        // Looking for a connection tries every one, so only do it when one
        // could win.
        let link = node
            .is_none_or(|node| self.view.is_container(node))
            .then(|| self.batch.pick(camera, pixel, width, height, reach))
            .flatten()
            .filter(|&link| node.is_none_or(|node| self.view.link_is_inside(link, node)));
        link.map(Selection::Link).or(node.map(Selection::Node))
    }

    /// A camera that sees the whole graph from the direction `from` looks.
    pub fn fitted(&self, from: Camera, width: f32, height: f32) -> Camera {
        let corners = self.view.corners();
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for &corner in &corners {
            low = low.min(corner.into());
            high = high.max(corner.into());
        }
        let mut camera = Camera {
            projection: Projection::for_scene((high - low).length() / 2.0),
            ..from
        };
        camera.fit_to_points(&corners, width, height, 0.08);
        camera
    }

    fn group_corners(&self) -> Vec<[f32; 3]> {
        self.group
            .iter()
            .filter_map(|&node| Some((self.view.mesh(node)?, self.view.transform(node)?)))
            .flat_map(|(mesh, transform)| {
                mesh.vertices()
                    .iter()
                    .map(move |&vertex| transform.transform_point(vertex))
            })
            .collect()
    }

    fn point_of_interest(&self) -> Option<[f32; 3]> {
        if !self.group.is_empty() {
            let corners = self.group_corners().into_iter().map(Vec3::from);
            let (low, high) = corners.fold((Vec3::MAX, Vec3::MIN), |(low, high), corner| {
                (low.min(corner), high.max(corner))
            });
            return Some(((low + high) / 2.0).to_array());
        }
        match self.selection? {
            Selection::Node(node) => Some(self.view.transform(node)?.translation),
            Selection::Link(link) => Some(self.view.link_path(link)?.point_at(0.5).to_array()),
        }
    }

    /// `camera` moved to put the selection in the middle of the window left of
    /// a panel `covered` pixels wide, at the same distance. `None` without a
    /// selection.
    pub fn centred(&self, camera: Camera, width: f32, height: f32, covered: f32) -> Option<Camera> {
        let point = self.point_of_interest()?;
        let mut goal = Camera {
            target: point,
            ..camera
        };
        goal.target = goal.target_for_screen_offset(point, [-covered / 2.0, 0.0], width, height);
        Some(goal)
    }

    /// Like [`GraphState::centred`], and close enough to read the selection.
    pub fn focused(&self, camera: Camera, width: f32, height: f32, covered: f32) -> Option<Camera> {
        let free = (width - covered).max(1.0);
        if !self.group.is_empty() {
            let mut fitted = camera;
            fitted.fit_to_points(&self.group_corners(), free, height, 0.12);
            let zoom = fitted.zoom;
            return self.centred(Camera { zoom, ..camera }, width, height, covered);
        }
        let zoom = match self.selection? {
            Selection::Node(node) => self.view.focus_zoom(node, free, height)?,
            Selection::Link(link) if self.view.link(link).is_some_and(|(a, b)| a == b) => {
                let (node, _) = self.view.link(link)?;
                self.view.focus_zoom(node, free, height)?
            }
            Selection::Link(link) => {
                // Both ends in view.
                let (from, to) = self.view.link_ends(link)?;
                let length = from.distance(to).max(0.01);
                (0.6 * free.min(height) / (length * width.min(height) * 0.34)).clamp(0.05, 20.0)
            }
        };
        self.centred(Camera { zoom, ..camera }, width, height, covered)
    }

    /// What the inspector says about the selection.
    pub fn describe(&self) -> Vec<String> {
        const NAMED: usize = 40;
        if !self.group.is_empty() {
            let mut lines = vec![
                "SELECTION".to_owned(),
                format!("{} boxes", self.group.len()),
            ];
            lines.extend(
                self.group
                    .iter()
                    .take(NAMED)
                    .filter_map(|&node| self.view.label(node).map(str::to_owned)),
            );
            if self.group.len() > NAMED {
                lines.push(format!("and {} more", self.group.len() - NAMED));
            }
            return lines;
        }
        match self.selection {
            Some(Selection::Node(node)) => self.view.describe_node(node),
            Some(Selection::Link(link)) => self.view.describe_link(link),
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WorkflowScene, parse_workflow};

    fn state() -> GraphState {
        let json = include_str!("../../../examples/workflows/Order_Processing.flow.json");
        let view = GraphView::from_workflow(WorkflowScene::new(
            parse_workflow(json).expect("workflow"),
            None,
        ));
        GraphState::new(view).expect("state")
    }

    #[test]
    fn a_group_keeps_its_members_and_what_holds_them() {
        let mut state = state();
        let (foreach, validate) = (
            named(&state, "Foreach Line Item"),
            named(&state, "Validate Order"),
        );
        let last = named(&state, "Log Completion");
        state.select_group(&[validate, foreach, validate, usize::MAX]);
        assert_eq!(state.group().len(), 2);
        assert_eq!(state.selection(), None);
        assert!(state.has_selection());
        assert!(!state.is_dimmed(validate) && !state.is_dimmed(foreach));
        assert!(state.is_dimmed(last));
        // What a member holds is selected with it.
        let inside = (0..state.view().node_count())
            .find(|&node| state.view().parent(node) == Some(foreach))
            .expect("a child");
        assert!(state.is_grouped(inside) && !state.is_dimmed(inside));
        assert_eq!(state.describe()[1], "2 boxes");

        // One left is an ordinary selection, and none is no selection.
        state.toggle(foreach);
        assert_eq!(state.selected_node(), Some(validate));
        assert!(state.group().is_empty() && !state.is_grouped(validate));
        state.toggle(validate);
        assert!(!state.has_selection());
        assert!(state.dimmed().iter().all(|&dim| !dim));

        // A plain selection replaces a group.
        state.select_group(&[validate, last]);
        state.select(Some(Selection::Node(last)));
        assert!(state.group().is_empty());
    }

    #[test]
    fn moving_a_group_moves_a_child_of_a_member_only_once() {
        let mut state = state();
        let foreach = named(&state, "Foreach Line Item");
        let inside = (0..state.view().node_count())
            .find(|&node| state.view().parent(node) == Some(foreach) && !state.view().is_lane(node))
            .expect("a step inside");
        let last = named(&state, "Log Completion");
        let place =
            |state: &GraphState, node| state.view().transform(node).expect("placed").translation;
        let before = [foreach, inside, last].map(|node| place(&state, node));
        assert!(state.move_group([1.0, 0.0, 0.0]).is_none());
        state.select_group(&[foreach, inside, last]);
        let moved = state.move_group([1.0, 0.0, 2.0]).expect("moved");
        for (node, was) in [foreach, inside, last].into_iter().zip(before) {
            let now = place(&state, node);
            assert!((now[0] - was[0] - 1.0).abs() < 1e-4, "{node}");
            assert!((now[2] - was[2] - 2.0).abs() < 1e-4, "{node}");
        }
        let mut unique = moved.nodes.clone();
        unique.dedup();
        assert_eq!(unique, moved.nodes);
        assert!(state.move_group([f32::NAN, 0.0, 0.0]).is_none());
    }

    #[test]
    fn a_rectangle_takes_the_boxes_it_wholly_holds() {
        let state = state();
        let view = state.view();
        let camera = state.fitted(Camera::top(), 1000.0, 800.0);
        let everything = view.nodes_inside(&camera, [1000.0, 800.0, 0.0, 0.0], 1000.0, 800.0);
        let steps = (0..view.node_count()).filter(|&node| !view.is_lane(node));
        assert_eq!(everything, steps.collect::<Vec<_>>());
        assert!(
            view.nodes_inside(&camera, [0.0, 0.0, 1.0, 1.0], 1000.0, 800.0)
                .is_empty()
        );
        // Around one child: that child, not the container it sits in.
        let foreach = named(&state, "Foreach Line Item");
        let child = (0..view.node_count())
            .find(|&node| view.parent(node) == Some(foreach) && !view.is_lane(node))
            .expect("a child");
        let [left, top, right, bottom] = view
            .screen_bounds(child, &camera, 1000.0, 800.0)
            .expect("on screen");
        assert!(left < right && top < bottom);
        assert_eq!(view.screen_bounds(usize::MAX, &camera, 1000.0, 800.0), None);
        let around = [left - 0.5, top - 0.5, right + 0.5, bottom + 0.5];
        let taken = view.nodes_inside(&camera, around, 1000.0, 800.0);
        assert!(taken.contains(&child) && !taken.contains(&foreach));
    }

    #[test]
    fn a_theme_recolors_every_connection_and_can_be_undone() {
        let mut state = state();
        let all = state.view().link_count();
        let dark: Vec<u32> = (0..all)
            .map(|link| state.batch().vertices_of(link)[0].color)
            .collect();
        assert!(state.set_theme(GraphTheme::DARK).is_empty());
        assert_eq!(state.set_theme(GraphTheme::LIGHT).len(), all);
        let (from, _) = state.view().link(0).expect("link");
        state.select(Some(Selection::Node(from)));
        assert_eq!(
            state.batch().vertices_of(0)[0].color,
            GraphTheme::LIGHT.marked
        );
        state.select(None);
        state.set_theme(GraphTheme::DARK);
        for (link, color) in dark.into_iter().enumerate() {
            assert_eq!(state.batch().vertices_of(link)[0].color, color);
        }
    }

    fn marked(state: &GraphState, link: usize) -> bool {
        state
            .batch()
            .vertices_of(link)
            .iter()
            .any(|vertex| vertex.color == MARKED_LINK_COLOR)
    }

    fn named(state: &GraphState, name: &str) -> usize {
        (0..state.view().node_count())
            .find(|&node| state.view().label(node) == Some(name))
            .unwrap_or_else(|| panic!("no node {name}"))
    }

    #[test]
    fn selecting_marks_that_node_s_connections_and_dims_the_unrelated() {
        let mut state = state();
        let plain = state.batch().clone();
        let validate = named(&state, "Validate Order");
        let changed = state.select(Some(Selection::Node(validate)));
        for link in 0..state.view().link_count() {
            let own = state.view().links_of(validate).contains(&link);
            assert_eq!(marked(&state, link), own, "{link}");
            if own {
                assert!(changed.contains(&link));
            }
        }
        assert!(!state.is_dimmed(validate));
        assert!(
            !state.is_dimmed(named(&state, "Fetch Order")),
            "a neighbour"
        );
        assert!(
            state.is_dimmed(named(&state, "Log Completion")),
            "unrelated"
        );
        // A connection between two dimmed nodes fades with them.
        let faded_link = (0..state.view().link_count())
            .find(|&link| {
                let (from, to) = state.view().link(link).expect("link");
                state.is_dimmed(from) && state.is_dimmed(to)
            })
            .expect("one somewhere");
        assert_ne!(
            state.batch().vertices_of(faded_link)[0].color,
            state.view().link_color(faded_link)
        );
        state.select(None);
        assert_eq!(*state.batch(), plain);
        assert!(state.dimmed().iter().all(|&dim| !dim));
        state.select(Some(Selection::Node(10_000)));
        assert_eq!(state.selection(), None);
    }

    #[test]
    fn a_selected_step_keeps_its_containers_and_a_container_its_contents() {
        let mut state = state();
        let normalize = named(&state, "Normalize");
        let foreach = named(&state, "Foreach Line Item");
        state.select(Some(Selection::Node(normalize)));
        assert!(!state.is_dimmed(foreach));
        state.select(Some(Selection::Node(foreach)));
        assert!(!state.is_dimmed(normalize));
    }

    #[test]
    fn zooming_into_a_container_dims_what_is_outside_even_when_selected_inside() {
        let mut state = state();
        let plain = state.batch().clone();
        let foreach = named(&state, "Foreach Line Item");
        let outside = named(&state, "Validate Order");
        state.set_scope(Some(foreach));
        assert_eq!(state.scope(), Some(foreach));
        for node in 0..state.view().node_count() {
            let inside =
                state.view().is_within(node, foreach) || state.view().is_within(foreach, node);
            assert_eq!(state.is_dimmed(node), !inside, "{node}");
        }
        state.select(Some(Selection::Node(named(&state, "Normalize"))));
        assert!(state.is_dimmed(outside));
        state.select(None);
        state.set_scope(None);
        assert_eq!(*state.batch(), plain);
    }

    #[test]
    fn a_search_dims_all_but_its_results_and_what_holds_them() {
        let mut state = state();
        let normalize = named(&state, "Normalize");
        let results = [normalize];
        state.set_matches(Some((normalize, &results)));
        assert!(!state.is_dimmed(normalize));
        assert!(!state.is_dimmed(named(&state, "Foreach Line Item")));
        assert!(state.is_dimmed(named(&state, "Validate Order")));
        state.set_matches(None);
        assert!(state.dimmed().iter().all(|&dim| !dim));
    }

    #[test]
    fn selecting_a_connection_keeps_only_its_ends() {
        let mut state = state();
        state.select(Some(Selection::Link(0)));
        let (from, to) = state.view().link(0).expect("link");
        for node in 0..state.view().node_count() {
            assert_eq!(state.is_dimmed(node), node != from && node != to);
        }
    }

    #[test]
    fn stepping_through_nodes_passes_over_branches_and_goes_round() {
        let mut state = state();
        let mut seen = Vec::new();
        while let Some(node) = state.neighbouring_node(true) {
            if seen.contains(&node) {
                break;
            }
            seen.push(node);
            state.select(Some(Selection::Node(node)));
        }
        let steps = (0..state.view().node_count())
            .filter(|&node| !state.view().is_lane(node))
            .count();
        assert_eq!(seen.len(), steps);
        assert!(
            steps < state.view().node_count(),
            "the example has branches"
        );
        state.select(Some(Selection::Node(seen[0])));
        assert_eq!(state.neighbouring_node(false), seen.last().copied());
        state.select(None);
        assert_eq!(state.neighbouring_node(false), seen.last().copied());
    }

    #[test]
    fn nudging_moves_a_node_about_that_far_on_screen() {
        let state = state();
        let (width, height) = (1280.0, 800.0);
        let camera = state.fitted(Camera::top(), width, height);
        let offset = state
            .screen_offset(&camera, 0, [20.0, 0.0], width, height, 10.0)
            .expect("node");
        let at = state.view().transform(0).expect("node").translation;
        let before = camera.project_point(at, width, height);
        let after =
            camera.project_point([at[0] + offset[0], at[1], at[2] + offset[2]], width, height);
        assert!(
            (after[0] - before[0] - 20.0).abs() < 0.5,
            "{before:?} {after:?}"
        );
        // Level with the ground it moves along the axes instead.
        let level = state
            .screen_offset(&Camera::front(), 0, [20.0, 0.0], width, height, 0.4)
            .expect("node");
        assert!(level[0] > 0.0 && level[2] == 0.0, "{level:?}");
    }

    #[test]
    fn a_moved_node_keeps_its_marked_connections() {
        let mut state = state();
        let (from, _) = state.view().link(0).expect("a connection");
        state.select(Some(Selection::Node(from)));
        let moved = state.move_node(from, [1.0, 0.0, 1.0]).expect("known node");
        assert!(!moved.links.is_empty() && marked(&state, 0));
        assert!(state.move_node(10_000, [1.0; 3]).is_none());
    }

    #[test]
    fn focusing_comes_closer_and_centring_does_not() {
        let mut state = state();
        let (width, height) = (1280.0, 800.0);
        let whole = state.fitted(Camera::isometric(), width, height);
        assert!(state.centred(whole, width, height, 0.0).is_none());
        let leaf = (0..state.view().node_count())
            .find(|&node| !state.view().is_container(node))
            .expect("an action");
        state.select(Some(Selection::Node(leaf)));
        let centred = state
            .centred(whole, width, height, 400.0)
            .expect("selected");
        assert_eq!(centred.zoom, whole.zoom);
        let focused = state
            .focused(whole, width, height, 400.0)
            .expect("selected");
        assert!(focused.zoom > whole.zoom * 2.0);
        let at = state.view().transform(leaf).expect("node").translation;
        for camera in [centred, focused] {
            let [x, y] = camera.project_point(at, width, height);
            assert!(
                (x - 440.0).abs() < 12.0 && (y - 400.0).abs() < 1.0,
                "{x} {y}"
            );
        }
        // A connection is centred between its ends and described.
        state.select(Some(Selection::Link(0)));
        assert!(state.focused(whole, width, height, 0.0).is_some());
        assert_eq!(state.describe()[0], "CONNECTION");
    }

    #[test]
    fn picking_finds_the_node_under_the_pixel() {
        let state = state();
        let camera = state.fitted(Camera::top(), 1280.0, 800.0);
        let leaf = (0..state.view().node_count())
            .find(|&node| !state.view().is_container(node))
            .expect("an action");
        let transform = state.view().transform(leaf).expect("node");
        let [x, y, z] = transform.translation;
        let at = camera.project_point([x, y + transform.scale[1], z], 1280.0, 800.0);
        assert_eq!(
            state.pick(&camera, at, 1280.0, 800.0, 6.0),
            Some(Selection::Node(leaf))
        );
        assert_eq!(state.pick(&camera, [1.0, 1.0], 1280.0, 800.0, 6.0), None);
    }

    #[test]
    fn a_connection_inside_a_container_can_be_picked() {
        let state = state();
        let camera = state.fitted(Camera::top(), 1280.0, 800.0);
        let view = state.view();
        let (mut nested, mut picked) = (0, 0);
        for link in 0..view.link_count() {
            let (from, _) = view.link(link).expect("a connection");
            if view.parent(from).is_none() {
                continue;
            }
            nested += 1;
            let middle = view.link_path(link).expect("a path").point_at(0.5);
            let at = camera.project_point(middle.to_array(), 1280.0, 800.0);
            // The box behind it, which used to take the pointer.
            let behind = view.pick_node(&camera, at, 1280.0, 800.0);
            if behind.is_some_and(|node| view.link_is_inside(link, node))
                && state.pick(&camera, at, 1280.0, 800.0, 6.0) == Some(Selection::Link(link))
            {
                picked += 1;
            }
        }
        assert!(
            nested > 0 && picked == nested,
            "{picked} of {nested} nested connections picked"
        );
        let title = view.link_title(0).expect("a title");
        assert!(title.contains(" → "), "{title}");
        assert_eq!(view.link_title(view.link_count()), None);
    }
}
