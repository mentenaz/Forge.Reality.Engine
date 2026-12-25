# Forge Reality Engine

A standalone Rust crate for 3D scene math, with a GPUI demo that renders a
rotating cube and pyramid using GPUI's GPU-accelerated painting pipeline.

The reusable `forge_reality_engine` library defines camera, mesh, transform,
and projection types without depending on GPUI. The GPUI demo and standalone
WGPU renderer are separate, so the engine library can be added to another GPUI
workspace without pulling in a second GPUI package.

Mesh faces use outward counterclockwise vertex winding. Back-facing faces are
filled for now, but only front-facing faces contribute outline edges, so edges
on the far side of the cube and pyramid no longer draw across their surfaces.

## Run the demo

```powershell
cargo run -p forge-reality-engine-demo
```

## Render with WGPU

The separate WGPU crate rasterizes mesh triangles with a depth buffer and
returns RGBA pixels. It also has a standalone viewer; it is not integrated
into the GPUI demo.

```powershell
cargo run -p forge-reality-renderer-wgpu --example render_scene
```

The example writes `target\depth-buffered-scene.ppm`. It requires an available
WGPU adapter.

To display the WGPU renderer inside a GPUI window:

```powershell
cargo run -p forge-reality-engine-demo --bin forge-reality-wgpu-gpui
cargo run -p forge-reality-engine-demo --bin forge-reality-wgpu-gpui -- --obj examples/models/cube.obj
```

The preview loads the built-in cube-and-pyramid scene by default. Pass
`--obj <file.obj>` to load and normalize one Wavefront OBJ mesh instead; file
loading and parsing happen in the background. The preview includes view,
rotation, zoom, pause, and rotation-speed controls. Keyboard shortcuts are
Space to pause/resume, Left/Right to rotate, Up/Down to adjust rotation speed,
F/T/I to switch front/top/isometric views, and R to reset the view and speed.
Drag with the left mouse button over the preview to orbit; use the mouse wheel
to zoom.
WGPU renders each frame offscreen, then reads it back to CPU memory for GPUI
to display; this is not zero-copy texture sharing.

To see and interact with the live WGPU render in its own window:

```powershell
cargo run -p forge-reality-renderer-wgpu --example window_viewer
```

The viewer starts with 25 shapes, matching the GPUI stress example's generated
scene. Use `1`, `2`, or `3` for 25, 100, or 400 shapes. `Space` pauses/resumes
camera rotation, `R` resets the scene, `F`/`T`/`I` switch views, left-drag
orbits, scroll zooms, and `Esc` closes the window. Click a shape to select it;
the nearest visible shape is highlighted, and its position, rotation, scale,
and mesh counts appear in the on-screen inspector at the right. Click empty
space to clear the selection; clicks in the inspector do not pick shapes behind
it. The arrow keys cycle through named objects without requiring a geometry
click, and Backspace clears the selection. Object names combine their shape
type and grid position. The title reports the selected object, frame rate, CPU
render-and-submit time, frame interval, and scene build/upload time.
Selected shapes also get a depth-tested gold edge outline. Faces use flat
directional lighting, and the camera clips geometry against near and far planes.
Scene geometry is transformed and uploaded only when a workload changes; the
camera transform stays on the GPU. To load one Wavefront OBJ mesh instead of
the default stress scene:

```powershell
cargo run -p forge-reality-renderer-wgpu --example window_viewer -- --obj examples/models/cube.obj
```

The OBJ importer reads vertex positions and polygon faces, supports positive
and negative vertex indices (including `v/vt/vn` face tokens), and centers and
scales the mesh to fit the viewer. Normals and materials are ignored; faces use
a generated flat color and are lit from their winding. Convex polygon faces
are recommended. The imported object is selected on startup. The CPU render
time excludes GPU execution and display pacing;
it is not a GPU frame-time measurement. For comparison, run
`cargo run -p forge-reality-engine-demo --example stress --release` with the
same shape count. Treat the CPU values as directional rather than directly
equivalent: GPUI includes projected-face sorting and path painting, while the
WGPU value measures command encoding and queue submission.

Run a bounded benchmark on the actual window-surface rendering path:

