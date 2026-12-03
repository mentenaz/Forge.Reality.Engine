// SPDX-License-Identifier: GPL-3.0-or-later
//! Interactive 3D navigation of a database schema using the Forge Reality
//! Engine. Projection and picking come from the engine crate; this file only
//! paints and handles GPUI input.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use forge_reality_engine::{
    Camera, Minimap, ObjectId, ProjectedMesh, SchemaMatch, SchemaScene, box_screen_bounds,
    parse_schema,
};
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, FontWeight, IntoElement, KeyBinding,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Render,
    ScrollEvent, Window, WindowBounds, WindowOptions, actions, canvas, div, point, prelude::*, px,
    rgb, rgba, size,
};
use gpui_platform::application;

#[path = "viewer_common.rs"]
mod viewer_common;

use viewer_common::{
    FOG_MAX, MINIMAP_PADDING, MiniRect, MinimapPlacement, SearchKey, clip_polygon_to_rect, dim,
    edit_query, fade_color, fog_strength, minimap_rect, paint_minimap, truncate,
};

const DEFAULT_SCHEMA: &str = "examples/schemas/memory.json";
const CLICK_SLOP: f32 = 4.0;
/// How far past the schema's footprint (world units) a pan may go.
const PAN_BOUNDS_MARGIN: f32 = 0.5;
/// Width and outer margin of the table inspector panel on the right.
const INSPECTOR_WIDTH: f32 = 340.0;
const INSPECTOR_MARGIN: f32 = 16.0;
const SELECTED_COLOR: u32 = 0xffd24a;
const LINK_COLOR: u32 = 0x79edff;
/// Boxes shorter than this on screen get no name unless emphasised.
const MIN_LABELLED_BOX_PX: f32 = 8.0;
/// Approximate width of one label character at `text_sm`, for overlap tests.
const LABEL_CHAR_PX: f32 = 7.5;
/// Cell size of the grid used to detect overlapping labels.
const LABEL_CELL_PX: f32 = 8.0;
const DIMMED_LINK_COLOR: u32 = 0x1f3b52;
/// Link brightness (0..1) by on-screen length bucket, shortest to longest.
const LINK_FADE_LEVELS: [f32; 4] = [1.0, 0.7, 0.45, 0.25];
/// A link this fraction of the viewport's larger side gets the faintest level.
const LONG_LINK_FRACTION: f32 = 0.8;
/// Visible link count above which links dim in proportion and lose arrowheads.
const LINK_DENSITY_FULL: usize = 800;
/// Link count up to which the minimap draws links at full brightness.
const MINIMAP_LINKS_FULL: f32 = 150.0;
/// Lowest brightness multiplier the density fade may apply.
const MIN_DENSITY: f32 = 0.2;
/// Plain boxes smaller than this (px) are painted without an outline.
const OUTLINE_MIN_PX: f32 = 20.0;
/// Opt-in frame timing (`FORGE_FRAME_STATS=1`): average prepaint (projection)
/// and paint time over 60 frames, printed to stderr.
static PREPAINT_NANOS: AtomicU64 = AtomicU64::new(0);
static PAINT_NANOS: AtomicU64 = AtomicU64::new(0);
static LINK_NANOS: AtomicU64 = AtomicU64::new(0);
static LINK_COUNT: AtomicUsize = AtomicUsize::new(0);
static BOX_COUNT: AtomicUsize = AtomicUsize::new(0);
static DOT_COUNT: AtomicUsize = AtomicUsize::new(0);
static RENDER_NANOS: AtomicU64 = AtomicU64::new(0);
static BOX_BUILD_NANOS: AtomicU64 = AtomicU64::new(0);
static BOX_NANOS: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicUsize = AtomicUsize::new(0);

fn stats_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("FORGE_FRAME_STATS").is_some())
}

fn record_paint(nanos: u64, tables: usize, tiny: usize) {
    PAINT_NANOS.fetch_add(nanos, Ordering::Relaxed);
    BOX_COUNT.fetch_add(tables, Ordering::Relaxed);
    DOT_COUNT.fetch_add(tiny, Ordering::Relaxed);
    let frames = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    if frames >= 60 {
        let prepaint = PREPAINT_NANOS.swap(0, Ordering::Relaxed) as f64 / 60.0e6;
        let paint = PAINT_NANOS.swap(0, Ordering::Relaxed) as f64 / 60.0e6;
        let links = LINK_NANOS.swap(0, Ordering::Relaxed) as f64 / 60.0e6;
        let link_count = LINK_COUNT.swap(0, Ordering::Relaxed) / 60;
        let render = RENDER_NANOS.swap(0, Ordering::Relaxed) as f64 / 60.0e6;
        let build_ms = BOX_BUILD_NANOS.swap(0, Ordering::Relaxed) as f64 / 60.0e6;
        let boxes_ms = BOX_NANOS.swap(0, Ordering::Relaxed) as f64 / 60.0e6;
        let box_count = BOX_COUNT.swap(0, Ordering::Relaxed) / 60;
        let dot_count = DOT_COUNT.swap(0, Ordering::Relaxed) / 60;
        FRAMES.store(0, Ordering::Relaxed);
        eprintln!(
            "frame stats (avg of 60): render {render:.2} ms | project {prepaint:.2} ms | paint {paint:.2} ms = links {links:.2} ms              (~{link_count}) + boxes {boxes_ms:.2} ms [path build {build_ms:.2} ms] (~{box_count} full, ~{dot_count} dots)"
        );
    }
}

/// Plain boxes smaller than this (px) are painted as one flat dot instead of
/// a projected mesh: fewer paths and no per-box projection.
const TINY_BOX_PX: f32 = 10.0;
/// Most links drawn per frame when more are visible; an evenly spaced subset
/// is kept (the selection's links always are).
const MAX_DRAWN_LINKS: usize = 1500;
/// Flat colour of a tiny box before fog.
const TINY_BOX_COLOR: u32 = 0x2f7aa8;

