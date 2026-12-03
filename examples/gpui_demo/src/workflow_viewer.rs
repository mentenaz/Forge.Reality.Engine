// SPDX-License-Identifier: GPL-3.0-or-later
//! Read-only 3D viewer for a `*.flow.json` workflow. Placement, projection and
//! picking come from the engine crate; this file only paints and handles
//! GPUI input. Nothing is ever written back to the workflow files.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use forge_reality_engine::{
    Camera, ContainerKind, FlowDirection, LaneKind, MenuEntry, Minimap, NodeAction, NodeKind,
    ObjectId, Outcome, ProjectedMesh, SearchMatch, ViewerEvent, WorkflowEdge, WorkflowLayoutConfig,
    WorkflowScene, box_screen_bounds, http_body_companion_path, node_menu, parse_workflow,
    parse_workflow_layout, preview_lines, script_companion_location,
};
use gpui::{
    App, Bounds, ClipboardItem, Context, FocusHandle, Focusable, FontWeight, IntoElement,
    KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Render, ScrollEvent, Window, WindowBounds, WindowOptions, actions, canvas, div,
    point, prelude::*, px, rgb, rgba, size,
};
use gpui_platform::application;

#[path = "viewer_common.rs"]
mod viewer_common;

use viewer_common::{
    BACKGROUND_COLOR, MINIMAP_PADDING, MiniRect, MinimapPlacement, SearchKey, clip_polygon_to_rect,
    dim, edit_query, fade_color, fog_strength, minimap_rect, paint_minimap, truncate,
};

const DEFAULT_WORKFLOW: &str = "examples/workflows/Order_Processing.flow.json";
const CLICK_SLOP: f32 = 4.0;
const SELECTED_COLOR: u32 = 0xffd24a;
const SUCCESS_COLOR: u32 = 0x79edff;
const FAILURE_COLOR: u32 = 0xff5c5c;
const MIXED_COLOR: u32 = 0xb78cff;
/// At most this many node labels are built per frame.
/// Opt-in frame timing (`FORGE_FRAME_STATS=1`): average projection and paint
/// time over 60 frames, printed to stderr. The paint number is CPU time spent
/// building and submitting paths, not GPU time.
static PROJECT_NANOS: AtomicU64 = AtomicU64::new(0);
static PAINT_NANOS: AtomicU64 = AtomicU64::new(0);
static NODE_TOTAL: AtomicUsize = AtomicUsize::new(0);
static FRAMES: AtomicUsize = AtomicUsize::new(0);

fn stats_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("FORGE_FRAME_STATS").is_some())
}

fn record_paint(nanos: u64, nodes: usize) {
    PAINT_NANOS.fetch_add(nanos, Ordering::Relaxed);
    NODE_TOTAL.fetch_add(nodes, Ordering::Relaxed);
    if FRAMES.fetch_add(1, Ordering::Relaxed) + 1 >= 60 {
        let project = PROJECT_NANOS.swap(0, Ordering::Relaxed) as f64 / 60.0e6;
        let paint = PAINT_NANOS.swap(0, Ordering::Relaxed) as f64 / 60.0e6;
        let nodes = NODE_TOTAL.swap(0, Ordering::Relaxed) / 60;
        FRAMES.store(0, Ordering::Relaxed);
        eprintln!(
            "frame stats (avg of 60): project {project:.2} ms | paint {paint:.2} ms (~{nodes} nodes on screen)"
        );
    }
}

/// Most labels drawn per frame; fewer, nearer names read better.
const MAX_LABELS: usize = 100;
/// How far one Shift+arrow press moves the selected node on screen (px).
const MOVE_STEP_PX: f32 = 20.0;
/// The most one press may move it in world units (near a level view the
/// ground under a pixel races away).
const MOVE_STEP_LIMIT: f32 = 0.4;
/// How far past the workflow's footprint (world units) a pan may go.
const PAN_BOUNDS_MARGIN: f32 = 0.5;
/// Smallest on-screen width (px) at which an action's / container's name is
/// shown (unless selected); bigger means names appear later when zooming in.
const MIN_ACTION_LABEL_PX: f32 = 64.0;
const MIN_CONTAINER_LABEL_PX: f32 = 120.0;
/// How much of the shared distance fog the workflow viewer applies (0 none,
/// 1 the schema viewer's strength). Dense scenes read better with less.
const FOG_SCALE: f32 = 0.5;
/// Action boxes smaller than this (px) are painted without an outline.
const OUTLINE_MIN_PX: f32 = 20.0;
/// Most edges drawn per frame when more are visible; an evenly spaced subset
/// is kept (the selection's edges always are).
const MAX_DRAWN_EDGES: usize = 700;
/// Visible edge count above which edges dim in proportion and lose arrowheads.
const EDGE_DENSITY_FULL: usize = 400;
/// Lowest brightness multiplier the density fade may apply.
const MIN_EDGE_DENSITY: f32 = 0.3;
/// Edge brightness (0..1) by on-screen length bucket, shortest to longest.
const EDGE_FADE_LEVELS: [f32; 4] = [1.0, 0.75, 0.5, 0.3];
/// An edge this fraction of the viewport's larger side gets the faintest level.
const LONG_EDGE_FRACTION: f32 = 0.8;
/// Edge count up to which the minimap draws edges at full brightness.
const MINIMAP_EDGES_FULL: f32 = 150.0;
/// Width and outer margin of the inspector panels on the right.
const INSPECTOR_WIDTH: f32 = 360.0;
const INSPECTOR_MARGIN: f32 = 16.0;
/// How close (in pixels) a click must be to a connection to select it.
const EDGE_PICK_PIXELS: f32 = 6.0;
/// Nodes smaller than this on screen (in pixels) are drawn as one rectangle.
const TINY_NODE_PIXELS: f32 = 4.0;
const ARROW_LENGTH: f32 = 10.0;
const ARROW_HALF_ANGLE: f32 = 0.45;

actions!(
    workflow_viewer,
    [
        FrontView,
        TopView,
        IsometricView,
        ResetView,
        OrbitLeft,
        OrbitRight,
        NextNode,
        FocusSelected,
        FitView,
        OpenSearch,
        NextFlow,
        PreviousFlow,
        OpenFlowPicker,
        ClearSelection,
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        RestoreLayout
    ]
);

#[derive(Clone, Copy, PartialEq)]
enum Emphasis {
    Normal,
    Selected,
    Related,
    Dimmed,
}

/// Multiplies each colour channel by `factor` (darkens when below 1).
fn shade(color: u32, factor: f32) -> u32 {
    let scale = |shift: u32| ((((color >> shift) & 0xff) as f32 * factor) as u32).min(255);
    (scale(16) << 16) | (scale(8) << 8) | scale(0)
}

fn node_color(kind: NodeKind, action_type: &str) -> u32 {
    match kind {
        NodeKind::Container(ContainerKind::Foreach) => 0x16324f,
        NodeKind::Container(ContainerKind::Until) => 0x2a2350,
        NodeKind::Container(ContainerKind::If) => 0x123d3f,
        NodeKind::Container(ContainerKind::Try) => 0x40301a,
        NodeKind::Lane(LaneKind::Then) => 0x1b4d45,
        NodeKind::Lane(LaneKind::Else) => 0x4d3f1b,
        NodeKind::Lane(LaneKind::Try) => 0x1b3f55,
        NodeKind::Lane(LaneKind::Catch) => 0x55301b,
        NodeKind::Action => match action_type.to_ascii_lowercase().as_str() {
            "http" => 0x1f6f8b,
            "script" => 0x6b4fb3,
            "transform" => 0x1e7d5a,
            "log" => 0x4a5568,
            "notify" | "sendemail" => 0xb7791f,
            "delay" | "waitforport" | "setenv" => 0x3b6ea5,
            _ => 0x3d5a80,
        },
    }
}

fn edge_category(edge: &WorkflowEdge) -> usize {
    if edge.is_failure_path() {
        0
    } else if edge.outcomes.contains(&Outcome::Failed) {
        1
    } else {
        2
    }
}

const EDGE_COLORS: [u32; 3] = [FAILURE_COLOR, MIXED_COLOR, SUCCESS_COLOR];

struct FocusGoal {
    target: [f32; 3],
    zoom: Option<f32>,
}

#[derive(Clone, Copy, PartialEq)]
enum DragMode {
    Orbit,
    Pan,
}

/// A choice in the right-click menu.
#[derive(Clone, Copy, PartialEq)]
enum MenuChoice {
    Node(NodeAction),
    FitAll,
    ResetView,
    FrontView,
    TopView,
    IsometricView,
}

/// One row of the open context menu; `None` is a separator.
struct MenuRow {
    label: String,
    choice: Option<MenuChoice>,
}

/// The open right-click menu.
struct ContextMenuState {
    position: [f32; 2],
    /// The node the menu was opened on; `None` for empty canvas.
    node: Option<ObjectId>,
    rows: Vec<MenuRow>,
    cursor: usize,
}

/// Script or request-body text for the selected node's inspector.
struct NodePreview {
    /// `(flow index, node index)` the sections were loaded for.
    key: (usize, usize),
    sections: Vec<(String, Vec<String>)>,
}

/// State of the open search box.
struct SearchState {
    query: String,
    results: Vec<SearchMatch>,
    cursor: usize,
}

