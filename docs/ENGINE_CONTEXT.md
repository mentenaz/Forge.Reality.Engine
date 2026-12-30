# Engine context

## Purpose

Forge Reality Engine is a standalone Rust project intended to explore 3D
workflow visualization outside Mentenaz Forge Super. Its first milestone is
a small interactive cube prototype; it is not yet a general-purpose 3D
engine.

## Current structure

- `crates/forge_reality_engine` contains GPUI-independent geometry code.
- `crates/forge_reality_generator` writes large workflow and schema test inputs
  (see `forge-reality-generate --help` in its source); it depends only on the engine.
- `crates/forge_reality_viewer` is the GPUI view of schemas and workflows, as a
  library that another application can show.
- `examples/gpui_demo` is the desktop demo and depends on both the engine
  crate and GPUI.
- The engine's `Camera` stores yaw, pitch, roll, and zoom, provides front,
  top, and isometric presets, and projects world points into 2D screen space. It also has a `target` point it
  orbits around, with `pan_pixels` and `move_target_toward` for panning and
  animated focus. The WGPU renderer ignores `target` (parity tests use a zero
  target).
- `build_stress_scene` in the engine crate creates the shared, deterministic
  25/100/400-object workloads used by both the GPUI stress example and WGPU
  viewer/benchmark. Keep these workloads shared so renderer inputs match.
- `Mesh` stores vertices and polygon faces; `Transform` stores per-object
  translation, Euler rotation, and scale. Mesh construction validates face
  indices and requires at least three vertices per face. Face vertices must
  be ordered counterclockwise when viewed from outside the mesh.
- `Mesh::project` applies the object transform and camera, then returns
  projected vertices, depth-sorted faces, and deduplicated edges belonging to
  front-facing faces. This omits back-side outlines that previously crossed
  the filled surfaces.
- The GPUI demo renders a cube and pyramid through the same mesh path. It
  paints projected faces, outlines, and an optional ground grid through
  GPUI's canvas/path APIs. Geometry projection is CPU-side; there is no
  custom `wgpu` pipeline in this demo.
- `crates/forge_reality_renderer_wgpu` is a separate offscreen renderer. It
  transforms and triangulates mesh faces on the CPU, rasterizes them with a
  WGPU color target and `Depth32Float` depth buffer, then reads RGBA pixels
  back to the CPU. `examples/render_scene.rs` writes a PPM image. The
  `forge-reality-wgpu-gpui` binary in `examples/gpui_demo` hosts this renderer
  in a GPUI window with view, rotation, zoom, and pause controls. It renders
  offscreen and copies pixels through CPU memory into a GPUI image; this is
  not zero-copy texture sharing. The binary accepts `--obj <file.obj>` to
  asynchronously load and normalize a Wavefront OBJ instead of the default
  scene. The preview supports Space to pause, Left/Right to rotate, Up/Down to
  adjust rotation speed, F/T/I for view presets, and R to reset the view and
  speed; toolbar buttons expose the same actions plus zoom.
- `examples/window_viewer.rs` presents the WGPU renderer in its own window
  and reproduces the GPUI stress scene's 25/100/400-shape workloads. It
  transforms each workload into world-space vertices once, caches its vertex
  buffer, updates camera projection through a uniform, and reuses the depth
  target until the surface size changes. Click picking projects scene
  triangles and chooses the nearest visible hit; the selected object is
  highlighted, with its transform and mesh counts shown in a right-side
  on-screen inspector. Stress-scene object names identify shape type and grid
  position; the viewer's arrow keys cycle selection and Backspace clears it.
  Picking ignores the inspector region. The renderer applies flat directional
  lighting, near/far camera clipping, and depth-tested edge outlines for the
  selected mesh. `--obj <path>` loads a single Wavefront OBJ mesh; OBJ normals
  and materials are ignored, and polygon faces are triangulated as a fan.
  Camera projection parity with the engine is covered across presets and
  viewport sizes. Normal viewing reports CPU render-and-submit time and frame
  cadence. Its bounded `--benchmark smoke`,
  `--benchmark quick`, and `--benchmark standard` modes measure actual
  window-surface frames, reporting CPU submission, optional GPU render-pass
  timestamps, end-to-end rendering/presentation, frame intervals, and scene
  build/upload setup separately. Timestamp collection synchronously waits for
  each measured submission, so those results are diagnostic rather than
  normal interactive pacing. The window is separate from the GPUI demo; the
  renderer has no lighting.
- `examples/benchmark.rs` runs fixed warmup and measured rounds for all three
  shared workloads. It reports CPU prepare/encode/submit, GPU render-pass
  timestamp queries when the adapter supports them, and synchronous
  end-to-end readback time separately. CPU timing includes offscreen target
  and readback setup plus command encoding, unlike the interactive surface
  path. Run it in release mode; readback is diagnostic.
