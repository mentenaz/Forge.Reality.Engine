// SPDX-License-Identifier: GPL-3.0-or-later
//! How someone rearranged a [`GraphView`], as something to save and apply
//! again: for each changed box, how it was moved, turned and resized from
//! where the layout put it. Boxes are named (table name, workflow node path),
//! so an arrangement outlives small changes to what it was made of.

use std::collections::HashMap;

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::GraphView;
use crate::limits::{self, LimitExceeded, check};

/// The format written by [`Arrangement::to_json`].
pub const ARRANGEMENT_VERSION: u32 = 1;
/// Differences smaller than this are rounding, not changes.
const SLIGHT: f32 = 1.0e-4;

/// The changes a user made to a graph's layout: which boxes were moved, turned or resized, and by
/// how much, so they can be saved and put back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Arrangement {
    version: u32,
    boxes: Vec<BoxChange>,
}

/// One box's changes, measured inside the container that holds it, if any.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct BoxChange {
    id: String,
    #[serde(rename = "move", default)]
    shift: [f32; 3],
    /// Radians round the upright axis.
    #[serde(default)]
    turn: f32,
    /// How many times as large as the layout made it, along each axis.
    #[serde(default = "unchanged")]
    size: [f32; 3],
}

fn unchanged() -> [f32; 3] {
    [1.0; 3]
}

/// Why a saved arrangement could not be read.
#[derive(Debug)]
pub enum ArrangementError {
    /// The text is not JSON of the expected shape.
    Json(serde_json::Error),
    /// Written by a different version of the format.
    Version(u32),
    /// A number that is not finite or is absurdly large.
    Value(String),
    /// More text, or more boxes, than the limits allow.
    TooLarge(LimitExceeded),
}

impl std::fmt::Display for ArrangementError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(error) => write!(formatter, "not an arrangement: {error}"),
            Self::Version(version) => write!(
                formatter,
                "arrangement version {version}, but only {ARRANGEMENT_VERSION} is understood"
            ),
            Self::Value(id) => write!(formatter, "unusable numbers for `{id}`"),
            Self::TooLarge(limit) => limit.fmt(formatter),
        }
    }
}

impl std::error::Error for ArrangementError {}

impl Arrangement {
    /// Whether nothing is changed.
    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }

    /// The arrangement as JSON, ready to save.
    pub fn to_json(&self) -> Result<String, ArrangementError> {
        serde_json::to_string_pretty(self).map_err(ArrangementError::Json)
    }

    /// Reads what [`Arrangement::to_json`] wrote, refusing other versions, oversized input and
    /// numbers that are not usable.
    pub fn parse(text: &str) -> Result<Self, ArrangementError> {
        check(text.len(), limits::MAX_JSON_BYTES, "bytes of arrangement")
            .map_err(ArrangementError::TooLarge)?;
        let arrangement: Self = serde_json::from_str(text).map_err(ArrangementError::Json)?;
        if arrangement.version != ARRANGEMENT_VERSION {
            return Err(ArrangementError::Version(arrangement.version));
        }
        check(arrangement.boxes.len(), limits::MAX_NODES, "arranged boxes")
            .map_err(ArrangementError::TooLarge)?;
        let far = limits::MAX_LAYOUT_COORDINATE as f32;
        for change in &arrangement.boxes {
            let sound = change.shift.iter().all(|value| value.abs() <= far)
                && change.turn.abs() <= far
                && change.size.iter().all(|&value| value > 0.0 && value <= far);
            if !sound {
                return Err(ArrangementError::Value(change.id.clone()));
            }
        }
        Ok(arrangement)
    }
}

