# Roadmap: from prototype to a production engine

Status: **proposal, written 30 November 2026.** Not urgent. This is a slow-paced, long-running
effort: one small item at a time, each one tested and usable before the next begins.

Workflow and database visualisation (the adapters, the Designer and schema views, replacing
`gpui_flow` in Forge Super) are deliberately **last**. This document is about the engine itself.

## 1. Where the engine is today

Facts below were read from the code and `docs/ENGINE_CONTEXT.md` on 30 November 2026. Nothing
here was measured by building.

**Core crate (`forge_reality_engine`, no GPUI or WGPU dependency, only `serde` and `serde_json`)**

- `Camera`: yaw, pitch, roll, zoom and an orbit `target`. Presets (front, top, isometric), orbit,
  zoom, pan, fit to points, animated move of the target, unproject to a plane.
- `Transform`: translation, Euler rotation, scale. `Mesh`: vertices and polygon faces with a colour
  per face, checked on construction. Built-in cube and pyramid. Wavefront OBJ import (positions and
  faces only).
- CPU projection with depth-sorted faces and outlines of front-facing faces only. A minimap, a
  screen-space index used for picking, and a deterministic 25/100/400-object stress scene.
- Workflow and database parsers and scene builders (`workflow.rs`, `schema.rs`, about 2,400 lines).
  These are domain code and are out of scope for this roadmap until the end.

**WGPU renderer (`forge_reality_renderer_wgpu`)**

- Depth-buffered triangle rendering, flat directional lighting, near and far clipping, a depth-tested
  selection outline, an on-screen inspector panel (8x8 bitmap font), offscreen RGBA output and
  window-surface output, bounded benchmarks.
- A GPUI preview exists in `examples/gpui_demo`, which reads each frame back to the CPU. It is not
  zero-copy.

**Quality baseline**

- 99 tests (71 engine, 15 renderer, 13 demo). No `unsafe` and no `unwrap()`.
- No CI, no pinned toolchain, no lint policy, no `cargo-deny`, no CHANGELOG or security policy.
- 43 of 106 public items in the core crate have doc comments. Errors are mostly `anyhow`.
- The parsers have no input size limits.
- GPUI is pinned to a Forge Super commit; `wgpu` is pinned to a git revision that is the same one
  Forge Super uses.

## 2. What is missing

| Layer | Missing |
|---|---|
| Scene model | No scene graph (parent and child transforms). No stable object IDs: selection is an index. A scene is a list of `(mesh, transform)` pairs and any change rebuilds it. No bounding volumes, no spatial index. |
| Math | Euler angles only (no quaternions, no smooth rotation blending). No matrix type; points are `[f32; 3]`. |
| Camera | The GPU renderer ignores the camera's focus target. No free navigation, no animated transitions, no saved views, no explicit projection or field-of-view settings. |
| Geometry | Only cube, pyramid and OBJ. No sphere, cylinder or plane. **No line, curve or arrow primitives, which a graph needs for connections.** No text in 3D. |
| Rendering | Flat colour per face: no materials or smooth shading. No instancing, no level of detail, no culling against the view frustum (only near and far clipping). Transparency and anti-aliasing: not confirmed either way. |
| Interaction | Picking works on screen position per object, with no ray casting. No box select, no hover, no move, rotate or scale handles. |
| Integration | The picture reaches GPUI through a CPU readback. On Windows GPUI draws with DirectX and on macOS with Metal; only Linux and the web use `wgpu`, so sharing the host's GPU device is not available there. |
| Formats | OBJ positions and faces only. No scene save or load. No normals or materials. |
| Quality | See "Quality baseline" above. |

## 3. Principles

1. **The core stays independent.** `forge_reality_engine` must not depend on GPUI, WGPU or Forge
   Super. This is also the rule in `AGENTS.md`.
2. **One item at a time.** Each item gets a branch, tests first, a working demo at the end, and a
   CHANGELOG line. Do not start the next until the current one is merged.
3. **Keep the working prototype working.** The existing demo, viewers and benchmarks are the
   regression harness. Do not remove them before the replacement passes the same checks.
4. **Small steps, measured.** Validate behaviour and platform support before adding advanced
   features (the existing advice in `ENGINE_CONTEXT.md`).
