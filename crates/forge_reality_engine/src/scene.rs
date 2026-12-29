// SPDX-License-Identifier: GPL-3.0-or-later
//! A scene graph: objects with parents and children, where a child's
//! transform is relative to its parent's.
//!
//! Every node has a *local* transform (set by you, relative to its parent)
//! and a *world* matrix (derived: the parent's world matrix times the local
//! one). Moving a parent changes the world matrices of everything below it
//! but never the children's local transforms.
//!
//! World matrices are cached. Changing a local transform or a parent marks
//! only that node; [`SceneGraph::update`] then recomputes just the affected
//! subtrees and says how many nodes it touched. Reads such as
//! [`SceneGraph::world_matrix`] are correct at any time, updated or not.
//!
//! Nodes are named by [`ObjectId`], so ids stay valid while other nodes come
//! and go, and a removed node's id finds nothing.
//!
//! ```
//! use forge_reality_engine::{SceneGraph, Transform};
//!
//! let mut scene = SceneGraph::new();
//! let arm = scene.add("arm", Transform::new([0.0, 2.0, 0.0], [0.0; 3], [1.0; 3])).unwrap();
//! let hand = scene
//!     .add_child(arm, "hand", Transform::new([1.0, 0.0, 0.0], [0.0; 3], [1.0; 3]))
//!     .unwrap();
//! // Move the arm: the hand follows, and its local transform is untouched.
//! scene.set_local(arm, Transform::new([5.0, 2.0, 0.0], [0.0; 3], [1.0; 3]));
//! assert_eq!(scene.world_matrix(hand).unwrap().w_axis.truncate().to_array(), [6.0, 2.0, 0.0]);
//! assert_eq!(scene.local(hand).unwrap().translation, [1.0, 0.0, 0.0]);
//! ```

use std::fmt;

use glam::Mat4;

use crate::Transform;
use crate::arena::{ArenaFull, ObjectArena, ObjectId};
use crate::bounds::Aabb;
use crate::ray::Ray;

/// Why a scene-graph operation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneError {
    /// No more node ids are available.
    Full,
    /// The node id is stale or was never part of this graph.
    NoSuchNode,
    /// The parent id is stale or was never part of this graph.
    NoSuchParent,
    /// The change would make a node its own ancestor.
    WouldCreateCycle,
}

impl fmt::Display for SceneError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Full => "the scene graph is full",
            Self::NoSuchNode => "no such node (the id is stale or foreign)",
            Self::NoSuchParent => "no such parent (the id is stale or foreign)",
            Self::WouldCreateCycle => "a node cannot become its own ancestor",
        })
    }
}

impl std::error::Error for SceneError {}

impl From<ArenaFull> for SceneError {
    fn from(_: ArenaFull) -> Self {
        Self::Full
    }
}

/// A ray hit on a node of a [`SceneGraph`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    /// The node that was hit.
    pub id: ObjectId,
    /// Distance along the ray, in world units.
    pub distance: f32,
}

#[derive(Clone, Debug)]
struct Node<T> {
    data: T,
    local: Transform,
    /// A box around the object in its own space, if it has a shape.
    bounds: Option<Aabb>,
    /// Cached world matrix; only valid while `dirty` is `false`.
    world: Mat4,
    dirty: bool,
    parent: Option<ObjectId>,
    children: Vec<ObjectId>,
}

/// Objects of type `T` arranged in a tree, each with a local transform.
#[derive(Clone, Debug)]
pub struct SceneGraph<T> {
    nodes: ObjectArena<Node<T>>,
    /// Nodes whose local transform or parent changed since the last update.
    /// May hold stale ids of removed nodes; those are skipped.
    changed: Vec<ObjectId>,
}

impl<T> Default for SceneGraph<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SceneGraph<T> {
    /// A graph with no nodes.
    pub fn new() -> Self {
        Self {
            nodes: ObjectArena::new(),
            changed: Vec::new(),
        }
    }

    /// Number of nodes in the graph.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// `true` when the graph has no nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// `true` if `id` names a node that is in the graph now.
    pub fn contains(&self, id: ObjectId) -> bool {
        self.nodes.contains(id)
    }

    /// Adds a node with no parent.
    pub fn add(&mut self, data: T, local: Transform) -> Result<ObjectId, SceneError> {
        self.insert(data, local, None)
    }

    /// Adds a node under `parent`.
    pub fn add_child(
        &mut self,
        parent: ObjectId,
        data: T,
        local: Transform,
    ) -> Result<ObjectId, SceneError> {
        if !self.nodes.contains(parent) {
            return Err(SceneError::NoSuchParent);
        }
        let id = self.insert(data, local, Some(parent))?;
        if let Some(parent_node) = self.nodes.get_mut(parent) {
            parent_node.children.push(id);
        }
        Ok(id)
    }

    fn insert(
        &mut self,
        data: T,
        local: Transform,
        parent: Option<ObjectId>,
    ) -> Result<ObjectId, SceneError> {
        let id = self.nodes.insert(Node {
            data,
            local,
            bounds: None,
            world: Mat4::IDENTITY,
            dirty: true,
            parent,
            children: Vec::new(),
        })?;
        self.changed.push(id);
        Ok(id)
    }

