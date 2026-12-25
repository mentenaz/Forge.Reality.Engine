# Forge Reality Engine

Read `docs/ENGINE_CONTEXT.md` before changing the engine or demo.

## Project constraints

- Keep `forge-reality-engine` independent of GPUI and UI frameworks.
- Keep the GPUI desktop prototype in `examples/gpui_demo`.
- Keep camera, mesh, transform, and projection math in the engine crate;
  presentation and GPUI event handling belong in the demo or a UI adapter.
- GPUI and `gpui-component` are pinned in the root `Cargo.toml` to the revisions
  Forge Super uses (`mentenaz/gpui` and `mentenaz/gpui-kit`). Do not replace
  them with crates.io versions.
- When integrating this library into Forge Super, use the host workspace's
  GPUI dependency rather than adding a second GPUI source.
- The GPUI demo still projects and paints geometry on the CPU. The separate
  WGPU crate has both offscreen output and a standalone window viewer; neither
  is integrated with GPUI.
- Preserve the README review notice unless a human removes it.

## Validation

Run these from the repository root:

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
```

Keep changes focused, avoid panic-based error handling in new code, and add
tests for engine behavior that changes.