struct WorkflowViewer {
    focus_handle: FocusHandle,
    scene: Rc<WorkflowScene>,
    camera: Camera,
    /// The selected node, by its stable graph id (read with `selected`).
    selection: Option<ObjectId>,
    /// Container the view is zoomed into; everything outside it is dimmed.
    scoped: Option<ObjectId>,
    last_pointer: Option<[f32; 2]>,
    press_origin: Option<[f32; 2]>,
    drag_mode: Option<DragMode>,
    focus_goal: Option<FocusGoal>,
    /// Window size from the last render, for focusing past the inspector.
    viewport: [f32; 2],
    /// Zoom that frames the whole workflow; Esc eases back to it.
    fit_zoom: f32,
    search: Option<SearchState>,
    /// The open right-click menu.
    menu: Option<ContextMenuState>,
    /// Where the right button went down, to tell a click from a pan.
    right_press: Option<[f32; 2]>,
    /// The selected connection (an index into the workflow's edges).
    selected_edge: Option<usize>,
    preview: Option<NodePreview>,
    /// A neutral message, such as a request sent to the host.
    status: Option<String>,
    /// `true` while the pointer is dragging the minimap view marker.
    minimap_drag: bool,
    /// Every `*.flow.json` next to the open file (or in the opened folder).
    flows: Vec<FlowEntry>,
    /// Index in `flows` of the loaded workflow.
    current: usize,
    /// Index in `flows` last navigated to, even if it failed to load.
    attempted: usize,
    /// Open flow picker: the highlighted row.
    picker: Option<usize>,
    /// A problem to show the user, such as a flow that failed to load.
    notice: Option<String>,
}