const ARROW_LENGTH: f32 = 11.0;
const ARROW_HALF_ANGLE: f32 = 0.45;

/// How a table is drawn relative to the current selection.
#[derive(Clone, Copy, PartialEq)]
enum Emphasis {
    Normal,
    Selected,
    Related,
    Dimmed,
}

actions!(
    schema_viewer,
    [
        FrontView,
        TopView,
        IsometricView,
        ResetView,
        OrbitLeft,
        OrbitRight,
        NextTable,
        FocusSelected,
        FitView,
        OpenSearch,
        ClearSelection
    ]
);

#[derive(Clone, Copy, PartialEq)]
enum DragMode {
    Orbit,
    Pan,
}

/// State of the open search box.
struct SearchState {
    query: String,
    results: Vec<SchemaMatch>,
    cursor: usize,
}

struct SchemaViewer {
    focus_handle: FocusHandle,
    scene: Rc<SchemaScene>,
    camera: Camera,
    /// The selected table, by its stable graph id (read with `selected`).
    selection: Option<ObjectId>,
    last_pointer: Option<[f32; 2]>,
    press_origin: Option<[f32; 2]>,
    drag_mode: Option<DragMode>,
    focus_goal: Option<[f32; 3]>,
    /// Window size from the last render, for focusing past the inspector.
    viewport: [f32; 2],
    search: Option<SearchState>,
    /// `true` while the pointer is dragging the minimap view marker.
    minimap_drag: bool,
}

