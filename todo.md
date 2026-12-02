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
- [ ] Stable object IDs instead of list indexes.
  2 Dec 2026: `WorkflowScene` now also exposes its nodes as a `SceneGraph` with stable ids
  (`graph`, `object_id`), and picks through it; `SchemaScene` does the same (both of its pickers are on
  rays). The stress scene is not moved yet, and the viewers still address nodes by index.
  In progress: `ObjectId` (slot + generation) and `ObjectArena<T>` exist and are tested; the stress
  scene, the schema and workflow scenes and the renderer's selection still use list indexes, and move
  over with the scene graph. (1 Dec 2026)
- [x] Scene graph with parent and child transforms; propagate only on change. (1 Dec 2026)
  `SceneGraph<T>`: nodes named by `ObjectId`, local transforms, cached world matrices, `update()` that
  recomputes only what changed. Not used by the viewers yet; they move over in a later M1 step.
- [ ] Quaternions and a matrix type (keep the Euler API as a compatibility layer).
  In progress: `Transform::to_matrix`, `rotation_quat` and `from_matrix` exist and are proven equal to the
  Euler maths; the camera and renderer still use Euler. (1 Dec 2026)
- [ ] Bounding boxes and spheres; ray casting; picking moved onto it.
  Done so far (1 Dec 2026): `Aabb` and `BoundingSphere` (exact box transform, safe sphere transform),
  `Mesh::bounds`, per-node, subtree and scene bounds; `Ray` with box, sphere, triangle and mesh tests
  (back-face culling that agrees with the renderers, mirrored meshes handled), `Camera::pixel_ray`,
  `SceneGraph::raycast`. Left: move the existing picking (stress scene, schema, workflow, renderer) onto
  it. Compared with the old pickers (1 Dec 2026): stress scenes agree on 99.99% of 126,000 samples (the
  rest within 0.05 px of a silhouette); schemas agree exactly. `WorkflowScene::pick` is now on rays (2 Dec
  2026), which fixed it choosing a container instead of the child on top of it (25.6% of picked pixels in
  the isometric view) and made the per-label pick 10x faster. Left: the schema picker (identical, so no
  rush) and the renderer's stress-scene picker. Tests: `crates/forge_reality_engine/tests/pick_equivalence.rs`.
- [ ] Tests: moving a parent keeps child local transforms; picking matches the old screen index.

### M2: A graph-capable engine (12 to 19 days)

- [ ] Connection primitives: lines, curves, arrows as batched geometry.
- [ ] Instanced node rendering and incremental scene updates; split the renderer `lib.rs`.
- [ ] Camera upgrades: projection settings, fly-to, saved views; honour the focus target.

### M3: A richer engine (18 to 30 days)

- [ ] Labels in 3D (decide D2 first).
- [ ] Materials, transparency, level of detail.
- [ ] Hover, box select, move, rotate and scale handles.

### M4: Hardening (8 to 13 days)

- [ ] Typed errors in library crates; input limits on every parser; a versioned scene format.
- [ ] Document every public item, then switch on `missing_docs = "warn"` in `[workspace.lints]`.
- [ ] Property tests, parser fuzzing, golden-image tests, benchmarks that fail CI on regressions.

### M5: GPUI integration (spike 3 to 5 days, then unknown)

- [ ] Spike: how GPUI presents an external texture on Windows, macOS and Linux; document it.
- [ ] Decide D4, then implement the chosen path.

### Last

- [ ] Domain adapters, a shared graph model, layout providers, and moving Forge Super's
  `gpui_flow` users onto it, in stages (see the roadmap).
