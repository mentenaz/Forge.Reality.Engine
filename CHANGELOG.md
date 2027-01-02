# Changelog

All notable changes to this project are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## Versioning

All crates share the workspace version (currently `0.1.0`) and follow
[Semantic Versioning](https://semver.org/). While the version is below `1.0`,
a minor bump (`0.x`) may change public APIs; the change is listed here. Nothing
has been published to crates.io: `forge-reality-engine-demo` and
`forge-reality-renderer-wgpu` depend on git sources and are marked
`publish = false`.

## [Unreleased]

### A big house

`--example big_house` is a house on its own plot, built of triangles: three bedrooms, a washroom, a kitchen with ovens, fridge, sink, washing machine and an island, a lounge, a separate dining room and a garage with a car in it. Outside are a porch, a walk through the garden to a pool with loungers, a drive, lamps that light up at night, and a fence with a garden gate and a pair of drive gates. The pool mirrors the house, the fence and the sky in rippled water. Look on from above (drag, `WASD`, scroll; `C` takes the roof off) or walk about with `Tab`; doors and gates open with a click or `E`.
- Ceiling lights in the entry, passage, kitchen, lounge and garage.
- Real reflections in the bath water and the washroom mirror, as in the pool.
- The dining table is laid with wine glasses and tumblers, and its candles burn.
- The bath is heaped with billowing foam, and a path runs from the drive to the front walk.
- The house stands up on a stone base, with steps to the porch and the back door.
- A street before the plot: a road, sidewalks on both sides, street lamps and the drive's crossing.
- A mailbox by the front gate and a fire hydrant on the sidewalk.

### A bathroom study

`--example bathroom_study` shows a bathroom built of triangles, to look at close to: a roll-top bath on brass feet with taps, water and froth; a basin on a pedestal under a round mirror and two lamps; a toilet with an oak seat; a ladder towel rail; a shelf of bottles, rolled towels and candles; tiled walls and a chequered floor. In the cottage it is a room of its own on the left-hand end, with its own roof and lamp, behind a door from the living room that opens on a click; the small window there moved to the bathroom's end wall.

### Copper tumbler study

`--example cup_study` shows two hammered copper tumblers, one standing and one
on its side, to look round in 3D.

`--example cup_photo -- <cups.png>` paints one particular photo of such cups,
kept outside the repository, onto 3D shapes to look round.
`--example cup_auto -- <cup.png or .jpg>` does it for a photo of any one upright
tapered cup on white, finding the cup by itself, and a mug's handle. Turned, a plain cup is painted from the shades read off the photo, so that the unseen sides are whole. `cup_auto --write` saves a plain cup as numbers, which the new `mug` example draws with refinements of its own: a rounded foot and lip, and shine. `cup_auto` also follows curved sides, reads a checked background as nothing, and gives a cup with a drink in it a surface. A plain cup is painted by the engine from every side; P shows the photo on it. In the cottage, the mug on the coffee table is now one drafted from a photo. Five such mugs, glazed in different colours and holding coffee, tea or chocolate, stand on the coffee and dining tables, each with a soft shadow and a little steam; their coffee carries a ring of froth packed with bubbles, and milk and chocolate a lighter one. `cup_auto -- <photo> --drink target/cottage-drinks/coffee.png` saves a photographed drink, which the cottage's coffees then hold. Where the near rim hides part of a drink in a photo, its froth is carried round from what shows. A mug's handle is traced along both arms into the body, with the photo's thickness, and is broader than it is thick. The drink sits as deep in the cup as the photo shows it, and the rim is matched to the inside of the lip. A dark drink such as black coffee now counts when judging how far down into the cup the camera looks. Steam on a drink is taken off its surface and drawn rising above the cup.

### A fuller cottage kitchen

The cottage kitchen of `building_triangles` now has a dresser of plates and
jars, a breakfast table and stools under the round window, a vegetable rack,
a rug, an apron, a broom, a log basket, a clock and drying onions and herbs.

### Fittings study

`--example fittings_study` shows a laid dining table with chairs, a dresser and
sideboard, basins, ovens and hobs, a fridge, dishwasher and washing machine,
and small electrical things. Its window is now shared with the kitchen study.
Stainless steel has its own brushed finish, with fine level grain and soft
imitated reflections.

### Brick study

- `cargo run --release -p forge-reality-renderer-wgpu --example brick_study` shows one brick,
  built up in six steps to a lifelike old one. Its shape is made once and then drawn.

### Furniture study

- `furniture_study` draws twenty-four pieces of furniture on a floor, six each for the garden, the house, the office and the lounge, all together or one by one (`D`, `T`), built up in six steps. The fire in the lounge moves, with sparks, embers and flickering light.

### Roof study

- `roof_study` draws eight sorts of roof tile as triangles (plain, fish-scale, slate, cedar
  shingle, pantile, barrel, Roman and interlocking), each as one tile, a patch on its battens
  and a whole gabled roof, new, weathered or old.
- `building_triangles` has a gabled roof of plain clay tiles, with gable ends in the walls'
  finish and timbers beneath; `C` lifts off its front, then all of it. A brick chimney stands
  over the fireplace and smokes while the fire is lit. Indoors is a boarded ceiling on beams,
  under which the room is dimmer away from the windows, lit by a lamp over the table (`L`). `N` turns to night, with stars, a moon and light from the windows. A kitchen with its own gable, through a doorway from the dining table. Its furniture has a study of its own (`--example kitchen_study`).

### Plant study and garden

- `plant_study` draws 25 kinds of plant built as the leaf study builds its leaves: pot plants,
  bushes, shrubs and flowers, all together or one at a time (`T`), with veins, shine, light
  through the leaves, shadows and a gentle wind.
- `building_triangles` has a garden of them round the cottage, with a lawn of grass blades, inside a hedge, with a few pot
  plants indoors; they cannot be walked through, and `G` takes them away.

### Building

- `building` puts the study's windows and doors into a small one-room cottage with no roof yet; click to open or shut them, and `P` changes the walls from brick to plaster. It is furnished with pieces from the furniture study.
- `building_triangles` is the same cottage drawn as triangles, with a map of the sun's
  shadows, to compare the two ways; its title says how long each picture took.
- In both, `Tab` walks about the cottage (`W A S D`, `Shift` runs): walls, shut doors and
  furniture are in the way, and open doors let you through.
- `building_triangles` has a fire burning in its fireplace (`F`) and lists its keys in the
  corner (`H`).

### Building study

- `cargo run --release -p forge-reality-renderer-wgpu --example building_study` shows a window
  in a brick wall, six kinds of it, together or one by one (`T`), in brick or coloured plaster (`P`) worked seven ways (`V`), opening at a click (or `O` for all), and six doors in the same wall (`D`) opening onto a hall, and six that slide, turn, roll, part and fold, some of themselves, built up in six steps to a lifelike one: brick and mortar, the depth of the
  opening, glass that mirrors the street over a room, weather and shadows.

### Walk mode (a trial)

- `Walker` and `Footprint` in the engine: standing and walking at eye level, not passing through
  things. `examples/gpui_demo/examples/walk` shows a database schema as a town to walk about in,
  a floor of windows for each column, on city blocks with relations painted along the streets
  and parks on the empty blocks, under a drifting sky with the distance fading and leafy trees
  in the wind (`G` stills them). Underfoot are asphalt streets, kerbed blocks of
  paving, and parks with gravel paths, grass, daisies and ponds that show the sky.
- WGPU renderer: `render_scene_into_with` lets an application draw its own passes into a frame
  against the scene's depth (`SceneLayers`, `LayerView`), with `device`, `queue` and `format`
  to build them. `wgpu` is re-exported.

### Fitting the view

- Fitting the view to a large scene could leave a point just in front of the camera that was then not
  drawn (`Camera::fit_to_points`).

### Viewer library

- The schema and workflow viewer is now a library, `forge-reality-viewer` (`open`, `Viewer`,
  `ViewerOptions`, `ViewerOutput`), so that another application can show it.
  `forge-reality-graph-gpui` is the window around it and behaves as before.
- The viewer fills the element it is put in, not the whole window, so it can sit in a panel or a
  tab. It leaves the keyboard where the application has put it, and the key help wraps beside the
  map when there is little room. `examples/gpui_demo/examples/embedded.rs` shows it beside a
  sidebar.
- The viewer follows the application's `gpui_component` theme and no longer sets it.
  `ViewerOptions::light` is replaced by `theme_key`, and `ViewerOutput::ThemeChosen` by
  `ThemeRequested`: the application changes the theme, and keeps the user's choice.

### Materials

- Each object can have a material (`Material`): opacity, shine, sharpness, metal and glow, with
  ready-made glass, metal, glowing and matte ones. The default looks as objects did before.
- The WGPU renderer draws transparent objects after the solid ones, farthest first
  (`set_object_material`). Objects that pass through or sit inside one another can come out in the
  wrong order, and each transparent object costs two draw calls.
- `window_viewer`: `M` changes the selected object's material.
- Scenes keep materials, which makes the scene format version 2; version 1 files still open.

### Scenes

- A versioned scene format (`SceneFile`): shapes, nested objects, connections and the camera as JSON.
  Older versions are upgraded as they are read and newer ones are refused.
- `window_viewer` opens a scene with `--scene <file>` and saves one with `S`.

### Documentation

- Every public item has a doc comment, and the `missing_docs` lint is on for the whole workspace,
  so CI fails when a new public item has none.

### Testing

- Speed checks: CI times the engine's parsing, layout, picking, search and similar work before and
  after a change on the same runner, and fails if a case is more than 1.5 times slower
  (`.github/speed.sh`; `[slower]` in a commit message allows an intended one).
- Golden-image tests for the WGPU renderer (`tests/golden.rs`), drawn with Windows' software
  adapter so they need no graphics card and run in CI. The renderer gains `new_software`.
- Layout tests (`tests/layout_determinism.rs`): the same input places every box the same way across
  repeated runs, thread counts and the order things are listed in.
- Property tests for transforms and the camera (`tests/properties.rs`) and generated-input tests
  for the four parsers (`tests/fuzz_parsers.rs`), using `proptest`. `PROPTEST_CASES` sets how many
  cases each tries (256 by default); they are random, so a rare failure can show up in any run.

### Changed

- The WGPU renderer lights faces from the sky above and the ground below as well as from the lamp,
  with a faint sheen, so the sides of a box are easier to tell apart. Every picture it draws changes.
- The renderer can draw a soft shadow under each object (`set_shadows_visible`, off by default), and
  `forge-reality-graph-gpui` turns it on.
- `forge-reality-graph-gpui` keeps how you rearranged the boxes, in `<file>.arrangement.json` beside
  what it opened (which is never written to), and puts them back next time. The engine gains
  `Arrangement`, `GraphView::arrangement` and `GraphView::arrange`.
- `forge-reality-graph-gpui` follows the Windows light or dark setting until `L` chooses the other
  one; choosing the system's again goes back to following it.
- Turned boxes are turned on the corner map too. `GraphMap::footprint` now gives a box's four corners
  instead of an upright rectangle.
- A box selected in `forge-reality-graph-gpui` has handles: arrows move it along one direction, a ring
  turns it, and square knobs resize it. A container takes what it holds with it, and Shift+Backspace
  puts everything back. The engine gains `GraphView::turn_node` and `resize_node`, and the handle
  shapes and drag sums (`handle_shapes`, `handle_at`, `HandleDrag`).
- Shadows of turned boxes turn with them.
- In workflows, connections now join a box halfway up its side instead of at its top edge.
- The renderer can draw a floor under the scene (`set_floor_visible`, off by default), level with the
  lowest object and fading into the background, with faint grid lines whose spacing follows the zoom. The viewer turns it on, so that shadows show on the
  dark theme too.
- In `forge-reality-graph-gpui`, pointing at a connection draws it wider and names the two boxes it
  joins. A connection inside a loop or condition can now be selected too; the box around it used to
  take the click.
- A schema's layout no longer depends on the order its tables and relations are listed in: it is now
  computed in table-name order. Schemas not already listed that way are arranged differently than
  before.
- Dragging to turn the view in `forge-reality-graph-gpui` stops just above the floor, so the scene is
  no longer seen from beneath. The engine gains `Camera::orbit_above_floor`.
- The WGPU renderer returns its own `RenderError` instead of `anyhow::Error`, so a host can tell a
  missing adapter from a bad index. `?` still works in `anyhow` code; a function that returns a
  renderer call directly needs `Ok(…?)`.
- `forge-reality-graph-gpui` remembers the theme chosen with `L`. `--light` and the new `--dark` set
  it for one run only.
- `forge-reality-graph-gpui`: the box under the pointer is brightened and its full name shown,
  with a ring around it when it is small on screen.
  Shift+drag adds the boxes inside a rectangle to the selection, Shift+click adds or removes one, and
  selected boxes move together. In the engine, `GraphState::select_group`, `toggle` and
  `move_group`, `GraphView::nodes_inside`, and `ViewerEvent::NodesSelected` (code that matches
  `ViewerEvent` exhaustively needs the new arm). In the renderer, `set_hovered_object` and
  `set_marked_objects`.

### Security

- The parsers refuse inputs beyond the sizes in the new `forge_reality_engine::limits`, with a
  `TooLarge` error, and layout and OBJ coordinates of absurd size. The viewers stop reading a file at
  the same size. Code that matches `SchemaError`, `WorkflowError` or `ObjParseError` exhaustively
  needs the new arm.
- Large workflows and schemas no longer take time that grows with the square of their size to check,
  stage and lay out.
- `WorkflowScene` no longer panics on a hand-built workflow whose parent indices are wrong.

### Fixed

- `math::quat_to_euler`, and so `Transform::from_matrix`, was off by up to a few tenths of a
  degree for a pitch close to 90 degrees.
- A relation from a table to itself is drawn, as a loop off a corner of the table. In the engine,
  `GraphView::link_path`.
- The side panels of `forge-reality-graph-gpui` end above the key help, which covered their last
  rows.
- On the light theme a selected box is bright gold, as on the dark theme, instead of a dull brown.
  `GraphTheme::selected_face`, and in the renderer `set_selected_face_color`.
- A box behind another no longer has its name drawn over the one in front. In the engine,
  `GraphView::labels`.
- A container keeps its name when a box inside it has one where the container's would go: the
  name moves to another place on its rim.

### Added

- Light and dark themes in `forge-reality-graph-gpui`: `L` switches, `--light` starts in light. The
  renderer has `set_theme_colors` and the engine `GraphTheme`.

### Changed

- GPUI now comes from `mentenaz/gpui` at `e3e5107840` (was Forge Super `63894e4`), as Forge Super
  itself does.
- The search panel of `forge-reality-graph-gpui` has a text field from `gpui-component`, with a
  cursor, selection, paste and a clear button. In the engine, `SearchBox::set_query`.
- Its right-click menu is the `gpui-component` popup menu. The inspector says what kind of thing is
  selected, has buttons to copy its text and to close it, divides its sections and shows a scrollbar.

### Security

- `serde_json` 1.0.157, for RUSTSEC-2026-0649, -0650 and -0659.

### Added

- `forge-reality-graph-gpui` now dims what is unrelated to the selection, outside a container zoomed
  into, or not found by an open search; and lays workflows out left to right with
  `FORGE_FLOW_DIRECTION=right`. In the engine, `GraphState::set_scope`, `set_matches`, `dimmed`,
  `neighbouring_node` and `screen_offset`, and `GraphView::parent`, `is_within` and `is_lane`; in the
  renderer, `GpuMeshRenderer::set_dimmed_objects`.
- `forge-reality-graph-gpui` switches between the workflows of a folder: `[` and `]` step through them
  and `O` lists them; it can also be started on a folder. The listing is shared with the workflow viewer.
- In `forge-reality-graph-gpui`: the tables and columns each column links to, cardinality labels on the
  selected table's lines, a workflow step's script or request body file in the inspector, and
  Shift+Backspace to undo moves. In the engine, `GraphView::restore_layout`, `GraphView::cardinalities`,
  `GraphView::workflow`, `GraphState::restore_layout`, `SchemaScene::restore_layout` and
  `SchemaScene::is_moved`; the schema inspector text lists column links. The companion file reading is
  shared with the workflow viewer.
- `forge-reality-graph-gpui` now has what the standalone graph viewer has: search, a map, a right-click
  menu with copying to the clipboard, panning, moving boxes, flights, connection picking and keyboard
  control, drawn with GPUI's panels and text. The selection, coloring, moving and camera logic is
  `GraphState` in the engine, with `Selection` and `MARKED_LINK_COLOR`.
- The GPUI trial (roadmap M5): `forge-reality-graph-gpui` shows a schema or workflow rendered by the
  WGPU renderer in a GPUI window, with GPUI text for names and an inspector, orbit, zoom and selection,
  and `--measure`. In the renderer, `FrameTarget`, `create_frame_target` and `render_scene_into` keep
  offscreen buffers between frames, and `GpuMeshRenderer::new_bgra` renders in GPUI's pixel order.
  Findings in `docs/GPUI_INTEGRATION.md`.
- A right-click menu in the graph viewer: for a node, focusing, zooming into a container, jumping to
  connected nodes, copying its path, id, inputs or columns, and (for workflows) requests for a host
  application, which are printed to the console here; on the background, fit all and the view
  directions. `Menu`, `MenuAction` and `GraphView::menu` in the engine; `Popup` and `Overlay::popup` in
  the renderer; `arboard` as a development dependency for the clipboard.
- A map in the graph viewer: the whole graph from above in the lower left corner, with what the camera
  sees outlined and the selection marked. Click or drag it to look there; `M` hides it. `GraphMap` and
  `GraphView::map` in the engine; `ScreenShape` and `Overlay::shapes` in the renderer.
- The graph viewer's inspector scrolls (wheel or PageUp/PageDown over it) and wraps long lines; scripts
  and nested inputs are laid out line by line. `ScrollPanel` in the engine and `Overlay::panel_columns`
  in the renderer.
- Search in the graph viewer: `/` or Ctrl+F, results as you type, Enter or a click to select and fly to
  one, and `N` / Shift+`N` to go through the matches afterwards. `GraphView::search` and `SearchBox` in
  the engine; `Overlay::panel_capacity` and `Overlay::panel_line_at` in the renderer.
- Detail in the graph viewer: names on boxes, an inspector panel (columns or inputs, and connections),
  connections colored by outcome, colors by kind of node, double click or `F` to fly to the selection.
  In the engine `GraphView` gained `labels`, `describe_node`, `describe_link`, `link_color`,
  `focus_zoom` and `is_container`; in the renderer, text overlays (`Overlay`, `TextLabel`),
  `set_connection_width`, `set_connection_fade` and `set_edges_visible`. Connections are now drawn as
  rectangles of a chosen width instead of GPU lines. Shaders are validated in tests (`naga`).
- `GraphView` (roadmap M2): a schema or workflow as boxes and connections, with moves that report what
  changed; `ConnectionBatch::replace` and `ConnectionBatch::pick`, `SchemaScene::move_table`,
  `Mesh::recolored`, and `GpuMeshRenderer::update_connections` to send only changed connections. The new
  `graph_viewer` example shows a schema or workflow file in the WGPU renderer, with selection and moving,
  and measures itself with `--measure`.
- Camera upgrades (roadmap M2): `Projection` (camera distance, near and far, and optionally moving the
  camera back when zooming out, so large scenes fit; `Projection::for_scene`), `Camera::lens`, and
  `CameraFlight` for eased moves between views. The window viewer pans with a right drag, flies to the
  front, top and isometric views and (with `G`) to the selected object, and keeps views with `V` that `B`
  flies through. A new `camera` example checks a 400-unit scene offscreen.
- Instanced rendering and in-place updates (roadmap M2): the WGPU renderer stores each distinct mesh
  once and draws all objects using it in one call. `set_object_transform` moves one object by sending only
  its record, `render_scene_rgba` renders the uploaded scene offscreen, and `scene_mesh_count` reports the
  number of meshes. Up and Down lift the selected object in the window viewer; a new `instancing` example
  checks and times updates.
- Connections (roadmap M2): `Connection`, `ConnectionPath` (lines, cubic and arched curves
  flattened to a given tolerance), `Arrow` and `ConnectionBatch`, which collects many connections into
  one list of line segments with a vertex range for each. The WGPU renderer draws a batch in one call
  (`set_connections`, `set_selected_connection`); the window viewer shows them with `C`, and a new
  `connections` example checks and times them offscreen.
- Foundations (roadmap M0): GitHub Actions CI (formatting; clippy with
  warnings denied, tests and docs on Windows; tests of the GPU-free crates on
  Linux; `cargo deny`), `rust-toolchain.toml` pinning Rust 1.100.0, `rustfmt.toml`,
  `clippy.toml`, a `[workspace.lints]` policy (no `unsafe`; warn on `dbg!`,
  `todo!`, `unimplemented!` and `unwrap()` outside tests), `deny.toml`,
  `SECURITY.md` and this file.
- `forge-reality-generator` crate and `forge-reality-generate` tool: copy a
  workflow many times in parallel lanes (with a matching layout file that keeps
  every copy's hand-arranged positions) and generate schemas of any size.
- Workflow layout: `WorkflowLayoutConfig` (node size, stage/sibling/branch gaps,
  `FlowDirection::{Down, Right}`) and `WorkflowScene::with_config`; connections
  are untangled by ordering nodes within a stage, and stages are centred.
- Camera: `pan_on_plane` (the point under the pointer follows it),
  `clamp_target_to_bounds`, `target_for_screen_offset`, `is_behind_near_plane`.
- Schema and workflow viewers: distance fog; connection fade by length and
  density with a cap on connections drawn; labels anchored on the box top and
  placed so they do not overlap; tiny boxes drawn as dots; the selection's
  connections drawn on top; an opaque help bar; a clipped, faded minimap;
  focusing a table or node places it left of the inspector panel;
  `FORGE_FRAME_STATS=1` prints frame timings; `FORGE_FLOW_DIRECTION=right`.
- Math (roadmap M1, decision D1): `glam` 0.34 is a dependency, re-exported as
  `forge_reality_engine::glam`. `Transform::to_matrix`, `rotation_quat` and `from_matrix`, and the
  `math` module (`euler_to_quat`, `quat_to_euler`), give quaternion and matrix forms that match the
  existing Euler rotation exactly (`[pitch, yaw, roll]`: yaw about Y, then pitch about X, then roll
  about Z).
- Stable object ids (roadmap M1): `ObjectId` (a slot number plus a generation counter) and
  `ObjectArena<T>`. Removing an object invalidates every id that named it, even after its slot is
  reused, so selection and links can hold ids safely. Lookup, insert and remove are O(1); a slot whose
  generation would overflow is retired; running out of slots is an error, not a panic.
- Scene graph (roadmap M1): `SceneGraph<T>` and `SceneError`. Nodes have a local transform relative to
  their parent and a cached world matrix. Moving a parent moves its children in world space without
  changing their local transforms; `update()` recomputes only the changed subtrees and returns how many
  matrices it touched; `world_matrix` is always correct, even before `update()`. Reparenting refuses
  cycles, removing a node removes its subtree, and very deep trees do not recurse.
- Bounding volumes (roadmap M1): `Aabb` and `BoundingSphere`, `Mesh::bounds` and
  `Mesh::bounding_sphere`, and `SceneGraph::set_bounds`, `world_bounds`, `subtree_bounds` and
  `scene_bounds`. Moving an `Aabb` by a matrix gives the exact tightest box; moving a sphere is exact for
  translation, rotation and uniform scale and a safe over-estimate otherwise (it grows by the matrix's
  largest stretch, which is not the same as its longest column when there is shear). Constructors return
  `None` for NaN or infinite input.
- Ray casting (roadmap M1): `Ray` with `intersect_aabb`, `intersect_sphere`, `intersect_triangle` and
  `intersect_mesh` (distance along the ray; `Cull::Back` skips back faces the way the renderers do, and
  a mirrored mesh is treated as drawn, inside-out); `Camera::position` and `Camera::pixel_ray`, which is
  consistent with `project_point`; and `SceneGraph::raycast` / `raycast_bounds`, which test bounds first
  and then the surface, nearest first, and stop as soon as nothing nearer can remain.
- Picking equivalence test (roadmap M1): the renderer's `window_viewer` tests compare the old
  screen-space picker with ray picking through the whole new pipeline (pixel ray, `SceneGraph` bounds,
  mesh surface) on the 25-, 100- and 400-object stress scenes. Measured over 126,000 samples they agree
  on 99.99%, and every difference disappears when the pixel moves by 0.05 px or less; the test asserts
  exactly that. Also a scene-graph test that a nearer surface inside a later, overlapping bounding box is
  still found.
- Picker comparison tests (roadmap M1), `crates/forge_reality_engine/tests/pick_equivalence.rs`: the
  schema and workflow pickers must return what ray picking returns, on every sampled pixel, plus a
  regression test that clicking the visible top of a child picks the child (see Fixed).
- `WorkflowScene::graph` and `object_id` (roadmap M1): the workflow's nodes as a `SceneGraph` with the
  flow's nesting (a container is its children's parent; box size is held as bounds, so it never scales
  them). Picking goes through `SceneGraph::raycast`. At 3,000 nodes a click takes about 0.16 ms (was
  0.45 to 0.8 ms). The graph mirrors `placements()`, which remains what the viewers read.
  `SceneGraph` and `ObjectArena` are now `Clone` and `Debug`.
- `SchemaScene::graph` and `object_id` (roadmap M1): the tables as a flat `SceneGraph`, box size held as
  bounds. `pick` goes through `SceneGraph::raycast` and `pick_with_index` casts the same ray, so both are
  now ray picking (they already agreed with it on every sampled pixel). At 5,000 tables a click went from
  0.73 to about 0.18 ms.
- `stress_scene_graph` and `pick_stress_scene` (roadmap M1): the stress scene as a flat `SceneGraph`.
  The WGPU `window_viewer` picks through it, replacing its screen-space triangle picker (they agreed
  except within 0.05 px of silhouettes); faces still count from either side, so imported meshes stay
  pickable. The one-off comparison test went with the old picker.
- `WorkflowScene::move_node`, `restore_layout` and `is_moved` (roadmap M1): the scene graph now decides
  where workflow nodes are. Moving a node moves everything it holds, and placements, picking,
  connections and the minimap follow. In the workflow viewer, Shift+arrows move the selected node and
  Shift+Backspace restores the layout. View only: no file is written, and containers do not resize.
- `Camera::rotation` and `Camera::view_matrix` (roadmap M1).
- `WorkflowScene::node_of` and `SchemaScene::table_of` (roadmap M1): from a graph id back to the node or
  table. The schema, workflow and WGPU window viewers now hold their selections as stable ids; the
  workflow viewer also its zoomed container and menu target. Ids belong to the loaded scene, and the
  viewers drop them when another one is loaded.

### Changed

- The keys of `forge-reality-graph-gpui` follow the original viewers: `F`, `T`, `I` views, `A` fit all,
  `R` reset, Enter focus, `N` / Shift+`N` next or previous node (no longer search matches), left and
  right arrows orbit, Shift+arrows move the selected box. `G` still flies close; `H` is gone.
- Arrowheads are solid triangles that face the camera and stay a readable size, instead of four thin
  strokes. In a `ConnectionBatch` a head is now one segment, from its back to its tip, marked by the new
  field `LineVertex::head`.
- `GpuMeshRenderer::set_smoothing` draws the scene with four samples per pixel; the graph viewer uses it.
- `set_edges_visible` no longer outlines objects only a few pixels wide on screen, which made large
  scenes look pale seen whole.
- `Camera` has a new public field, `projection`; code that lists every field must add it. The default
  keeps the old distances.
- The WGPU renderer's `lib.rs` is split into modules, and object positions are applied on the GPU. On a
  GTX 680, 47 of 48 reference renders are byte-identical to before and one differs by a single pixel.
- The camera, `Transform::transform_point` and both WGPU shaders rotate with quaternions instead of
  Euler sines and cosines; `yaw`, `pitch`, `roll` and `Transform::rotation` are unchanged as the public
  interface. Offscreen renders on a GTX 680 matched the old ones apart from single edge pixels, and
  results may differ from before in floating-point rounding.
- GPUI is pinned to Forge Super `63894e4` (was `0527843`).
- Camera zoom range widened to 0.005 to 200 so very large scenes can be framed
  and entered.
- Workflow auto layout: larger default gaps, action boxes thicker (depth 100)
  and flatter, and box heights shrink with the footprints on very large flows
  (they used to turn into towers).
- Schema layout is about six times faster at 5000 tables (5.6 s to about 0.9 s)
  by using the cheaper force formula and `rayon` for large groups. Layouts can
  differ slightly from before in floating-point rounding.

### Removed

- The standalone `graph_viewer` example, replaced by `forge-reality-graph-gpui`, and what only it used:
  the renderer's text overlays (`Overlay` and the `_with_overlay` methods) and the engine's
  `ScrollPanel`. Entries above that mention them describe steps on the way. Its check that a graph
  changed in place draws like a fresh upload is now part of the `connections` example.
- The CPU-painted `forge-reality-schema-viewer` and `forge-reality-workflow-viewer` programs, replaced by
  `forge-reality-graph-gpui`, which now opens the example workflow when no file is named, shows which
  container is zoomed into and logs selections with `FORGE_REALITY_LOG_EVENTS`. Not carried over: depth
  fog, and the `FORGE_FRAME_STATS` timings (`--measure` takes their place).

### Fixed

- In large graphs, whose boxes are scaled down, connections hung well above the boxes they join and
  looked drawn over them. Their height now follows the box's size.
- Schema connections run along the bottom of the tables, and the connections of a selected box are
  hidden by boxes in front of them instead of being drawn through them. A single connection selected by
  clicking it still shows through.
- Connections joining the same two boxes, in either direction, were drawn on top of each other. They now
  run side by side, and a schema's cardinality labels sit at different distances along them.
- With a layout file that places only some nodes, the automatically placed ones could land on those.
  They now move across the flow until clear. Files that place every node, or none, are laid out as before.
- The automatic workflow layout spaced neighbours as if each were the size of a single step, so
  containers overlapped what was beside them. Stages are now spaced by the members' sizes. Flows made of
  steps only, and flows whose layout file places every node, are laid out as before.
- `forge-reality-graph-gpui` dropped frames when maximized because it painted every box of the map again
  on each frame; the map's boxes are now an image redrawn only when they change. `--no-map` and
  `--no-names` help find such costs.
- `forge-reality-wgpu-gpui` never released the images of old frames, so its memory grew by about 48 MB a
  second.
- WGPU window colors were washed out: the first surface format offered was an sRGB one, which converted
  colors a second time. A format without that conversion is now preferred.
- The WGPU renderer ignored the camera's target, so panning and focusing had no effect there.
- The WGPU renderer's selection highlight was speckled: the object number was interpolated and then
  compared exactly. It is now passed flat, so the gold tint and outline are solid.
- `WorkflowScene::pick` chose a container instead of the child sitting on it. It compared the depth at
  each face's centre; on Order Processing with its saved layout that was wrong for 25.6% of the picked
  pixels in the isometric view (the viewer's default), and for 43.8% with the automatic layout, where it
  also confused overlapping unrelated nodes. It now casts the camera's ray at each box and takes the
  nearest surface. It is also faster: the per-label indexed pick at 3,000 nodes went from 175 ms to 17 ms,
  and a single click from 0.76 ms to 0.45 ms.
- Ray casting let a ray through the exact diagonal of a quad face (or aimed at a cube corner) slip
  between the two triangles and hit whatever was behind. Triangle edges now have a tolerance of 1e-5 of
  the triangle (about 0.01 px on a full-screen triangle).
- Labels floated above their boxes on large scenes (fixed world-space offset).
- Panning toward the horizon accelerated until every node left the screen;
  the pointer-following pan is now capped at 1.5 times the plain pan and a pan
  is kept within the scene's bounds.
- Picking and the screen index no longer consider nodes behind the camera.
- Dashed selection links (boxes were drawn over them).
- Workspace is clippy-clean with warnings denied.
