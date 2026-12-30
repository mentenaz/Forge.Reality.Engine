# Integrating Forge Reality Engine into Forge Super

A plan for showing Forge Super's workflows and database schemas in 3D with this engine. Written
5 December 2026 from a reading of Forge Super at `6df1bd74a4` (4 December 2026) and this repository
at `38cc655`. Nothing in Forge Super was changed.

**Updated 25 December 2026:** Forge Super now takes GPUI from `mentenaz/gpui` and `gpui-component`
from `mentenaz/gpui-kit`, and this repository pins the same two revisions, so stage 1 (moving the
pins) is done. The compatibility check below and the references to the older layout of Forge Super
have not been redone.

**Updated 30 December 2026:** D5 is decided. The view is a library in this repository,
`forge-reality-viewer`, which Forge Super takes in its `Cargo.toml`; only the tab around it belongs in
Forge Super. It is the demo's viewer moved as it was, so most of section 4.2 is still to do. Sections
4.1, 4.2 and 7 say what changed.

## 1. Summary

- **Add a 3D view beside the existing editors. Do not replace `gpui_flow`.** The Designer is an
  editor; this engine's viewer is read-only.
- **The code is compatible today.** With this workspace moved to Forge Super's current GPUI and
  `wgpu` revisions, everything compiles unchanged and all 282 tests pass.
- **Forge's workflow files already parse.** The `.flow.json` fixture in `workflow_engine` loads
  (31 nodes, 18 connections), and the layout sidecar uses the same format and node paths.
- **The main work is packaging**: the viewer lives in this repository's demo program and has to
  become a GPUI component that follows Forge Super's rules.
- **Both first decisions are made**: the licence stays GPL-3.0-or-later and the code lives here
  (section 7).

## 2. Where Forge Super would use it

| Forge Super today | Size | What the 3D view would do | Priority |
|---|---|---|---|
| `designer_panel`: a `.flow.json` tab with an editable `gpui_flow` canvas, catalog, inspector and runs | about 12,400 lines | Read-only 3D view of the same flow, including unsaved changes | First |
| `database_panel`: `SchemaGraphTab`, table cards on a `gpui_flow` canvas | `graph.rs`, about 870 lines | 3D schema map for large databases | Second |
| `flows_panel`: the list of workflows | about 1,500 lines | An "Open in 3D" entry | With the first |
| `helm_panel`: the jobs of a GitHub Actions run | small graphs | Nothing. A flat graph suits it | None |

## 3. What fits already

| Area | Forge Super | This repository |
|---|---|---|
| Rust | 1.100.0, edition 2024 | The same |
| Container actions | `Foreach`, `Until`, `If`, `Try` | The same four |
| Run outcomes | `Succeeded`, `Failed`, `Skipped` | The same, and tolerant of others |
| Layout sidecar | `<name>.flow.layout.json`, `{"positions": {path: [x, y]}}`, branches as `then`/`else`/`try`/`catch` | The same |
| Minimal files | Labels, inputs and `runAfter` optional | Accepted (checked with a hand-written file) |
| Core crates | No GPUI needed | `forge-reality-engine` and `forge-reality-renderer-wgpu` have no GPUI dependency |

### Compatibility check

Run in a temporary copy of this repository, with the GPUI pin moved from `63894e4` (170 commits
behind) to `6df1bd74`, and `wgpu` and `naga` from `cddb2f5d` to `40f4aac8`:

- `cargo check --workspace --all-targets`: succeeded with no source changes.
- `cargo test --workspace`: 282 passed.
- **Not run:** the GPU examples and the viewer window on these revisions.

## 4. Design

```text
Forge Super                                   Forge Reality Engine (git dependency)
-----------                                   -------------------------------------
designer_panel <---\
                    \--- reality_view (new) --> forge-reality-engine        (scene, layout, picking)
                    /      GPUI component  \--> forge-reality-renderer-wgpu (draws to pixels)
database_panel <---/
```

Arrows mean "depends on". The new crate reads from the panels, not the other way round (see the
licence options in section 7).

### 4.1 Dependencies

Forge Super takes the engine and renderer crates from this repository at a fixed revision:

```toml
forge_reality_engine = { package = "forge-reality-engine", git = "https://github.com/mentenaz/Forge.Reality.Engine.git", rev = "<commit>" }
forge_reality_renderer_wgpu = { package = "forge-reality-renderer-wgpu", git = "https://github.com/mentenaz/Forge.Reality.Engine.git", rev = "<commit>" }
```

Neither depends on GPUI, so there is no cycle with this repository's demo, which depends on Forge
Super's GPUI.

`forge-reality-viewer` comes the same way. It does depend on GPUI, at the revisions Forge Super uses;
each time Forge Super moves them, this repository has to move too, then the `rev` in Forge Super.