impl SchemaViewer {
    fn new(scene: SchemaScene, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        // Animate the camera target toward the focus goal.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                if this
                    .update(cx, |viewer, cx| {
                        if let Some(goal) = viewer.focus_goal {
                            if viewer.camera.move_target_toward(goal, 0.2) {
                                viewer.focus_goal = None;
                            }
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let viewport = window.viewport_size();
        let mut viewer = Self {
            focus_handle,
            scene: Rc::new(scene),
            camera: Camera::default(),
            selection: None,
            last_pointer: None,
            press_origin: None,
            drag_mode: None,
            focus_goal: None,
            viewport: [viewport.width.as_f32(), viewport.height.as_f32()],
            search: None,
            minimap_drag: false,
        };
        viewer.fit_all(viewport.width.as_f32(), viewport.height.as_f32());
        viewer
    }

    /// Frames every table in a viewport of the given size.
    fn fit_all(&mut self, width: f32, height: f32) {
        let corners: Vec<[f32; 3]> = self
            .scene
            .nodes()
            .iter()
            .flat_map(|node| {
                let t = node.transform;
                (0..8).map(move |corner| {
                    [
                        t.translation[0]
                            + if corner & 1 == 0 {
                                -t.scale[0]
                            } else {
                                t.scale[0]
                            },
                        t.translation[1]
                            + if corner & 2 == 0 {
                                -t.scale[1]
                            } else {
                                t.scale[1]
                            },
                        t.translation[2]
                            + if corner & 4 == 0 {
                                -t.scale[2]
                            } else {
                                t.scale[2]
                            },
                    ]
                })
            })
            .collect();
        self.camera.fit_to_points(&corners, width, height, 0.12);
    }

    /// Switches to a view preset while keeping the current target.
    fn set_view(&mut self, view: Camera, cx: &mut Context<Self>) {
        self.camera = Camera {
            target: self.camera.target,
            ..view
        };
        cx.notify();
    }

    fn reset_view(&mut self, window: &Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        self.selection = None;
        self.focus_goal = None;
        self.camera = Camera::default();
        self.fit_all(viewport.width.as_f32(), viewport.height.as_f32());
        cx.notify();
    }

    fn fit_view(&mut self, _: &FitView, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        self.focus_goal = None;
        self.fit_all(viewport.width.as_f32(), viewport.height.as_f32());
        cx.notify();
    }

    /// The selected table's index.
    fn selected(&self) -> Option<usize> {
        self.selection.and_then(|id| self.scene.table_of(id))
    }

    fn select(&mut self, table: Option<usize>) {
        self.selection = table.and_then(|table| self.scene.object_id(table));
    }

    fn focus_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(center) = self
            .selected()
            .and_then(|index| self.scene.node_center(index))
        {
            // The inspector covers the right of the window: put the table in
            // the middle of the free area so its linked tables stay visible.
            let [width, height] = self.viewport;
            let shift = ((INSPECTOR_WIDTH + 2.0 * INSPECTOR_MARGIN) / 2.0).min(width * 0.3);
            self.focus_goal =
                Some(
                    self.camera
                        .target_for_screen_offset(center, [-shift, 0.0], width, height),
                );
            cx.notify();
        }
    }

    fn begin_drag(&mut self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {
        let position = [event.position.x.as_f32(), event.position.y.as_f32()];
        self.last_pointer = Some(position);
        let pan =
            event.button == MouseButton::Right || event.modifiers.shift || event.modifiers.control;
        self.drag_mode = Some(if pan { DragMode::Pan } else { DragMode::Orbit });
        self.press_origin = (!pan).then_some(position);
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.minimap_drag {
            if event.pressed_button.is_some() {
                let position = [event.position.x.as_f32(), event.position.y.as_f32()];
                self.minimap_move_to(position, window, false, cx);
            } else {
                self.minimap_drag = false;
            }
            return;
        }
        let (Some(mode), Some(_)) = (self.drag_mode, event.pressed_button) else {
            self.last_pointer = None;
            self.drag_mode = None;
            return;
        };
        let current = [event.position.x.as_f32(), event.position.y.as_f32()];
        if let Some(previous) = self.last_pointer {
            let delta = [current[0] - previous[0], current[1] - previous[1]];
            match mode {
                DragMode::Orbit => self.camera.orbit(delta[0] * 0.01, delta[1] * 0.01),
                DragMode::Pan => {
                    let viewport = window.viewport_size();
                    self.focus_goal = None;
                    // Follow the ground point under the pointer, so panning
                    // is 1:1 even when zoomed in on the near side.
                    self.camera.pan_on_plane(
                        previous,
                        current,
                        viewport.width.as_f32(),
                        viewport.height.as_f32(),
                        0.0,
                    );
                    // Never let a pan carry the view off the schema.
                    if let Some((min, max)) = self.scene.footprint_bounds() {
                        self.camera
                            .clamp_target_to_bounds(min, max, PAN_BOUNDS_MARGIN);
                    }
                }
            }
            cx.notify();
        }
        self.last_pointer = Some(current);
    }

    fn end_drag(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.minimap_drag = false;
        self.last_pointer = None;
        self.drag_mode = None;
        let Some(origin) = self.press_origin.take() else {
            return;
        };
        let position = [event.position.x.as_f32(), event.position.y.as_f32()];
        let moved = (position[0] - origin[0]).hypot(position[1] - origin[1]);
        if moved > CLICK_SLOP {
            return;
        }
        let viewport = window.viewport_size();
        let picked = self.scene.pick(
            &self.camera,
            position[0],
            position[1],
            viewport.width.as_f32(),
            viewport.height.as_f32(),
        );
        self.select(picked);
        if event.click_count >= 2 {
            self.focus_selected(cx);
        }
        cx.notify();
    }

    /// Minimap and world bounds for the current window size.
    fn minimap_for(&self, window: &Window) -> Option<MinimapPlacement> {
        let viewport = window.viewport_size();
        let (left, top, panel_width, panel_height) =
            minimap_rect(viewport.width.as_f32(), viewport.height.as_f32());
        let (min, max) = self.scene.footprint_bounds()?;
        let map = Minimap::fit(min, max, panel_width, panel_height, MINIMAP_PADDING)?;
        Some((map, min, max, left, top))
    }

    /// Moves the camera target to the world point under a window position
    /// that lies on the minimap, optionally easing there.
    fn minimap_move_to(
        &mut self,
        position: [f32; 2],
        window: &Window,
        animate: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((map, min, max, left, top)) = self.minimap_for(window) else {
            return;
        };
        let [x, z] = map.to_world([position[0] - left, position[1] - top]);
        let target = [
            x.clamp(min[0], max[0]),
            self.camera.target[1],
            z.clamp(min[1], max[1]),
        ];
        if animate {
            self.focus_goal = Some(target);
        } else {
            self.focus_goal = None;
            self.camera.target = target;
        }
        cx.notify();
    }

    fn minimap_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.minimap_drag = true;
        let position = [event.position.x.as_f32(), event.position.y.as_f32()];
        self.minimap_move_to(position, window, true, cx);
    }

    /// Scrolling over the minimap moves along Z instead of zooming.
    fn minimap_scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some((map, min, max, _, _)) = self.minimap_for(window) else {
            return;
        };
        let delta = event.delta.pixel_delta(px(40.0)).y.as_f32();
        self.focus_goal = None;
        self.camera.target[2] = (self.camera.target[2] + delta / map.scale()).clamp(min[1], max[1]);
        cx.notify();
    }

    fn open_search(&mut self, _: &OpenSearch, _: &mut Window, cx: &mut Context<Self>) {
        self.search = Some(SearchState {
            query: String::new(),
            results: Vec::new(),
            cursor: 0,
        });
        cx.notify();
    }

    /// Handles typing while the search box is open.
    fn search_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        let mut query = search.query.clone();
        match edit_query(event, &mut query) {
            SearchKey::Close => self.search = None,
            SearchKey::Commit => {
                let hit = search.results.get(search.cursor).map(|hit| hit.table);
                self.search = None;
                if let Some(table) = hit {
                    self.select(Some(table));
                    self.focus_selected(cx);
                }
            }
            SearchKey::Up => search.cursor = search.cursor.saturating_sub(1),
            SearchKey::Down => {
                if search.cursor + 1 < search.results.len() {
                    search.cursor += 1;
                }
            }
            SearchKey::Edited => {
                search.results = self.scene.schema().search(&query);
                search.query = query;
                search.cursor = 0;
            }
            SearchKey::Ignored => {}
        }
        cx.notify();
    }

    /// How every table should be drawn given the search or the selection.
    fn emphases(&self) -> Vec<Emphasis> {
        let count = self.scene.nodes().len();
        if let Some(search) = &self.search
            && !search.results.is_empty()
        {
            let current = search.results[search.cursor.min(search.results.len() - 1)].table;
            let mut hit = vec![false; count];
            for result in &search.results {
                if result.table < count {
                    hit[result.table] = true;
                }
            }
            return (0..count)
                .map(|index| {
                    if index == current {
                        Emphasis::Selected
                    } else if hit[index] {
                        Emphasis::Related
                    } else {
                        Emphasis::Dimmed
                    }
                })
                .collect();
        }
        match self.selected() {
            None => vec![Emphasis::Normal; count],
            Some(selected) => {
                let related = self.scene.related_tables(selected);
                (0..count)
                    .map(|index| {
                        if index == selected {
                            Emphasis::Selected
                        } else if related.contains(&index) {
                            Emphasis::Related
                        } else {
                            Emphasis::Dimmed
                        }
                    })
                    .collect()
            }
        }
    }