    /// The data stored on a node, or `None` if it has been removed.
    pub fn get(&self, id: ObjectId) -> Option<&T> {
        self.nodes.get(id).map(|node| &node.data)
    }

    /// Like [`SceneGraph::get`], for changing the data.
    pub fn get_mut(&mut self, id: ObjectId) -> Option<&mut T> {
        self.nodes.get_mut(id).map(|node| &mut node.data)
    }

    /// The node's parent; `None` for a root or a removed node.
    pub fn parent(&self, id: ObjectId) -> Option<ObjectId> {
        self.nodes.get(id)?.parent
    }

    /// The node's children, in the order they were attached.
    pub fn children(&self, id: ObjectId) -> &[ObjectId] {
        self.nodes
            .get(id)
            .map_or(&[], |node| node.children.as_slice())
    }

    /// The nodes with no parent, in slot order.
    pub fn roots(&self) -> impl Iterator<Item = ObjectId> {
        self.nodes
            .iter()
            .filter(|(_, node)| node.parent.is_none())
            .map(|(id, _)| id)
    }

    /// Every node with its id, in slot order.
    pub fn iter(&self) -> impl Iterator<Item = (ObjectId, &T)> {
        self.nodes.iter().map(|(id, node)| (id, &node.data))
    }

    /// The node's transform relative to its parent.
    pub fn local(&self, id: ObjectId) -> Option<&Transform> {
        self.nodes.get(id).map(|node| &node.local)
    }

    /// Sets the node's transform relative to its parent. Returns `false`
    /// (and changes nothing) if `id` is stale.
    pub fn set_local(&mut self, id: ObjectId, local: Transform) -> bool {
        let Some(node) = self.nodes.get_mut(id) else {
            return false;
        };
        node.local = local;
        self.mark_changed(id);
        true
    }

    /// Moves `id` under `parent` (or makes it a root with `None`). The
    /// node keeps its local transform, so its world position changes.
    pub fn set_parent(&mut self, id: ObjectId, parent: Option<ObjectId>) -> Result<(), SceneError> {
        if !self.nodes.contains(id) {
            return Err(SceneError::NoSuchNode);
        }
        if let Some(new_parent) = parent {
            if !self.nodes.contains(new_parent) {
                return Err(SceneError::NoSuchParent);
            }
            // Walking up from the new parent must not reach `id`.
            let mut cursor = Some(new_parent);
            while let Some(current) = cursor {
                if current == id {
                    return Err(SceneError::WouldCreateCycle);
                }
                cursor = self.nodes.get(current).and_then(|node| node.parent);
            }
        }
        let old_parent = self.nodes.get(id).and_then(|node| node.parent);
        if old_parent == parent {
            return Ok(());
        }
        if let Some(old) = old_parent.and_then(|old| self.nodes.get_mut(old)) {
            old.children.retain(|child| *child != id);
        }
        if let Some(new) = parent.and_then(|new| self.nodes.get_mut(new)) {
            new.children.push(id);
        }
        if let Some(node) = self.nodes.get_mut(id) {
            node.parent = parent;
        }
        self.mark_changed(id);
        Ok(())
    }