5. **No speculative dependencies.** A new dependency needs a written reason in the item that adds it.
6. **Re-estimate at every milestone.** The estimates below are rough and get firmer as items land.
7. **Parked is allowed.** An item can wait. Nothing here is on a deadline.

## 4. Milestones

Effort is in focused working days for one developer, tests included. Calendar time is much longer
at a slow pace. "Risk" is the chance that the estimate is badly wrong.

### M0: Foundations (1 to 2 days, low risk)

Make the project safe to change. Do this first.

- [x] CI workflow: `cargo fmt --check`, `cargo clippy --workspace --all-targets` with warnings denied,
  tests on Windows and Linux, `cargo doc`, `cargo deny check`.
- [x] `rust-toolchain.toml`, `rustfmt.toml`, and a `[workspace.lints]` policy inherited by every crate.
- [x] `deny.toml` (licences compatible with GPL-3.0-or-later, advisories, duplicate versions, the git
  sources for `wgpu` and GPUI explicitly allowed).
- [x] `CHANGELOG.md`, `SECURITY.md` and a short versioning note.
- [x] `#![warn(missing_docs)]` on the library crates. Moved to M4 (1 Dec 2026) and done there on
  29 Dec 2026.
- [x] GPU tests: no test needs a GPU or a window, so all tests run on every runner; GPU and window
  examples are compiled but not run (decided 1 Dec 2026).

Done when: every push runs the checks and they pass; the lint policy is in force.

**Status (1 Dec 2026):** done except `missing_docs`, which moved to M4 (done 29 Dec 2026). CI is green on Windows
and Linux; `cargo deny check` passes (five "unmaintained" notices for GPUI's transitive crates are
ignored in `deny.toml`, with reasons).

### M1: Scene foundation (5 to 8 days, low to medium risk)

The base everything else sits on. All in the core crate, testable without a GPU.

- [x] **Decision D1** (below): own math types or a library, made once, before any code.
- [x] Stable object IDs, so selection and updates stop depending on list order.
  Done 3 Dec 2026: the scenes' graphs name objects by `ObjectId` and the viewers hold their selections
  that way. Per-frame arrays are still indexed; ids are not kept across reloading a file.
- [x] Scene graph: parent and child transforms, with local and world transforms and propagation only
  when something changed.
  Done 1 Dec 2026: `SceneGraph<T>` (nodes are `ObjectId`s; reparenting cannot make a cycle; `update()`
  recomputes only changed subtrees and reports how many). The workflow viewer moves nodes through it, and the scenes pick through it.
- [x] Quaternion rotation (keep the Euler API as a compatibility layer) and a matrix type.
  Done 3 Dec 2026: the camera, `Transform` and both WGPU shaders rotate with quaternions
  (`Camera::rotation`, `view_matrix`); the Euler fields remain the public interface.
- [x] Bounding boxes and spheres per object and for the whole scene.
  Bounding volumes done 1 Dec 2026 (`Aabb`, `BoundingSphere`, `Mesh::bounds`, per-node, subtree and
  scene bounds on `SceneGraph`).
- [x] Ray casting against those bounds and against meshes; picking moves onto it.
  Done 2 Dec 2026: schema, workflow and stress-scene picking are on rays. Before each move the old
  picker was compared with rays: schemas agreed exactly; stress scenes agreed except within 0.05 px of
  silhouettes; the workflow picker was wrong (a container instead of the child on top of it for 25.6%
  of picked pixels in the isometric view). `ScreenIndex` remains as a first filter for label picking.
- [x] Tests that matter: moving a parent leaves child local transforms unchanged and updates world
  transforms; picking agrees with the old screen-space index on the existing stress scenes.
  Done 1 Dec 2026 for the stress scenes: ray picking agrees with the old screen-space picker on
  99.99% of 126,000 samples, and every difference vanishes within 0.05 px (the old picker reaches a
  hair past silhouettes). The schema and workflow pickers are compared in `pick_equivalence.rs` (see the ray casting item).

Done when: the existing demos work unchanged on the new model, and the old screen index is either
removed or proven equal.

**Status (3 Dec 2026): done.** Ray picking was proven against the old pickers before replacing them
(`ScreenIndex` remains as a first filter for labels), and the demos were signed off by the user.
Connection picking is still measured in screen pixels.

### M2: A graph-capable engine (about 12 to 19 days, medium risk)

