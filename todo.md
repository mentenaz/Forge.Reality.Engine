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