- `schema.rs` in the engine crate parses and validates a JSON database schema
  (`parse_schema`), lays tables out as scaled boxes in world space
  (`SchemaScene`), and picks the nearest table under a screen point.
  Sample schema: `examples/schemas/memory.json`
  (its relations are illustrative, not taken from a real database).
- `workflow.rs` in the engine crate parses `*.flow.json` workflows (actions,
  nested Foreach/Until/If/Try containers, `runAfter` edges with outcomes) and
  optional `*.flow.layout.json` positions, then places nodes in world space
  (`WorkflowScene`): containers are flat slabs with children on top. Layout
  keys use paths such as `ifVip/then/applyDiscount`; child positions are
  relative to their container, and branch lanes are placed side by side.
  Fixtures live in `examples/workflows/`. The top and isometric
  camera presets look down on the scene; `Camera::fit_to_points` centres and
  zooms the camera to frame a set of points. `Minimap` maps world X/Z to a
  small panel and back; `Camera::unproject_to_plane` intersects a screen pixel
  with a ground plane. `Workflow::search` and `Schema::search` find nodes;
  host requests such as opening a script are `ViewerEvent`s that a host like
  Forge would handle (`workflow_actions.rs`). Fixtures in
  `examples/workflows/` include the script and HTTP companion folders.
- `graph_view.rs`, `graph_session.rs` and the other `graph_*.rs` modules show a
  schema or a workflow as boxes and connections (`GraphView`) and hold what is
  selected, dimmed and moved (`GraphState`). The `forge-reality-viewer` crate
  draws it with the WGPU renderer inside GPUI, read-only, and
  `forge-reality-graph-gpui` in `examples/gpui_demo` is the app around it. It replaced the earlier CPU-painted schema and workflow viewers on
  5 December 2026; see `docs/GPUI_INTEGRATION.md`.
- The demo starts focused and supports pointer orbit, wheel zoom, view
  presets (which pause auto-rotation), grid toggle, keyboard rotation,
  pause/resume, speed adjustment, and reset.

## Dependency and integration decisions

The root `Cargo.toml` pins GPUI (`mentenaz/gpui`) and `gpui-component`
(`mentenaz/gpui-kit`) to the revisions Forge Super uses, and patches the
crates.io GPUI that the component library asks for to the same revision. Move
them together. Do not substitute published crates.io versions: they are not the
source/version this prototype has been checked against.

The WGPU renderer has its own `wgpu` Git pin. GPUI brings its own `wgpu`
release, and only pixels copied through CPU memory pass between the two.
The GPUI preview reuses the demo's pinned GPUI dependencies and presents
WGPU's offscreen readback through a GPUI image. This is a compatibility
prototype, not a zero-copy integration.

The reusable engine crate has no GPUI dependency. When bringing it into the
Forge Super workspace, add the engine crate as a path/workspace member and
have the host-side UI adapter use the workspace's existing `gpui.workspace`
dependency. Avoid compiling a second GPUI source into the host application.

## Useful commands

Run from the repository root:

```powershell
cargo run -p forge-reality-engine-demo
cargo run -p forge-reality-engine-demo --bin forge-reality-wgpu-gpui
cargo run -p forge-reality-engine-demo --bin forge-reality-wgpu-gpui -- --obj examples/models/cube.obj
cargo run --release -p forge-reality-engine-demo --bin forge-reality-graph-gpui -- [schema.json | X.flow.json | folder]
cargo run -p forge-reality-renderer-wgpu --example render_scene
cargo run -p forge-reality-renderer-wgpu --example window_viewer
cargo run --release -p forge-reality-renderer-wgpu --example window_viewer -- --benchmark smoke
cargo run --release -p forge-reality-renderer-wgpu --example window_viewer -- --benchmark quick
cargo run --release -p forge-reality-renderer-wgpu --example window_viewer -- --benchmark standard
cargo run --release -p forge-reality-renderer-wgpu --example benchmark -- --smoke
cargo run --release -p forge-reality-renderer-wgpu --example benchmark -- --quick
cargo test -p forge-reality-renderer-wgpu --example benchmark -j 8
cargo test -p forge-reality-renderer-wgpu --example window_viewer -j 8
cargo test -p forge-reality-engine -j 8
cargo test -p forge-reality-renderer-wgpu -j 8
cargo check -p forge-reality-engine-demo -j 8
cargo fmt --all -- --check
```

## Possible next steps

These are ideas, not implemented features:

1. Compare renderer-specific timings on the same hardware and viewport while
   accounting for the difference in measured work.
2. Add object selection and a small scene/object inspector.
3. Add more mesh constructors or a documented way to load mesh data.
4. Add a GPUI presentation path for the WGPU renderer.
5. Add lights and camera-space clipping to the WGPU renderer.

Keep each milestone small. Validate input, rendering, and platform behavior
before adding more advanced navigation or renderer features.
