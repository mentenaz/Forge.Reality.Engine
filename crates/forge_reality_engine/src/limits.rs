// SPDX-License-Identifier: GPL-3.0-or-later
//! The largest inputs the parsers accept. A file may come from anyone, and
//! one far beyond these sizes would exhaust memory or keep the layout busy
//! for minutes, so it is refused with an error instead. All are well above
//! the sizes the engine is measured with (5,000 tables, 3,000 steps).

/// Bytes of a schema, workflow or workflow layout file.
pub const MAX_JSON_BYTES: usize = 32 * 1024 * 1024;
/// Bytes of an OBJ file.
pub const MAX_OBJ_BYTES: usize = 64 * 1024 * 1024;
/// Bytes of any one name: a table, column, action key or label.
pub const MAX_NAME_BYTES: usize = 1024;
/// Tables in a schema. The layout's time grows with the square of this.
pub const MAX_TABLES: usize = 20_000;
/// Columns in a schema, over all its tables.
pub const MAX_COLUMNS: usize = 500_000;
/// Relations in a schema.
pub const MAX_RELATIONS: usize = 100_000;
/// Nodes in a workflow, branches included, and positions in a layout.
pub const MAX_NODES: usize = 20_000;
/// `runAfter` connections in a workflow.
pub const MAX_EDGES: usize = 100_000;
/// How far from the origin a saved layout position may be.
pub const MAX_LAYOUT_COORDINATE: f64 = 1.0e7;
/// Vertices in an OBJ file.
pub const MAX_OBJ_VERTICES: usize = 1_000_000;
/// Vertex references over all the faces of an OBJ file.
pub const MAX_OBJ_CORNERS: usize = 4_000_000;
/// How far from the origin an OBJ vertex may be.
pub const MAX_OBJ_COORDINATE: f32 = 1.0e12;

/// An input was bigger than one of the limits above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitExceeded {
    /// What there was too much of.
    pub what: &'static str,
    /// The most allowed.
    pub limit: usize,
}

impl std::fmt::Display for LimitExceeded {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "too large: more than {} {}",
            self.limit, self.what
        )
    }
}

impl std::error::Error for LimitExceeded {}

pub(crate) fn check(count: usize, limit: usize, what: &'static str) -> Result<(), LimitExceeded> {
    if count > limit {
        Err(LimitExceeded { what, limit })
    } else {
        Ok(())
    }
}