/// An angle brought to between minus and plus half a turn.
fn within_half_turn(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

impl GraphView {
    /// How the boxes differ from the layout.
    pub fn arrangement(&self) -> Arrangement {
        let boxes = (0..self.node_count())
            .filter_map(|node| self.change_of(node))
            .collect();
        Arrangement {
            version: ARRANGEMENT_VERSION,
            boxes,
        }
    }

    /// The name a box is saved under.
    fn id(&self, node: usize) -> Option<&str> {
        match self.workflow() {
            Some(workflow) => workflow.nodes.get(node).map(|node| node.path.as_str()),
            None => self.label(node),
        }
    }

    fn change_of(&self, node: usize) -> Option<BoxChange> {
        let now = self.transform(node)?;
        let laid_out = self.laid_out(node)?;
        // Where the box is, and was, inside its container.
        let (mut at, mut was) = (
            Vec3::from(now.translation),
            Vec3::from(laid_out.translation),
        );
        let mut turn = now.rotation[1];
        let mut lifted = now.scale[1] - laid_out.scale[1];
        if let Some(parent) = self.parent(node) {
            let held = self.transform(parent)?;
            let held_was = self.laid_out(parent)?;
            at = Quat::from_rotation_y(-held.rotation[1]) * (at - Vec3::from(held.translation));
            was -= Vec3::from(held_was.translation);
            turn -= held.rotation[1];
            lifted += held.scale[1] - held_was.scale[1];
        }
        // Growing taller lifts a box, and what stands on it: that comes with
        // the size, and is not a move of its own.
        let shift = (at - was - Vec3::Y * lifted).to_array();
        let turn = within_half_turn(turn);
        let size = std::array::from_fn(|axis| now.scale[axis] / laid_out.scale[axis]);
        let changed = shift.iter().any(|value| value.abs() > SLIGHT)
            || turn.abs() > SLIGHT
            || size.iter().any(|value: &f32| (value - 1.0).abs() > SLIGHT);
        changed.then(|| {
            Some(BoxChange {
                id: self.id(node)?.to_owned(),
                shift,
                turn,
                size,
            })
        })?
    }

    /// Puts the boxes as `arrangement` has them, starting from the layout, and
    /// says how many of its boxes are no longer there.
    pub fn arrange(&mut self, arrangement: &Arrangement) -> usize {
        self.restore_layout();
        let mut wanted: HashMap<&str, &BoxChange> = arrangement
            .boxes
            .iter()
            .map(|change| (change.id.as_str(), change))
            .collect();
        // Containers come before what they hold.
        for node in 0..self.node_count() {
            let Some(change) = self.id(node).and_then(|id| wanted.remove(id)) else {
                continue;
            };
            let Some(laid_out) = self.laid_out(node) else {
                continue;
            };
            if change.size != unchanged() {
                let half = std::array::from_fn(|axis| laid_out.scale[axis] * change.size[axis]);
                self.resize_node(node, half);
            }
            let held = self
                .parent(node)
                .and_then(|parent| self.transform(parent))
                .map_or(0.0, |parent| parent.rotation[1]);
            if change.turn != 0.0 {
                self.turn_node(node, held + change.turn);
            }
            let shift = Quat::from_rotation_y(held) * Vec3::from(change.shift);
            self.move_node(node, shift.to_array());
        }
        wanted.len()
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

    fn schema() -> GraphView {
        let json = r#"{"tables":[{"name":"a","columns":[{"name":"id","type":"int"}]},
            {"name":"b","columns":[{"name":"id","type":"int"}]}],"relations":[]}"#;
        GraphView::from_schema(SchemaScene::new(parse_schema(json).expect("schema")))
    }

    fn same(a: &GraphView, b: &GraphView) {
        for node in 0..a.node_count() {
            let (a, b) = (
                a.transform(node).expect("node"),
                b.transform(node).expect("node"),
            );
            let numbers = |t: crate::Transform| [t.translation, t.rotation, t.scale].concat();
            for (x, y) in numbers(a).into_iter().zip(numbers(b)) {
                assert!((x - y).abs() < 1.0e-3, "node {node}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_saved_arrangement_comes_back_the_same() {
        for make in [workflow as fn() -> GraphView, schema] {
            let mut changed = make();
            assert!(changed.arrangement().is_empty());
            // Every box gets a mix, containers and their contents alike.
            for node in 0..changed.node_count() {
                let [x, y, z] = changed.transform(node).expect("node").scale;
                if node % 2 == 0 {
                    changed
                        .resize_node(node, [x * 1.5, y * 2.0, z])
                        .expect("sized");
                }
                if node % 3 == 0 {
                    let yaw = changed.transform(node).expect("node").rotation[1];
                    changed.turn_node(node, yaw + 0.7).expect("turned");
                }
                if node % 4 < 2 {
                    changed.move_node(node, [0.3, 0.1, -0.2]).expect("moved");
                }
            }
            let text = changed.arrangement().to_json().expect("written");
            let mut again = make();
            let gone = again.arrange(&Arrangement::parse(&text).expect("read"));
            assert_eq!(gone, 0);
            same(&changed, &again);
        }
    }

    #[test]
    fn only_changed_boxes_are_saved_and_missing_ones_are_counted() {
        let mut view = schema();
        view.move_node(1, [1.0, 0.0, 0.0]).expect("moved");
        let saved = view.arrangement();
        assert_eq!(saved.boxes.len(), 1);
        assert_eq!(saved.boxes[0].id, "b");
        let renamed = saved
            .to_json()
            .expect("written")
            .replace("\"b\"", "\"gone\"");
        let renamed = Arrangement::parse(&renamed).expect("read");
        let mut other = schema();
        assert_eq!(other.arrange(&renamed), 1);
        assert!(other.arrangement().is_empty());
    }

    #[test]
    fn unusable_files_are_refused() {
        for text in [
            "",
            "{}",
            r#"{"version":2,"boxes":[]}"#,
            r#"{"version":1,"boxes":[{"id":"a","size":[0,1,1]}]}"#,
            r#"{"version":1,"boxes":[{"id":"a","move":[1e30,0,0]}]}"#,
            r#"{"version":1,"boxes":[{"id":"a","turn":1e39}]}"#,
        ] {
            assert!(Arrangement::parse(text).is_err(), "{text}");
        }
        assert!(Arrangement::parse(r#"{"version":1,"boxes":[{"id":"a"}]}"#).is_ok());
    }
}
