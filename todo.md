# Forge Reality Engine TODO

## Completed

- [x] Set up a standalone Rust workspace and a GPUI-independent geometry crate.
- [x] Add camera projection and navigation, mesh and transform types, and cube
  and pyramid geometry.
- [x] Build the GPUI demo with face fills, visible-edge outlines, view presets,
  camera controls, and an optional grid.
- [x] Add a deterministic shared stress-scene generator for 25, 100, and 400
  objects; use it in both the GPUI demo and WGPU viewer.
- [x] Add a separate WGPU renderer with a depth buffer and an offscreen PPM
  example.
- [x] Add a standalone interactive WGPU window viewer with workload switching,
  orbit, zoom, view presets, and frame metrics.
- [x] Cache transformed scene geometry on workload changes, move camera
  projection into the vertex shader, and reuse the surface depth target until
  the window size changes.
- [x] Add bounded offscreen and window-surface benchmarks with smoke, quick,
  and standard runs; report CPU, GPU (when supported), and frame timings
  separately.
- [x] Run renderer and engine tests, example checks, formatting, the offscreen
  render, and smoke/quick/standard window-surface benchmarks.

## Completed

- [x] Add tests comparing GPU camera projection with the engine's CPU
  projection across camera presets and viewport sizes.
- [x] Add WGPU viewer object selection: map a click to the nearest visible
  object and highlight the selected shape.
- [x] Show the selected-object index and rendering telemetry in the window
  title.
- [x] Add a dedicated on-screen inspector panel showing selected-object
  transform and mesh details; keep picking outside the panel.
- [x] Name stress-scene objects by shape and grid position, and cycle
  selection with the keyboard without clicking geometry.
- [x] Add a depth-tested gold outline around the selected object's edges.
- [x] Add flat directional lighting and near/far camera-space clipping to the
  WGPU renderer.
- [x] Load and normalize an external Wavefront OBJ mesh in the WGPU viewer.
- [x] Add focused tests for picking, including overlapping objects and clicks
  outside the scene, empty scenes, invalid coordinates, and zero-sized
  viewports.

## Later

- [x] Add a GPUI-hosted WGPU preview using the existing pinned GPUI dependency,
  with offscreen readback presentation and optional normalized OBJ loading.
- [x] Revisit renderer benchmarks with bounded smoke, quick, and standard
  window-surface runs on an NVIDIA GeForce GTX 680. GPU timestamp runs force a
  GPU wait, so their frame intervals are diagnostic rather than normal
  interactive pacing.

## Roadmap: toward a production engine

Not urgent, done slowly, one item at a time. The full write-up (current state, gaps, decisions,
risks, performance budgets, how to work through it) is in [docs/ROADMAP.md](docs/ROADMAP.md).
Workflow and database adapters, and replacing `gpui_flow` in Forge Super, come last.

Effort is in focused working days for one developer. Tick an item here when it is merged.

### M0: Foundations (1 to 2 days)

- [x] CI: fmt, clippy with warnings denied, tests on Windows and Linux, docs, `cargo deny`. (1 Dec 2026)
- [x] `rust-toolchain.toml`, `rustfmt.toml`, `[workspace.lints]` inherited by every crate. (1 Dec 2026)
- [x] `deny.toml` (GPL-compatible licences, advisories, allowed git sources for `wgpu` and GPUI). (1 Dec 2026)
- [x] `CHANGELOG.md`, `SECURITY.md`, a versioning note. (1 Dec 2026)
- [ ] `missing_docs = "warn"` on library crates. Moved to M4: about 210 public items have no
  doc comment, and warnings are errors in CI. The lint is in `[workspace.lints]`, commented out.
- [x] Decide how CI runs the GPU tests: no test needs a GPU or a window, so every test runs on
  every runner; GPU and window examples are compiled but never run. (1 Dec 2026)

### M1: Scene foundation (5 to 8 days)

- [x] Decide D1: own math types or a library (before any code). Decided `glam`. (1 Dec 2026)
- [x] Stable object IDs instead of list indexes. (3 Dec 2026)
  The workflow, schema and stress scenes expose `SceneGraph`s with stable ids and pick through them; the
  viewers hold their selection (and the workflow viewer its zoomed container and menu target) as ids.
  Per-frame arrays are still indexed, and ids are not kept across reloading a file.
- [x] Scene graph with parent and child transforms; propagate only on change. (1 Dec 2026)
  `SceneGraph<T>`: nodes named by `ObjectId`, local transforms, cached world matrices, `update()` that
  recomputes only what changed. The workflow viewer moves nodes through it, and the scenes pick through it.
- [x] Quaternions and a matrix type (keep the Euler API as a compatibility layer). (3 Dec 2026)
  `Camera::rotation` and `view_matrix`; the camera, `Transform` and both WGPU shaders rotate with
  quaternions. `yaw`, `pitch`, `roll` and the `Transform` Euler angles stay as the public interface.
- [x] Bounding boxes and spheres; ray casting; picking moved onto it. (2 Dec 2026)
  Schema, workflow and stress-scene picking are on rays; the old screen-space triangle picker is gone.
  `ScreenIndex` remains only as a quick first filter for label picking, and connection picking
  (`pick_edge`) is still measured in screen pixels. Moving the workflow picker fixed it choosing a
  container instead of the child on top of it.