    /// Removes the node and everything below it. Returns the removed data
    /// with their (now stale) ids, parents before children; empty if `id`
    /// was stale.
    pub fn remove(&mut self, id: ObjectId) -> Vec<(ObjectId, T)> {
        let Some(parent) = self.nodes.get(id).map(|node| node.parent) else {
            return Vec::new();
        };
        if let Some(parent_node) = parent.and_then(|parent| self.nodes.get_mut(parent)) {
            parent_node.children.retain(|child| *child != id);
        }
        let mut removed = Vec::new();
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            if let Some(node) = self.nodes.remove(current) {
                // Reversed so children are visited in their original order.
                stack.extend(node.children.iter().rev().copied());
                removed.push((current, node.data));
            }
        }
        removed
    }

    /// The node's world matrix: its parent's world matrix times its local
    /// one. Always up to date, even if [`SceneGraph::update`] has not run
    /// since the last change; `None` for a stale id.
    pub fn world_matrix(&self, id: ObjectId) -> Option<Mat4> {
        // Walk up to the nearest ancestor whose cached matrix is valid (or
        // the root), then multiply back down. No recursion, so deep trees
        // are fine.
        let mut chain = Vec::new();
        let mut cursor = Some(id);
        let mut base = Mat4::IDENTITY;
        while let Some(current) = cursor {
            let node = self.nodes.get(current)?;
            if !node.dirty {
                base = node.world;
                break;
            }
            chain.push(node.local);
            cursor = node.parent;
        }
        Some(
            chain
                .iter()
                .rev()
                .fold(base, |world, local| world * local.to_matrix()),
        )
    }

    /// Sets the box around the node's own shape, in its own space (for a
    /// mesh, `Mesh::bounds`), or removes it with `None`. Returns `false` (and
    /// changes nothing) if `id` is stale. Nodes without bounds are skipped
    /// when bounds are combined.
    pub fn set_bounds(&mut self, id: ObjectId, bounds: Option<Aabb>) -> bool {
        match self.nodes.get_mut(id) {
            Some(node) => {
                node.bounds = bounds;
                true
            }
            None => false,
        }
    }

    /// The box set with [`SceneGraph::set_bounds`]; `None` if there is none
    /// or `id` is stale.
    pub fn local_bounds(&self, id: ObjectId) -> Option<Aabb> {
        self.nodes.get(id)?.bounds
    }

    /// The node's box in world space: its own box moved by its world matrix.
    /// Always up to date (like [`SceneGraph::world_matrix`]); `None` if the
    /// node has no bounds or `id` is stale.
    pub fn world_bounds(&self, id: ObjectId) -> Option<Aabb> {
        let bounds = self.nodes.get(id)?.bounds?;
        Some(bounds.transformed(&self.world_matrix(id)?))
    }

    /// One box around the node and everything below it, in world space;
    /// `None` if none of them has bounds or `id` is stale. Call
    /// [`SceneGraph::update`] first when reading many nodes: it makes each
    /// read a lookup instead of a walk up the tree.
    pub fn subtree_bounds(&self, id: ObjectId) -> Option<Aabb> {
        if !self.nodes.contains(id) {
            return None;
        }
        let mut combined: Option<Aabb> = None;
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            if let Some(bounds) = self.world_bounds(current) {
                combined = Some(combined.map_or(bounds, |so_far| so_far.union(&bounds)));
            }
            stack.extend(self.children(current).iter().copied());
        }
        combined
    }

    /// One box around every node that has bounds, in world space; `None` for
    /// a scene where nothing has bounds.
    pub fn scene_bounds(&self) -> Option<Aabb> {
        self.nodes
            .ids()
            .filter_map(|id| self.world_bounds(id))
            .reduce(|so_far, bounds| so_far.union(&bounds))
    }

    /// The nearest node the ray hits, in two steps: nodes whose world bounds
    /// the ray misses are thrown out, then `narrow` is asked about the rest,
    /// nearest bounds first. It gets the node's id, data and world matrix and
    /// returns the distance to the node's real surface (for a mesh,
    /// `ray.intersect_mesh(..)`), or `None` for a miss. Testing stops as soon
    /// as no remaining node can be nearer than the best hit. Nodes without
    /// bounds are never hit.
    pub fn raycast<F>(&self, ray: &Ray, mut narrow: F) -> Option<RayHit>
    where
        F: FnMut(ObjectId, &T, &Mat4) -> Option<f32>,
    {
        let mut candidates: Vec<(f32, ObjectId)> = self
            .nodes
            .ids()
            .filter_map(|id| Some((ray.intersect_aabb(&self.world_bounds(id)?)?, id)))
            .collect();
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut best: Option<RayHit> = None;
        for (entry, id) in candidates {
            if best.is_some_and(|hit| entry > hit.distance) {
                break;
            }
            let (Some(data), Some(world)) = (self.get(id), self.world_matrix(id)) else {
                continue;
            };
            if let Some(distance) = narrow(id, data, &world)
                && best.is_none_or(|hit| distance < hit.distance)
            {
                best = Some(RayHit { id, distance });
            }
        }
        best
    }

    /// The node whose world bounds the ray enters first, with the distance to
    /// the bounds (not the surface). A quick, conservative pick; use
    /// [`SceneGraph::raycast`] for an exact one.
    pub fn raycast_bounds(&self, ray: &Ray) -> Option<RayHit> {
        self.nodes
            .ids()
            .filter_map(|id| {
                let distance = ray.intersect_aabb(&self.world_bounds(id)?)?;
                Some(RayHit { id, distance })
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance).then(a.id.cmp(&b.id)))
    }

    /// `true` if the node's cached world matrix is out of date (an
    /// [`SceneGraph::update`] would recompute it).
    pub fn is_dirty(&self, id: ObjectId) -> Option<bool> {
        self.nodes.get(id).map(|node| node.dirty)
    }

    /// Recomputes the cached world matrix of every node that changed, and of
    /// everything below such a node, parents before children. Returns how
    /// many matrices were recomputed: zero when nothing changed.
    pub fn update(&mut self) -> usize {
        if self.changed.is_empty() {
            return 0;
        }
        let mut roots: Vec<(usize, ObjectId)> = std::mem::take(&mut self.changed)
            .into_iter()
            .filter(|id| self.nodes.get(*id).is_some_and(|node| node.dirty))
            .map(|id| (self.depth(id), id))
            .collect();
        // Shallowest first, so a changed ancestor refreshes its descendants
        // (and clears their flags) before they are looked at on their own.
        roots.sort_by_key(|(depth, id)| (*depth, id.index()));

        let mut recomputed = 0;
        for (_, root) in roots {
            if !self.nodes.get(root).is_some_and(|node| node.dirty) {
                continue;
            }
            let parent_world = self
                .nodes
                .get(root)
                .and_then(|node| node.parent)
                .and_then(|parent| self.nodes.get(parent))
                .map_or(Mat4::IDENTITY, |parent| parent.world);
            let mut stack = vec![(root, parent_world)];
            while let Some((current, parent_world)) = stack.pop() {
                let Some(node) = self.nodes.get_mut(current) else {
                    continue;
                };
                node.world = parent_world * node.local.to_matrix();
                node.dirty = false;
                recomputed += 1;
                let world = node.world;
                stack.extend(node.children.iter().map(|child| (*child, world)));
            }
        }
        recomputed
    }

    /// Marks `id` and everything below it as needing a new world matrix.
    fn mark_changed(&mut self, id: ObjectId) {
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            let Some(node) = self.nodes.get_mut(current) else {
                continue;
            };
            if node.dirty && current != id {
                // Already marked, and so is everything below it.
                continue;
            }
            node.dirty = true;
            stack.extend(node.children.iter().copied());
        }
        self.changed.push(id);
    }

    /// Number of ancestors above the node.
    fn depth(&self, id: ObjectId) -> usize {
        let mut depth = 0;
        let mut cursor = self.nodes.get(id).and_then(|node| node.parent);
        while let Some(current) = cursor {
            depth += 1;
            cursor = self.nodes.get(current).and_then(|node| node.parent);
        }
        depth
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use std::collections::HashMap;

    fn at(x: f32, y: f32, z: f32) -> Transform {
        Transform::new([x, y, z], [0.0; 3], [1.0; 3])
    }

    fn position(scene: &SceneGraph<&'static str>, id: ObjectId) -> Vec3 {
        scene
            .world_matrix(id)
            .expect("live node")
            .transform_point3(Vec3::ZERO)
    }

    #[test]
    fn a_root_node_s_world_matrix_is_its_local_matrix() {
        let mut scene = SceneGraph::new();
        let local = Transform::new([1.0, 2.0, 3.0], [0.3, -0.5, 0.9], [2.0, 1.0, 0.5]);
        let id = scene.add("root", local).expect("room");
        assert!(
            scene
                .world_matrix(id)
                .expect("live")
                .abs_diff_eq(local.to_matrix(), 1.0e-6)
        );
        assert_eq!(scene.get(id), Some(&"root"));
        assert_eq!(scene.parent(id), None);
    }

    #[test]
    fn a_child_s_world_matrix_is_its_parent_s_times_its_own() {
        let mut scene = SceneGraph::new();
        let parent_local = Transform::new([1.0, 0.0, 0.0], [0.0, 0.7, 0.0], [2.0, 2.0, 2.0]);
        let child_local = Transform::new([0.0, 3.0, 0.0], [0.4, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let parent = scene.add("parent", parent_local).expect("room");
        let child = scene.add_child(parent, "child", child_local).expect("room");
        let expected = parent_local.to_matrix() * child_local.to_matrix();
        assert!(
            scene
                .world_matrix(child)
                .expect("live")
                .abs_diff_eq(expected, 1.0e-5)
        );
        assert_eq!(scene.parent(child), Some(parent));
        assert_eq!(scene.children(parent), [child]);
    }

    #[test]
    fn moving_a_parent_moves_the_children_but_not_their_local_transforms() {
        let mut scene = SceneGraph::new();
        let parent = scene.add("parent", at(0.0, 0.0, 0.0)).expect("room");
        let child = scene
            .add_child(parent, "child", at(1.0, 0.0, 0.0))
            .expect("room");
        let grandchild = scene
            .add_child(child, "grandchild", at(0.0, 1.0, 0.0))
            .expect("room");
        scene.update();
        assert_eq!(position(&scene, grandchild), Vec3::new(1.0, 1.0, 0.0));

        assert!(scene.set_local(parent, at(10.0, 0.0, 0.0)));
        // World positions follow...
        assert_eq!(position(&scene, child), Vec3::new(11.0, 0.0, 0.0));
        assert_eq!(position(&scene, grandchild), Vec3::new(11.0, 1.0, 0.0));
        // ...and so does the cache after an update...
        scene.update();
        assert_eq!(position(&scene, grandchild), Vec3::new(11.0, 1.0, 0.0));
        // ...while the children's own transforms never changed.
        assert_eq!(
            scene.local(child).expect("live").translation,
            [1.0, 0.0, 0.0]
        );
        assert_eq!(
            scene.local(grandchild).expect("live").translation,
            [0.0, 1.0, 0.0]
        );
    }

    #[test]
    fn reads_are_correct_before_and_after_update() {
        let mut scene = SceneGraph::new();
        let a = scene.add("a", at(1.0, 0.0, 0.0)).expect("room");
        let b = scene.add_child(a, "b", at(0.0, 2.0, 0.0)).expect("room");
        let before = scene.world_matrix(b).expect("live");
        assert_eq!(scene.is_dirty(b), Some(true));
        scene.update();
        assert_eq!(scene.is_dirty(b), Some(false));
        assert!(
            scene
                .world_matrix(b)
                .expect("live")
                .abs_diff_eq(before, 1.0e-6)
        );
    }

    #[test]
    fn update_recomputes_only_what_changed() {
        let mut scene = SceneGraph::new();
        // Two separate trees: a (a1, a2 (a2x)) and b (b1).
        let a = scene.add("a", at(0.0, 0.0, 0.0)).expect("room");
        let a1 = scene.add_child(a, "a1", at(1.0, 0.0, 0.0)).expect("room");
        let a2 = scene.add_child(a, "a2", at(2.0, 0.0, 0.0)).expect("room");
        let a2x = scene.add_child(a2, "a2x", at(0.0, 1.0, 0.0)).expect("room");
        let b = scene.add("b", at(5.0, 0.0, 0.0)).expect("room");
        let _b1 = scene.add_child(b, "b1", at(0.0, 0.0, 1.0)).expect("room");
        assert_eq!(scene.update(), 6, "everything is new the first time");
        assert_eq!(scene.update(), 0, "nothing changed");

        // A leaf: just itself.
        scene.set_local(a2x, at(0.0, 2.0, 0.0));
        assert_eq!(scene.update(), 1);
        // A middle node: itself and what is below it.
        scene.set_local(a2, at(3.0, 0.0, 0.0));
        assert_eq!(scene.update(), 2);
        // A root: its whole tree, and not the other tree.
        scene.set_local(a, at(0.0, 7.0, 0.0));
        assert_eq!(scene.update(), 4);
        // Changing a node and one of its descendants refreshes each once.
        scene.set_local(a1, at(9.0, 0.0, 0.0));
        scene.set_local(a, at(0.0, 8.0, 0.0));
        assert_eq!(scene.update(), 4);
        assert_eq!(position(&scene, a2x), Vec3::new(3.0, 10.0, 0.0));
        assert_eq!(position(&scene, b), Vec3::new(5.0, 0.0, 0.0));
    }

    #[test]
    fn reparenting_keeps_the_local_transform_and_changes_the_world_position() {
        let mut scene = SceneGraph::new();
        let left = scene.add("left", at(-10.0, 0.0, 0.0)).expect("room");
        let right = scene.add("right", at(10.0, 0.0, 0.0)).expect("room");
        let item = scene
            .add_child(left, "item", at(1.0, 0.0, 0.0))
            .expect("room");
        scene.update();
        assert_eq!(position(&scene, item), Vec3::new(-9.0, 0.0, 0.0));

        scene.set_parent(item, Some(right)).expect("valid move");
        assert_eq!(scene.parent(item), Some(right));
        assert_eq!(scene.children(left), []);
        assert_eq!(scene.children(right), [item]);
        assert_eq!(
            scene.local(item).expect("live").translation,
            [1.0, 0.0, 0.0]
        );
        assert_eq!(position(&scene, item), Vec3::new(11.0, 0.0, 0.0));
        assert_eq!(scene.update(), 1);

        scene.set_parent(item, None).expect("valid move");
        assert_eq!(scene.roots().count(), 3);
        assert_eq!(position(&scene, item), Vec3::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn a_node_can_never_become_its_own_ancestor() {
        let mut scene = SceneGraph::new();
        let a = scene.add("a", Transform::default()).expect("room");
        let b = scene.add_child(a, "b", Transform::default()).expect("room");
        let c = scene.add_child(b, "c", Transform::default()).expect("room");
        assert_eq!(
            scene.set_parent(a, Some(a)),
            Err(SceneError::WouldCreateCycle)
        );
        assert_eq!(
            scene.set_parent(a, Some(c)),
            Err(SceneError::WouldCreateCycle)
        );
        assert_eq!(
            scene.set_parent(b, Some(c)),
            Err(SceneError::WouldCreateCycle)
        );
        // Nothing was changed by the refused moves.
        assert_eq!(scene.parent(a), None);
        assert_eq!(scene.parent(b), Some(a));
        assert_eq!(scene.parent(c), Some(b));
    }

    #[test]
    fn removing_a_node_removes_its_subtree_and_stales_the_ids() {
        let mut scene = SceneGraph::new();
        let root = scene.add("root", Transform::default()).expect("room");
        let keep = scene
            .add_child(root, "keep", Transform::default())
            .expect("room");
        let branch = scene
            .add_child(root, "branch", Transform::default())
            .expect("room");
        let leaf1 = scene
            .add_child(branch, "leaf1", Transform::default())
            .expect("room");
        let leaf2 = scene
            .add_child(branch, "leaf2", Transform::default())
            .expect("room");

        let removed = scene.remove(branch);
        let names: Vec<&str> = removed.iter().map(|(_, name)| *name).collect();
        assert_eq!(
            names,
            ["branch", "leaf1", "leaf2"],
            "parents before children"
        );
        assert_eq!(scene.len(), 2);
        assert_eq!(scene.children(root), [keep]);
        for stale in [branch, leaf1, leaf2] {
            assert!(!scene.contains(stale));
            assert_eq!(scene.world_matrix(stale), None);
            assert!(!scene.set_local(stale, at(1.0, 1.0, 1.0)));
        }
        assert!(
            scene.remove(branch).is_empty(),
            "removing twice does nothing"
        );
        // A new node reusing a freed slot is a different node from the old ids.
        let fresh = scene
            .add_child(root, "fresh", Transform::default())
            .expect("room");
        assert!(!scene.contains(branch) && !scene.contains(leaf1) && !scene.contains(leaf2));
        assert!(scene.contains(fresh));
        scene.update();
    }

    #[test]
    fn stale_ids_are_refused_with_the_right_error() {
        let mut scene = SceneGraph::new();
        let gone = scene.add("gone", Transform::default()).expect("room");
        let live = scene.add("live", Transform::default()).expect("room");
        scene.remove(gone);
        assert_eq!(
            scene.add_child(gone, "x", Transform::default()).err(),
            Some(SceneError::NoSuchParent)
        );
        assert_eq!(
            scene.set_parent(gone, Some(live)),
            Err(SceneError::NoSuchNode)
        );
        assert_eq!(
            scene.set_parent(live, Some(gone)),
            Err(SceneError::NoSuchParent)
        );
        assert_eq!(scene.parent(gone), None);
        assert!(scene.children(gone).is_empty());
    }

    #[test]
    fn very_deep_trees_do_not_overflow_the_stack() {
        let mut scene = SceneGraph::new();
        let mut parent = scene.add(0_usize, at(1.0, 0.0, 0.0)).expect("room");
        let root = parent;
        for depth in 1..20_000 {
            parent = scene
                .add_child(parent, depth, at(1.0, 0.0, 0.0))
                .expect("room");
        }
        let deepest = parent;
        assert_eq!(scene.update(), 20_000);
        let far = scene
            .world_matrix(deepest)
            .expect("live")
            .transform_point3(Vec3::ZERO);
        assert_eq!(far, Vec3::new(20_000.0, 0.0, 0.0));
        // A change at the top, read before updating, still walks all the way.
        scene.set_local(root, at(2.0, 0.0, 0.0));
        let moved = scene
            .world_matrix(deepest)
            .expect("live")
            .transform_point3(Vec3::ZERO);
        assert_eq!(moved, Vec3::new(20_001.0, 0.0, 0.0));
        assert_eq!(scene.update(), 20_000);
        assert_eq!(scene.remove(root).len(), 20_000);
        assert!(scene.is_empty());
    }

    fn unit_box() -> Aabb {
        Aabb::new(Vec3::splat(-0.5), Vec3::splat(0.5)).expect("valid")
    }

    #[test]
    fn world_bounds_follow_the_node_and_its_parents() {
        let mut scene = SceneGraph::new();
        let parent = scene.add("parent", at(10.0, 0.0, 0.0)).expect("room");
        let child = scene
            .add_child(parent, "child", at(0.0, 5.0, 0.0))
            .expect("room");
        assert!(scene.set_bounds(child, Some(unit_box())));
        assert_eq!(scene.local_bounds(child), Some(unit_box()));

        let world = scene.world_bounds(child).expect("has bounds");
        assert_eq!(
            (world.min(), world.max()),
            (Vec3::new(9.5, 4.5, -0.5), Vec3::new(10.5, 5.5, 0.5))
        );
        // Moving the parent moves the box at once, before any update().
        scene.set_local(parent, at(-3.0, 0.0, 0.0));
        let moved = scene.world_bounds(child).expect("has bounds");
        assert_eq!(moved.center(), Vec3::new(-3.0, 5.0, 0.0));
        // The box in the node's own space never changed.
        assert_eq!(scene.local_bounds(child), Some(unit_box()));
        scene.update();
        assert_eq!(scene.world_bounds(child), Some(moved));
    }

    #[test]
    fn a_rotated_node_s_world_box_is_the_box_around_its_rotated_corners() {
        let mut scene = SceneGraph::new();
        let id = scene
            .add(
                "spinner",
                Transform::new([0.0; 3], [0.0, 0.0, std::f32::consts::FRAC_PI_4], [1.0; 3]),
            )
            .expect("room");
        scene.set_bounds(id, Some(unit_box()));
        let world = scene.world_bounds(id).expect("has bounds");
        // A unit square turned 45 degrees reaches sqrt(2)/2 along x and y.
        let reach = std::f32::consts::FRAC_1_SQRT_2;
        assert!((world.max().x - reach).abs() < 1.0e-5 && (world.max().y - reach).abs() < 1.0e-5);
        assert!((world.max().z - 0.5).abs() < 1.0e-5);
    }

    #[test]
    fn subtree_and_scene_bounds_combine_only_nodes_that_have_bounds() {
        let mut scene = SceneGraph::new();
        let a = scene.add("a", at(0.0, 0.0, 0.0)).expect("room");
        let a1 = scene.add_child(a, "a1", at(5.0, 0.0, 0.0)).expect("room");
        let a2 = scene.add_child(a, "a2", at(0.0, 7.0, 0.0)).expect("room"); // no shape
        let b = scene.add("b", at(0.0, 0.0, 20.0)).expect("room");
        assert_eq!(scene.scene_bounds(), None, "nothing has bounds yet");
        assert_eq!(scene.subtree_bounds(a), None);

        scene.set_bounds(a, Some(unit_box()));
        scene.set_bounds(a1, Some(unit_box()));
        scene.set_bounds(b, Some(unit_box()));
        // a's subtree: itself and a1 (a2 has no shape, so its offset is ignored).
        let under_a = scene.subtree_bounds(a).expect("bounds");
        assert_eq!(
            (under_a.min(), under_a.max()),
            (Vec3::new(-0.5, -0.5, -0.5), Vec3::new(5.5, 0.5, 0.5))
        );
        assert_eq!(scene.subtree_bounds(a2), None);
        assert_eq!(scene.subtree_bounds(a1), scene.world_bounds(a1));
        // The whole scene also reaches b.
        let all = scene.scene_bounds().expect("bounds");
        assert_eq!(
            (all.min(), all.max()),
            (Vec3::new(-0.5, -0.5, -0.5), Vec3::new(5.5, 0.5, 20.5))
        );
        assert!(all.contains_aabb(&under_a));
        let _ = b;
    }

    #[test]
    fn bounds_can_be_removed_and_stale_ids_have_none() {
        let mut scene = SceneGraph::new();
        let id = scene.add("x", Transform::default()).expect("room");
        scene.set_bounds(id, Some(unit_box()));
        assert!(scene.set_bounds(id, None));
        assert_eq!(
            (scene.local_bounds(id), scene.world_bounds(id)),
            (None, None)
        );
        scene.set_bounds(id, Some(unit_box()));
        scene.remove(id);
        assert!(!scene.set_bounds(id, Some(unit_box())));
        assert_eq!(scene.local_bounds(id), None);
        assert_eq!(scene.world_bounds(id), None);
        assert_eq!(scene.subtree_bounds(id), None);
        assert_eq!(scene.scene_bounds(), None);
    }

    // ---- ray casting

    use crate::{Cull, Mesh, Ray};

    fn cube_scene() -> (SceneGraph<Mesh>, ObjectId, ObjectId) {
        // Two unit-radius cubes on the x axis, at x = 0 and x = 10.
        let mut scene = SceneGraph::new();
        let near = scene.add(Mesh::cube(), at(0.0, 0.0, 0.0)).expect("room");
        let far = scene.add(Mesh::cube(), at(10.0, 0.0, 0.0)).expect("room");
        for id in [near, far] {
            let bounds = scene.get(id).and_then(Mesh::bounds);
            scene.set_bounds(id, bounds);
        }
        (scene, near, far)
    }

    fn mesh_distance(ray: &Ray) -> impl Fn(ObjectId, &Mesh, &Mat4) -> Option<f32> + '_ {
        move |_, mesh, world| {
            ray.intersect_mesh(mesh, world, Cull::Back)
                .map(|hit| hit.distance)
        }
    }

    #[test]
    fn a_scene_ray_returns_the_nearest_node_hit() {
        let (scene, near, far) = cube_scene();
        let from_left = Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X).expect("ray");
        let hit = scene
            .raycast(&from_left, mesh_distance(&from_left))
            .expect("hits");
        assert_eq!(hit.id, near);
        assert!((hit.distance - 4.0).abs() < 1.0e-4);

        let from_right = Ray::new(Vec3::new(20.0, 0.0, 0.0), -Vec3::X).expect("ray");
        let hit = scene
            .raycast(&from_right, mesh_distance(&from_right))
            .expect("hits");
        assert_eq!(hit.id, far);
        assert!((hit.distance - 9.0).abs() < 1.0e-4);

        let miss = Ray::new(Vec3::new(-5.0, 5.0, 0.0), Vec3::X).expect("ray");
        assert_eq!(scene.raycast(&miss, mesh_distance(&miss)), None);
        assert_eq!(scene.raycast_bounds(&miss), None);
    }

    #[test]
    fn the_narrow_phase_can_reject_a_node_whose_bounds_were_hit() {
        let (scene, near, far) = cube_scene();
        let ray = Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X).expect("ray");
        // Pretend the near cube's surface was missed: the far one is next.
        let hit = scene
            .raycast(&ray, |id, mesh, world| {
                if id == near {
                    None
                } else {
                    ray.intersect_mesh(mesh, world, Cull::Back)
                        .map(|h| h.distance)
                }
            })
            .expect("hits the far cube");
        assert_eq!(hit.id, far);
        assert!((hit.distance - 14.0).abs() < 1.0e-4);
    }

    #[test]
    fn testing_stops_once_nothing_nearer_can_remain() {
        let (scene, _, _) = cube_scene();
        let ray = Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X).expect("ray");
        let mut asked = 0;
        let hit = scene.raycast(&ray, |_, mesh, world| {
            asked += 1;
            ray.intersect_mesh(mesh, world, Cull::Back)
                .map(|h| h.distance)
        });
        assert!(hit.is_some());
        assert_eq!(
            asked, 1,
            "the far cube starts beyond the hit and is never tested"
        );
    }

    #[test]
    fn a_nearer_surface_inside_a_later_overlapping_box_is_still_found() {
        // Seen along +x from x = -5, the "deep" node's box is entered first
        // (at 4) but its surface is far inside it (11). The "shallow" node's
        // box overlaps it and is entered later (at 6), yet its surface (7) is
        // nearer. Testing may only stop once a box is entered *after* the best
        // hit, never merely because a hit exists.
        let mut scene: SceneGraph<&'static str> = SceneGraph::new();
        let deep = scene.add("deep", Transform::default()).expect("room");
        let shallow = scene.add("shallow", Transform::default()).expect("room");
        let box_of = |lo: f32, hi: f32| {
            Aabb::new(Vec3::new(lo, -1.0, -1.0), Vec3::new(hi, 1.0, 1.0)).expect("valid")
        };
        scene.set_bounds(deep, Some(box_of(-1.0, 7.0)));
        scene.set_bounds(shallow, Some(box_of(1.0, 3.0)));
        let ray = Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X).expect("ray");
        let hit = scene
            .raycast(&ray, |_, name, _| match *name {
                "deep" => Some(11.0),
                _ => Some(7.0),
            })
            .expect("hits");
        assert_eq!(hit.id, shallow);
        assert_eq!(hit.distance, 7.0);
    }

    #[test]
    fn ray_hits_follow_moved_parents_removals_and_missing_bounds() {
        let mut scene: SceneGraph<Mesh> = SceneGraph::new();
        let parent = scene.add(Mesh::cube(), at(0.0, 0.0, 0.0)).expect("room");
        let child = scene
            .add_child(parent, Mesh::cube(), at(0.0, 5.0, 0.0))
            .expect("room");
        let bounds = Mesh::cube().bounds();
        scene.set_bounds(child, bounds);
        let down = Ray::new(Vec3::new(0.0, 20.0, 0.0), -Vec3::Y).expect("ray");
        let hit = scene.raycast(&down, mesh_distance(&down)).expect("hits");
        assert_eq!(
            (hit.id, (hit.distance - 14.0).abs() < 1.0e-4),
            (child, true)
        );
        // The parent has no bounds, so only the child can be hit.
        assert_eq!(scene.raycast_bounds(&down).map(|h| h.id), Some(child));

        // Move the parent sideways: the same ray now misses, before update().
        scene.set_local(parent, at(30.0, 0.0, 0.0));
        assert_eq!(scene.raycast(&down, mesh_distance(&down)), None);
        scene.set_local(parent, at(0.0, 0.0, 0.0));
        assert!(scene.raycast(&down, mesh_distance(&down)).is_some());
        // A removed node cannot be hit.
        scene.remove(child);
        assert_eq!(scene.raycast(&down, mesh_distance(&down)), None);
    }

    #[test]
    fn bounds_only_picking_returns_the_nearest_bounds_entry() {
        let (scene, near, _) = cube_scene();
        let ray = Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X).expect("ray");
        let hit = scene.raycast_bounds(&ray).expect("hits");
        assert_eq!(hit.id, near);
        assert!((hit.distance - 4.0).abs() < 1.0e-4);
        // Starting between the cubes, only the far one is ahead.
        let between = Ray::new(Vec3::new(5.0, 0.0, 0.0), Vec3::X).expect("ray");
        assert_eq!(
            scene.raycast_bounds(&between).map(|h| h.distance),
            Some(4.0)
        );
    }

    /// Random edits checked against recomputing every world matrix from
    /// scratch, so the cache and the dirty tracking cannot drift apart.
    #[test]
    fn the_cache_always_agrees_with_a_from_scratch_recompute() {
        let mut state: u64 = 0xD1B5_4A32_D192_ED03;
        let mut next = move |bound: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((state >> 33) as usize) % bound
        };
        let mut scene: SceneGraph<usize> = SceneGraph::new();
        let mut ids: Vec<ObjectId> = Vec::new();
        let scratch = |scene: &SceneGraph<usize>, id: ObjectId| -> Mat4 {
            let mut chain = Vec::new();
            let mut cursor = Some(id);
            while let Some(current) = cursor {
                chain.push(*scene.local(current).expect("live"));
                cursor = scene.parent(current);
            }
            chain
                .iter()
                .rev()
                .fold(Mat4::IDENTITY, |world, local| world * local.to_matrix())
        };
        for step in 0..3000_usize {
            let live: Vec<ObjectId> = ids
                .iter()
                .copied()
                .filter(|id| scene.contains(*id))
                .collect();
            let pick = |n: usize| live[n % live.len().max(1)];
            match next(6) {
                0 | 1 => {
                    let local = at(
                        next(9) as f32 - 4.0,
                        next(9) as f32 - 4.0,
                        next(9) as f32 - 4.0,
                    );
                    let id = if live.is_empty() || next(4) == 0 {
                        scene.add(step, local)
                    } else {
                        scene.add_child(pick(next(1000)), step, local)
                    };
                    ids.push(id.expect("room"));
                }
                2 if !live.is_empty() => {
                    let local = at(next(9) as f32 - 4.0, 0.5, next(9) as f32 - 4.0);
                    scene.set_local(pick(next(1000)), local);
                }
                3 if live.len() > 1 => {
                    let (child, parent) = (pick(next(1000)), pick(next(1000)));
                    let _ = scene.set_parent(child, Some(parent)); // cycles are refused
                }
                4 if live.len() > 3 => {
                    scene.remove(pick(next(1000)));
                }
                _ => {}
            }
            if step % 7 == 0 {
                scene.update();
            }
            let live: Vec<ObjectId> = ids
                .iter()
                .copied()
                .filter(|id| scene.contains(*id))
                .collect();
            if let Some(&id) = live.get(next(live.len().max(1))) {
                let cached = scene.world_matrix(id).expect("live");
                assert!(
                    cached.abs_diff_eq(scratch(&scene, id), 1.0e-3),
                    "step {step}: the cache disagrees with a recompute for {id}"
                );
            }
        }
        scene.update();
        let mut seen: HashMap<ObjectId, ()> = HashMap::new();
        for (id, _) in scene.iter() {
            assert!(
                scene
                    .world_matrix(id)
                    .expect("live")
                    .abs_diff_eq(scratch(&scene, id), 1.0e-3)
            );
            assert_eq!(scene.is_dirty(id), Some(false));
            seen.insert(id, ());
        }
        assert_eq!(seen.len(), scene.len());
    }
}