The `wgpu` revisions no longer match: Forge Super's GPUI uses the released `wgpu` 31. A Windows build
leaves that one out, as GPUI draws with Direct3D there; on Linux and macOS both would be built.

### 4.2 The new crate: `reality_view`

`reality_view` is now `forge-reality-viewer`, in `crates/forge_reality_viewer`. It fills whatever
element it is put in and follows the application's light or dark theme (see
`examples/gpui_demo/examples/embedded.rs`), but still reads files and uses its own two sets of
colours. What Forge Super needs of it:

| Forge Super rule or need | Change from the demo |
|---|---|
| Panels are built from `gpui_component` widgets | Replace the hand-made inspector, search box, menu and picker |
| Follow the theme | Background, text, panels and box colours come from the theme; today they are fixed |
| Blocking work off the main thread | Load, lay out and render in `cx.background_spawn`; show a spinner meanwhile (a 5,000-table layout takes about 1 s) |
| Every root fills the dock | `.size_full()` on all states, including loading and errors |
| A tab, not a program | Implement `workspace::Item` (and `SerializableItem` to reopen it) |
| A GPU may be missing | If no adapter can be created, say so in the tab and leave the rest of Forge working |
| No panics, no discarded errors | Surface renderer errors in the tab |

Keep from the demo: one frame in flight, and releasing each replaced image (`gpu_frames.rs`).
Without that, memory grew by about 48 MB a second.

### 4.3 How frames reach the window

GPUI on Windows draws with Direct3D 11 and accepts no external texture, so the engine renders with
its own `wgpu` device, reads the pixels back and hands GPUI an image (decision D4, see
`GPUI_INTEGRATION.md`). Measured in the demo on a GTX 680, maximized at 1920x1009: about 60 frames
per second for 3,000-node workflows and a 5,000-table schema. Linux and macOS have not been run.
Create the device only when a 3D tab is first opened.

## 5. Adapters

### 5.1 Workflows

Use the Designer's own save function, so the 3D view shows the canvas as it is, saved or not:

```rust
let (definition, layout) = workflow_json::save(state, flow_id, flow_name, &preserved);
let workflow = parse_workflow(&serde_json::to_string(&definition)?)?;
let layout = parse_workflow_layout(&serde_json::to_string(&layout)?)?;
```

The Designer's canvas state is private, so `designer_panel` needs a small public method that returns
this pair.

- Rebuild when the Designer's structure fingerprint changes. Object ids do not survive a rebuild, so
  restore the selection and camera **by node path**.
- `Action::pos` inside `.flow.json` is not read here. Positions come from the sidecar, which is what
  the Designer writes.
- Forge's `serde_json` has `preserve_order` on, so actions keep their file order.

**Node sizes differ and need checking.** A Designer leaf is 172 x 46 and a step here is 180 x 100,
with different container padding. Saved positions arranged tightly for the flat cards could overlap
in 3D: this engine leaves saved positions as they are. `WorkflowLayoutConfig` can set `node_width`,
`node_depth` and `group_padding`; try real flows with the Designer's sizes first.

### 5.2 Database schemas

Build the engine's `Schema` from `database_panel`'s `SchemaGraph`:

| `SchemaGraph` | Engine `Schema` |
|---|---|
| `tables` (a `HashMap`) | `tables`, **sorted by id** so the layout is the same every time |
| `GraphColumn { id.name, type_name }` | `Column { name, data_type }` |
| `GraphRelationship.target_table` / `target_columns[0]` (the referenced side) | `from_table` / `from_column` |
| `GraphRelationship.source_table` / `source_columns[0]` (holds the foreign key) | `to_table` / `to_column` |
| `Cardinality::OneToOne`, `OneToMany`, `ManyToMany` | `"1:1"`, `"1:N"`, `"N:M"` |

- Relationships carry one column each today. If composite keys arrive, add one relation per column
  pair; parallel lines are drawn side by side.
- The engine validates only in `parse_schema`. Either go through JSON or make validation public.
- Primary keys, nullability and indexes have no place in the engine's model yet.
- A table that references itself is **not drawn** yet.

### 5.3 Events back to Forge

The engine already describes host requests as data (`ViewerEvent`: node selected, connection
selected, open script, edit body, show in canvas). `reality_view` should re-emit them as GPUI events:

| Event | Designer | Database panel |
|---|---|---|
| Node selected | Select the same node on the canvas | Show it in the object inspector |
| Show in canvas | Switch to the 2D tab, centred on the node | Open the 2D schema graph |
| Open script, edit body | The existing handlers | Not applicable |
| Table actions | Not applicable | "Preview rows", "Row count", joined preview |

The last row needs **host-supplied menu entries**, which the engine's menu does not have yet.

## 6. Engine work needed here