- [x] **Connection primitives**: lines, curves and arrows as batched geometry (4 to 6 days).
  Done 4 Dec 2026: geometry in the engine (`ConnectionBatch`), drawn by the WGPU renderer in one call
  with depth testing and a highlight. On a GTX 680 at 1280x800, 20,000 connections (200,000 segments)
  add about 1.2 ms to the GPU pass; building them takes about 22 ms and uploading 5 ms, so they should
  not be rebuilt every frame. Lines are one pixel wide, cannot yet be picked in 3D, and the GPUI viewers
  do not use them.
- [x] **Instanced node rendering and incremental scene updates**, and split the 1,900-line renderer
  `lib.rs` into modules (5 to 8 days). Moving one node must not rebuild the scene.
  Done 4 Dec 2026. On a GTX 680 at 1280x800 with 10,000 objects sharing 10 meshes, moving one object
  takes about 0.02 ms against 16 to 21 ms for a rebuild, and the GPU pass is about 0.4 ms. Adding or removing
  objects still rebuilds, connections are rebuilt whole, and the GPUI viewers do not use this renderer.
- [x] **Camera upgrades**: projection settings, near and far control, smooth fly-to, saved views; the
  renderer honours the focus target (3 to 5 days).
  Done 4 Dec 2026 (`Projection`, `CameraFlight`). A 400-unit scene fits and renders on a GTX 680. Saved
  views are not persisted, and the GPUI viewers have not adopted the new projection or flights.

Done when: a few thousand nodes and their connections render smoothly and can be selected and moved,
measured and recorded against the performance budgets in section 6.

**Status (4 Dec 2026): done.** `graph_viewer` (a WGPU renderer
example, removed 5 Dec 2026 once `forge-reality-graph-gpui` had replaced it) shows schemas and workflows, selects nodes and connections and moves nodes in place; moving
in place was verified to draw the same pixels as a rebuild. With `--measure`, on a GTX 680 in a
1280x800 window, each frame orbiting and moving one node:

| Workload (nodes / connections) | CPU per frame, not waiting | GPU pass | Click |
|---|---|---|---|
| Small (100 / 200) | 0.7 ms | 0.04 ms | 0.05 ms |
| Medium (1,000 / 2,000) | 0.7 ms | 0.17 ms | 0.5 ms |
| Large (5,000 / 10,000) | 0.7 ms | 0.8 ms | 2.3 ms |
| Order Processing x97 (3,007 / 1,912) | 0.7 ms | 0.13 ms | 0.5 ms |

Those were taken before names, box edges and wide lines. With them: 1.7 ms of CPU per frame for the
3,007-node workflow and 2.4 ms for the 5,000-table schema (mostly placing names, about 1 ms), still far
inside 16.7 ms. Moving a node took 0.007 to 0.07 ms (median), and loading the 5,000-table schema about
1 s, nearly all of it layout. The budget workloads are generated schemas with extra random relations.

**With vsync:** in the closing run by the user (3,007-node workflow, GTX 680, 1280x800 window, with
names, box edges and wide lines) every frame was on time both standing still and orbiting while moving
a node: 0 of 240 over 17.5 ms, mean 16.67 ms, p99 17.0 ms. Some earlier runs had about 40% of frames
late, including a 31-node file with nothing changing and the previous day's build; it recurred while the
minimap was added, equally with and without it. The uneven runs were all launched by the automated
session, whose processes Windows lists under Remote Desktop (`RDP-Tcp#0`), which is the likely but
unproven cause. Treat it as something about the session rather than the drawing load, and recheck if it
returns for a person at the screen.

Not covered: other GPUs, larger windows, smoothing of edges (no multisampling).

### M3: A richer engine (about 18 to 30 days, medium to high risk)

- [x] **Labels in 3D**: not built. Decision D2, 30 Dec 2026: names stay GPUI text over the picture,
  and a box with another in front of it goes without. Names drawn by the renderer would be needed
  only to show them without GPUI.
- [x] **Materials and transparency** (split from level of detail on 29 Dec 2026).
  Done 29 Dec 2026 in the engine (`Material`), the WGPU renderer and the window viewer. Transparent
  objects are ordered by their centres, so ones that intersect or contain each other can be drawn in
  the wrong order. The GPUI viewers do not set materials.