    fn zoom(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(40.0)).y.as_f32();
        self.camera.zoom_by((-delta * 0.002).exp());
        cx.notify();
    }

    fn next_table(&mut self, _: &NextTable, _: &mut Window, cx: &mut Context<Self>) {
        let count = self.scene.nodes().len();
        if count > 0 {
            let next = self.selected().map_or(0, |index| (index + 1) % count);
            self.select(Some(next));
            self.focus_selected(cx);
            cx.notify();
        }
    }

    fn focus_selected_action(&mut self, _: &FocusSelected, _: &mut Window, cx: &mut Context<Self>) {
        self.focus_selected(cx);
    }

    fn clear_selection(&mut self, _: &ClearSelection, _: &mut Window, cx: &mut Context<Self>) {
        self.selection = None;
        cx.notify();
    }
}

impl Focusable for SchemaViewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SchemaViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let camera = self.camera;
        let selected = self.selected();
        let scene = Rc::clone(&self.scene);
        let viewport = window.viewport_size();
        let (width, height) = (viewport.width.as_f32(), viewport.height.as_f32());
        self.viewport = [width, height];

        let render_started = stats_enabled().then(Instant::now);
        let emphases = Rc::new(self.emphases());
        let paint_emphases = Rc::clone(&emphases);

        // One index per frame answers every label-occlusion question quickly.
        let screen_index = scene.screen_index(&camera, width, height);

        // Label declutter: gather every candidate, then place them greedily
        // (selection first, then nearest first) and skip any whose rectangle
        // would overlap one already placed, so names thin out when zoomed out.
        let mut candidates = Vec::new();
        for node in scene.nodes() {
            let mut top = node.transform.translation;
            // Anchor exactly on the box top; the gap is in pixels so it
            // neither floats on shrunken big schemas nor grows with zoom.
            top[1] += node.transform.scale[1];
            let [x, y] = camera.project_point(top, width, height);
            if !(x >= -100.0 && x <= width + 100.0 && y >= -20.0 && y <= height + 20.0) {
                continue;
            }
            let emphasis = emphases[node.table_index];
            if emphasis == Emphasis::Normal {
                // Skip names of boxes too small on screen to be worth reading.
                let mut bottom = node.transform.translation;
                bottom[1] -= node.transform.scale[1];
                let box_height = (camera.project_point(bottom, width, height)[1] - y).abs();
                if box_height < MIN_LABELLED_BOX_PX {
                    continue;
                }
            }
            // Hide the label only when a nearer table is drawn over its anchor.
            let own_depth =
                camera.project_point_with_depth(node.transform.translation, width, height)[2];
            let covered_by_nearer_table = scene
                .pick_with_index(&screen_index, &camera, x, y + 12.0, width, height)
                .filter(|hit| *hit != node.table_index)
                .and_then(|hit| scene.node_center(hit))
                .is_some_and(|center| {
                    camera.project_point_with_depth(center, width, height)[2] < own_depth
                });
            if covered_by_nearer_table {
                continue;
            }
            let priority = match emphasis {
                Emphasis::Selected => 0,
                Emphasis::Related => 1,
                Emphasis::Normal => 2,
                Emphasis::Dimmed => 3,
            };
            candidates.push((priority, own_depth, x, y, node.table_index));
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let label_depths = candidates
            .iter()
            .fold((f32::MAX, f32::MIN), |r, c| (r.0.min(c.1), r.1.max(c.1)));

        let mut occupied: HashSet<(i32, i32)> = HashSet::new();
        let mut labels = Vec::new();
        for (priority, depth, x, y, table_index) in candidates {
            let name = &scene.schema().tables[table_index].name;
            let label_width = name.chars().count() as f32 * LABEL_CHAR_PX + 8.0;
            let (left, right) = (x - label_width / 2.0, x + label_width / 2.0);
            let (upper, lower) = (y - 24.0, y - 4.0);
            let cells = |cell: f32| (cell / LABEL_CELL_PX).floor() as i32;
            let (x0, x1, y0, y1) = (cells(left), cells(right), cells(upper), cells(lower));
            let free = (x0..=x1).all(|cx| (y0..=y1).all(|cy| !occupied.contains(&(cx, cy))));
            // The selection always keeps its label, even over other text.
            if !free && priority != 0 {
                continue;
            }
            for cx in x0..=x1 {
                for cy in y0..=y1 {
                    occupied.insert((cx, cy));
                }
            }
            let color = match priority {
                0 => SELECTED_COLOR,
                1 => 0xdcecff,
                3 => 0x4a6580,
                _ => fade_color(0xdcecff, fog_strength(depth, label_depths)),
            };
            labels.push(
                div()
                    .absolute()
                    .left(px(x - 90.0))
                    .top(px(y - 24.0))
                    .w(px(180.0))
                    .text_center()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(color))
                    .child(name.clone()),
            );
        }

        let link_labels = scene
            .links()
            .iter()
            .zip(&scene.schema().relations)
            .enumerate()
            .filter_map(|(link_index, (&(from, to), relation))| {
                // Cardinality labels only for the selected table's links; on a
                // big schema they would otherwise litter the whole scene.
                if selected != Some(from) && selected != Some(to) {
                    return None;
                }
                let (a, b) = scene.link_anchors(link_index)?;
                let middle = [
                    (a[0] + b[0]) / 2.0,
                    (a[1] + b[1]) / 2.0,
                    (a[2] + b[2]) / 2.0,
                ];
                let [x, y] = camera.project_point(middle, width, height);
                if !(x >= -100.0 && x <= width + 100.0 && y >= -20.0 && y <= height + 20.0) {
                    return None;
                }
                if scene
                    .pick_with_index(&screen_index, &camera, x, y, width, height)
                    .is_some()
                {
                    return None;
                }
                let color = SELECTED_COLOR;
                Some(
                    div()
                        .absolute()
                        .left(px(x - 20.0))
                        .top(px(y - 9.0))
                        .w(px(40.0))
                        .text_center()
                        .text_xs()
                        .text_color(rgb(color))
                        .child(relation.cardinality.clone()),
                )
            })
            .collect::<Vec<_>>();

        if let Some(started) = render_started {
            RENDER_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
        }

        let detail = selected.and_then(|index| {
            let table = scene.schema().tables.get(index)?;
            let column_links = scene.column_links(index);
            Some(
                div()
                    .absolute()
                    .right(px(INSPECTOR_MARGIN))
                    .top(px(INSPECTOR_MARGIN))
                    .w(px(INSPECTOR_WIDTH))
                    .max_h(px((height - 32.0).max(120.0)))
                    .overflow_hidden()
                    .p_3()
                    .rounded_md()
                    .bg(rgb(0x0b1a2e))
                    .border_1()
                    .border_color(rgb(0x1f4b73))
                    .text_sm()
                    .text_color(rgb(0xdcecff))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(SELECTED_COLOR))
                            .child(table.name.clone()),
                    )
                    .children(table.columns.iter().map(|column| {
                        let links = column_links
                            .iter()
                            .filter(|link| link.column == column.name)
                            .map(|link| {
                                format!(
                                    "{} {}.{} ({})",
                                    if link.outgoing { "->" } else { "<-" },
                                    link.other_table,
                                    link.other_column,
                                    link.cardinality
                                )
                            })
                            .collect::<Vec<_>>();
                        let linked = !links.is_empty();
                        div()
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .text_color(rgb(if linked { LINK_COLOR } else { 0xdcecff }))
                                    .child(column.name.clone())
                                    .child(
                                        div()
                                            .text_color(rgb(0x8db8da))
                                            .child(column.data_type.clone()),
                                    ),
                            )
                            .children(links.into_iter().map(|line| {
                                div()
                                    .pl_3()
                                    .text_xs()
                                    .text_color(rgb(LINK_COLOR))
                                    .child(line)
                            }))
                    })),
            )
        });

        let minimap_panel = scene.footprint_bounds().and_then(|(min, max)| {
            let (left, top, panel_width, panel_height) = minimap_rect(width, height);
            let map = Minimap::fit(min, max, panel_width, panel_height, MINIMAP_PADDING)?;

            let rects: Vec<MiniRect> = scene
                .nodes()
                .iter()
                .map(|node| {
                    let t = node.transform;
                    let a = map
                        .to_panel([t.translation[0] - t.scale[0], t.translation[2] - t.scale[2]]);
                    let b = map
                        .to_panel([t.translation[0] + t.scale[0], t.translation[2] + t.scale[2]]);
                    let emphasis = emphases[node.table_index];
                    let base = 0x542a83;
                    MiniRect {
                        x: a[0],
                        y: a[1],
                        w: (b[0] - a[0]).max(2.0),
                        h: (b[1] - a[1]).max(2.0),
                        fill: if emphasis == Emphasis::Dimmed {
                            dim(base)
                        } else {
                            base
                        },
                        outline: match emphasis {
                            Emphasis::Selected => Some(SELECTED_COLOR),
                            Emphasis::Related => Some(LINK_COLOR),
                            _ => None,
                        },
                    }
                })
                .collect();

            // Thousands of links at full brightness fill the panel solid.
            let minimap_density =
                (MINIMAP_LINKS_FULL / scene.links().len().max(1) as f32).clamp(0.12, 1.0);
            let lines: Vec<([f32; 2], [f32; 2], u32)> = scene
                .links()
                .iter()
                .filter_map(|&(from, to)| {
                    let a = scene.node_center(from)?;
                    let b = scene.node_center(to)?;
                    let dimmed =
                        emphases[from] == Emphasis::Dimmed || emphases[to] == Emphasis::Dimmed;
                    let base = if dimmed { dim(LINK_COLOR) } else { LINK_COLOR };
                    Some((
                        map.to_panel([a[0], a[2]]),
                        map.to_panel([b[0], b[2]]),
                        fade_color(base, minimap_density),
                    ))
                })
                .collect();

            // The ground area currently on screen, clipped to the panel so a
            // tilted view keeps its true shape instead of hugging the edges.
            let view_area: Option<Vec<[f32; 2]>> =
                [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]]
                    .iter()
                    .map(|corner| {
                        camera
                            .unproject_to_plane(*corner, width, height, 0.0)
                            .map(|ground| map.to_panel([ground[0], ground[2]]))
                    })
                    .collect::<Option<Vec<_>>>()
                    .map(|corners| clip_polygon_to_rect(&corners, panel_width, panel_height))
                    .filter(|clipped| clipped.len() >= 3);

            Some(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(panel_width))
                    .h(px(panel_height))
                    .rounded_md()
                    .bg(rgb(0x0b1a2e))
                    .border_1()
                    .border_color(rgb(0x1f4b73))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::minimap_down))
                    .on_scroll(cx.listener(Self::minimap_scroll))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                paint_minimap(bounds, &rects, &lines, view_area.as_deref(), window)
                            },
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
        });

        let search_box = self.search.as_ref().map(|search| {
            let start = if search.cursor >= 8 {
                search.cursor - 7
            } else {
                0
            };
            let rows = search
                .results
                .iter()
                .enumerate()
                .skip(start)
                .take(8)
                .map(|(position, hit)| {
                    let table = &scene.schema().tables[hit.table];
                    div()
                        .flex()
                        .justify_between()
                        .px_2()
                        .when(position == search.cursor, |row| row.bg(rgb(0x16324f)))
                        .text_xs()
                        .child(
                            div()
                                .text_color(rgb(if position == search.cursor {
                                    SELECTED_COLOR
                                } else {
                                    0xdcecff
                                }))
                                .child(truncate(&table.name, 32)),
                        )
                        .child(
                            div()
                                .text_color(rgb(0x8db8da))
                                .child(truncate(hit.column.as_deref().unwrap_or(""), 30)),
                        )
                })
                .collect::<Vec<_>>();
            let hint = if search.query.trim().is_empty() {
                Some("Type a table, column or type | Up/Down | Enter: go | Esc: close")
            } else if search.results.is_empty() {
                Some("No matches")
            } else {
                None
            };
            div()
                .absolute()
                .left(px(((width - 520.0) / 2.0).max(8.0)))
                .top(px(48.0))
                .w(px(520.0))
                .p_3()
                .rounded_md()
                .bg(rgb(0x0b1a2e))
                .border_1()
                .border_color(rgb(0x1f4b73))
                .text_color(rgb(0xdcecff))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(div().text_sm().child(format!("Search: {}|", search.query)))
                .children(
                    hint.map(|text| div().mt_1().text_xs().text_color(rgb(0x8db8da)).child(text)),
                )
                .children(rows)
        });

        let paint_scene = Rc::clone(&scene);
        div()
            .id("schema-viewer")
            .key_context(if self.search.is_some() {
                "SchemaViewerSearch"
            } else {
                "SchemaViewer"
            })
            .on_key_down(cx.listener(Self::search_key))
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &FrontView, _, cx| this.set_view(Camera::front(), cx)))
            .on_action(cx.listener(|this, _: &TopView, _, cx| this.set_view(Camera::top(), cx)))
            .on_action(
                cx.listener(|this, _: &IsometricView, _, cx| this.set_view(Camera::isometric(), cx)),
            )
            .on_action(cx.listener(|this, _: &ResetView, window, cx| this.reset_view(window, cx)))
            .on_action(cx.listener(|this, _: &OrbitLeft, _, cx| {
                this.camera.orbit(-0.2, 0.0);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OrbitRight, _, cx| {
                this.camera.orbit(0.2, 0.0);
                cx.notify();
            }))
            .on_action(cx.listener(Self::focus_selected_action))
            .on_action(cx.listener(Self::next_table))
            .on_action(cx.listener(Self::fit_view))
            .on_action(cx.listener(Self::open_search))
            .on_action(cx.listener(Self::clear_selection))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::begin_drag))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::begin_drag))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_drag))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::end_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end_drag))
            .on_mouse_up_out(MouseButton::Right, cx.listener(Self::end_drag))
            .on_scroll(cx.listener(Self::zoom))
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x07111f))
            .child(
                canvas(
                    move |bounds, _, _| {
                        let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
                        // Off-screen and behind-the-camera tables are skipped.
                        // Tiny plain boxes skip the full mesh projection and
                        // are painted as flat dots.
                        let started = stats_enabled().then(Instant::now);
                        let mut full = Vec::new();
                        let mut tiny = Vec::new();
                        for node in paint_scene.nodes() {
                            let [x0, y0, x1, y1] = box_screen_bounds(&camera, &node.transform, w, h);
                            if x1 < 0.0 || y1 < 0.0 || x0 > w || y0 > h {
                                continue;
                            }
                            if camera.is_behind_near_plane(node.transform.translation) {
                                continue;
                            }
                            let extent = (x1 - x0).max(y1 - y0);
                            if extent < TINY_BOX_PX
                                && paint_emphases[node.table_index] == Emphasis::Normal
                            {
                                tiny.push((node.table_index, [x0, y0, x1, y1]));
                            } else {
                                full.push((
                                    node.table_index,
                                    paint_scene.box_mesh().project(&camera, &node.transform, w, h),
                                ));
                            }
                        }
                        if let Some(started) = started {
                            PREPAINT_NANOS
                                .fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
                        }
                        (full, tiny)
                    },
                    move |bounds, (projected, tiny), window, _| {
                        let started = stats_enabled().then(Instant::now);
                        let counts = (projected.len(), tiny.len());
                        paint_viewport(
                            bounds,
                            &projected,
                            &tiny,
                            &scene,
                            &camera,
                            selected,
                            &emphases,
                            window,
                        );
                        if let Some(started) = started {
                            record_paint(started.elapsed().as_nanos() as u64, counts.0, counts.1);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(labels)
            .children(link_labels)
            .children(detail)
            .children(minimap_panel)
            .children(search_box)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .px(px(16.0))
                    .py(px(6.0))
                    // Opaque enough that links and boxes behind never muddy the text.
                    .bg(rgba(0x07111fe6))
                    .border_t_1()
                    .border_color(rgb(0x1f4b73))
                    .text_sm()
                    .text_color(rgb(0x8db8da))
                    .child(
                        "Drag: orbit | Right/Shift/Ctrl-drag: pan | Wheel: zoom | Click: select | Double-click/Enter/N: focus | Esc: clear | Minimap: click, drag or scroll | /: search | A: fit all | F/T/I: views | R: reset",
                    ),
            )
    }
}

// One frame's worth of inputs, each used once; a context struct would only
// move the same eight values around.
#[allow(clippy::too_many_arguments)]
fn paint_viewport(
    bounds: Bounds<gpui::Pixels>,
    projected: &[(usize, ProjectedMesh)],
    tiny: &[(usize, [f32; 4])],
    scene: &SchemaScene,
    camera: &Camera,
    selected: Option<usize>,
    emphases: &[Emphasis],
    window: &mut Window,
) {
    let origin = bounds.origin;
    let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
    let to_point = |p: [f32; 2]| point(origin.x + px(p[0]), origin.y + px(p[1]));

    let link_started = stats_enabled().then(Instant::now);
    // Relation links first so table boxes cover anything behind them, except
    // the selection's links (highlighted), which are painted after the boxes. The rest fade with their
    // on-screen length (long links cause the "hairball") in a few brightness
    // buckets, since a path has a single colour; off-screen links are skipped.
    let mut highlighted = PathBuilder::stroke(px(2.5));
    let mut faded: Vec<PathBuilder> = LINK_FADE_LEVELS
        .iter()
        .map(|_| PathBuilder::stroke(px(if selected.is_some() { 1.0 } else { 1.5 })))
        .collect();
    let long_link = width.max(height) * LONG_LINK_FRACTION;
    // Visible links first: how many there are sets how bright each one is.
    let visible = scene
        .links()
        .iter()
        .enumerate()
        .filter_map(|(link_index, &(from, to))| {
            let (start, end) = scene.link_anchors(link_index)?;
            let start = camera.project_point(start, width, height);
            let end = camera.project_point(end, width, height);
            let off_screen = (start[0] < 0.0 && end[0] < 0.0)
                || (start[0] > width && end[0] > width)
                || (start[1] < 0.0 && end[1] < 0.0)
                || (start[1] > height && end[1] > height);
            (!off_screen).then_some((from, to, start, end))
        })
        .collect::<Vec<_>>();
    let visible = if visible.len() > MAX_DRAWN_LINKS {
        let stride = visible.len().div_ceil(MAX_DRAWN_LINKS);
        visible
            .into_iter()
            .enumerate()
            .filter(|(position, (from, to, _, _))| {
                position % stride == 0 || selected.is_some_and(|s| s == *from || s == *to)
            })
            .map(|(_, link)| link)
            .collect()
    } else {
        visible
    };
    let visible_link_count = visible.len();
    let crowded = visible.len() > LINK_DENSITY_FULL;
    let density = (LINK_DENSITY_FULL as f32 / visible.len().max(1) as f32).clamp(MIN_DENSITY, 1.0);
    if crowded {
        // Thin strokes when crowded; the highlighted links keep their width.
        faded = LINK_FADE_LEVELS
            .iter()
            .map(|_| PathBuilder::stroke(px(1.0)))
            .collect();
    }
    for (from, to, start, end) in visible {
        let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
        let length = dx.hypot(dy);
        let builder = match selected {
            Some(index) if index == from || index == to => &mut highlighted,
            _ => {
                let level =
                    ((length / long_link).clamp(0.0, 1.0) * LINK_FADE_LEVELS.len() as f32) as usize;
                &mut faded[level.min(LINK_FADE_LEVELS.len() - 1)]
            }
        };
        builder.move_to(to_point(start));
        builder.line_to(to_point(end));

        // Arrowhead at the `to` end, pointing along from -> to; dropped when
        // there are so many links that the heads would just be noise.
        if length > ARROW_LENGTH && (!crowded || selected.is_some_and(|s| s == from || s == to)) {
            let angle = dy.atan2(dx);
            for side in [-1.0_f32, 1.0] {
                let wing = angle + std::f32::consts::PI + side * ARROW_HALF_ANGLE;
                builder.move_to(to_point(end));
                builder.line_to(to_point([
                    end[0] + wing.cos() * ARROW_LENGTH,
                    end[1] + wing.sin() * ARROW_LENGTH,
                ]));
            }
        }
    }
    // Faintest (longest) first so brighter short links stay on top.
    let base = if selected.is_some() {
        DIMMED_LINK_COLOR
    } else {
        LINK_COLOR
    };
    for (builder, strength) in faded.into_iter().zip(LINK_FADE_LEVELS).rev() {
        if let Ok(path) = builder.build() {
            window.paint_path(path, rgb(fade_color(base, strength * density)));
        }
    }

    if let Some(started) = link_started {
        LINK_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
        LINK_COUNT.fetch_add(visible_link_count, Ordering::Relaxed);
    }

    // Paint each table as a unit (faces, then outline), far to near, so the
    // edges of a box behind another are covered by the nearer box.
    let mut order = projected.iter().collect::<Vec<_>>();
    let mesh_depth = |mesh: &ProjectedMesh| {
        mesh.faces.iter().map(|face| face.depth).sum::<f32>() / mesh.faces.len().max(1) as f32
    };
    order.sort_by(|left, right| mesh_depth(&left.1).total_cmp(&mesh_depth(&right.1)));

    let box_started = stats_enabled().then(Instant::now);
    // Distance fog: blend each table toward the background by how far it is
    // from the camera relative to the visible tables.
    let depth_of = |index: usize| {
        scene.node_center(index).map_or(0.0, |center| {
            camera.project_point_with_depth(center, width, height)[2]
        })
    };
    let depth_range = projected
        .iter()
        .map(|(index, _)| *index)
        .chain(tiny.iter().map(|(index, _)| *index))
        .map(depth_of)
        .fold((f32::MAX, f32::MIN), |r, d| (r.0.min(d), r.1.max(d)));

    // Tiny boxes: one fill path per fog bucket, painted before the full ones.
    const DOT_BUCKETS: usize = 4;
    let mut dots: Vec<PathBuilder> = (0..DOT_BUCKETS).map(|_| PathBuilder::fill()).collect();
    for (index, [x0, y0, x1, y1]) in tiny {
        let fog = fog_strength(depth_of(*index), depth_range);
        let bucket = (((1.0 - fog) / FOG_MAX) * (DOT_BUCKETS - 1) as f32).round() as usize;
        let dot = &mut dots[bucket.min(DOT_BUCKETS - 1)];
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hw, hh) = (((x1 - x0) / 2.0).max(1.0), ((y1 - y0) / 2.0).max(1.0));
        dot.move_to(to_point([cx - hw, cy - hh]));
        dot.line_to(to_point([cx + hw, cy - hh]));
        dot.line_to(to_point([cx + hw, cy + hh]));
        dot.line_to(to_point([cx - hw, cy + hh]));
        dot.close();
    }
    for (bucket, dot) in dots.into_iter().enumerate().rev() {
        let fog = 1.0 - FOG_MAX * bucket as f32 / (DOT_BUCKETS - 1) as f32;
        if let Ok(path) = dot.build() {
            window.paint_path(path, rgb(fade_color(TINY_BOX_COLOR, fog)));
        }
    }

    // Phase 1: build every box's paths; phase 2: paint them in far-to-near
    // order. Measured on 5000 tables: building is ~30% of the box cost and
    // `paint_path` (main thread only) the rest, so threading the build gained
    // nothing and was removed.
    let jobs = order
        .iter()
        .map(|(index, mesh)| {
            let emphasis = emphases[*index];
            let fog = if matches!(emphasis, Emphasis::Normal) {
                fog_strength(depth_of(*index), depth_range)
            } else {
                1.0
            };
            (mesh, emphasis, fog)
        })
        .collect::<Vec<_>>();
    let build_started = stats_enabled().then(Instant::now);
    let built: Vec<Vec<(gpui::Path, u32)>> = jobs
        .iter()
        .map(|(mesh, emphasis, fog)| build_box_paths(mesh, *emphasis, *fog, origin))
        .collect();
    if let Some(started) = build_started {
        BOX_BUILD_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
    for paths in built {
        for (path, color) in paths {
            window.paint_path(path, rgb(color));
        }
    }

    // The selected table's links go on top of the boxes: drawn underneath,
    // every box in front of a link would cut it into dashes and hide where
    // it goes.
    if let Ok(path) = highlighted.build() {
        window.paint_path(path, rgb(SELECTED_COLOR));
    }
    if let Some(started) = box_started {
        BOX_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
}

/// Builds the paths for one box in paint order: visible faces far to near,
/// then the outline (skipped for mid-size plain boxes). Pure, so boxes can be
/// built on any thread.
fn build_box_paths(
    mesh: &ProjectedMesh,
    emphasis: Emphasis,
    fog: f32,
    origin: gpui::Point<gpui::Pixels>,
) -> Vec<(gpui::Path, u32)> {
    let to_point = |p: [f32; 2]| point(origin.x + px(p[0]), origin.y + px(p[1]));
    let mut paths = Vec::new();
    let mut faces = mesh.faces.iter().collect::<Vec<_>>();
    faces.sort_by(|left, right| left.depth.total_cmp(&right.depth));
    for face in faces {
        // Faces turned away from the camera are always hidden behind the
        // box's own front faces, so painting them is wasted work.
        if !face.visible {
            continue;
        }
        let Some(first) = face.points.first() else {
            continue;
        };
        let mut path = PathBuilder::fill();
        path.move_to(to_point(*first));
        for vertex in face.points.iter().skip(1) {
            path.line_to(to_point(*vertex));
        }
        path.close();
        if let Ok(path) = path.build() {
            let color = if emphasis == Emphasis::Dimmed {
                dim(face.color)
            } else {
                fade_color(face.color, fog)
            };
            paths.push((path, color));
        }
    }

    let size = mesh
        .vertices
        .iter()
        .fold([f32::MAX, f32::MIN, f32::MAX, f32::MIN], |b, v| {
            [
                b[0].min(v[0]),
                b[1].max(v[0]),
                b[2].min(v[1]),
                b[3].max(v[1]),
            ]
        });
    let box_px = (size[1] - size[0]).max(size[3] - size[2]).max(0.0);
    // Mid-size plain boxes get no outline: their shaded faces already show
    // the form, and it saves a stroke path per box.
    if emphasis == Emphasis::Normal && box_px < OUTLINE_MIN_PX {
        return paths;
    }
    let (width_px, color) = match emphasis {
        Emphasis::Selected => (3.0, SELECTED_COLOR),
        Emphasis::Related => (2.5, LINK_COLOR),
        Emphasis::Dimmed => (1.0, dim(LINK_COLOR)),
        Emphasis::Normal => (1.5, fade_color(LINK_COLOR, fog)),
    };
    let mut outline = PathBuilder::stroke(px(width_px));
    for [start, end] in &mesh.edges {
        let (Some(start), Some(end)) = (mesh.vertices.get(*start), mesh.vertices.get(*end)) else {
            continue;
        };
        outline.move_to(to_point(*start));
        outline.line_to(to_point(*end));
    }
    if let Ok(path) = outline.build() {
        paths.push((path, color));
    }
    paths
}

fn load_scene(path: &str) -> Result<SchemaScene, String> {
    let json =
        std::fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let schema = parse_schema(&json).map_err(|error| format!("{path}: {error}"))?;
    Ok(SchemaScene::new(schema))
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| DEFAULT_SCHEMA.to_string());
    let scene = match load_scene(&path) {
        Ok(scene) => scene,
        Err(error) => {
            eprintln!("Could not load schema: {error}");
            return;
        }
    };

    application().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("f", FrontView, Some("SchemaViewer")),
            KeyBinding::new("t", TopView, Some("SchemaViewer")),
            KeyBinding::new("i", IsometricView, Some("SchemaViewer")),
            KeyBinding::new("r", ResetView, Some("SchemaViewer")),
            KeyBinding::new("left", OrbitLeft, Some("SchemaViewer")),
            KeyBinding::new("right", OrbitRight, Some("SchemaViewer")),
            KeyBinding::new("n", NextTable, Some("SchemaViewer")),
            KeyBinding::new("a", FitView, Some("SchemaViewer")),
            KeyBinding::new("/", OpenSearch, Some("SchemaViewer")),
            KeyBinding::new("ctrl-f", OpenSearch, Some("SchemaViewer")),
            KeyBinding::new("enter", FocusSelected, Some("SchemaViewer")),
            KeyBinding::new("escape", ClearSelection, Some("SchemaViewer")),
        ]);
        let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| SchemaViewer::new(scene, window, cx)),
        );
        if let Err(error) = opened {
            eprintln!("Could not open schema viewer window: {error}");
            return;
        }
        cx.activate(true);
    });
}