impl WorkflowViewer {
    fn new(scene: WorkflowScene, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                if this
                    .update(cx, |viewer, cx| {
                        if let Some(goal) = &viewer.focus_goal {
                            let moved = viewer.camera.move_target_toward(goal.target, 0.2);
                            let zoomed = match goal.zoom {
                                Some(zoom) => {
                                    let delta = zoom - viewer.camera.zoom;
                                    viewer
                                        .camera
                                        .zoom_by(1.0 + (zoom / viewer.camera.zoom - 1.0) * 0.2);
                                    delta.abs() < 0.005
                                }
                                None => true,
                            };
                            if moved && zoomed {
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
            camera: Camera::isometric(),
            fit_zoom: 1.0,
            search: None,
            menu: None,
            right_press: None,
            selected_edge: None,
            preview: None,
            status: None,
            minimap_drag: false,
            flows: Vec::new(),
            current: 0,
            attempted: 0,
            picker: None,
            notice: None,
            selection: None,
            scoped: None,
            last_pointer: None,
            press_origin: None,
            drag_mode: None,
            focus_goal: None,
            viewport: [viewport.width.as_f32(), viewport.height.as_f32()],
        };
        viewer.fit_all(viewport.width.as_f32(), viewport.height.as_f32());
        viewer
    }

    /// Frames the whole workflow in a viewport of the given size.
    fn fit_all(&mut self, width: f32, height: f32) {
        let corners: Vec<[f32; 3]> = self
            .scene
            .placements()
            .iter()
            .flat_map(|placement| {
                let t = placement.transform;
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
        self.fit_zoom = self.camera.zoom;
    }

    /// Reports an event to the host. A standalone viewer has no host, so the
    /// events are only logged (set `FORGE_REALITY_LOG_EVENTS`), and requests
    /// the viewer cannot carry out itself show up as a status message.
    fn emit(&mut self, event: ViewerEvent) {
        if std::env::var_os("FORGE_REALITY_LOG_EVENTS").is_some() {
            eprintln!("[viewer-event] {event:?}");
        }
        self.status = match &event {
            ViewerEvent::OpenScript { path } => Some(format!("Host request: open script ({path})")),
            ViewerEvent::EditBody { path } => Some(format!("Host request: edit body ({path})")),
            ViewerEvent::ShowInCanvas { path } => {
                Some(format!("Host request: show in canvas ({path})"))
            }
            _ => None,
        };
    }

    /// The selected node's index in the current scene.
    fn selected(&self) -> Option<usize> {
        self.selection.and_then(|id| self.scene.node_of(id))
    }

    /// The container the view is zoomed into, by index.
    fn scope(&self) -> Option<usize> {
        self.scoped.and_then(|id| self.scene.node_of(id))
    }

    fn id_of(&self, node: Option<usize>) -> Option<ObjectId> {
        node.and_then(|node| self.scene.object_id(node))
    }

    /// Selects a node (or clears the selection) and reports it.
    fn select_node(&mut self, node: Option<usize>) {
        let changed = self.selected() != node || self.selected_edge.is_some();
        self.selection = self.id_of(node);
        self.selected_edge = None;
        if !changed {
            return;
        }
        let event = match node.and_then(|index| self.scene.workflow().nodes.get(index)) {
            Some(info) => ViewerEvent::NodeSelected {
                path: info.path.clone(),
            },
            None => ViewerEvent::SelectionCleared,
        };
        self.emit(event);
    }

    fn select_edge(&mut self, edge_index: usize) {
        let workflow = self.scene.workflow();
        let Some(edge) = workflow.edges.get(edge_index) else {
            return;
        };
        let event = ViewerEvent::ConnectionSelected {
            from: workflow.nodes[edge.from].path.clone(),
            to: workflow.nodes[edge.to].path.clone(),
        };
        self.selection = None;
        self.selected_edge = Some(edge_index);
        self.emit(event);
    }

    /// Opens the right-click menu at a window position: the node menu when a
    /// node is under it (selecting that node), otherwise a canvas menu.
    fn open_context_menu(&mut self, position: [f32; 2], window: &Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        let node = self.scene.pick(
            &self.camera,
            position[0],
            position[1],
            viewport.width.as_f32(),
            viewport.height.as_f32(),
        );
        let rows: Vec<MenuRow> = match node {
            Some(index) => {
                self.select_node(Some(index));
                let path = self.scene.workflow().nodes[index].path.clone();
                self.emit(ViewerEvent::NodeContextMenu { path });
                node_menu(self.scene.workflow(), index)
                    .into_iter()
                    .map(|entry| match entry {
                        MenuEntry::Item { label, action } => MenuRow {
                            label,
                            choice: Some(MenuChoice::Node(action)),
                        },
                        MenuEntry::Separator => MenuRow {
                            label: String::new(),
                            choice: None,
                        },
                    })
                    .collect()
            }
            None => [
                ("Fit all", Some(MenuChoice::FitAll)),
                ("Reset view", Some(MenuChoice::ResetView)),
                ("", None),
                ("Front view", Some(MenuChoice::FrontView)),
                ("Top view", Some(MenuChoice::TopView)),
                ("Isometric view", Some(MenuChoice::IsometricView)),
            ]
            .into_iter()
            .map(|(label, choice)| MenuRow {
                label: label.to_string(),
                choice,
            })
            .collect(),
        };
        let cursor = rows
            .iter()
            .position(|row| row.choice.is_some())
            .unwrap_or(0);
        self.menu = Some(ContextMenuState {
            position,
            node: self.id_of(node),
            rows,
            cursor,
        });
        cx.notify();
    }

    /// Moves the menu cursor to the next or previous selectable row.
    fn step_menu(&mut self, forward: bool) {
        let Some(menu) = self.menu.as_mut() else {
            return;
        };
        let count = menu.rows.len();
        let mut position = menu.cursor;
        for _ in 0..count {
            position = if forward {
                (position + 1) % count
            } else {
                (position + count - 1) % count
            };
            if menu.rows[position].choice.is_some() {
                menu.cursor = position;
                return;
            }
        }
    }

    /// Runs the menu row at `row` and closes the menu.
    fn activate_menu_row(&mut self, row: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        if let Some(choice) = menu.rows.get(row).and_then(|row| row.choice) {
            let node = menu.node.and_then(|id| self.scene.node_of(id));
            self.run_menu_choice(choice, node, window, cx);
        }
        cx.notify();
    }

    fn run_menu_choice(
        &mut self,
        choice: MenuChoice,
        node: Option<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        match choice {
            MenuChoice::FitAll => {
                let viewport = window.viewport_size();
                self.focus_goal = None;
                self.fit_all(viewport.width.as_f32(), viewport.height.as_f32());
            }
            MenuChoice::ResetView => self.reset_view(window, cx),
            MenuChoice::FrontView => self.set_view(Camera::front(), cx),
            MenuChoice::TopView => self.set_view(Camera::top(), cx),
            MenuChoice::IsometricView => self.set_view(Camera::isometric(), cx),
            MenuChoice::Node(action) => {
                if let Some(node) = node {
                    self.run_node_action(action, node, cx);
                }
            }
        }
    }

    fn run_node_action(&mut self, action: NodeAction, node: usize, cx: &mut Context<Self>) {
        let Some(info) = self.scene.workflow().nodes.get(node) else {
            return;
        };
        let (path, key) = (info.path.clone(), info.key.clone());
        let inputs = info
            .inputs
            .as_ref()
            .and_then(|value| serde_json::to_string_pretty(value).ok());
        match action {
            NodeAction::FocusHere => self.focus_node(node, false, cx),
            NodeAction::ZoomInto => {
                self.scoped = self.id_of(Some(node));
                self.focus_node(node, true, cx);
            }
            NodeAction::GoTo(target) => {
                self.select_node(Some(target));
                self.focus_node(target, false, cx);
            }
            NodeAction::CopyPath => self.copy_text(path, "path", cx),
            NodeAction::CopyId => self.copy_text(key, "id", cx),
            NodeAction::CopyInputs => {
                if let Some(text) = inputs {
                    self.copy_text(text, "inputs", cx);
                }
            }
            NodeAction::OpenScript | NodeAction::EditBody | NodeAction::ShowInCanvas => {
                if let Some(event) = action.host_event(&path) {
                    self.emit(event);
                }
            }
        }
        cx.notify();
    }

    fn copy_text(&mut self, text: String, what: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status = Some(format!("Copied {what}"));
    }

    /// Loads the script or request body preview for the selected node.
    fn ensure_preview(&mut self) {
        let Some(node) = self.selected() else {
            self.preview = None;
            return;
        };
        let key = (self.current, node);
        if self
            .preview
            .as_ref()
            .is_some_and(|preview| preview.key == key)
        {
            return;
        }
        let sections = self
            .flows
            .get(self.current)
            .map(|flow| load_preview(&flow.path, self.scene.workflow(), node))
            .unwrap_or_default();
        self.preview = Some(NodePreview { key, sections });
    }

    fn set_view(&mut self, view: Camera, cx: &mut Context<Self>) {
        self.camera = Camera {
            target: self.camera.target,
            ..view
        };
        cx.notify();
    }

    fn reset_view(&mut self, window: &Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        self.select_node(None);
        self.scoped = None;
        self.focus_goal = None;
        self.camera = Camera::isometric();
        self.fit_all(viewport.width.as_f32(), viewport.height.as_f32());
        cx.notify();
    }

    fn fit_view(&mut self, _: &FitView, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        self.focus_goal = None;
        self.fit_all(viewport.width.as_f32(), viewport.height.as_f32());
        cx.notify();
    }

    fn focus_node(&mut self, node: usize, fit_zoom: bool, cx: &mut Context<Self>) {
        let Some(placement) = self.scene.placements().get(node) else {
            return;
        };
        let extent = placement.transform.scale[0].max(placement.transform.scale[2]) * 2.0;
        let zoom = fit_zoom.then(|| (0.6 / (0.34 * extent.max(0.05))).clamp(0.35, 4.0));
        // An inspector covers the right of the window while something is
        // selected: put the node in the middle of the free area so what it
        // connects to stays visible. The shift is measured at the goal zoom.
        let [width, height] = self.viewport;
        let shift = if self.selected().is_some() || self.selected_edge.is_some() {
            ((INSPECTOR_WIDTH + 2.0 * INSPECTOR_MARGIN) / 2.0).min(width * 0.3)
        } else {
            0.0
        };
        let mut at_goal = self.camera;
        if let Some(zoom) = zoom {
            at_goal.zoom = zoom;
        }
        self.focus_goal = Some(FocusGoal {
            target: at_goal.target_for_screen_offset(
                placement.transform.translation,
                [-shift, 0.0],
                width,
                height,
            ),
            zoom,
        });
        cx.notify();
    }

    fn focus_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(node) = self.selected() {
            self.focus_node(node, false, cx);
        }
    }

    fn begin_drag(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let position = [event.position.x.as_f32(), event.position.y.as_f32()];
        if self.menu.take().is_some() {
            cx.notify();
        }
        self.right_press = (event.button == MouseButton::Right).then_some(position);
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
                    // Never let a pan carry the view off the workflow.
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
        if event.button == MouseButton::Right {
            // A right press that did not move opens the menu; one that moved
            // was a pan.
            if let Some(origin) = self.right_press.take() {
                let position = [event.position.x.as_f32(), event.position.y.as_f32()];
                if (position[0] - origin[0]).hypot(position[1] - origin[1]) <= CLICK_SLOP {
                    self.open_context_menu(position, window, cx);
                }
            }
            return;
        }
        let Some(origin) = self.press_origin.take() else {
            return;
        };
        let position = [event.position.x.as_f32(), event.position.y.as_f32()];
        if (position[0] - origin[0]).hypot(position[1] - origin[1]) > CLICK_SLOP {
            return;
        }
        let viewport = window.viewport_size();
        let (w, h) = (viewport.width.as_f32(), viewport.height.as_f32());
        match self
            .scene
            .pick(&self.camera, position[0], position[1], w, h)
        {
            Some(node) => self.select_node(Some(node)),
            // Not on a node: a click close to a connection selects it.
            None => match self.scene.pick_edge(
                &self.camera,
                position[0],
                position[1],
                w,
                h,
                EDGE_PICK_PIXELS,
            ) {
                Some(edge) => self.select_edge(edge),
                None => self.select_node(None),
            },
        }
        if event.click_count >= 2
            && let Some(node) = self.selected()
        {
            let is_container = matches!(
                self.scene.workflow().nodes[node].kind,
                NodeKind::Container(_) | NodeKind::Lane(_)
            );
            if is_container {
                self.scoped = self.id_of(Some(node));
            }
            self.focus_node(node, is_container, cx);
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
            self.focus_goal = Some(FocusGoal { target, zoom: None });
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

    /// Scrolling over the minimap moves along the flow instead of zooming.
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

    fn zoom(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(40.0)).y.as_f32();
        self.camera.zoom_by((-delta * 0.002).exp());
        cx.notify();
    }

    fn next_node(&mut self, _: &NextNode, _: &mut Window, cx: &mut Context<Self>) {
        let nodes = &self.scene.workflow().nodes;
        let order: Vec<usize> = (0..nodes.len())
            .filter(|&index| !matches!(nodes[index].kind, NodeKind::Lane(_)))
            .collect();
        if order.is_empty() {
            return;
        }
        let next = match self
            .selected()
            .and_then(|s| order.iter().position(|&i| i == s))
        {
            Some(position) => order[(position + 1) % order.len()],
            None => order[0],
        };
        self.select_node(Some(next));
        self.focus_node(next, false, cx);
    }

    fn focus_selected_action(&mut self, _: &FocusSelected, _: &mut Window, cx: &mut Context<Self>) {
        self.focus_selected(cx);
    }

    fn clear_selection(&mut self, _: &ClearSelection, _: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.select_node(None);
        if self.scoped.take().is_some() {
            // Leaving a container: ease back to the default zoom.
            self.focus_goal = Some(FocusGoal {
                target: self.camera.target,
                zoom: Some(self.fit_zoom),
            });
        }
        cx.notify();
    }

    /// Moves the selected node, with everything it holds, about `delta`
    /// pixels on screen along its own ground level. View only: the flow file
    /// is not changed.
    fn nudge_selected(&mut self, delta: [f32; 2], window: &Window, cx: &mut Context<Self>) {
        if self.search.is_some() || self.picker.is_some() {
            return;
        }
        let Some(node) = self.selected() else {
            self.status = Some("Select a node first, then Shift+arrows move it".to_string());
            cx.notify();
            return;
        };
        let Some(centre) = self
            .scene
            .placements()
            .get(node)
            .map(|placement| placement.transform.translation)
        else {
            return;
        };
        let viewport = window.viewport_size();
        let (width, height) = (viewport.width.as_f32(), viewport.height.as_f32());
        let from = self.camera.project_point(centre, width, height);
        let to = [from[0] + delta[0], from[1] + delta[1]];
        let ground = |pixel| {
            self.camera
                .unproject_to_plane(pixel, width, height, centre[1])
        };
        // Level views cannot map the screen onto the ground: use the axes.
        let offset = ground(from)
            .zip(ground(to))
            .map(|(a, b)| [b[0] - a[0], 0.0, b[2] - a[2]])
            .filter(|offset| offset[0].hypot(offset[2]) <= MOVE_STEP_LIMIT)
            .unwrap_or_else(|| {
                let step = MOVE_STEP_LIMIT / 4.0 / MOVE_STEP_PX;
                [delta[0] * step, 0.0, delta[1] * step]
            });
        if Rc::make_mut(&mut self.scene).move_node(node, offset) {
            let label = self.scene.workflow().nodes[node].label.clone();
            self.status = Some(format!(
                "Moved {label} (view only; Shift+Backspace restores the layout)"
            ));
        }
        cx.notify();
    }

    fn restore_layout(&mut self, cx: &mut Context<Self>) {
        if self.search.is_none() && self.scene.is_moved() {
            Rc::make_mut(&mut self.scene).restore_layout();
            self.status = Some("Layout restored".to_string());
            cx.notify();
        }
    }

    /// Loads `flows[index]` and resets the view. A flow that fails to load
    /// leaves the current one open and shows the error.
    fn switch_to(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(entry) = self.flows.get(index) else {
            return;
        };
        self.attempted = index;
        match load_scene(&entry.path) {
            Ok(scene) => {
                // Drop everything that names a node while the old scene is
                // still loaded: its ids could name other nodes in the new one.
                self.select_node(None);
                self.menu = None;
                self.scoped = None;
                self.scene = Rc::new(scene);
                self.current = index;
                self.status = None;
                self.search = None;
                self.picker = None;
                self.focus_goal = None;
                self.notice = None;
                self.camera = Camera::isometric();
                let viewport = window.viewport_size();
                self.fit_all(viewport.width.as_f32(), viewport.height.as_f32());
            }
            Err(error) => self.notice = Some(error),
        }
        cx.notify();
    }

    fn step_flow(&mut self, forward: bool, window: &Window, cx: &mut Context<Self>) {
        let count = self.flows.len();
        if count < 2 {
            return;
        }
        let next = if forward {
            (self.attempted + 1) % count
        } else {
            (self.attempted + count - 1) % count
        };
        self.switch_to(next, window, cx);
    }

    fn open_picker(&mut self, _: &OpenFlowPicker, _: &mut Window, cx: &mut Context<Self>) {
        if !self.flows.is_empty() {
            self.search = None;
            self.picker = Some(self.attempted.min(self.flows.len() - 1));
            cx.notify();
        }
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
    fn search_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            match event.keystroke.key.as_str() {
                "escape" => self.menu = None,
                "up" => self.step_menu(false),
                "down" => self.step_menu(true),
                "enter" => {
                    if let Some(row) = self.menu.as_ref().map(|menu| menu.cursor) {
                        self.activate_menu_row(row, window, cx);
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        if let Some(cursor) = self.picker {
            match event.keystroke.key.as_str() {
                "escape" => self.picker = None,
                "up" => self.picker = Some(cursor.saturating_sub(1)),
                "down" => {
                    if cursor + 1 < self.flows.len() {
                        self.picker = Some(cursor + 1);
                    }
                }
                "enter" => {
                    self.picker = None;
                    self.switch_to(cursor, window, cx);
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        let Some(search) = self.search.as_mut() else {
            return;
        };
        let mut query = search.query.clone();
        match edit_query(event, &mut query) {
            SearchKey::Close => self.search = None,
            SearchKey::Commit => {
                let hit = search.results.get(search.cursor).map(|hit| hit.node);
                self.search = None;
                if let Some(node) = hit {
                    if let Some(scope) = self.scope()
                        && !self.scene.is_within(node, scope)
                    {
                        self.scoped = None;
                    }
                    self.select_node(Some(node));
                    self.focus_node(node, false, cx);
                }
            }
            SearchKey::Up => search.cursor = search.cursor.saturating_sub(1),
            SearchKey::Down => {
                if search.cursor + 1 < search.results.len() {
                    search.cursor += 1;
                }
            }
            SearchKey::Edited => {
                search.results = self.scene.workflow().search(&query);
                search.query = query;
                search.cursor = 0;
            }
            SearchKey::Ignored => {}
        }
        cx.notify();
    }

    /// How every node should be drawn given the selection and zoomed scope.
    fn emphasis(&self) -> Vec<Emphasis> {
        let workflow = self.scene.workflow();
        let count = workflow.nodes.len();

        // Nodes kept bright because of the selection: its neighbours, the
        // containers around it and the contents of a selected container.
        let mut related = vec![false; count];
        if let Some(selected) = self.selected() {
            for edge in &workflow.edges {
                if edge.from == selected {
                    related[edge.to] = true;
                } else if edge.to == selected {
                    related[edge.from] = true;
                }
            }
            for (index, flag) in related.iter_mut().enumerate() {
                if self.scene.is_within(selected, index) || self.scene.is_within(index, selected) {
                    *flag = true;
                }
            }
        }

        // Search hits, plus the containers around them.
        let search_hits: Option<(usize, Vec<bool>)> = self.search.as_ref().and_then(|search| {
            if search.results.is_empty() {
                return None;
            }
            let mut visible = vec![false; count];
            for hit in &search.results {
                let mut node = Some(hit.node);
                while let Some(index) = node {
                    if std::mem::replace(&mut visible[index], true) {
                        break;
                    }
                    node = workflow.nodes[index].parent;
                }
            }
            let current = search.results[search.cursor.min(search.results.len() - 1)].node;
            Some((current, visible))
        });

        (0..count)
            .map(|index| {
                if let Some(scope) = self.scope()
                    && !(self.scene.is_within(index, scope) || self.scene.is_within(scope, index))
                {
                    return Emphasis::Dimmed;
                }
                if let Some((current, visible)) = &search_hits {
                    return if index == *current {
                        Emphasis::Selected
                    } else if visible[index] {
                        Emphasis::Related
                    } else {
                        Emphasis::Dimmed
                    };
                }
                if let Some(edge) = self.selected_edge.and_then(|edge| workflow.edges.get(edge)) {
                    return if index == edge.from || index == edge.to {
                        Emphasis::Selected
                    } else {
                        Emphasis::Dimmed
                    };
                }
                match self.selected() {
                    None => Emphasis::Normal,
                    Some(selected) if selected == index => Emphasis::Selected,
                    Some(_) if related[index] => Emphasis::Related,
                    Some(_) => Emphasis::Dimmed,
                }
            })
            .collect()
    }
}

impl Focusable for WorkflowViewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for WorkflowViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let camera = self.camera;
        let selected = self.selected();
        let scene = Rc::clone(&self.scene);
        let workflow = scene.workflow();
        let viewport = window.viewport_size();
        let (width, height) = (viewport.width.as_f32(), viewport.height.as_f32());
        self.viewport = [width, height];
        self.ensure_preview();
        let previews: Vec<(String, Vec<String>)> = self
            .preview
            .as_ref()
            .map(|preview| preview.sections.clone())
            .unwrap_or_default();
        let emphases = self.emphasis();

        // One index per frame answers every label-occlusion question quickly.
        let screen_index = scene.screen_index(&camera, width, height);

        // Node labels: actions on their box top, containers at a slab corner.
        // Candidates are gathered first, then placed so overlapping names thin out.
        let candidates = scene
            .placements()
            .iter()
            .filter_map(|placement| {
                let node = &workflow.nodes[placement.node];
                let transform = placement.transform;
                let top = transform.translation[1] + transform.scale[1];
                let is_selected = selected == Some(placement.node);
                let is_action = matches!(node.kind, NodeKind::Action);

                let left_edge = camera.project_point(
                    [
                        transform.translation[0] - transform.scale[0],
                        top,
                        transform.translation[2],
                    ],
                    width,
                    height,
                );
                let right_edge = camera.project_point(
                    [
                        transform.translation[0] + transform.scale[0],
                        top,
                        transform.translation[2],
                    ],
                    width,
                    height,
                );
                let screen_width =
                    (right_edge[0] - left_edge[0]).hypot(right_edge[1] - left_edge[1]);
                let minimum = if is_action {
                    MIN_ACTION_LABEL_PX
                } else {
                    MIN_CONTAINER_LABEL_PX
                };
                if screen_width < minimum && !is_selected {
                    return None;
                }

                let anchor = if is_action {
                    camera.project_point(
                        [transform.translation[0], top, transform.translation[2]],
                        width,
                        height,
                    )
                } else {
                    camera.project_point(
                        [
                            transform.translation[0] - transform.scale[0],
                            top,
                            transform.translation[2] - transform.scale[2],
                        ],
                        width,
                        height,
                    )
                };

                // Skip labels that are off screen.
                let on_screen = anchor[0] >= -100.0
                    && anchor[0] <= width + 100.0
                    && anchor[1] >= -20.0
                    && anchor[1] <= height + 20.0;
                if !on_screen {
                    return None;
                }

                // Hide a label when an unrelated, nearer node covers its anchor.
                let own_depth =
                    camera.project_point_with_depth(transform.translation, width, height)[2];
                let hidden = scene
                    .pick_with_index(
                        &screen_index,
                        &camera,
                        anchor[0],
                        anchor[1] + 10.0,
                        width,
                        height,
                    )
                    .filter(|hit| {
                        *hit != placement.node
                            && !scene.is_within(*hit, placement.node)
                            && !scene.is_within(placement.node, *hit)
                    })
                    .and_then(|hit| scene.placements().get(hit))
                    .is_some_and(|hit| {
                        camera.project_point_with_depth(hit.transform.translation, width, height)[2]
                            < own_depth
                    });
                if hidden {
                    return None;
                }

                let emphasis = emphases[placement.node];
                let priority = match emphasis {
                    Emphasis::Selected => 0,
                    _ if !is_action => 1,
                    Emphasis::Dimmed => 3,
                    _ => 2,
                };
                let color = match emphasis {
                    Emphasis::Selected => SELECTED_COLOR,
                    Emphasis::Dimmed => 0x4a6580,
                    _ if is_action => 0xdcecff,
                    _ => 0x8db8da,
                };
                let label_width = if is_action {
                    screen_width.clamp(80.0, 170.0)
                } else {
                    170.0
                };
                Some(LabelCandidate {
                    priority,
                    depth: own_depth,
                    anchor,
                    centered: is_action,
                    box_width: label_width,
                    color,
                    text: truncate(&node.label, 26),
                })
            })
            .collect::<Vec<_>>();
        let labels = place_labels(candidates);

        let detail =
            selected.and_then(|index| {
                let node = workflow.nodes.get(index)?;
                let label_of = |node: usize| workflow.nodes[node].label.clone();
                let outcomes_text = |edge: &WorkflowEdge| {
                    edge.outcomes
                        .iter()
                        .map(Outcome::as_str)
                        .collect::<Vec<_>>()
                        .join(" / ")
                };
                let after: Vec<(String, u32)> = workflow
                    .edges
                    .iter()
                    .filter(|edge| edge.to == index)
                    .map(|edge| {
                        (
                            format!("{} ({})", label_of(edge.from), outcomes_text(edge)),
                            EDGE_COLORS[edge_category(edge)],
                        )
                    })
                    .collect();
                let next: Vec<(String, u32)> = workflow
                    .edges
                    .iter()
                    .filter(|edge| edge.from == index)
                    .map(|edge| {
                        (
                            format!("{} ({})", label_of(edge.to), outcomes_text(edge)),
                            EDGE_COLORS[edge_category(edge)],
                        )
                    })
                    .collect();
                let inputs: Vec<String> = node
                    .inputs
                    .as_ref()
                    .and_then(|value| serde_json::to_string_pretty(value).ok())
                    .map(|text| {
                        text.lines()
                            .take(16)
                            .map(|line| truncate(line, 46))
                            .collect()
                    })
                    .unwrap_or_default();
                let child_count = workflow
                    .nodes
                    .iter()
                    .filter(|child| child.parent == Some(index))
                    .count();

                let section = |title: &'static str, rows: Vec<(String, u32)>| {
                    (!rows.is_empty()).then(|| {
                        div()
                            .mt_2()
                            .child(div().text_xs().text_color(rgb(0x8db8da)).child(title))
                            .children(rows.into_iter().map(|(text, color)| {
                                div().text_xs().text_color(rgb(color)).child(text)
                            }))
                    })
                };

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
                                .child(node.label.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x8db8da))
                                .child(format!("{} | {}", node.action_type, node.path)),
                        )
                        .children((child_count > 0).then(|| {
                            div()
                                .mt_1()
                                .text_xs()
                                .child(format!("{child_count} child nodes"))
                        }))
                        .children(section("Runs after", after))
                        .children(section("Runs next", next))
                        .children(previews.into_iter().map(|(title, lines)| {
                            div()
                                .mt_2()
                                .child(div().text_xs().text_color(rgb(0x8db8da)).child(title))
                                .children(lines.into_iter().map(|line| {
                                    div()
                                        .text_xs()
                                        .font_family("monospace")
                                        .text_color(rgb(0xb8d4ea))
                                        .child(line)
                                }))
                        }))
                        .children((!inputs.is_empty()).then(|| {
                            div()
                                .mt_2()
                                .child(div().text_xs().text_color(rgb(0x8db8da)).child("Inputs"))
                                .children(inputs.into_iter().map(|line| {
                                    div().text_xs().text_color(rgb(0xb8d4ea)).child(line)
                                }))
                        })),
                )
            });

        let scope_note = self.scope().map(|scope| {
            format!(
                "Inside: {} (Esc to leave)",
                workflow.nodes[scope].label.clone()
            )
        });

        let picker_box = self.picker.map(|cursor| {
            let start = if cursor >= 10 { cursor - 9 } else { 0 };
            let rows = self
                .flows
                .iter()
                .enumerate()
                .skip(start)
                .take(10)
                .map(|(position, entry)| {
                    div()
                        .flex()
                        .justify_between()
                        .px_2()
                        .when(position == cursor, |row| row.bg(rgb(0x16324f)))
                        .text_xs()
                        .child(
                            div()
                                .text_color(rgb(if position == cursor {
                                    SELECTED_COLOR
                                } else {
                                    0xdcecff
                                }))
                                .child(truncate(&entry.name, 44)),
                        )
                        .child(
                            div()
                                .text_color(rgb(0x8db8da))
                                .child(if position == self.current { "open" } else { "" }),
                        )
                })
                .collect::<Vec<_>>();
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
                .child(div().text_sm().child("Open flow"))
                .child(
                    div()
                        .mb_1()
                        .text_xs()
                        .text_color(rgb(0x8db8da))
                        .child("Up/Down | Enter: open | Esc: close"),
                )
                .children(rows)
        });

        let flow_line = (!self.flows.is_empty()).then(|| {
            format!(
                "{} ({}/{}){}",
                self.flows[self.current.min(self.flows.len() - 1)].name,
                self.current + 1,
                self.flows.len(),
                if self.flows.len() > 1 {
                    " | [ ] switch | O: list"
                } else {
                    ""
                }
            )
        });
        let notice = self.notice.clone();

        let minimap_panel = scene.footprint_bounds().and_then(|(min, max)| {
            let (left, top, panel_width, panel_height) = minimap_rect(width, height);
            let map = Minimap::fit(min, max, panel_width, panel_height, MINIMAP_PADDING)?;

            let rects: Vec<MiniRect> = scene
                .placements()
                .iter()
                .map(|placement| {
                    let t = placement.transform;
                    let a = map
                        .to_panel([t.translation[0] - t.scale[0], t.translation[2] - t.scale[2]]);
                    let b = map
                        .to_panel([t.translation[0] + t.scale[0], t.translation[2] + t.scale[2]]);
                    let node = &workflow.nodes[placement.node];
                    let emphasis = emphases[placement.node];
                    let base = node_color(node.kind, &node.action_type);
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
                            Emphasis::Related => Some(SUCCESS_COLOR),
                            _ => None,
                        },
                    }
                })
                .collect();

            // Thousands of edges at full brightness fill the panel solid.
            let minimap_density =
                (MINIMAP_EDGES_FULL / workflow.edges.len().max(1) as f32).clamp(0.12, 1.0);
            let lines: Vec<([f32; 2], [f32; 2], u32)> = workflow
                .edges
                .iter()
                .filter_map(|edge| {
                    let from = scene.placements().get(edge.from)?.transform.translation;
                    let to = scene.placements().get(edge.to)?.transform.translation;
                    let color = EDGE_COLORS[edge_category(edge)];
                    let dimmed = emphases[edge.from] == Emphasis::Dimmed
                        || emphases[edge.to] == Emphasis::Dimmed;
                    Some((
                        map.to_panel([from[0], from[2]]),
                        map.to_panel([to[0], to[2]]),
                        fade_color(if dimmed { dim(color) } else { color }, minimap_density),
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
                    let node = &workflow.nodes[hit.node];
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
                                .child(truncate(&node.label, 30)),
                        )
                        .child(div().text_color(rgb(0x8db8da)).child(truncate(
                            &format!("{} | {}", node.action_type, node.path),
                            34,
                        )))
                })
                .collect::<Vec<_>>();
            let hint = if search.query.trim().is_empty() {
                Some("Type to search name, type, path or inputs | Up/Down | Enter: go | Esc: close")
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

        let edge_detail = self.selected_edge.and_then(|edge_index| {
            let edge = workflow.edges.get(edge_index)?;
            let (from, to) = (&workflow.nodes[edge.from], &workflow.nodes[edge.to]);
            let when = edge
                .outcomes
                .iter()
                .map(Outcome::as_str)
                .collect::<Vec<_>>()
                .join(" or ");
            Some(
                div()
                    .absolute()
                    .right(px(16.0))
                    .top(px(16.0))
                    .w(px(360.0))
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
                            .child("Connection"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .child(format!("{} -> {}", from.label, to.label)),
                    )
                    .child(
                        div()
                            .mt_1()
                            .text_xs()
                            .text_color(rgb(EDGE_COLORS[edge_category(edge)]))
                            .child(format!("Runs after: {when}")),
                    )
                    .child(
                        div()
                            .mt_1()
                            .text_xs()
                            .text_color(rgb(0x8db8da))
                            .child(format!("{} -> {}", from.path, to.path)),
                    ),
            )
        });

        let menu_element = self.menu.as_ref().map(|menu| {
            let menu_width = 300.0;
            let menu_height = menu.rows.len() as f32 * 24.0 + 8.0;
            let left = menu.position[0].min(width - menu_width - 8.0).max(8.0);
            let top = menu.position[1].min(height - menu_height - 8.0).max(8.0);
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(menu_width))
                .py_1()
                .rounded_md()
                .bg(rgb(0x0b1a2e))
                .border_1()
                .border_color(rgb(0x1f4b73))
                .text_xs()
                .text_color(rgb(0xdcecff))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .children(menu.rows.iter().enumerate().map(|(index, row)| {
                    match row.choice {
                        None => div().h(px(1.0)).my_1().bg(rgb(0x1f4b73)),
                        Some(_) => div()
                            .px_3()
                            .py_1()
                            .when(index == menu.cursor, |item| item.bg(rgb(0x16324f)))
                            .child(truncate(&row.label, 44))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                                    cx.stop_propagation();
                                    this.activate_menu_row(index, window, cx);
                                }),
                            ),
                    }
                }))
        });

        let status = self.status.clone();
        let paint_scene = Rc::clone(&scene);
        let paint_scene_b = Rc::clone(&scene);
        div()
            .id("workflow-viewer")
            .key_context(if self.search.is_some() || self.picker.is_some() || self.menu.is_some() {
                "WorkflowViewerSearch"
            } else {
                "WorkflowViewer"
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
            .on_action(cx.listener(Self::next_node))
            .on_action(cx.listener(Self::fit_view))
            .on_action(cx.listener(Self::open_search))
            .on_action(cx.listener(Self::open_picker))
            .on_action(cx.listener(|this, _: &NextFlow, window, cx| this.step_flow(true, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousFlow, window, cx| this.step_flow(false, window, cx)))
            .on_action(cx.listener(Self::clear_selection))
            .on_action(cx.listener(|this, _: &MoveLeft, window, cx| {
                this.nudge_selected([-MOVE_STEP_PX, 0.0], window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveRight, window, cx| {
                this.nudge_selected([MOVE_STEP_PX, 0.0], window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveUp, window, cx| {
                this.nudge_selected([0.0, -MOVE_STEP_PX], window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveDown, window, cx| {
                this.nudge_selected([0.0, MOVE_STEP_PX], window, cx)
            }))
            .on_action(cx.listener(|this, _: &RestoreLayout, _, cx| this.restore_layout(cx)))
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
            .bg(rgb(BACKGROUND_COLOR))
            .child(
                canvas(
                    move |bounds, _, _| {
                        let started = stats_enabled().then(Instant::now);
                        let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
                        // Off-screen nodes are not projected or painted.
                        let projected = paint_scene
                            .placements()
                            .iter()
                            .filter_map(|placement| {
                                let [x0, y0, x1, y1] =
                                    box_screen_bounds(&camera, &placement.transform, w, h);
                                if x1 < 0.0 || y1 < 0.0 || x0 > w || y0 > h {
                                    return None;
                                }
                                if camera.is_behind_near_plane(placement.transform.translation) {
                                    return None;
                                }
                                Some((
                                    placement.node,
                                    paint_scene
                                        .box_mesh()
                                        .project(&camera, &placement.transform, w, h),
                                ))
                            })
                            .collect::<Vec<_>>();
                        if let Some(started) = started {
                            PROJECT_NANOS
                                .fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
                        }
                        projected
                    },
                    move |bounds, projected, window, _| {
                        let started = stats_enabled().then(Instant::now);
                        paint_viewport(bounds, &projected, &paint_scene_b, &camera, &emphases, window);
                        if let Some(started) = started {
                            record_paint(started.elapsed().as_nanos() as u64, projected.len());
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(labels)
            .children(detail)
            .children(edge_detail)
            .children(minimap_panel)
            .children(search_box)
            .children(picker_box)
            .children(menu_element)
            .child(
                div()
                    .absolute()
                    .left(px(16.0))
                    .top(px(12.0))
                    .text_color(rgb(0xdcecff))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(workflow.name.clone()),
                    )
                    .children(flow_line.map(|line| {
                        div().text_xs().text_color(rgb(0x8db8da)).child(line)
                    }))
                    .children(status.map(|text| {
                        div()
                            .w(px(420.0))
                            .text_xs()
                            .text_color(rgb(SUCCESS_COLOR))
                            .child(text)
                    }))
                    .children(notice.map(|text| {
                        div()
                            .w(px(420.0))
                            .text_xs()
                            .text_color(rgb(FAILURE_COLOR))
                            .child(text)
                    }))
                    .child(div().text_xs().text_color(rgb(SUCCESS_COLOR)).child("cyan: runs after Succeeded"))
                    .child(div().text_xs().text_color(rgb(FAILURE_COLOR)).child("red: runs after Failed"))
                    .child(div().text_xs().text_color(rgb(MIXED_COLOR)).child("purple: Succeeded or Failed"))
                    .children(scope_note.map(|note| {
                        div().mt_1().text_xs().text_color(rgb(SELECTED_COLOR)).child(note)
                    })),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .px(px(16.0))
                    .py(px(6.0))
                    // Opaque enough that edges and boxes behind never muddy the text.
                    .bg(rgba(0x07111fe6))
                    .border_t_1()
                    .border_color(rgb(0x1f4b73))
                    .text_sm()
                    .text_color(rgb(0x8db8da))
                    .child(
                        "Drag: orbit | Right/Shift/Ctrl-drag: pan | Wheel: zoom | Click: select node or connection | Right-click: menu | Double-click container: zoom in | Enter/N: focus | Shift+arrows: move selected (view only) | Shift+Backspace: restore | Esc: leave | Minimap: click, drag or scroll | /: search | [ ] / O: flows | A: fit all | F/T/I: views | R: reset",
                    ),
            )
    }
}

/// A label that could be drawn this frame, before overlap checks.
struct LabelCandidate {
    /// 0 selected, 1 container, 2 action, 3 dimmed: placed in this order.
    priority: u8,
    /// Smaller is nearer; nearer labels win among equals.
    depth: f32,
    anchor: [f32; 2],
    /// Actions are centred on the anchor, containers start at it.
    centered: bool,
    box_width: f32,
    color: u32,
    text: String,
}

/// Approximate width of one `text_xs` character, for overlap tests.
const LABEL_CHAR_PX: f32 = 6.5;
/// Cell size of the grid used to detect overlapping labels.
const LABEL_CELL_PX: f32 = 8.0;

/// Places labels greedily (selection first, then containers, actions, dimmed;
/// nearest first within each), skipping any whose rectangle would overlap one
/// already placed, and at most `MAX_LABELS`. The selection always keeps its
/// label.
fn place_labels(mut candidates: Vec<LabelCandidate>) -> Vec<gpui::Div> {
    candidates.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then(a.depth.total_cmp(&b.depth))
    });
    let mut occupied: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
    let mut labels = Vec::new();
    for candidate in candidates {
        let selected = candidate.priority == 0;
        if labels.len() >= MAX_LABELS && !selected {
            continue;
        }
        let text_width =
            (candidate.text.chars().count() as f32 * LABEL_CHAR_PX + 6.0).min(candidate.box_width);
        let left = if candidate.centered {
            candidate.anchor[0] - text_width / 2.0
        } else {
            candidate.anchor[0]
        };
        let (upper, lower) = (candidate.anchor[1] - 17.0, candidate.anchor[1] - 2.0);
        let cell = |value: f32| (value / LABEL_CELL_PX).floor() as i32;
        let (x0, x1) = (cell(left), cell(left + text_width));
        let (y0, y1) = (cell(upper), cell(lower));
        let free = (x0..=x1).all(|cx| (y0..=y1).all(|cy| !occupied.contains(&(cx, cy))));
        if !free && !selected {
            continue;
        }
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                occupied.insert((cx, cy));
            }
        }
        let label = div()
            .absolute()
            .top(px(upper))
            .w(px(candidate.box_width))
            .h(px(15.0))
            .overflow_hidden()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(candidate.color))
            .child(candidate.text);
        labels.push(if candidate.centered {
            label
                .left(px(candidate.anchor[0] - candidate.box_width / 2.0))
                .text_center()
        } else {
            label.left(px(candidate.anchor[0]))
        });
    }
    labels
}

fn paint_viewport(
    bounds: Bounds<gpui::Pixels>,
    projected: &[(usize, ProjectedMesh)],
    scene: &WorkflowScene,
    camera: &Camera,
    emphases: &[Emphasis],
    window: &mut Window,
) {
    let origin = bounds.origin;
    let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
    let to_point = |p: [f32; 2]| point(origin.x + px(p[0]), origin.y + px(p[1]));
    let workflow = scene.workflow();

    // Top-level ancestor of every node (parents come before their children).
    let mut root_of: Vec<usize> = Vec::with_capacity(workflow.nodes.len());
    for node in &workflow.nodes {
        let root = match node.parent {
            Some(parent) => root_of[parent],
            None => root_of.len(),
        };
        root_of.push(root);
    }
    let mesh_depth = |mesh: &ProjectedMesh| {
        mesh.faces.iter().map(|face| face.depth).sum::<f32>() / mesh.faces.len().max(1) as f32
    };

    // Top-level subtrees are painted as units, far to near. Inside a subtree
    // parents come before their children so containers never cover them, and
    // an edge is painted right after the nearer of its two subtrees so any
    // nearer box is drawn over it. Subtrees with nothing on screen are absent.
    let mut groups: HashMap<usize, Vec<&(usize, ProjectedMesh)>> = HashMap::new();
    for entry in projected {
        groups.entry(root_of[entry.0]).or_default().push(entry);
    }
    let mut ordered: Vec<(usize, f32)> = groups
        .iter()
        .map(|(root, members)| {
            let depth = members
                .iter()
                .find(|(node, _)| node == root)
                .or(members.first())
                .map_or(0.0, |(_, mesh)| mesh_depth(mesh));
            (*root, depth)
        })
        .collect();
    ordered.sort_by(|left, right| left.1.total_cmp(&right.1).then(left.0.cmp(&right.0)));
    let slot_of: HashMap<usize, usize> = ordered
        .iter()
        .enumerate()
        .map(|(slot, (root, _))| (*root, slot))
        .collect();

    let mut slot_edges: Vec<Vec<usize>> = vec![Vec::new(); ordered.len()];
    for (edge_index, edge) in workflow.edges.iter().enumerate() {
        let slot = [root_of[edge.from], root_of[edge.to]]
            .iter()
            .filter_map(|root| slot_of.get(root))
            .max();
        if let Some(slot) = slot {
            slot_edges[*slot].push(edge_index);
        }
    }

    // Project every edge once: off-screen edges are dropped, and when more
    // than MAX_DRAWN_EDGES are visible an evenly spaced subset is kept (the
    // selection's edges always are).
    let touches_selection = |edge: &WorkflowEdge| {
        emphases[edge.from] == Emphasis::Selected || emphases[edge.to] == Emphasis::Selected
    };
    let mut anchors: Vec<Option<([f32; 2], [f32; 2])>> = (0..workflow.edges.len())
        .map(|edge_index| {
            let (start, end) = scene.edge_anchors(edge_index)?;
            let start = camera.project_point(start, width, height);
            let end = camera.project_point(end, width, height);
            let off_screen = (start[0] < 0.0 && end[0] < 0.0)
                || (start[0] > width && end[0] > width)
                || (start[1] < 0.0 && end[1] < 0.0)
                || (start[1] > height && end[1] > height);
            (!off_screen).then_some((start, end))
        })
        .collect();
    let visible = anchors.iter().flatten().count();
    if visible > MAX_DRAWN_EDGES {
        let stride = visible.div_ceil(MAX_DRAWN_EDGES);
        let mut position = 0;
        for (edge_index, anchor) in anchors.iter_mut().enumerate() {
            if anchor.is_none() {
                continue;
            }
            if position % stride != 0 && !touches_selection(&workflow.edges[edge_index]) {
                *anchor = None;
            }
            position += 1;
        }
    }
    let drawn = anchors.iter().flatten().count();
    let frame = EdgeFrame {
        anchors,
        density: (EDGE_DENSITY_FULL as f32 / drawn.max(1) as f32).clamp(MIN_EDGE_DENSITY, 1.0),
        crowded: drawn > EDGE_DENSITY_FULL,
        long_edge: width.max(height) * LONG_EDGE_FRACTION,
    };

    // Distance fog: blend plain nodes toward the background by how far they
    // are from the camera relative to the visible ones.
    let depth_of = |node: usize| {
        scene.placements().get(node).map_or(0.0, |placement| {
            camera.project_point_with_depth(placement.transform.translation, width, height)[2]
        })
    };
    let depth_range = projected
        .iter()
        .map(|(node, _)| depth_of(*node))
        .fold((f32::MAX, f32::MIN), |range, depth| {
            (range.0.min(depth), range.1.max(depth))
        });

    for (slot, (root, _)) in ordered.iter().enumerate() {
        let mut members: Vec<(usize, f32, &(usize, ProjectedMesh))> = groups[root]
            .iter()
            .map(|entry| (workflow.nodes[entry.0].depth, mesh_depth(&entry.1), *entry))
            .collect();
        members.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.total_cmp(&right.1)));
        for (_, _, (index, mesh)) in members {
            let fog = if emphases[*index] == Emphasis::Normal {
                1.0 - (1.0 - fog_strength(depth_of(*index), depth_range)) * FOG_SCALE
            } else {
                1.0
            };
            paint_node(
                window,
                &to_point,
                workflow,
                *index,
                mesh,
                emphases[*index],
                fog,
            );
        }
        paint_edges(
            window,
            &to_point,
            workflow,
            emphases,
            &slot_edges[slot],
            &frame,
            EdgePass::Background,
        );
    }

    // The selection's edges last: drawn with their subtree, every box in
    // front of them would cut them into dashes.
    let highlighted: Vec<usize> = workflow
        .edges
        .iter()
        .enumerate()
        .filter(|(_, edge)| {
            emphases[edge.from] == Emphasis::Selected || emphases[edge.to] == Emphasis::Selected
        })
        .map(|(index, _)| index)
        .collect();
    paint_edges(
        window,
        &to_point,
        workflow,
        emphases,
        &highlighted,
        &frame,
        EdgePass::Highlighted,
    );
}

fn paint_node(
    window: &mut Window,
    to_point: &impl Fn([f32; 2]) -> gpui::Point<gpui::Pixels>,
    workflow: &forge_reality_engine::Workflow,
    index: usize,
    mesh: &ProjectedMesh,
    emphasis: Emphasis,
    fog: f32,
) {
    let node = &workflow.nodes[index];
    let base = node_color(node.kind, &node.action_type);

    // Tiny nodes (big workflows seen whole) are a single filled rectangle.
    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for vertex in &mesh.vertices {
        min = [min[0].min(vertex[0]), min[1].min(vertex[1])];
        max = [max[0].max(vertex[0]), max[1].max(vertex[1])];
    }
    if max[0] - min[0] < TINY_NODE_PIXELS && max[1] - min[1] < TINY_NODE_PIXELS {
        let color = match emphasis {
            Emphasis::Selected => SELECTED_COLOR,
            Emphasis::Dimmed => dim(base),
            _ => base,
        };
        let mut path = PathBuilder::fill();
        path.move_to(to_point([min[0], min[1]]));
        path.line_to(to_point([max[0], min[1]]));
        path.line_to(to_point([max[0], max[1]]));
        path.line_to(to_point([min[0], max[1]]));
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(color));
        }
        return;
    }

    let mut faces = mesh.faces.iter().collect::<Vec<_>>();
    faces.sort_by(|left, right| left.depth.total_cmp(&right.depth));
    for face in faces.into_iter().filter(|face| face.visible) {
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
            // Cube vertices 2, 3, 6 and 7 are the top (+Y) face.
            let is_top = face
                .vertices
                .iter()
                .all(|vertex| matches!(vertex, 2 | 3 | 6 | 7));
            let color = if is_top { base } else { shade(base, 0.7) };
            let color = if emphasis == Emphasis::Dimmed {
                dim(color)
            } else {
                fade_color(color, fog)
            };
            window.paint_path(path, rgb(color));
        }
    }

    let is_container = !matches!(node.kind, NodeKind::Action);
    // Mid-size plain action boxes get no outline: their shaded faces already
    // show the form, and it saves a stroke path per box.
    let box_px = (max[0] - min[0]).max(max[1] - min[1]);
    if emphasis == Emphasis::Normal && !is_container && box_px < OUTLINE_MIN_PX {
        return;
    }
    let (line_width, color) = match emphasis {
        Emphasis::Selected => (3.0, SELECTED_COLOR),
        Emphasis::Related => (2.0, SUCCESS_COLOR),
        Emphasis::Dimmed => (1.0, dim(0x3b6a8a)),
        Emphasis::Normal if is_container => (1.2, fade_color(0x3b6a8a, fog)),
        Emphasis::Normal => (1.5, fade_color(SUCCESS_COLOR, fog)),
    };
    let mut outline = PathBuilder::stroke(px(line_width));
    for [start, end] in &mesh.edges {
        let (Some(start), Some(end)) = (mesh.vertices.get(*start), mesh.vertices.get(*end)) else {
            continue;
        };
        outline.move_to(to_point(*start));
        outline.line_to(to_point(*end));
    }
    if let Ok(path) = outline.build() {
        window.paint_path(path, rgb(color));
    }
}

/// Which edges a `paint_edges` call draws.
#[derive(Clone, Copy, PartialEq)]
enum EdgePass {
    /// Everything except the selection's edges (painted with their subtree,
    /// so nearer boxes cover them).
    Background,
    /// Only the selection's edges, painted last so no box breaks them up.
    Highlighted,
}

/// The edges of one frame: each edge's projected end points (`None` for edges
/// that are off screen or thinned out) and how faint and detailed they are.
struct EdgeFrame {
    anchors: Vec<Option<([f32; 2], [f32; 2])>>,
    /// Brightness multiplier from the number of visible edges.
    density: f32,
    /// Too many edges to afford arrowheads and thick strokes.
    crowded: bool,
    /// Screen length (px) at which an edge gets the faintest level.
    long_edge: f32,
}

/// Paints the given edges: one stroke per (outcome colour, emphasis, length)
/// group, faintest (longest) first.
fn paint_edges(
    window: &mut Window,
    to_point: &impl Fn([f32; 2]) -> gpui::Point<gpui::Pixels>,
    workflow: &forge_reality_engine::Workflow,
    emphases: &[Emphasis],
    edge_indices: &[usize],
    frame: &EdgeFrame,
    pass: EdgePass,
) {
    if edge_indices.is_empty() {
        return;
    }
    let levels = EDGE_FADE_LEVELS.len();
    let widths = [2.0_f32, 3.4, 1.0];
    // Slot: ((category * 3 + state) * levels + level).
    let mut strokes: Vec<PathBuilder> = (0..9 * levels)
        .map(|slot| {
            let state = (slot / levels) % 3;
            let width = if frame.crowded && state != 1 {
                1.0
            } else {
                widths[state]
            };
            PathBuilder::stroke(px(width))
        })
        .collect();
    for &edge_index in edge_indices {
        let edge = &workflow.edges[edge_index];
        let Some(Some((start, end))) = frame.anchors.get(edge_index) else {
            continue;
        };
        let state =
            if emphases[edge.from] == Emphasis::Dimmed || emphases[edge.to] == Emphasis::Dimmed {
                2
            } else if emphases[edge.from] == Emphasis::Selected
                || emphases[edge.to] == Emphasis::Selected
            {
                1
            } else {
                0
            };
        if (pass == EdgePass::Background) == (state == 1) {
            continue;
        }
        let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
        let length = dx.hypot(dy);
        let level = if state == 1 {
            0
        } else {
            (((length / frame.long_edge).clamp(0.0, 1.0) * levels as f32) as usize).min(levels - 1)
        };
        let builder = &mut strokes[(edge_category(edge) * 3 + state) * levels + level];
        builder.move_to(to_point(*start));
        builder.line_to(to_point(*end));

        // Arrowheads are dropped when there are so many edges they are noise.
        if length > ARROW_LENGTH && (!frame.crowded || state == 1) {
            let angle = dy.atan2(dx);
            for side in [-1.0_f32, 1.0] {
                let wing = angle + PI + side * ARROW_HALF_ANGLE;
                builder.move_to(to_point(*end));
                builder.line_to(to_point([
                    end[0] + wing.cos() * ARROW_LENGTH,
                    end[1] + wing.sin() * ARROW_LENGTH,
                ]));
            }
        }
    }
    for (slot, builder) in strokes.into_iter().enumerate().rev() {
        let (category, state, level) = (slot / (3 * levels), (slot / levels) % 3, slot % levels);
        if let Ok(path) = builder.build() {
            let color = EDGE_COLORS[category];
            let color = match state {
                2 => dim(color),
                _ => color,
            };
            let strength = if state == 1 {
                1.0
            } else {
                EDGE_FADE_LEVELS[level] * frame.density
            };
            window.paint_path(path, rgb(fade_color(color, strength)));
        }
    }
}

/// Sections shown under the inspector for the selected node: a script's
/// source or an HTTP request body, from Forge's companion file when it exists
/// and otherwise from the flow's own inputs.
fn load_preview(
    flow_path: &Path,
    workflow: &forge_reality_engine::Workflow,
    node: usize,
) -> Vec<(String, Vec<String>)> {
    const MAX_FILE_BYTES: u64 = 64 * 1024;
    let read_limited = |path: &Path| -> Option<String> {
        use std::io::Read as _;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(MAX_FILE_BYTES)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let Some(info) = workflow.nodes.get(node) else {
        return Vec::new();
    };
    let mut sections = Vec::new();
    match info.action_type.to_ascii_lowercase().as_str() {
        "script" => {
            let from_file =
                script_companion_location(flow_path, &info.path).and_then(|(dir, stem)| {
                    let entry = std::fs::read_dir(dir)
                        .ok()?
                        .filter_map(Result::ok)
                        .map(|entry| entry.path())
                        .find(|path| {
                            path.is_file()
                                && path.file_stem().and_then(|name| name.to_str())
                                    == Some(stem.as_str())
                        })?;
                    let text = read_limited(&entry)?;
                    let name = entry.file_name()?.to_string_lossy().into_owned();
                    Some((format!("Script - {name}"), text))
                });
            let inline = || {
                let code = info
                    .inputs
                    .as_ref()?
                    .get("source")?
                    .get("code")?
                    .as_str()?
                    .to_string();
                Some(("Script - inline".to_string(), code))
            };
            if let Some((title, text)) = from_file.or_else(inline) {
                sections.push((title, preview_lines(&text, 24, 70)));
            }
        }
        "http" => {
            let from_file = http_body_companion_path(flow_path, &info.path).and_then(|path| {
                let text = read_limited(&path)?;
                let name = path.file_name()?.to_string_lossy().into_owned();
                Some((format!("Request body - {name}"), text))
            });
            let inline = || {
                let body = info.inputs.as_ref()?.get("body")?;
                let text = serde_json::to_string_pretty(body).ok()?;
                Some(("Request body - inline".to_string(), text))
            };
            if let Some((title, text)) = from_file.or_else(inline) {
                sections.push((title, preview_lines(&text, 24, 70)));
            }
        }
        _ => {}
    }
    sections
}

fn layout_path_for(workflow_path: &Path) -> Option<PathBuf> {
    let name = workflow_path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".json")?;
    Some(workflow_path.with_file_name(format!("{stem}.layout.json")))
}

/// A workflow file the viewer can open.
struct FlowEntry {
    path: PathBuf,
    name: String,
}

/// Every `*.flow.json` directly inside `dir`, sorted by name.
fn list_flows(dir: &Path) -> Vec<FlowEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut flows: Vec<FlowEntry> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter_map(|path| {
            let name = path
                .file_name()?
                .to_str()?
                .strip_suffix(".flow.json")?
                .to_string();
            Some(FlowEntry { path, name })
        })
        .collect();
    flows.sort_by_key(|entry| entry.name.to_lowercase());
    flows
}

/// Works out which flows to offer and which file to start on. A directory
/// offers all its flows; a file offers the flows beside it, starting on it.
/// The boolean is `true` when a bad flow may be skipped at startup.
fn resolve_start(arg: Option<String>) -> Result<(Vec<FlowEntry>, usize, bool), String> {
    let path = PathBuf::from(arg.unwrap_or_else(|| DEFAULT_WORKFLOW.to_string()));
    if path.is_dir() {
        let flows = list_flows(&path);
        if flows.is_empty() {
            return Err(format!("no .flow.json files in {}", path.display()));
        }
        return Ok((flows, 0, true));
    }
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut flows = list_flows(directory);
    let index = match flows
        .iter()
        .position(|entry| entry.path.file_name() == path.file_name())
    {
        Some(index) => index,
        None => {
            // Not listed (for example a missing file): keep it so opening it
            // reports a proper error.
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("workflow")
                .trim_end_matches(".json")
                .trim_end_matches(".flow")
                .to_string();
            flows.push(FlowEntry {
                path: path.clone(),
                name,
            });
            flows.len() - 1
        }
    };
    Ok((flows, index, false))
}

fn load_scene(path: &Path) -> Result<WorkflowScene, String> {
    let shown = path.display();
    let json =
        std::fs::read_to_string(path).map_err(|error| format!("cannot read {shown}: {error}"))?;
    let workflow = parse_workflow(&json).map_err(|error| format!("{shown}: {error}"))?;

    // The layout file is optional and only ever read.
    let layout = match layout_path_for(path) {
        Some(layout_path) if layout_path.exists() => {
            let text = std::fs::read_to_string(&layout_path)
                .map_err(|error| format!("cannot read {}: {error}", layout_path.display()))?;
            Some(
                parse_workflow_layout(&text)
                    .map_err(|error| format!("{}: {error}", layout_path.display()))?,
            )
        }
        _ => None,
    };
    Ok(WorkflowScene::with_config(
        workflow,
        layout.as_ref(),
        &layout_config(),
    ))
}

/// Layout rules for the viewer. `FORGE_FLOW_DIRECTION=right` lays flows out
/// left to right instead of top to bottom.
fn layout_config() -> WorkflowLayoutConfig {
    let right = std::env::var("FORGE_FLOW_DIRECTION")
        .is_ok_and(|value| value.eq_ignore_ascii_case("right"));
    WorkflowLayoutConfig {
        direction: if right {
            FlowDirection::Right
        } else {
            FlowDirection::Down
        },
        ..WorkflowLayoutConfig::default()
    }
}

fn main() {
    let (flows, start, may_skip) = match resolve_start(std::env::args().nth(1)) {
        Ok(start) => start,
        Err(error) => {
            eprintln!("Could not load workflow: {error}");
            return;
        }
    };

    // A folder may contain a broken flow: open the first one that loads.
    let order: Vec<usize> = if may_skip {
        (0..flows.len()).collect()
    } else {
        vec![start]
    };
    let mut first_error = None;
    let mut loaded = None;
    for index in order {
        match load_scene(&flows[index].path) {
            Ok(scene) => {
                loaded = Some((index, scene));
                break;
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    let Some((current, scene)) = loaded else {
        eprintln!(
            "Could not load workflow: {}",
            first_error.unwrap_or_else(|| "no workflow".to_string())
        );
        return;
    };
    let notice = if current == 0 { None } else { first_error };

    application().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("f", FrontView, Some("WorkflowViewer")),
            KeyBinding::new("t", TopView, Some("WorkflowViewer")),
            KeyBinding::new("i", IsometricView, Some("WorkflowViewer")),
            KeyBinding::new("r", ResetView, Some("WorkflowViewer")),
            KeyBinding::new("a", FitView, Some("WorkflowViewer")),
            KeyBinding::new("/", OpenSearch, Some("WorkflowViewer")),
            KeyBinding::new("ctrl-f", OpenSearch, Some("WorkflowViewer")),
            KeyBinding::new("]", NextFlow, Some("WorkflowViewer")),
            KeyBinding::new("[", PreviousFlow, Some("WorkflowViewer")),
            KeyBinding::new("o", OpenFlowPicker, Some("WorkflowViewer")),
            KeyBinding::new("left", OrbitLeft, Some("WorkflowViewer")),
            KeyBinding::new("right", OrbitRight, Some("WorkflowViewer")),
            KeyBinding::new("shift-left", MoveLeft, Some("WorkflowViewer")),
            KeyBinding::new("shift-right", MoveRight, Some("WorkflowViewer")),
            KeyBinding::new("shift-up", MoveUp, Some("WorkflowViewer")),
            KeyBinding::new("shift-down", MoveDown, Some("WorkflowViewer")),
            KeyBinding::new("shift-backspace", RestoreLayout, Some("WorkflowViewer")),
            KeyBinding::new("n", NextNode, Some("WorkflowViewer")),
            KeyBinding::new("enter", FocusSelected, Some("WorkflowViewer")),
            KeyBinding::new("escape", ClearSelection, Some("WorkflowViewer")),
        ]);
        let bounds = Bounds::centered(None, size(px(1300.0), px(850.0)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| {
                    let mut viewer = WorkflowViewer::new(scene, window, cx);
                    viewer.flows = flows;
                    viewer.current = current;
                    viewer.attempted = current;
                    viewer.notice = notice;
                    viewer
                })
            },
        );
        if let Err(error) = opened {
            eprintln!("Could not open workflow viewer window: {error}");
            return;
        }
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "forge-reality-flows-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn touch(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, r#"{"id":"x","actions":{}}"#).expect("write file");
        path
    }

    #[test]
    fn lists_only_flow_files_sorted_case_insensitively() {
        let dir = temp_dir("list");
        touch(&dir, "b.flow.json");
        touch(&dir, "A.flow.json");
        touch(&dir, "A.flow.layout.json");
        touch(&dir, "notes.json");
        let names: Vec<String> = list_flows(&dir).into_iter().map(|f| f.name).collect();
        assert_eq!(names, vec!["A", "b"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_argument_offers_its_siblings_and_starts_on_it() {
        let dir = temp_dir("file");
        touch(&dir, "a.flow.json");
        let second = touch(&dir, "b.flow.json");
        let (flows, start, may_skip) =
            resolve_start(Some(second.to_string_lossy().into_owned())).expect("resolves");
        assert_eq!(flows.len(), 2);
        assert_eq!(flows[start].name, "b");
        assert!(!may_skip);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_directory_argument_offers_all_flows_and_may_skip_bad_ones() {
        let dir = temp_dir("dir");
        touch(&dir, "a.flow.json");
        let (flows, start, may_skip) =
            resolve_start(Some(dir.to_string_lossy().into_owned())).expect("resolves");
        assert_eq!((flows.len(), start, may_skip), (1, 0, true));
        let empty = temp_dir("empty");
        assert!(resolve_start(Some(empty.to_string_lossy().into_owned())).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn a_missing_file_is_kept_so_loading_reports_the_error() {
        let dir = temp_dir("missing");
        let missing = dir.join("gone.flow.json");
        let (flows, start, _) =
            resolve_start(Some(missing.to_string_lossy().into_owned())).expect("resolves");
        assert_eq!(flows[start].name, "gone");
        assert!(load_scene(&flows[start].path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_json_is_reported_not_loaded() {
        let dir = temp_dir("invalid");
        let path = dir.join("bad.flow.json");
        std::fs::write(&path, "{\"actions\": {},}").expect("write file");
        assert!(load_scene(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    const ORDER_PROCESSING: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../workflows/Order_Processing.flow.json"
    );

    fn order_processing() -> (PathBuf, forge_reality_engine::Workflow) {
        let path = PathBuf::from(ORDER_PROCESSING);
        let text = std::fs::read_to_string(&path).expect("fixture exists");
        (path, parse_workflow(&text).expect("fixture is valid"))
    }

    fn node_index(workflow: &forge_reality_engine::Workflow, path: &str) -> usize {
        workflow
            .nodes
            .iter()
            .position(|node| node.path == path)
            .expect("node exists")
    }

    #[test]
    fn script_nodes_preview_their_companion_file() {
        let (path, workflow) = order_processing();
        let sections = load_preview(&path, &workflow, node_index(&workflow, "validate"));
        assert_eq!(sections.len(), 1);
        assert!(sections[0].0.starts_with("Script"));
        assert!(!sections[0].1.is_empty());
    }

    #[test]
    fn http_nodes_preview_their_request_body() {
        let (path, workflow) = order_processing();
        let sections = load_preview(&path, &workflow, node_index(&workflow, "fetchOrder"));
        assert_eq!(sections.len(), 1);
        assert!(sections[0].0.starts_with("Request body"));
    }

    #[test]
    fn other_nodes_and_missing_files_have_no_preview_or_fall_back_to_inputs() {
        let (path, workflow) = order_processing();
        assert!(load_preview(&path, &workflow, node_index(&workflow, "logFinal")).is_empty());
        // Wrong directory: the companion file is missing, so the inline
        // script code in the flow's own inputs is shown instead.
        let elsewhere = std::env::temp_dir().join("nowhere.flow.json");
        let sections = load_preview(&elsewhere, &workflow, node_index(&workflow, "validate"));
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].0, "Script - inline");
        assert!(load_preview(&path, &workflow, 9999).is_empty());
    }
}
