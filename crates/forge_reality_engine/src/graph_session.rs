// SPDX-License-Identifier: GPL-3.0-or-later
//! A [`GraphView`] being looked at: what is selected, how its connections are
//! colored, moves, and where the camera should go. A host draws it and is
//! told what changed.

use glam::Vec3;

use crate::{Camera, ConnectionBatch, GraphView, Moved, Projection};

/// The color of connections that belong to the selected node.
pub const MARKED_LINK_COLOR: u32 = 0xffc71f;
/// How strongly other connections show while something is selected, and all of
/// them in a graph with more than `DENSE_LINKS`.
const UNRELATED_STRENGTH: f32 = 0.25;
const DENSE_STRENGTH: f32 = 0.5;
const DENSE_LINKS: usize = 3000;

/// What is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Node(usize),
    Link(usize),
}

pub struct GraphState {
    view: GraphView,
    batch: ConnectionBatch,
    selection: Option<Selection>,
}

impl GraphState {
    /// `None` for an empty graph, or one with a connection whose position is
    /// not finite.
    pub fn new(view: GraphView) -> Option<Self> {
        if view.node_count() == 0 {
            return None;
        }
        let batch = view.batch(|link| view.link_color(link))?;
        Some(Self {
            view,
            batch,
            selection: None,
        })
    }

    pub fn view(&self) -> &GraphView {
        &self.view
    }

    /// Every connection as currently colored; connection numbers are the
    /// view's.
    pub fn batch(&self) -> &ConnectionBatch {
        &self.batch
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    pub fn selected_node(&self) -> Option<usize> {
        match self.selection {
            Some(Selection::Node(node)) => Some(node),
            _ => None,
        }
    }

    pub fn selected_link(&self) -> Option<usize> {
        match self.selection {
            Some(Selection::Link(link)) => Some(link),
            _ => None,
        }
    }

    fn color(view: &GraphView, selection: Option<Selection>, link: usize) -> u32 {
        match selection {
            Some(Selection::Node(node))
                if view
                    .link(link)
                    .is_some_and(|(from, to)| from == node || to == node) =>
            {
                MARKED_LINK_COLOR
            }
            _ => view.link_color(link),
        }
    }

    fn refresh(&mut self, links: &[usize]) {
        let (view, selection) = (&self.view, self.selection);
        view.refresh(&mut self.batch, links, |link| {
            Self::color(view, selection, link)
        });
    }

    /// Changes the selection and returns the connections recolored by it. A
    /// node or connection that does not exist selects nothing.
    pub fn select(&mut self, selection: Option<Selection>) -> Vec<usize> {
        let selection = selection.filter(|&choice| match choice {
            Selection::Node(node) => node < self.view.node_count(),
            Selection::Link(link) => link < self.view.link_count(),
        });
        let mut links = Vec::new();
        for choice in [self.selection, selection] {
            if let Some(Selection::Node(node)) = choice {
                links.extend_from_slice(self.view.links_of(node));
            }
        }
        links.sort_unstable();
        links.dedup();
        self.selection = selection;
        self.refresh(&links);
        links
    }

    /// Moves a node with all it contains, keeping the connections attached.
    pub fn move_node(&mut self, node: usize, offset: [f32; 3]) -> Option<Moved> {
        let moved = self.view.move_node(node, offset)?;
        self.refresh(&moved.links);
        Some(moved)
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
        if self.selection.is_some() {
            UNRELATED_STRENGTH
        } else if self.view.link_count() > DENSE_LINKS {
            DENSE_STRENGTH
        } else {
            1.0
        }
    }

    /// The node under a pixel, else a connection within `reach` pixels.
    pub fn pick(
        &self,
        camera: &Camera,
        pixel: [f32; 2],
        width: f32,
        height: f32,
        reach: f32,
    ) -> Option<Selection> {
        self.view
            .pick_node(camera, pixel, width, height)
            .map(Selection::Node)
            .or_else(|| {
                self.batch
                    .pick(camera, pixel, width, height, reach)
                    .map(Selection::Link)
            })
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

    fn point_of_interest(&self) -> Option<[f32; 3]> {
        match self.selection? {
            Selection::Node(node) => Some(self.view.transform(node)?.translation),
            Selection::Link(link) => {
                let (from, to) = self.view.link_ends(link)?;
                Some(from.midpoint(to).to_array())
            }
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
        let zoom = match self.selection? {
            Selection::Node(node) => self.view.focus_zoom(node, free, height)?,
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

    fn marked(state: &GraphState, link: usize) -> bool {
        state
            .batch()
            .vertices_of(link)
            .iter()
            .any(|vertex| vertex.color == MARKED_LINK_COLOR)
    }

    #[test]
    fn selecting_recolors_that_node_s_connections_and_restores_the_last() {
        let mut state = state();
        let plain = state.batch().clone();
        let (from, _) = state.view().link(0).expect("a connection");
        let changed = state.select(Some(Selection::Node(from)));
        assert_eq!(changed, state.view().links_of(from));
        for link in 0..state.view().link_count() {
            assert_eq!(marked(&state, link), changed.contains(&link), "{link}");
        }
        assert!(state.link_strength() < 1.0);
        assert_eq!(state.select(None), changed);
        assert_eq!(*state.batch(), plain);
        assert_eq!(state.link_strength(), 1.0);
        state.select(Some(Selection::Node(10_000)));
        assert_eq!(state.selection(), None);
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
}