| Gap | Needed for | Estimate |
|---|---|---|
| Move the GPUI pin and `wgpu` to Forge Super's | Anything | 0.5 day |
| A color or tint per box, changed in place | Run status | 2 to 3 days |
| Host-supplied menu entries | Database actions | 1 day |
| Draw self-referencing relations | Schemas | 0.5 day |
| Limits on file size, nesting and counts; typed errors | Shipping: flows come from any project | 3 to 5 days |

**Run status.** `StatusSink::with_scope` reports `(scope, action_id, status, detail)`, with
`Running`, `Ready`, `Succeeded`, `Failed` and `Skipped`. The action id is the bare id, so the adapter
must map it to node paths, and decide what a step inside a loop shows (suggested: the latest
iteration, as the canvas does; confirm against `run_state.rs`).

**From the roadmap, this plan does not need:** 3D labels (GPUI draws them), move, rotate and scale
handles (the view is read-only), or documentation of every public item. Do the input limits and
typed errors from M4; leave the rest of M3 and M4 until a use appears.

## 7. Decisions to make first

### Licence (roadmap D3)

**Decided 30 December 2026: these crates stay GPL-3.0-or-later**, so option C is not taken. Whether
Forge Super's panels depend on the viewer directly (B) or reach it without depending on it (A) is
settled when it is wired in.

This repository is GPL-3.0-or-later. Forge Super's `zed` application is GPL-3.0-or-later, while
`gpui`, `designer_panel` and `database_panel` are Apache-2.0 and `gpui_flow` is MIT.

| Option | Effect |
|---|---|
| **A. `reality_view` is GPL, and the Apache panels do not depend on it** (suggested) | The app stays GPL as today and the panels stay Apache. The panels reach the view through an action or hook registered at startup |
| B. The panels depend on it directly | Simpler, but those panels can then only be distributed under the GPL |
| C. Relicense the two engine crates (for example MIT or Apache-2.0) | Removes the constraint. Only the copyright holder can decide this, and any outside contributions need their authors' agreement |

A GPL crate in Forge Super needs a `LICENSE-GPL` link and the matching `license` field to pass
`script/check-licenses`. This is an engineering reading, not legal advice.

### Where the code lives (roadmap D5)

**Decided 30 December 2026: here.** The view, the engine and the renderer are libraries in this
repository. What depends on `workspace`, `ui` and Forge Super's theme, the `workspace::Item` around
the view, goes in Forge Super.

## 8. Stages

Estimates are focused days for one developer, and are guesses until stage 2 is done.

| Stage | Where | Done when | Estimate |
|---|---|---|---|
| 0. Decide licence and location | | Section 7 answered | |
| 1. Align revisions | Here | Pins moved; GPU examples and the viewer run on them; CI passes | 0.5 to 1 |
| 2. Prove it in Forge Super | Forge Super | A command opens a `.flow.json` in a bare 3D tab in `script/run-isolated.ps1`; build time and binary size noted | 2 to 4 |
| 3. Make it a proper tab | Forge Super | The table in 4.2 is met; closing the tab frees the GPU resources | 4 to 7 |
| 4. Connect the Designer | Both | Live canvas shown in 3D; selection follows both ways | 3 to 5 |
| 5. Run status | Both | Boxes show a running flow | 3 to 5 |
| 6. Database schemas | Both | The schema graph opens in 3D with the table actions | 3 to 5 |
| 7. Before release | Both | Input limits; tried without a GPU adapter and over remote desktop; Linux and macOS builds checked | 3 to 6 |

Stop after stage 2 if the view is not worth its cost: it is the cheapest point to find out.

## 9. Rules to follow in Forge Super

From its `AGENTS.md` and `CLAUDE.md`, the ones this work meets:

- Add the review notice to the top of its `README.md` before changing any source file; only a person
  removes it.
- Library roots are named files set in `Cargo.toml` (`src/reality_view.rs`), with no `mod.rs`.
- No `unwrap()`, and no `let _ =` on fallible calls.
- Build with `-j 8`; test by hand with `script/run-isolated.ps1`.
- Viewing a flow only reads files. Any "run" offered from the 3D view must go through the
  Designer's existing path and its `forge_trust_gate` check.

## 10. Risks and unknowns

| Risk | Note |
|---|---|
| A second graphics device beside GPUI's | Works in the demo on one Windows PC with one old GPU. Virtual machines and remote desktop are untested |
| `wgpu` moves with upstream merges | See 4.1 |
| Saved positions overlapping in 3D | See 5.1; check early |
| Linux and macOS | Never run |
| Longer builds | Not measured. Forge Super's macOS builds are already close to their time limits |
| Users may not want 3D for small flows | Keep it optional, and learn from stage 2 |

## 11. Not covered

Editing in 3D, replacing `gpui_flow`, and a shared graph model for both views. The roadmap places
these last, and nothing here prevents them.