```powershell
cargo run --release -p forge-reality-renderer-wgpu --example window_viewer -- --benchmark smoke
cargo run --release -p forge-reality-renderer-wgpu --example window_viewer -- --benchmark quick
cargo run --release -p forge-reality-renderer-wgpu --example window_viewer -- --benchmark standard
```

Each mode benchmarks the 25/100/400-shape workloads in sequence. Smoke uses
1 warmup + 3 measured frames per workload; quick uses 5 + 15; standard uses
30 + 120. It reports CPU submit time, GPU render-pass time when timestamp
queries are supported, end-to-end render/present time, frame intervals, and
scene build/upload setup time separately. GPU timestamps synchronously wait
for each measured submission, so these results are diagnostic and do not
represent normal interactive pacing. The window closes after all workloads
finish.

Run the bounded offscreen benchmark in release mode:

```powershell
cargo run --release -p forge-reality-renderer-wgpu --example benchmark -- --smoke
cargo run --release -p forge-reality-renderer-wgpu --example benchmark -- --quick
cargo run --release -p forge-reality-renderer-wgpu --example benchmark
```

`--smoke` runs 1 warmup and 2 measured frames per workload; `--quick` runs 5
and 15; the standard run uses 30 and 120. It reports median, p95, p99, and max
for CPU scene preparation/encoding/submission, GPU render-pass timestamps
(when supported), and end-to-end rendering including a synchronous pixel
readback. CPU timing includes offscreen target/readback setup and copy-command
encoding; it is not the interactive window-present path. Scene construction
is timed separately. The GPUI stress example and WGPU viewer use the same scene
generator. These are renderer-specific timing breakdowns, not a direct
apples-to-apples comparison of complete GPUI and WGPU frame cost.

GPUI and the `gpui-component` library are pinned to the Git revisions that
Mentenaz Forge Super uses. When integrating the library into that workspace,
remove the demo's Git dependencies and use the host workspace's
`gpui.workspace = true` dependency in the UI adapter.

## Schema and workflow viewer

One GPUI program shows database schemas and Forge workflows, drawn by the WGPU
renderer. It never writes to the files it opens.

```powershell
# A database schema
cargo run --release -p forge-reality-engine-demo --bin forge-reality-graph-gpui -- examples\schemas\memory.json

# A Forge workflow (*.flow.json, plus its *.flow.layout.json when present),
# or a folder of workflows
cargo run --release -p forge-reality-engine-demo --bin forge-reality-graph-gpui -- examples\workflows
```

| Input | Action |
|---|---|
| Drag / right drag / scroll | Orbit / pan / zoom |
| Click, double click | Select; fly to the selection |
| Right click | Menu for a box or the background |
| `/` or Ctrl+F | Search |
| `F` `T` `I`, `A`, `R` | Front, top, isometric; fit all; reset |
| Enter, `G` | Centre the selection; fly close to it |
| `N` / Shift+`N` | Next / previous box |
| Left / Right | Orbit |
| Drag the selected box, Shift+arrows, PageUp / PageDown | Move it (the view only) |
| Shift+Backspace | Undo moves |
| `[` `]` `O` | Switch between the workflows of a folder |
| `M`, Esc | Map on or off; deselect and leave a container |

`FORGE_FLOW_DIRECTION=right` lays workflows out left to right. Sample inputs
are in `examples/schemas` and `examples/workflows`. How the renderer gets into
the GPUI window is described in `docs/GPUI_INTEGRATION.md`; planned work is in
`todo.md`.

## Viewport controls

- Drag with the left mouse button to orbit the camera.
- Scroll to zoom.
- `F`, `T`, `I`: switch to front, top, or isometric view and pause rotation.
- `G`: toggle the ground grid.
- `Left` / `Right`: orbit horizontally.
- `Up` / `Down`: change automatic rotation speed.
- `Space`: pause or resume automatic rotation.
- `R`: reset the camera and rotation speed.

## License

Forge Reality Engine is free software: you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by the Free
Software Foundation, either version 3 of the License, or (at your option) any
later version.

This program is distributed in the hope that it will be useful, but WITHOUT
ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
FOR A PARTICULAR PURPOSE. See the [LICENSE](LICENSE) file for the full text.

Copyright (C) 2026 Francois Huyzers

Third-party dependencies keep their own licenses (MIT, Apache-2.0, BSD,
MPL-2.0 and similar), all of which are compatible with GPL-3.0-or-later.