- [ ] **Level of detail.** Not started; worth doing when a scene is measured to need it.
  Measured 30 Dec 2026 on a GTX 1050 Ti: no current scene needs it.
  - `forge-reality-graph-gpui`, maximised (1920x1009), turning the view: a 5000-table schema and a
    3007-node workflow both had a median frame of 16.7 ms (60 frames a second), of which rendering
    and reading back took 7.3 and 6.2 ms. Their boxes are cubes, so there is nothing simpler to
    draw instead. The mean frame was 17.4 and 18.2 ms, so some refreshes were missed; the machine
    was short of memory at the time, which may be why.
  - Measured again the same day, three runs of each: mean 16.7 to 16.9 ms. 41 to 52 of 240 frames
    were over 17.5 ms, but only 0 to 3 were 25 ms or more, a missed refresh. The rest was jitter
    in when frames were noted, often with an early frame beside it. `--measure` now counts a frame
    as late from 25 ms.
  - GPU time alone for the same two scenes, offscreen at 1600x900: 0.6 to 2.3 ms.
  - It would help with many detailed meshes. GPU time, offscreen at 1600x900, spheres with outlines:

    | Spheres | 4096 triangles each | 192 triangles each |
    |---|---|---|
    | 400 | 6.1 ms | 0.4 ms |
    | 2000 | 20.1 ms | 1.6 ms |

    No viewer builds such a scene today.
- [x] **Interaction**: hover, box select, move, rotate and scale handles (6 to 10 days).
  Hover and box select done 26 Dec 2026 in `forge-reality-graph-gpui`, with moving several boxes
  together. Connection hover done 27 Dec 2026. Handles done 29 Dec 2026, for one selected box;
  turning is round the upright axis only.

### M4: Hardening (about 8 to 13 days, low to medium risk)

- [x] Typed errors in the library crates (keep `anyhow` for examples and binaries).
  Done 26 Dec 2026: the engine had its own error types; the renderer now returns `RenderError`.
- [x] Input limits on every parser (file size, nesting depth, node and edge counts), a versioned
  scene format with migration, and no panics in library code.
  Input limits done 26 Dec 2026 (`limits`, `tests/hostile_input.rs`; nesting depth is the 128 levels
  `serde_json` allows). Damaged files were tested for panics, which is not a proof that library code
  has none. The versioned scene format done 29 Dec 2026 (`SceneFile`: version 1, with an upgrade step
  per later version; `window_viewer --scene`, and `S` to save). It covers meshes, nested objects,
  connections and the camera; the schema and workflow viewers keep their own arrangement files.
- [x] Documentation of every public item, then switch on `missing_docs` in `[workspace.lints]`.
  Done 29 Dec 2026, for every crate in the workspace.
- [x] Property tests for transforms and projection, fuzzing for the parsers, golden-image tests for
  the renderer, determinism tests for layouts, benchmarks that fail CI on regressions.
  Golden images done 26 Dec 2026 (`tests/golden.rs`, Windows only; the window path and the inspector
  panel are not covered). Layout determinism tests done 27 Dec 2026
  (`tests/layout_determinism.rs`). Property tests and
  parser fuzzing done 27 Dec 2026 (`proptest`, in CI; not coverage-guided). Speed checks that fail
  CI done 29 Dec 2026 (`.github/speed.sh`: engine CPU work, old code against new on one runner,
  fails above 1.5 times; drawing on the GPU is not timed). With that, every part is done.

### M5: GPUI integration (unknown, high risk)

Start with a **spike of 3 to 5 days** after M1 to learn what is actually possible, then decide.

**Spike done 4 December 2026: see `GPUI_INTEGRATION.md`.** It recommends keeping readback (D4), which
holds 60 fps inside GPUI up to a maximized 1080p window on a GTX 680.
**D4 decided 5 Dec 2026: keep readback.**

- [x] Find out how GPUI presents an external texture on each platform, and what `wgpu` backend and
  version each platform uses. Document the answer. (Read from the sources; only Windows was run.)
- [x] Decide: keep readback (acceptable for small scenes), draw through GPUI's own painting, or
  interop with DirectX and Metal. Decision D4: keep readback (5 Dec 2026).
- [x] Implement the chosen path: it is what `forge-reality-graph-gpui` already does.

