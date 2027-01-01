# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

`AGENTS.md` and `docs/ENGINE_CONTEXT.md` are the authoritative project instructions; read `docs/ENGINE_CONTEXT.md` before changing the engine or demo. Preserve the review notice at the top of `README.md` unless a human removes it.

## License

The project is GPL-3.0-or-later (`LICENSE`, `license` in the root `Cargo.toml`). Start every new Rust source file with `// SPDX-License-Identifier: GPL-3.0-or-later`. Keep dependencies GPL-compatible (permissive licenses are; avoid GPL-2.0-only or proprietary ones).

## Commands

Run from the repository root (PowerShell, Windows). Workspace is edition 2024.

```powershell
cargo fmt --all -- --check
cargo test -p forge-reality-engine -j 8
cargo test -p forge-reality-renderer-wgpu -j 8
cargo check -p forge-reality-engine-demo -j 8
cargo check -p forge-reality-renderer-wgpu --example render_scene -j 8
cargo check -p forge-reality-renderer-wgpu --example window_viewer -j 8
cargo test -p forge-reality-renderer-wgpu --example window_viewer -j 8
cargo test -p forge-reality-renderer-wgpu --example benchmark -j 8
cargo run --release -p forge-reality-renderer-wgpu --example benchmark -- --smoke
bash .github/speed.sh main                               # fails if engine CPU work got slower than at `main`
```

Single test: `cargo test -p forge-reality-engine <test_name>`.

Run targets (the WGPU ones need an available adapter):

```powershell
cargo run -p forge-reality-engine-demo                                   # CPU-projected GPUI demo
cargo run --release -p forge-reality-engine --example scale_check [-- --write <dir>]   # engine timings on generated big workflows/schemas
cargo run --release -p forge-reality-generator -- workflow examples/workflows/Order_Processing.flow.json --copies 97 --lanes 14 --out <dir>/big.flow.json   # N copies of a flow (+ matching layout)
cargo run --release -p forge-reality-generator -- schema --tables 5000 --out <dir>/big.schema.json   # a schema of any size
cargo run -p forge-reality-engine-demo --example stress --release        # GPUI stress scene
cargo run --release -p forge-reality-engine-demo --bin forge-reality-graph-gpui -- [schema.json | X.flow.json | folder] [--measure] [--maximized]   # the schema and workflow viewer
cargo run -p forge-reality-engine-demo --bin forge-reality-wgpu-gpui [-- --obj examples/models/cube.obj]
cargo run -p forge-reality-renderer-wgpu --example render_scene          # writes target\depth-buffered-scene.ppm
cargo run --release -p forge-reality-renderer-wgpu --example camera      # checks a large scene: fitted view and flight
cargo run --release -p forge-reality-renderer-wgpu --example instancing  # checks + times in-place object updates
cargo run --release -p forge-reality-renderer-wgpu --example connections # checks connections and in-place graph changes, times connections; writes target\connections.ppm
cargo run -p forge-reality-renderer-wgpu --example window_viewer [-- --obj <file.obj> | --scene <file.json>]   # S saves a scene, M changes a material
cargo run --release -p forge-reality-renderer-wgpu --example window_viewer -- --benchmark smoke|quick|standard
```

## Architecture

Six workspace members (package names use hyphens, directories use underscores):

- `crates/forge_reality_engine` (`forge-reality-engine`) — GPUI-free math/geometry: `Camera` (yaw/pitch/roll/zoom, front/top/isometric presets, projection), `Mesh` (vertices + polygon faces, validated on construction), `Transform` (translation, Euler rotation, scale), `obj.rs` (Wavefront OBJ import), and `stress_scene.rs` (`build_stress_scene`, the deterministic 25/100/400-object workloads), and `schema.rs` (JSON database schema -> box layout, links, picking), and `workflow.rs` (`*.flow.json` + optional layout -> nested container placement, `runAfter` edges). The `graph_*.rs` modules turn either into one graph for viewing (`GraphView`, `GraphState`: selection, dimming, search, menu, map, labels). `Camera::top()/isometric()` look down on the scene (positive pitch; +Y faces visible); `Camera::fit_to_points` frames a set of points. Camera, mesh, transform and projection math belong here, never in the demo.
- `crates/forge_reality_generator` (`forge-reality-generator`, binary `forge-reality-generate`) — writes large test inputs: `replicate_workflow` copies a `*.flow.json` N times in parallel lanes (and, if the source has a `.flow.layout.json`, a matching layout that keeps every copy's hand-arranged positions in a grid of cells), `generate_schema` builds a schema of any size. Output is checked with the engine's own parsers.
- `crates/forge_reality_png` (`forge-reality-png`) — `forge-reality-png <picture.png> [--out <folder>] [--name <module>]` writes a Rust module (pixels and texture upload, using `wgpu`) and the WGSL that draws it. `tests/generated/` is its output for a dummy picture; `--example show` draws that and compares it with the PNG.
- `crates/forge_reality_renderer_wgpu` — separate offscreen/windowed WGPU rasterizer (`src/lib.rs` and modules): each distinct mesh is triangulated once (`geometry.rs`), objects are instances positioned in the shader, drawn with a color target plus `Depth32Float` depth buffer; offscreen paths read RGBA back. Its `examples/` hold `render_scene`, `instancing`, `connections`, `window_viewer` (own window, picking, inspector, lighting, near/far clipping, surface benchmarks), and `benchmark` (offscreen timings).
- `crates/forge_reality_viewer` (`forge-reality-viewer`) — the GPUI view of schemas and workflows as a library (`open`, `Viewer`, `ViewerOutput`; panels in `graph_ui.rs`), for this repository's app and for Forge Super. What only an application can do (saving the theme choice, acting on menu requests, quitting) it asks for with `ViewerOutput`.
- `examples/gpui_demo` (`forge-reality-engine-demo`) — GPUI presentation only. `main.rs` is the CPU-projected demo; `graph_host.rs` is `forge-reality-graph-gpui`, the window around the viewer library, and `wgpu_host.rs` backs `forge-reality-wgpu-gpui`; both copy WGPU offscreen pixels through CPU memory into a GPUI image (not zero-copy; see `docs/GPUI_INTEGRATION.md`) and must release old images (`gpu_frames.rs`, in the viewer crate). `examples/stress.rs` is the GPUI stress example, and `examples/embedded.rs` shows the viewer as one part of a window.

Key invariants:

- Mesh faces must be counterclockwise when viewed from outside. `Mesh::project` depth-sorts faces and emits deduplicated edges only for front-facing faces.
- `build_stress_scene` is shared by the GPUI stress example, the WGPU viewer and the benchmarks; keep it shared so renderer inputs stay comparable.
- Keep the engine crate independent of GPUI/UI frameworks. GPUI event handling and painting live in the demo or a UI adapter.
- `gpui`/`gpui_platform` (from `mentenaz/gpui`) and `gpui-component` (from `mentenaz/gpui-kit`) are pinned in the root `Cargo.toml` to the revisions Forge Super uses; move them together, keep the `[patch.crates-io]` entries on the same GPUI rev, and never swap in crates.io versions. The WGPU crate has its own `wgpu` Git pin, separate from the one GPUI uses. When integrating into Forge Super, use the host's `gpui.workspace` dependency rather than a second GPUI source.
- Keep changes focused, avoid panic-based error handling in new code, and add tests for changed engine behavior.
- Benchmark timings measure different work per renderer (e.g. GPUI includes face sorting/path painting; WGPU measures encode/submit), so they are directional, not apples-to-apples.
