# Schema viewer TODO

> **Historical (5 December 2026).** The CPU-painted schema and workflow viewers this file describes
> were removed; `forge-reality-graph-gpui` replaced them. Current work is tracked in `todo.md`.

Goal: a standalone 3D database-schema navigator built on the Forge Reality
Engine (viewer: `examples/gpui_demo/src/schema_viewer.rs`, model:
`crates/forge_reality_engine/src/schema.rs`). Keep it standalone; nothing is
imported into `zed_Source` until these items are done. Database import is
deliberately last. The older engine TODO is in `todo.md`.

## Done

- [x] JSON schema model with validation, grid layout, box meshes, relation
  links and picking in the engine crate.
- [x] GPUI viewer: orbit, zoom, click/`N` selection, column and relation
  inspector, table-name and cardinality labels.
- [x] Fix boxes behind other boxes showing their outlines: paint each table
  as a unit, far to near, and hide labels covered by another table.

## 1. Camera pan and focus (engine change)

The camera only orbits and zooms around the origin, so large schemas cannot
be explored.

- [x] Add a camera `target` and `pan` to the engine `Camera`, with tests.
- [x] Right-drag (or Shift+left-drag) pans in the viewer.
- [x] Focus on a table: `N`, `Enter` and double-click recentre the camera on
  the selected table with a short animation.
- [x] View presets (`F`/`T`/`I`) keep the current target; `R` resets it.
- [ ] Decide whether the WGPU renderer should support `target` (it ignores it
  today, so the GPU/CPU projection parity test only covers a zero target).

## 2. Automatic layout

Positions are derived from the data (no layout file), as in zed_Source today.

- [x] Data-driven automatic layout: deterministic, independent of table
  order, and keeps related tables close together (force-directed).
- [x] Table footprints never overlap (overlap-removal pass, tested).
- [ ] Optional, later: persisted position overrides in a separate layout
  file, only if the derived layout proves insufficient.

## 3. Readable relations

- [x] Anchor links on box edges instead of box centres; add arrowheads.
- [x] Highlight the selected table's related tables and dim the rest.
- [x] Link to specific columns and show them in the inspector (linked
  columns are marked with `->`/`<-` notes).
- [ ] Decide whether labels should fade instead of disappearing when covered.

## 4. Finding things

- [x] Search box that jumps to a node and dims non-matches. Workflow viewer:
  `/` or Ctrl+F; matches label, key, type, path and inputs. Schema viewer:
  matches table name, column name and column type, and shows the matching
  column.
- [x] Schema viewer catch-up: fit-to-window on open (`R` resets, `A` fits
  all), search, and the minimap (shared with the workflow viewer through
  `examples/gpui_demo/src/viewer_common.rs`).
- [ ] Hide or collapse groups of tables.

## 5. Scale check

Measured with `cargo run --release -p forge-reality-engine --example scale_check`
(engine work only; GPUI painting cost is not measured). Generated inputs can be
written with `-- --write <dir>` and opened in the viewers.

- [x] Measure 100-3000 node workflows and 100-1000 table schemas. Findings:
  per-frame projection is cheap (6 ms for 3000 nodes); label occlusion did one
  O(n) pick per label (1.6 s for 3000 labels) and overlap removal was the
  slow part of schema layout (1.1 s for 1000 tables).
- [x] Fixed: picking skips boxes by screen bounds (click at 3000 nodes: 5.6 ms
  to 0.5 ms); a per-frame `ScreenIndex` makes label occlusion fast (all 3000
  labels in 77 ms, realistic ~60 labels about 1 ms); workflow placement at
  3000 nodes 281 ms to 28 ms; schema layout at 1000 tables 1.1 s to 0.37 s.
- [x] Viewers skip off-screen nodes and labels, cap labels per frame, draw
  tiny nodes as one rectangle, and group paint order in one pass.
- [ ] Not measured: GPUI paint time and real frame rate on the 1000-3000 node
  files; check by eye with the generated files.
- [ ] Check layout stability when tables are added or removed (moved from
  item 2).
- [ ] Decide whether the WGPU renderer is needed for very large scenes (it
  would also need text rendering).
- [ ] Revisit box depth sorting if overlapping boxes mis-sort.

## 6. Workflow viewer (read-only first)

Target: `H:\ForgeDemo\TaskChainDemo\.zed\workflows\Order_Processing.flow.json`
plus its `.flow.layout.json` (parent-relative positions keyed by path). Closest
mockups: `docs/Graphics/Designer (2).png` and `Designer (1).png`.

- [x] Engine model (GPUI-free): parse actions, nested containers (Foreach,
  Until, If then/else, Try/catch) and `runAfter` edges with outcomes
  (`crates/forge_reality_engine/src/workflow.rs`, tested against a copy of
  Order Processing in `examples/workflows/`).
- [x] Read the layout file when present; fall back to automatic layout.
- [x] Containers as boxes around their children; node colour by type
  (`examples/gpui_demo/src/workflow_viewer.rs`).
- [x] `Failed` edges in red, `Succeeded` edges in cyan (purple when either),
  with arrowheads.
- [x] Inspector for a node (type, inputs, runs after / runs next); double-click
  a container to zoom in and dim everything outside it (Esc leaves).
- [x] Never write to `.zed` unless explicitly asked (the viewer only reads).
- [x] Minimap: top-down overview with the visible area marked; click to
  jump, drag to slide, scroll to move along the flow (`Minimap` in the engine,
  `Camera::unproject_to_plane` for the view marker).
- [x] Checked the parser against every workflow in
  `TaskChainDemo/.zed/workflows`: Order Processing, `flow-20260929-193523` (6
  nodes) and `flow-20261012-182955` (11 nodes, layout fully matched) load and
  place correctly. `flow-20260923-085356.flow.json` is invalid JSON (a
  trailing comma) and is rejected with a clear error.
- [x] Open any flow in the workflows folder without restarting: pass a
  folder (or a file, which offers its siblings); `[` / `]` switch, `O` opens a
  list. A flow that fails to load keeps the current one open and shows the
  error; at startup a folder skips broken flows.
- [ ] Later: inset subflow view and timeline.
- [ ] On hold: execution status overlay. The only run history found
  (`.forge/history`) is from the legacy Forge and is not relevant; wait for
  the current run-result format.

## Out of scope for this crate

Scenery (islands, cities, waterfalls, planet, brain), VR/hand tracking,
bloom/glass post-processing and photoreal lighting belong in a separate,
later crate. Product features in the mockups (AI copilot, marketplace,
collaboration) are not engine work.

## Known issues

- [x] Fixed: the engine's `Camera::top()` and `Camera::isometric()` presets
  looked from below. They now look down on the scene; the minimum zoom was
  lowered to 0.1 so wide scenes can be framed. The workflow viewer no longer
  has its own cameras. `stress.rs` and `window_viewer.rs` still define
  equivalent views and could use the presets.
- [x] Fixed: workflow edges are painted right after the nearer of their two
  subtrees, so nearer boxes cover them.
- [x] The workflow viewer frames the whole flow on open, on `R` and on `A`.

## 7. Database import (last)

- [ ] Import Supabase/Postgres metadata into the JSON schema format.
- [ ] Read real foreign keys instead of the illustrative relations in
  `examples/schemas/memory.json`.