### Last: domain adapters (not estimated here)

Workflow and database adapters, a shared graph model, layout providers, and moving Forge Super's
`gpui_flow` users onto it. These come after the engine is solid. The staged approach discussed on
30 November 2026: a GPUI-free graph core first, then one feature at a time, with the 3D view as an
optional extra.

## 5. Totals

| Scope | Focused days |
|---|---|
| Production-quality core (M0, M1, parts of M2 and M4) | about 23 to 37 |
| Graph-capable engine (M2 added) | add 12 to 19 |
| Richer engine (M3 added) | add 18 to 30 |
| Hardening (M4 in full) | add 8 to 13 |
| GPUI integration (M5) | unknown; spike first |

At a slow pace this is months, not weeks. The estimates are only a way to compare items and to notice
when one is running far over.

## 6. Performance budgets (targets to measure, not current results)

| Workload | Target |
|---|---|
| Small | 100 nodes, 200 connections |
| Medium | 1,000 nodes, 2,000 connections |
| Large | 5,000 nodes, 10,000 connections (a stress test, not a minimum) |
| Frame rate | 60 frames per second |
| Dragging a node | No full scene rebuild |
| Camera movement | No per-frame work that scales with unchanged geometry |

The existing stress scenes (25, 100 and 400 objects) and benchmarks are the starting point. The
renderer's CPU timings are directional only (see `ENGINE_CONTEXT.md`).

## 7. Decisions to make

| # | Decision | When | Notes |
|---|---|---|---|
| D1 | Math: keep own `[f32; 3]` helpers, or adopt a library such as `glam` | Start of M1 | **Decided 1 Dec 2026: `glam` (0.34).** Re-exported as `forge_reality_engine::glam` so every user shares one version. Why: quaternions and matrices are easy to get subtly wrong, and `glam` is the common, well-tested choice (MIT OR Apache-2.0, passes `cargo deny`). Public data (`Transform` fields, `Mesh` vertices) keeps `[f32; 3]` arrays for now; conversion happens at the edge, so existing code and the Euler API keep working. |
| D2 | Text in 3D: an existing text-rendering library, or an own glyph or signed-distance atlas | Before M3 text | **Decided 30 Dec 2026: neither.** Names stay GPUI text over the picture. |
| D3 | Licence of new crates. Today the workspace is GPL-3.0-or-later; Forge Super's vendored `gpui_flow` is MIT | Before moving any code between them | **Decided 30 Dec 2026: stay GPL-3.0-or-later**, new crates too. The project stays open source, and whoever distributes something built on it shares their source. Forge Super's Apache-licensed panels may use it, but what is distributed together is then under the GPL. |
| D4 | GPUI integration path | After the M5 spike | **Decided 5 Dec 2026: keep readback.** It holds 60 fps at the sizes measured and needs nothing unsafe or platform-specific. Revisit for windows of 2560x1440 or more, several 3D views at once, or if power use matters. |
| D5 | Where a future graph core lives: this repository or Forge Super | Before the domain stage | **Decided 30 Dec 2026: this repository**, as a standalone app and libraries that Forge Super takes in its `Cargo.toml`. The view is `forge-reality-viewer`. |
| D6 | The `wgpu` pin | Ongoing | A Git revision. Forge Super's GPUI uses the released `wgpu` 31, which a Windows build leaves out, so only Linux and macOS would build two. |

## 8. Risks

- **Text rendering** often takes longer than expected.
- **GPU integration on Windows** may force a design change.
- **Performance targets** depend on instancing and on hardware not yet measured.
- **Dependency drift**: GPUI and `wgpu` are git pins. Bumping the GPUI pin needs a rebuild and a look
  at the demos each time (the pin was last moved to Forge Super `63894e4e66` on 30 November 2026).
- **Scope creep**: a nicer renderer is tempting. M1 and M2 matter more than any visual effect.

## 9. How to work through this slowly

1. Pick the next unchecked item in order. Skip nothing in M0.
2. Make a branch named after the item. Write the tests first where that is possible.
3. Keep the demo and the benchmarks working. Note any change in their results in the CHANGELOG.
4. Merge the item, tick it here and in `todo.md`, and note the date.
5. At the end of each milestone, re-read this document and update the estimates and decisions.
6. If an item is blocked or loses priority, write why under it and move on.