- [x] Tests: moving a parent keeps child local transforms; picking matches the old screen index. (1 Dec 2026)

### M2: A graph-capable engine (12 to 19 days)

- [x] Connection primitives: lines, curves, arrows as batched geometry. (4 Dec 2026)
  `ConnectionBatch` in the engine; the WGPU renderer draws it in one call (`set_connections`), hidden by
  nearer objects, with the selected one in gold on top. `C` in the window viewer shows it; the
  `connections` example checks the pixels and times it (GTX 680, 1280x800: 20,000 connections add about
  1.2 ms of GPU time; building them takes 22 ms on the CPU). Left for later: lines wider than one pixel,
  picking them in 3D, and the GPUI viewers still paint their own.
- [x] Instanced node rendering and incremental scene updates; split the renderer `lib.rs`. (4 Dec 2026)
  Equal meshes are stored once and drawn in one call; `set_object_transform` updates one object (about
  0.02 ms against 16 to 21 ms to rebuild 10,000 on a GTX 680, per the `instancing` example). Left: adding or
  removing objects still rebuilds, connections are rebuilt whole, and the GPUI viewers do not use this
  renderer.
- [x] Camera upgrades: projection settings, fly-to, saved views; honour the focus target. (4 Dec 2026)
  `Projection` and `CameraFlight` in the engine; the WGPU renderer follows the target and takes near and
  far from the camera. Saved views live in the window viewer only and are not written to disk; the GPUI
  viewers keep their own easing and the default projection.
- [x] Done when: a few thousand nodes and their connections render smoothly and can be selected and
  moved, measured against the budgets. (4 Dec 2026) Table in `docs/ROADMAP.md`; the closing
  `graph_viewer --measure` run on a GTX 680 had no late frames with vsync. Earlier runs sometimes did,
  cause not established.

### Graph viewer: catching up with the GPUI viewers (before M3)

- [x] Search. (4 Dec 2026)
- [x] Scrolling inspector. (4 Dec 2026) With it: no box edges on boxes only a few pixels wide.
- [x] Minimap. (4 Dec 2026) Boxes only; it does not draw connections.
- [x] Right-click menu. (4 Dec 2026) Unlike the workflow viewer, zooming into a container does not dim
  the rest.
- [x] Smoother edges, and solid arrowheads. (4 Dec 2026)
- [ ] Smoother text (still the 8 pixel font).

### M5 spike: the renderer inside GPUI

- [x] Find out what GPUI allows and measure it. (4 Dec 2026) `docs/GPUI_INTEGRATION.md`;
  `forge-reality-graph-gpui` shows a schema or workflow in a GPUI window.
- [x] Fix the frame leak in `forge-reality-wgpu-gpui` found on the way. (4 Dec 2026)
- [ ] Decide D4 (recommended: keep readback).
- [x] Search, minimap, right-click menu, inspector, panning, moving boxes and flights in the GPUI
  program, with GPUI's own panels and text. (4 Dec 2026) Waiting for a hands-on check.
- [x] Late frames when maximized: the map is drawn as a cached image. (4 Dec 2026)
- [ ] Share `GraphState` with the standalone `graph_viewer`, or retire that example.

### GPUI graph program: gaps against the original viewers

- [x] Column links in the schema inspector and cardinalities on the selected table's lines. (4 Dec 2026)
- [x] Script and request body files in the inspector. (4 Dec 2026)
- [x] Undo moves with Shift+Backspace. (4 Dec 2026)
- [x] Switching between the workflows of a folder (`[`, `]`, `O`). (5 Dec 2026)
- [x] Bug fixed: without a layout file, containers spilled over their neighbours (8 pairs in Order
  Processing, 2,364 in the 3,000-node test flow). (5 Dec 2026)
- [ ] A layout file that places only some nodes: the others are still placed automatically and may land
  on the placed ones.
- [x] Left-to-right layout (`FORGE_FLOW_DIRECTION=right`). (5 Dec 2026)
- [x] Dimming around a container zoomed into, around a selection and around search results.
  (5 Dec 2026)
- [x] Keys as in the originals; `G`, PageUp and PageDown are extra. (5 Dec 2026)
- [x] A hands-on comparison, then the original viewers retired. (5 Dec 2026)
- [ ] Relations between the same two tables draw on top of each other.

### M3: A richer engine (18 to 30 days)

- [ ] Labels in 3D (decide D2 first).
- [ ] Materials, transparency, level of detail.
- [ ] Hover, box select, move, rotate and scale handles.

### M4: Hardening (8 to 13 days)

- [ ] Typed errors in library crates; input limits on every parser; a versioned scene format.
- [ ] Document every public item, then switch on `missing_docs = "warn"` in `[workspace.lints]`.
- [ ] Property tests, parser fuzzing, golden-image tests, benchmarks that fail CI on regressions.

### M5: GPUI integration (spike 3 to 5 days, then unknown)

- [x] Spike: how GPUI presents an external texture on Windows, macOS and Linux; document it.
  (4 Dec 2026, from the sources; `docs/GPUI_INTEGRATION.md`)
- [ ] Decide D4, then implement the chosen path.

### Last

- [ ] Domain adapters, a shared graph model, layout providers, and moving Forge Super's
  `gpui_flow` users onto it, in stages (see the roadmap).
