// SPDX-License-Identifier: GPL-3.0-or-later
//! A database schema or a workflow drawn by the WGPU renderer inside a GPUI
//! window: the scene is rendered offscreen, read back and shown as a GPUI
//! image, with GPUI's own text, panels, search, map and menu over it. See
//! `docs/GPUI_INTEGRATION.md`.
//!
//! [`open`] reads a file or a folder of workflows, and [`Viewer`] shows what
//! it read, filling whatever element it is put in: a whole window, or a panel
//! or tab beside other things. It expects `gpui_component` to have been
//! initialised. What only the application can do, it asks for with a
//! [`ViewerOutput`].
//!
//! A `*.flow.json` file is a workflow (with the layout file beside it, if
//! any), anything else a schema. Given a workflow or a folder, `[`, `]` and
//! `O` switch between the workflows of that folder. `FORGE_FLOW_DIRECTION=right`
//! lays workflows out left to right. `L` switches between the light and dark
//! themes; the viewer follows the system setting until a different one is
//! chosen.

mod arrangement_file;
mod bounded_read;
mod flows;
mod gpu_frames;
mod graph_ui;
mod preview;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context as _;
use flows::{FlowEntry, layout_config, offer};
use forge_reality_engine::{
    Camera, CameraFlight, ConnectionBatch, GraphMap, GraphState, GraphTheme, GraphView, Handle,
    HandleDrag, HandleShape, MenuAction, Mesh, Moved, SchemaScene, SearchBox, Selection, Transform,
    ViewerEvent, WorkflowScene, handle_at, handle_shapes, limits, parse_schema, parse_workflow,
    parse_workflow_layout,
};
use forge_reality_renderer_wgpu::{FrameTarget, GpuMeshRenderer};
use gpui::{
    AppContext as _, Bounds, ClipboardItem, Context, DispatchPhase, Entity, EventEmitter,
    FocusHandle, ImageSource, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, RenderImage, ScrollDelta, ScrollEvent,
    ScrollHandle, Subscription, Window, WindowAppearance, canvas, div, img, prelude::*, px, rgb,
    rgba,
};
use gpui_component::{
    Theme, ThemeMode,
    input::{InputEvent, InputState},
};
use graph_ui::{
    LINE_HEIGHT, MAP_PADDING, MAP_SIZE, MapView, OpenMenu, PANEL_MARGIN, PANEL_WIDTH, Palette,
    caption_element, handle_overlay, label_element, map_overlay, map_pixels, view_of,
};
use image::{Frame, RgbaImage};
use preview::load_preview;

pub use bounded_read::read_text;
pub use gpu_frames::Frames;

/// Connection width in logical pixels.
const LINE_WIDTH: f32 = 2.0;
/// How near, in logical pixels, a click must be to a connection.
const LINK_REACH: f32 = 6.0;
/// Roughly a character and a line of the label font, in logical pixels.
const LABEL_FONT: [f32; 2] = [7.0, 16.0];
const MAX_LABELS: usize = 150;
const CLICK_SLOP: f32 = 4.0;
/// How near, in logical pixels, the pointer must be to take hold of a handle.
const HANDLE_REACH: f32 = 8.0;
/// A hovered box narrower and shorter than this on screen, in logical pixels,
/// gets a ring: brightening alone is hardly seen on it.
const RING_BELOW: f32 = 40.0;
/// The smallest ring, and the room between it and its box.
const RING_SIZE: f32 = 22.0;
const RING_MARGIN: f32 = 8.0;
const FLIGHT_SECONDS: f32 = 0.6;
/// How far PageUp and PageDown raise and lower the selected node.
const KEY_STEP: f32 = 0.2;
/// How far on screen, in logical pixels, Shift with an arrow moves it, and no
/// further than this in the world.
const MOVE_STEP: f32 = 20.0;
const MOVE_LIMIT: f32 = 0.4;
/// How far an arrow key turns the view, in radians.
const ORBIT_STEP: f32 = 0.2;
/// Lines and characters of a companion file the inspector shows; it scrolls
/// and wraps, so this only guards against huge files.
const PREVIEW_SIZE: [usize; 2] = [400, 200];
const WARMUP_FRAMES: usize = 30;
const MEASURED_FRAMES: usize = 240;
/// A frame this long after the one before missed a refresh of a 60 Hz screen:
/// one and a half refreshes. Anything shorter is jitter in when the frame was
/// noted, which an early frame beside it makes up for.
const LATE_FRAME: Duration = Duration::from_millis(25);
/// The width the key help needs to fit on one line.
const HELP_ONE_LINE: f32 = 830.0;
const HELP: &str = "/ search   F T I views   A fit all   R reset   Enter focus   N next   Shift+arrows move   Shift+click/drag select   M map   L light/dark   right click menu";

fn load(path: &Path) -> anyhow::Result<GraphState> {
    let read = |path: &Path| bounded_read::read_text(path, limits::MAX_JSON_BYTES);
    let text = read(path)?;
    let view = match path.to_string_lossy().strip_suffix(".flow.json") {
        Some(stem) => {
            let layout_path = PathBuf::from(format!("{stem}.flow.layout.json"));
            let layout = layout_path
                .exists()
                .then(|| anyhow::Ok(parse_workflow_layout(&read(&layout_path)?)?))
                .transpose()?;
            GraphView::from_workflow(WorkflowScene::with_config(
                parse_workflow(&text)?,
                layout.as_ref(),
                &layout_config(),
            ))
        }
        None => GraphView::from_schema(SchemaScene::new(parse_schema(&text)?)),
    };
    GraphState::new(view).context("There is nothing that can be shown")
}

/// Puts the boxes as they were last left. Returns what to tell the user, and
/// whether the saved arrangement must be left alone: one that cannot be read
/// is not to be written over.
fn arrange(state: &mut GraphState, path: &Path) -> (String, bool) {
    match arrangement_file::read(path) {
        Ok(None) => (String::new(), false),
        Ok(Some(saved)) => {
            let notice = match state.arrange(&saved) {
                0 => String::new(),
                gone => format!("{gone} arranged boxes are no longer here"),
            };
            (notice, false)
        }
        Err(error) => (format!("{error:#}. Changes will not be saved."), true),
    }
}

/// The graph to show first, and the workflows that can be switched to.
pub struct Opened {
    path: PathBuf,
    state: GraphState,
    flows: Vec<FlowEntry>,
    current: usize,
}

/// Opens a schema file, a workflow file, or the first workflow of a folder
/// that loads.
///
/// # Errors
///
/// When nothing there can be read and shown.
pub fn open(path: &Path) -> anyhow::Result<Opened> {
    let workflow = path.to_string_lossy().ends_with(".flow.json");
    if !(workflow || path.is_dir()) {
        return Ok(Opened {
            path: path.to_owned(),
            state: load(path)?,
            flows: Vec::new(),
            current: 0,
        });
    }
    let (flows, start, may_skip) = offer(path.to_owned()).map_err(anyhow::Error::msg)?;
    let mut failure = None;
    let tries = if may_skip { flows.len() } else { 1 };
    for current in (0..flows.len()).cycle().skip(start).take(tries) {
        match load(&flows[current].path) {
            Ok(state) => {
                return Ok(Opened {
                    path: flows[current].path.clone(),
                    state,
                    current,
                    flows,
                });
            }
            Err(error) => failure = Some(error),
        }
    }
    Err(failure.unwrap_or_else(|| anyhow::anyhow!("There is no workflow to open")))
}

/// The flow before or after `current` among `count`, going round.
fn neighbour(count: usize, current: usize, forward: bool) -> usize {
    (current + if forward { 1 } else { count.saturating_sub(1) }) % count.max(1)
}

/// Everything the renderer is first given.
struct Upload {
    boxes: Vec<(Mesh, Transform)>,
    batch: ConnectionBatch,
}

impl Upload {
    fn of(state: &GraphState) -> anyhow::Result<Self> {
        let view = state.view();
        let boxes = (0..view.node_count())
            .map(|node| {
                let mesh = view.mesh(node).context("Node has no box")?;
                let transform = view.transform(node).context("Node has no transform")?;
                Ok((mesh.clone(), transform))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Self {
            boxes,
            batch: state.batch().clone(),
        })
    }
}

/// What has changed since the renderer was last told.
#[derive(Default)]
struct Changes {
    nodes: Vec<(usize, Transform)>,
    links: Vec<usize>,
    /// Whether which nodes are dimmed may have changed.
    dimming: bool,
}

/// How the selection is to be drawn.
#[derive(Clone, Copy)]
struct Marks {
    node: Option<usize>,
    link: Option<usize>,
    strength: f32,
    theme: GraphTheme,
}

/// What a frame is asked to show.
#[derive(Clone, Copy, PartialEq)]
struct Request {
    camera: Camera,
    /// Physical pixels.
    size: [u32; 2],
    scale: f32,
    /// Counts changes to the selection and positions.
    revision: usize,
    /// The box under the pointer.
    hovered: Option<usize>,
    /// The connection under the pointer.
    hovered_link: Option<usize>,
}

/// A frame's request with what must be applied first.
struct Job {
    /// A different graph, to replace the one the renderer holds.
    reload: Option<Upload>,
    request: Request,
    marks: Marks,
    changes: Changes,
    /// The connections as they are now, when any changed.
    batch: Option<ConnectionBatch>,
    /// Which nodes are dimmed now, when that may have changed.
    dimmed: Option<Vec<bool>>,
    /// The boxes selected together, when they may have changed.
    group: Option<Vec<usize>>,
}

/// `share` of `color` and the rest of `other`, channel by channel.
fn mix(color: u32, other: u32, share: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |mixed, shift| {
        let channel = |value: u32| ((value >> shift) & 0xff) as f32;
        let value = channel(other) + (channel(color) - channel(other)) * share;
        mixed | ((value.round() as u32) << shift)
    })
}

/// The renderer and what it holds between frames. It moves to a background
/// thread for each frame and back.
struct Gpu {
    renderer: GpuMeshRenderer,
    target: Option<FrameTarget>,
}

impl Gpu {
    async fn new(upload: Upload) -> anyhow::Result<Self> {
        let mut renderer = GpuMeshRenderer::new_bgra().await?;
        renderer.set_edges_visible(true);
        renderer.set_shadows_visible(true);
        renderer.set_floor_visible(true);
        renderer.set_smoothing(true);
        let mut gpu = Self {
            renderer,
            target: None,
        };
        gpu.load(&upload)?;
        Ok(gpu)
    }

    /// Replaces the graph the renderer holds.
    fn load(&mut self, upload: &Upload) -> anyhow::Result<()> {
        let meshes: Vec<_> = upload
            .boxes
            .iter()
            .map(|(mesh, transform)| (mesh, transform))
            .collect();
        self.renderer.set_selected_object(None)?;
        self.renderer.set_selected_connection(None)?;
        self.renderer.set_hovered_connection(None)?;
        self.renderer.set_scene(&meshes)?;
        Ok(self.renderer.set_connections(&upload.batch)?)
    }

    fn render(&mut self, job: &Job) -> anyhow::Result<Vec<u8>> {
        if let Some(upload) = &job.reload {
            self.load(upload)?;
        }
        for (node, transform) in &job.changes.nodes {
            self.renderer.set_object_transform(*node, transform)?;
        }
        if let Some(batch) = &job.batch {
            self.renderer
                .update_connections(batch, &job.changes.links)?;
        }
        if let Some(dimmed) = &job.dimmed {
            self.renderer.set_dimmed_objects(dimmed)?;
        }
        if let Some(group) = &job.group {
            self.renderer.set_marked_objects(group)?;
        }
        self.renderer.set_hovered_object(job.request.hovered)?;
        self.renderer.set_selected_object(job.marks.node)?;
        self.renderer.set_selected_connection(job.marks.link)?;
        self.renderer
            .set_hovered_connection(job.request.hovered_link)?;
        self.renderer
            .set_connection_fade(job.marks.strength, Some(job.marks.theme.marked));
        self.renderer
            .set_theme_colors(job.marks.theme.background, job.marks.theme.marked);
        self.renderer
            .set_selected_face_color(job.marks.theme.selected_face);
        self.renderer
            .set_connection_width(LINE_WIDTH * job.request.scale);
        let [width, height] = job.request.size;
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.width() != width || target.height() != height)
        {
            self.target = Some(self.renderer.create_frame_target(width, height)?);
        }
        let target = self.target.as_mut().context("No frame target")?;
        Ok(self
            .renderer
            .render_scene_into(&job.request.camera, target)?
            .pixels)
    }
}

/// Wraps blue-green-red-alpha pixels as a GPUI image, without copying them.
fn to_image(pixels: Vec<u8>, [width, height]: [u32; 2]) -> anyhow::Result<Arc<RenderImage>> {
    let image = RgbaImage::from_raw(width, height, pixels)
        .context("The rendered frame has the wrong size")?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(image)])))
}

#[derive(Default)]
struct Measurement {
    previous: Option<Instant>,
    frames: usize,
    intervals: Vec<Duration>,
    renders: Vec<Duration>,
    /// Time spent describing each frame's elements to GPUI.
    builds: Vec<Duration>,
    last_build: Duration,
}

fn percentile(samples: &mut [Duration], fraction: f64) -> f64 {
    samples.sort_unstable();
    let index = ((samples.len() as f64 * fraction).ceil() as usize).saturating_sub(1);
    samples
        .get(index)
        .copied()
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}

/// What a held button is doing.
#[derive(Clone, Copy)]
enum Drag {
    /// Left button on the scene; moving the node it started on, if selected.
    Left {
        carrying: Option<usize>,
    },
    /// Left button on a handle of the selected node.
    Handle {
        node: usize,
        drag: HandleDrag,
    },
    /// Left button with Shift: a rectangle to select what it holds.
    Box,
    Map,
    Right,
}

#[derive(Clone, Copy)]
struct Press {
    origin: [f32; 2],
    moved: bool,
    drag: Drag,
}

/// How a [`Viewer`] starts.
#[derive(Clone, Copy, Debug)]
pub struct ViewerOptions {
    /// Show the map in the corner.
    pub map: bool,
    /// Show names on the boxes.
    pub names: bool,
    /// The theme to keep to: light if `true`. `None` follows the system's.
    pub light: Option<bool>,
    /// Turn the view on every frame, time it, and report
    /// [`ViewerOutput::Measured`].
    pub measure: bool,
}

impl Default for ViewerOptions {
    fn default() -> Self {
        Self {
            map: true,
            names: true,
            light: None,
            measure: false,
        }
    }
}

/// What a [`Viewer`] asks of the application showing it.
#[derive(Debug)]
pub enum ViewerOutput {
    /// A menu entry that only the application can act on was chosen.
    Requested(ViewerEvent),
    /// What is selected in a workflow changed.
    Selected(ViewerEvent),
    /// The user chose a theme, to be remembered: light if `true`, or `None` to
    /// follow the system's.
    ThemeChosen(Option<bool>),
    /// The timings asked for with [`ViewerOptions::measure`] are done.
    Measured(String),
}

/// The view of a schema or a workflow, with its panels, search, map and menu.
pub struct Viewer {
    focus: FocusHandle,
    /// The file shown; companion files are looked for beside it.
    path: PathBuf,
    /// The workflows that can be switched to, which is shown, and which was
    /// last asked for.
    flows: Vec<FlowEntry>,
    current: usize,
    attempted: usize,
    /// The highlighted row of the open workflow list.
    picker: Option<usize>,
    /// A graph the renderer has yet to be given, and the revision it came
    /// with: frames asked for before it are of the old one.
    reload: Option<Upload>,
    loaded_at: usize,
    state: GraphState,
    /// `None` while a frame is being rendered.
    gpu: Option<Gpu>,
    frames: Frames,
    shown: Option<Request>,
    camera: Option<Camera>,
    /// Logical width and height, and the display scale, as last seen.
    /// The viewer's own size in the window, and the window's scale factor.
    window: ([f32; 2], f32),
    /// Where the viewer's top left corner is in the window.
    origin: [f32; 2],
    /// The search field or the menu had the keys when last drawn. True at
    /// first, so that a new viewer takes them.
    keys_lent: bool,
    revision: usize,
    pending: Changes,
    /// Drawn for a light window rather than a dark one.
    light: bool,
    /// The theme asked for; `None` follows the system's.
    theme_choice: Option<bool>,
    /// What the inspector says, kept while the selection stays.
    details: Vec<String>,
    /// How far the inspector is scrolled; each selection starts at the top.
    inspector_scroll: ScrollHandle,
    flight: Option<(CameraFlight, Instant)>,
    pointer: [f32; 2],
    /// The box under the pointer while no button is held.
    hovered: Option<usize>,
    /// The connection under it then, when no box is.
    hovered_link: Option<usize>,
    /// The handle under the pointer.
    grip: Option<Handle>,
    press: Option<Press>,
    search: SearchBox,
    searching: bool,
    /// Where the panel on the right ended when it was last laid out.
    panel_bottom: f32,
    /// The text field of the search panel.
    query_input: Entity<InputState>,
    _query_changes: Subscription,
    /// The query and chosen result the dimming shows, while searching.
    matched: Option<(String, usize)>,
    menu: Option<OpenMenu>,
    show_map: bool,
    /// The map's boxes as an image, and the revision and size it was made
    /// for.
    map_images: Frames,
    map_drawn: Option<(usize, [u32; 2])>,
    show_names: bool,
    notice: String,
    /// Boxes have changed since the arrangement was last saved.
    unsaved: bool,
    /// The saved arrangement could not be read, so it is not written over.
    keep_saved: bool,
    status: String,
    measurement: Option<Measurement>,
}

impl EventEmitter<ViewerOutput> for Viewer {}

impl Viewer {
    /// Shows `opened` in `window`, taking the keyboard.
    pub fn new(
        opened: Opened,
        options: ViewerOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut viewer = Self::unthemed(opened, options, window, cx);
        viewer.theme_choice = options.light;
        if options
            .light
            .unwrap_or_else(|| is_light(window.appearance()))
        {
            viewer.set_light(true, window, cx);
        }
        cx.observe_window_appearance(window, |viewer: &mut Viewer, window, cx| {
            let light = is_light(window.appearance());
            if viewer.theme_choice.is_none() && light != viewer.light {
                viewer.set_light(light, window, cx);
            }
        })
        .detach();
        viewer
    }

    /// Tells the user something, in the top left corner.
    pub fn set_notice(&mut self, notice: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = notice.into();
        cx.notify();
    }

    fn unthemed(
        opened: Opened,
        options: ViewerOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Opened {
            path,
            mut state,
            flows,
            current,
        } = opened;
        let (notice, keep_saved) = arrange(&mut state, &path);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let query_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Name, column or type"));
        let query_changes = cx.subscribe(&query_input, |host, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let text = input.read(cx).value();
                host.search.set_query(host.state.view(), &text);
                cx.notify();
            }
        });
        match Upload::of(&state) {
            Ok(upload) => {
                cx.spawn_in(window, async move |this, cx| {
                    let gpu = cx
                        .background_spawn(async move { Gpu::new(upload).await })
                        .await;
                    // The window may be gone by now.
                    this.update_in(cx, |host, window, cx| {
                        match gpu {
                            Ok(gpu) => host.gpu = Some(gpu),
                            Err(error) => host.status = format!("Could not start: {error:#}"),
                        }
                        host.request_frame(window, cx);
                    })
                    .ok();
                })
                .detach();
            }
            Err(error) => eprintln!("Could not prepare the scene: {error:#}"),
        }
        Self {
            focus,
            path,
            flows,
            current,
            attempted: current,
            picker: None,
            reload: None,
            loaded_at: 0,
            state,
            gpu: None,
            frames: Frames::default(),
            shown: None,
            camera: None,
            window: ([0.0; 2], 1.0),
            origin: [0.0; 2],
            keys_lent: true,
            revision: 0,
            pending: Changes::default(),
            panel_bottom: 0.0,
            light: false,
            theme_choice: None,
            details: Vec::new(),
            inspector_scroll: ScrollHandle::new(),
            flight: None,
            pointer: [0.0; 2],
            hovered: None,
            hovered_link: None,
            grip: None,
            press: None,
            search: SearchBox::new(),
            searching: false,
            query_input,
            _query_changes: query_changes,
            matched: None,
            menu: None,
            show_map: options.map,
            map_images: Frames::default(),
            map_drawn: None,
            show_names: options.names,
            notice,
            unsaved: false,
            keep_saved,
            status: "Starting the renderer...".to_owned(),
            measurement: options.measure.then(Measurement::default),
        }
    }

    // ----- sizes -----

    fn physical(&self) -> [f32; 2] {
        let ([width, height], scale) = self.window;
        [(width * scale).round(), (height * scale).round()]
    }

    /// A window position as a position in the viewer.
    fn local(&self, at: Point<Pixels>) -> [f32; 2] {
        [
            at.x.as_f32() - self.origin[0],
            at.y.as_f32() - self.origin[1],
        ]
    }

    /// Notes where the viewer has been laid out.
    fn placed(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let origin = [bounds.origin.x.as_f32(), bounds.origin.y.as_f32()];
        let size = [bounds.size.width.as_f32(), bounds.size.height.as_f32()];
        if (origin, size) != (self.origin, self.window.0) {
            self.origin = origin;
            self.window.0 = size;
            cx.notify();
        }
    }

    /// An unseen child filling the viewer. It learns where the viewer is and
    /// how big, and hears a drag or a release that has left it.
    fn surface(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let placing = cx.entity();
        let following = placing.clone();
        canvas(
            move |bounds, _, cx| {
                // Once this frame is laid out.
                cx.defer(move |cx| {
                    placing.update(cx, |host, cx| host.placed(bounds, cx));
                });
            },
            move |_, _, window, _| {
                let moving = following.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        moving.update(cx, |host, cx| {
                            if host.press.is_some() {
                                host.mouse_move(event, window, cx);
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        following.update(cx, |host, cx| match event.button {
                            MouseButton::Left => host.left_up(event, window, cx),
                            MouseButton::Right => host.right_up(event, window, cx),
                            _ => {}
                        });
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The width of the panel on the right: less in a narrow viewer.
    fn panel_width(&self) -> f32 {
        PANEL_WIDTH
            .min(self.window.0[0] - 2.0 * PANEL_MARGIN)
            .max(0.0)
    }

    /// A position in the viewer in the renderer's pixels.
    fn pixel(&self, at: [f32; 2]) -> [f32; 2] {
        at.map(|value| value * self.window.1)
    }

    /// Physical pixels the inspector covers on the right.
    fn covered(&self) -> f32 {
        let taken = self.panel_width() + 2.0 * PANEL_MARGIN;
        // A panel over most of the view leaves too little to fit things into.
        if self.state.has_selection() && taken < 0.6 * self.window.0[0] {
            taken * self.window.1
        } else {
            0.0
        }
    }

    fn search_rows(height: f32) -> usize {
        ((height - 2.0 * PANEL_MARGIN - 30.0) / LINE_HEIGHT).max(4.0) as usize
    }

    fn map(&self) -> Option<GraphMap> {
        let [width, height] = self.window.0;
        let wide = MAP_SIZE[0].min(width * 0.35);
        let tall = MAP_SIZE[1].min(height * 0.35);
        if !(self.show_map && wide >= 80.0 && tall >= 60.0) {
            return None;
        }
        let area = [
            PANEL_MARGIN,
            height - PANEL_MARGIN - tall,
            PANEL_MARGIN + wide,
            height - PANEL_MARGIN,
        ];
        self.state.view().map(area, MAP_PADDING)
    }

    /// Redraws the map's image if what it shows has changed.
    fn update_map_image(&mut self, window: &mut Window) {
        let Some(map) = self.map() else {
            return;
        };
        let scale = self.window.1;
        let [left, top, right, bottom] = map.area();
        let size = [
            ((right - left) * scale).round() as u32,
            ((bottom - top) * scale).round() as u32,
        ];
        // Boxes only move or change color with a new revision.
        let drawn = (self.revision, size);
        if self.map_drawn == Some(drawn) {
            return;
        }
        let view = self.state.view();
        let color = |node| view.mesh(node)?.faces().first().map(|face| face.color);
        let mut blocks: Vec<([[f32; 2]; 4], u32)> = (0..view.node_count())
            .filter_map(|node| {
                let color = color(node)?;
                let color = if self.state.is_grouped(node) {
                    self.palette().graph.marked
                } else if self.state.is_dimmed(node) {
                    // Mostly the map's own background.
                    mix(color, self.palette().map_background, 0.25)
                } else {
                    color
                };
                Some((map.footprint(view, node, 0.0)?, color))
            })
            .collect();
        if let Some(bounds) = self
            .state
            .selected_node()
            .and_then(|node| map.footprint(view, node, 6.0))
        {
            blocks.push((bounds, self.palette().graph.marked));
        }
        let background = self.palette().map_background;
        let pixels = map_pixels([left, top], scale, size, &blocks, background);
        match to_image(pixels, size) {
            Ok(image) => {
                self.map_images.show(image, window);
                self.map_drawn = Some(drawn);
            }
            Err(error) => self.status = format!("Could not draw the map: {error:#}"),
        }
    }

    fn map_view(&self, map: &GraphMap, camera: &Camera) -> MapView {
        let [width, height] = self.physical();
        let cross = map.to_window([camera.target[0], camera.target[2]]);
        MapView {
            area: map.area(),
            outline: map.view_outline(camera, width, height),
            cross: map.contains(cross).then_some(cross),
        }
    }

    // ----- frames -----

    /// Starts rendering if the picture is out of date and nothing is being
    /// rendered already.
    fn request_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window.1 = window.scale_factor();
        let [width, height] = self.physical();
        if width < 1.0 || height < 1.0 {
            return;
        }
        self.follow_search();
        let camera = *self
            .camera
            .get_or_insert_with(|| self.state.fitted(Camera::isometric(), width, height));
        let request = Request {
            camera,
            size: [width as u32, height as u32],
            scale: self.window.1,
            revision: self.revision,
            hovered: self.hovered,
            hovered_link: self.hovered_link,
        };
        if self.shown == Some(request) {
            return;
        }
        let Some(mut gpu) = self.gpu.take() else {
            return;
        };
        let changes = std::mem::take(&mut self.pending);
        let job = Job {
            reload: self.reload.take(),
            request,
            marks: Marks {
                node: self.state.selected_node(),
                link: self.state.selected_link(),
                strength: self.state.link_strength(),
                theme: self.state.theme(),
            },
            batch: (!changes.links.is_empty()).then(|| self.state.batch().clone()),
            dimmed: changes.dimming.then(|| self.state.dimmed().to_vec()),
            group: changes.dimming.then(|| self.state.group().to_vec()),
            changes,
        };
        cx.spawn_in(window, async move |this, cx| {
            let started = Instant::now();
            let (gpu, frame) = cx
                .background_spawn(async move {
                    let frame = gpu
                        .render(&job)
                        .and_then(|pixels| to_image(pixels, job.request.size));
                    (gpu, frame)
                })
                .await;
            let rendered = started.elapsed();
            this.update_in(cx, |host, window, cx| {
                host.gpu = Some(gpu);
                if request.revision < host.loaded_at {
                    // A picture of the graph that has since been replaced.
                    host.request_frame(window, cx);
                    return;
                }
                host.shown = Some(request);
                match frame {
                    Ok(frame) => {
                        host.frames.show(frame, window);
                        host.status.clear();
                    }
                    Err(error) => host.status = format!("Frame failed: {error:#}"),
                }
                cx.notify();
                if host.measurement.is_some() {
                    // One new view for each frame the display takes.
                    cx.on_next_frame(window, move |host, window, cx| {
                        host.measured(rendered, window, cx);
                    });
                } else if host.flight.is_some() {
                    cx.on_next_frame(window, Self::fly);
                } else {
                    host.request_frame(window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn measured(&mut self, rendered: Duration, window: &mut Window, cx: &mut Context<Self>) {
        let size = self.shown.map(|request| request.size).unwrap_or_default();
        let nodes = self.state.view().node_count();
        let Some(measurement) = self.measurement.as_mut() else {
            return;
        };
        let now = Instant::now();
        if measurement.frames >= WARMUP_FRAMES
            && let Some(previous) = measurement.previous
        {
            measurement.intervals.push(now.duration_since(previous));
            measurement.renders.push(rendered);
            measurement.builds.push(measurement.last_build);
        }
        measurement.previous = Some(now);
        measurement.frames += 1;
        if measurement.intervals.len() >= MEASURED_FRAMES {
            let count = measurement.intervals.len();
            let mean = measurement.intervals.iter().sum::<Duration>() / count as u32;
            cx.emit(ViewerOutput::Measured(format!(
                "{nodes} nodes in GPUI at {}x{}: frame interval mean {:.2} ms, median {:.2} ms, p99 {:.2} ms | render and read back median {:.2} ms, p99 {:.2} ms | build elements median {:.2} ms | late (25 ms or more) {}/{count}",
                size[0],
                size[1],
                mean.as_secs_f64() * 1000.0,
                percentile(&mut measurement.intervals, 0.5),
                percentile(&mut measurement.intervals, 0.99),
                percentile(&mut measurement.renders, 0.5),
                percentile(&mut measurement.renders, 0.99),
                percentile(&mut measurement.builds, 0.5),
                measurement
                    .intervals
                    .iter()
                    .filter(|interval| **interval >= LATE_FRAME)
                    .count(),
            )));
            return;
        }
        if let Some(camera) = self.camera.as_mut() {
            camera.orbit(0.004, 0.0);
        }
        self.request_frame(window, cx);
    }

    /// Redraws after anything that changes the picture or what is over it.
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.request_frame(window, cx);
        cx.notify();
    }

    // ----- camera -----

    fn fly_to(&mut self, goal: Camera, window: &mut Window, cx: &mut Context<Self>) {
        let Some(camera) = self.camera else {
            return;
        };
        let idle = self.flight.is_none();
        self.flight = Some((
            CameraFlight::new(camera, goal, FLIGHT_SECONDS),
            Instant::now(),
        ));
        if idle {
            cx.on_next_frame(window, Self::fly);
        }
        cx.notify();
    }

    /// One step of the flight under way.
    fn fly(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // While a frame is being rendered, its arrival asks for the next step.
        if self.gpu.is_none() {
            return;
        }
        let Some((flight, last)) = self.flight.as_mut() else {
            return;
        };
        let now = Instant::now();
        self.camera = Some(flight.advance(now.duration_since(*last).as_secs_f32()));
        *last = now;
        if flight.is_finished() {
            self.flight = None;
        }
        let before = self.shown;
        self.changed(window, cx);
        // A step too small to change the picture would otherwise end it here.
        if self.flight.is_some() && self.gpu.is_some() && self.shown == before {
            cx.on_next_frame(window, Self::fly);
        }
    }

    fn focus_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [width, height] = self.physical();
        let covered = self.covered();
        if let Some(goal) = self
            .camera
            .and_then(|camera| self.state.focused(camera, width, height, covered))
        {
            self.fly_to(goal, window, cx);
        }
    }

    fn fly_to_whole(&mut self, from: Camera, window: &mut Window, cx: &mut Context<Self>) {
        let [width, height] = self.physical();
        let goal = self.state.fitted(from, width, height);
        self.fly_to(goal, window, cx);
    }

    // ----- selection and moving -----

    /// Takes note of recolored connections and of what is dimmed now.
    fn restyled(&mut self, links: Vec<usize>) {
        self.pending.links.extend(links);
        self.pending.dimming = true;
        self.revision += 1;
    }

    pub(crate) fn palette(&self) -> Palette {
        if self.light {
            Palette::LIGHT
        } else {
            Palette::DARK
        }
    }

    fn set_light(&mut self, light: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.light = light;
        let mode = if light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(mode, Some(window), cx);
        let links = self.state.set_theme(self.palette().graph);
        self.restyled(links);
        self.map_drawn = None;
        self.changed(window, cx);
    }

    /// Switches theme at the user's request and remembers the choice.
    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let light = !self.light;
        // Choosing what the system has goes back to following it.
        self.theme_choice = (light != is_light(window.appearance())).then_some(light);
        self.set_light(light, window, cx);
        cx.emit(ViewerOutput::ThemeChosen(self.theme_choice));
    }

    fn select(
        &mut self,
        selection: Option<Selection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if selection == self.state.selection() && self.state.group().is_empty() {
            return;
        }
        let links = self.state.select(selection);
        self.selection_changed(links, window, cx);
    }

    /// Shows what is selected now, after `links` were recolored by it.
    fn selection_changed(
        &mut self,
        links: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.details = inspector_lines(&self.path, &self.state);
        if let Some(event) = selection_event(&self.state) {
            cx.emit(ViewerOutput::Selected(event));
        }
        self.inspector_scroll.set_offset(Point::default());
        self.restyled(links);
        self.changed(window, cx);
    }

    fn set_scope(&mut self, scope: Option<usize>) {
        if scope != self.state.scope() {
            let links = self.state.set_scope(scope);
            self.restyled(links);
        }
    }

    /// Dims around the results of the open search, or stops doing so.
    fn follow_search(&mut self) {
        let wanted = self
            .searching
            .then(|| self.search.chosen())
            .flatten()
            .map(|hit| (self.search.query().to_owned(), hit.node));
        if wanted == self.matched {
            return;
        }
        let results: Vec<usize> = self.search.hits().iter().map(|hit| hit.node).collect();
        let matches = wanted.as_ref().map(|(_, node)| (*node, results.as_slice()));
        let links = self.state.set_matches(matches);
        self.matched = wanted;
        self.restyled(links);
    }

    /// Escape: leaves the container zoomed into, if any, and deselects.
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let left_container = self.state.scope().is_some();
        self.set_scope(None);
        self.select(None, window, cx);
        if left_container && let Some(camera) = self.camera {
            self.fly_to_whole(camera, window, cx);
        }
        self.changed(window, cx);
    }

    /// Back to how the graph opened, moved boxes excepted.
    fn reset_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_scope(None);
        self.select(None, window, cx);
        self.fly_to_whole(Camera::isometric(), window, cx);
    }

    /// Turns to look from the direction `view` does, staying where we are.
    fn look_from(&mut self, view: Camera, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(camera) = self.camera {
            let goal = Camera {
                yaw: view.yaw,
                pitch: view.pitch,
                roll: view.roll,
                ..camera
            };
            self.fly_to(goal, window, cx);
        }
    }

    fn orbit(&mut self, by: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.flight = None;
        if let Some(camera) = self.camera.as_mut() {
            camera.orbit(by, 0.0);
            self.changed(window, cx);
        }
    }

    /// Brings the selection to the middle without coming closer.
    fn centre_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [width, height] = self.physical();
        let covered = self.covered();
        if let Some(goal) = self
            .camera
            .and_then(|camera| self.state.centred(camera, width, height, covered))
        {
            self.fly_to(goal, window, cx);
        }
    }

    fn step_node(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(node) = self.state.neighbouring_node(forward) {
            self.select(Some(Selection::Node(node)), window, cx);
            self.centre_selection(window, cx);
        }
    }

    /// Moves the selected node about `delta` logical pixels on screen.
    fn nudge(&mut self, delta: [f32; 2], window: &mut Window, cx: &mut Context<Self>) {
        let first = self.state.selected_boxes().first().copied();
        let (Some(camera), Some(node)) = (self.camera, first) else {
            self.notice = "Select a box first, then Shift+arrows move it".to_owned();
            return;
        };
        let [width, height] = self.physical();
        let delta = self.pixel(delta);
        if let Some(offset) = self
            .state
            .screen_offset(&camera, node, delta, width, height, MOVE_LIMIT)
        {
            self.move_selected(offset, window, cx);
        }
    }

    fn move_selected(&mut self, offset: [f32; 3], window: &mut Window, cx: &mut Context<Self>) {
        let moved = match self.state.selected_node() {
            Some(node) => self.state.move_node(node, offset),
            None => self.state.move_group(offset),
        };
        if let Some(moved) = moved {
            self.apply(moved, window, cx);
        }
    }

    /// Has the renderer draw what a change to the boxes did.
    fn apply(&mut self, moved: Moved, window: &mut Window, cx: &mut Context<Self>) {
        for node in moved.nodes {
            if let Some(transform) = self.state.view().transform(node) {
                self.pending.nodes.push((node, transform));
            }
        }
        self.pending.links.extend(moved.links);
        self.revision += 1;
        self.unsaved = true;
        // A drag is saved when the button is let go.
        if self.press.is_none() {
            self.save_arrangement();
        }
        self.changed(window, cx);
    }

    /// Writes down how the boxes have been rearranged, if that has changed.
    fn save_arrangement(&mut self) {
        if !std::mem::take(&mut self.unsaved) || self.keep_saved || self.measurement.is_some() {
            return;
        }
        if let Err(error) = arrangement_file::write(&self.path, &self.state.view().arrangement()) {
            self.notice = format!("{error:#}");
        }
    }

    /// The handles of the selected box, as `camera` shows them in a picture of
    /// this many pixels.
    fn handles(&self, camera: &Camera, [width, height]: [f32; 2], scale: f32) -> Vec<HandleShape> {
        self.state
            .selected_node()
            .and_then(|node| self.state.view().transform(node))
            .map_or_else(Vec::new, |transform| {
                handle_shapes(transform, camera, width, height, scale)
            })
    }

    /// The handle under the pointer.
    fn handle_under(&self) -> Option<Handle> {
        let camera = self.camera?;
        let shapes = self.handles(&camera, self.physical(), self.window.1);
        handle_at(
            &shapes,
            self.pixel(self.pointer),
            HANDLE_REACH * self.window.1,
        )
    }

    /// Takes hold of the handle under the pointer, if there is one.
    fn take_handle(&self) -> Option<(usize, HandleDrag)> {
        let handle = self.handle_under()?;
        let node = self.state.selected_node()?;
        let transform = self.state.view().transform(node)?;
        let camera = self.camera?;
        let [width, height] = self.physical();
        let at = self.pixel(self.pointer);
        let drag = HandleDrag::new(handle, transform, &camera, at, width, height)?;
        Some((node, drag))
    }

    fn restore_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(moved) = self.state.restore_layout() else {
            self.notice = "Nothing has been moved".to_owned();
            return;
        };
        for node in moved.nodes {
            if let Some(transform) = self.state.view().transform(node) {
                self.pending.nodes.push((node, transform));
            }
        }
        self.pending.links.extend(moved.links);
        self.revision += 1;
        self.notice = "Layout restored".to_owned();
        self.unsaved = true;
        self.save_arrangement();
        self.changed(window, cx);
    }

    // ----- switching workflows -----

    /// Shows `flows[index]` from the start. One that does not load leaves the
    /// current one open and says why.
    fn switch_to(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.flows.get(index).map(|flow| flow.path.clone()) else {
            return;
        };
        self.attempted = index;
        // Colored for the theme before the renderer is given it.
        let theme = self.palette().graph;
        self.save_arrangement();
        let loaded = load(&path).and_then(|mut state| {
            state.set_theme(theme);
            let arranged = arrange(&mut state, &path);
            Ok((Upload::of(&state)?, state, arranged))
        });
        match loaded {
            Ok((upload, state, (notice, keep_saved))) => {
                self.state = state;
                self.path = path;
                self.current = index;
                self.reload = Some(upload);
                // Everything that names a node or a place belongs to the old one.
                self.revision += 1;
                self.loaded_at = self.revision;
                self.pending = Changes::default();
                self.details.clear();
                self.camera = None;
                self.shown = None;
                self.flight = None;
                self.press = None;
                self.hovered = None;
                self.hovered_link = None;
                self.grip = None;
                self.search = SearchBox::new();
                self.searching = false;
                self.matched = None;
                self.menu = None;
                self.notice = notice;
                self.keep_saved = keep_saved;
            }
            Err(error) => self.notice = format!("{error:#}"),
        }
        self.changed(window, cx);
    }

    fn step_flow(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.flows.len() > 1 {
            let next = neighbour(self.flows.len(), self.attempted, forward);
            self.switch_to(next, window, cx);
        }
    }

    fn open_picker(&mut self) {
        if !self.flows.is_empty() {
            self.searching = false;
            self.menu = None;
            self.picker = Some(self.attempted.min(self.flows.len() - 1));
        }
    }

    fn picker_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cursor) = self.picker else {
            return;
        };
        let last = self.flows.len().saturating_sub(1);
        match key {
            "escape" => self.picker = None,
            "up" => self.picker = Some(cursor.saturating_sub(1)),
            "down" => self.picker = Some((cursor + 1).min(last)),
            "pageup" => self.picker = Some(cursor.saturating_sub(10)),
            "pagedown" => self.picker = Some((cursor + 10).min(last)),
            "enter" => {
                self.picker = None;
                self.switch_to(cursor, window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    // ----- search and menu -----

    fn take_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = false;
        if let Some(node) = self.search.chosen().map(|hit| hit.node) {
            self.select(Some(Selection::Node(node)), window, cx);
            self.focus_selection(window, cx);
        }
        cx.notify();
    }

    fn scroll_search(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let notches = notches(event);
        if notches != 0.0 {
            self.search.step(if notches > 0.0 { -1 } else { 1 });
            cx.notify();
        }
    }

    fn run(&mut self, action: MenuAction, window: &mut Window, cx: &mut Context<Self>) {
        self.notice.clear();
        if let Some(from) = self.camera.and_then(|camera| view_of(&action, camera)) {
            self.fly_to_whole(from, window, cx);
            return;
        }
        match action {
            MenuAction::Focus(node) => {
                self.select(Some(Selection::Node(node)), window, cx);
                self.centre_selection(window, cx);
            }
            MenuAction::ZoomInto(node) => {
                self.set_scope(Some(node));
                self.select(Some(Selection::Node(node)), window, cx);
                self.focus_selection(window, cx);
            }
            MenuAction::GoTo(node) => {
                self.select(Some(Selection::Node(node)), window, cx);
                self.focus_selection(window, cx);
            }
            MenuAction::Copy { what, text } => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.notice = format!("Copied {what}");
            }
            MenuAction::Host(event) => cx.emit(ViewerOutput::Requested(event)),
            // Handled above.
            MenuAction::WholeGraph
            | MenuAction::FrontView
            | MenuAction::TopView
            | MenuAction::IsometricView => {}
        }
        cx.notify();
    }

    // ----- input -----

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        // An open menu has the keyboard.
        if self.menu.is_some() {
            return;
        }
        if self.picker.is_some() {
            self.picker_key(key, window, cx);
            return;
        }
        // The search panel's text field has the keyboard.
        if self.searching {
            return;
        }
        // What the keys move may no longer be under the pointer.
        self.hovered = None;
        self.hovered_link = None;
        self.grip = None;
        match key {
            "f" if modifiers.control => self.open_search(window, cx),
            "/" => self.open_search(window, cx),
            "f" => self.look_from(Camera::front(), window, cx),
            "t" => self.look_from(Camera::top(), window, cx),
            "i" => self.look_from(Camera::isometric(), window, cx),
            "a" => {
                if let Some(camera) = self.camera {
                    self.fly_to_whole(camera, window, cx);
                }
            }
            "r" => self.reset_view(window, cx),
            "enter" => self.centre_selection(window, cx),
            "g" => self.focus_selection(window, cx),
            "n" => self.step_node(!modifiers.shift, window, cx),
            "m" => self.show_map = !self.show_map,
            "l" => self.toggle_theme(window, cx),
            "escape" => self.clear(window, cx),
            "[" => self.step_flow(false, window, cx),
            "]" => self.step_flow(true, window, cx),
            "o" => self.open_picker(),
            "backspace" if modifiers.shift => self.restore_layout(window, cx),
            "left" if modifiers.shift => self.nudge([-MOVE_STEP, 0.0], window, cx),
            "right" if modifiers.shift => self.nudge([MOVE_STEP, 0.0], window, cx),
            "up" if modifiers.shift => self.nudge([0.0, -MOVE_STEP], window, cx),
            "down" if modifiers.shift => self.nudge([0.0, MOVE_STEP], window, cx),
            "left" => self.orbit(-ORBIT_STEP, window, cx),
            "right" => self.orbit(ORBIT_STEP, window, cx),
            "pageup" => self.move_selected([0.0, KEY_STEP, 0.0], window, cx),
            "pagedown" => self.move_selected([0.0, -KEY_STEP, 0.0], window, cx),
            _ => return,
        }
        cx.notify();
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = SearchBox::new();
        self.searching = true;
        self.menu = None;
        self.picker = None;
        self.query_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        // Or the key that opened the search is typed into it.
        cx.stop_propagation();
    }

    fn step_search(&mut self, by: isize, cx: &mut Context<Self>) {
        self.search.step(by);
        cx.stop_propagation();
        cx.notify();
    }

    fn left_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.pointer = self.local(event.position);
        // With a menu open, a click outside it only closes it.
        if self.menu.take().is_some() {
            cx.notify();
            return;
        }
        self.searching = false;
        self.picker = None;
        if let Some(ground) = self.map().and_then(|map| map.ground_at(self.pointer)) {
            if let Some(camera) = self.camera {
                let mut goal = camera;
                goal.target = [ground[0], camera.target[1], ground[1]];
                self.fly_to(goal, window, cx);
            }
            self.press = Some(Press {
                origin: self.pointer,
                moved: false,
                drag: Drag::Map,
            });
            return;
        }
        self.hovered = None;
        self.hovered_link = None;
        self.grip = None;
        // The handles lie over everything, so they are tried first.
        if let Some((node, drag)) = self.take_handle() {
            self.flight = None;
            self.press = Some(Press {
                origin: self.pointer,
                moved: false,
                drag: Drag::Handle { node, drag },
            });
            cx.notify();
            return;
        }
        if event.modifiers.shift {
            self.flight = None;
            self.press = Some(Press {
                origin: self.pointer,
                moved: false,
                drag: Drag::Box,
            });
            cx.notify();
            return;
        }
        // The second of two clicks flies to what the first selected.
        if event.click_count >= 2 && self.state.has_selection() {
            self.press = None;
            self.focus_selection(window, cx);
            return;
        }
        self.flight = None;
        let [width, height] = self.physical();
        let carrying = self
            .camera
            .and_then(|camera| {
                self.state
                    .view()
                    .pick_node(&camera, self.pixel(self.pointer), width, height)
            })
            .filter(|&node| {
                self.state.selected_node() == Some(node) || self.state.is_grouped(node)
            });
        self.press = Some(Press {
            origin: self.pointer,
            moved: false,
            drag: Drag::Left { carrying },
        });
        cx.notify();
    }

    fn right_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pointer = self.local(event.position);
        self.menu = None;
        self.flight = None;
        self.press = Some(Press {
            origin: self.pointer,
            moved: false,
            drag: Drag::Right,
        });
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.pointer;
        self.pointer = self.local(event.position);
        let Some(mut press) = self.press else {
            if event.pressed_button.is_none() {
                self.update_hover(cx);
            }
            return;
        };
        if event.pressed_button.is_none() {
            self.press = None;
            self.save_arrangement();
            return;
        }
        press.moved |= (self.pointer[0] - press.origin[0]).hypot(self.pointer[1] - press.origin[1])
            > CLICK_SLOP;
        self.press = Some(press);
        let Some(camera) = self.camera else {
            return;
        };
        let [width, height] = self.physical();
        let (before, now) = (self.pixel(previous), self.pixel(self.pointer));
        let mut next = camera;
        match press.drag {
            Drag::Map => {
                if let Some(map) = self.map() {
                    let [x, z] = map.nearest_ground(self.pointer);
                    self.flight = None;
                    next.target = [x, camera.target[1], z];
                }
            }
            _ if !press.moved => return,
            Drag::Box => {
                cx.notify();
                return;
            }
            Drag::Right => next.pan_pixels(now[0] - before[0], now[1] - before[1], width, height),
            Drag::Left { carrying: None } => next.orbit_above_floor(
                (self.pointer[0] - previous[0]) * 0.01,
                (self.pointer[1] - previous[1]) * 0.01,
            ),
            Drag::Left {
                carrying: Some(node),
            } => {
                // Along the node's own height, so it stays under the pointer.
                let Some(transform) = self.state.view().transform(node) else {
                    return;
                };
                let level = transform.translation[1];
                let ground = |at| camera.unproject_to_plane(at, width, height, level);
                if let (Some(from), Some(to)) = (ground(before), ground(now)) {
                    self.move_selected([to[0] - from[0], 0.0, to[2] - from[2]], window, cx);
                }
                return;
            }
            Drag::Handle { node, drag } => {
                if let Some(change) = drag.change(&camera, now, width, height)
                    && let Some(moved) = self.state.drag_handle(node, change)
                {
                    self.apply(moved, window, cx);
                }
                return;
            }
        }
        self.camera = Some(next);
        self.changed(window, cx);
    }

    fn left_up(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.press.take() else {
            return;
        };
        self.save_arrangement();
        if matches!(press.drag, Drag::Box) {
            self.shift_select(press, window, cx);
            return;
        }
        if matches!(press.drag, Drag::Left { .. })
            && !press.moved
            && let Some(camera) = self.camera
        {
            let [width, height] = self.physical();
            let picked = self.state.pick(
                &camera,
                self.pixel(self.pointer),
                width,
                height,
                LINK_REACH * self.window.1,
            );
            self.notice.clear();
            self.select(picked, window, cx);
        }
    }

    /// Shift and the left button: a click adds or removes one box, a drag
    /// adds the boxes inside its rectangle.
    fn shift_select(&mut self, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(camera) = self.camera else {
            return;
        };
        let [width, height] = self.physical();
        let now = self.pixel(self.pointer);
        let links = if press.moved {
            let from = self.pixel(press.origin);
            let view = self.state.view();
            let rectangle = [from[0], from[1], now[0], now[1]];
            let inside = view.nodes_inside(&camera, rectangle, width, height);
            if inside.is_empty() {
                return;
            }
            let mut boxes = self.state.selected_boxes();
            boxes.extend(inside);
            self.state.select_group(&boxes)
        } else {
            let Some(node) = self.state.view().pick_node(&camera, now, width, height) else {
                return;
            };
            self.state.toggle(node)
        };
        self.notice.clear();
        self.selection_changed(links, window, cx);
    }

    /// Finds the box or connection under the pointer, if the pointer is over
    /// the scene: what a click there would select.
    fn update_hover(&mut self, cx: &mut Context<Self>) {
        let [x, y] = self.pointer;
        let under_panel = self
            .panel_corner()
            .is_some_and(|corner| covers(corner, x, y));
        let blocked = self.menu.is_some()
            || under_panel
            || self.map().is_some_and(|map| map.contains(self.pointer));
        let [width, height] = self.physical();
        let under = self.camera.filter(|_| !blocked).and_then(|camera| {
            let reach = LINK_REACH * self.window.1;
            self.state
                .pick(&camera, self.pixel(self.pointer), width, height, reach)
        });
        // A handle under the pointer is what a press would take.
        let grip = (!blocked).then(|| self.handle_under()).flatten();
        if grip != self.grip {
            self.grip = grip;
            cx.notify();
        }
        let under = under.filter(|_| grip.is_none());
        let (hovered, link) = match under {
            Some(Selection::Node(node)) => (Some(node), None),
            Some(Selection::Link(link)) => (None, Some(link)),
            None => (None, None),
        };
        if (hovered, link) != (self.hovered, self.hovered_link) {
            self.hovered = hovered;
            self.hovered_link = link;
            cx.notify();
        }
    }

    fn right_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.press.take() else {
            return;
        };
        let on_map = self.map().is_some_and(|map| map.contains(self.pointer));
        if press.moved || on_map || !matches!(press.drag, Drag::Right) {
            return;
        }
        let Some(camera) = self.camera else {
            return;
        };
        let [width, height] = self.physical();
        let node = self
            .state
            .view()
            .pick_node(&camera, self.pixel(self.pointer), width, height);
        // A member of a group gets its menu without ending the group.
        if let Some(node) = node
            && !self.state.is_grouped(node)
        {
            self.select(Some(Selection::Node(node)), window, cx);
        }
        let menu = self.state.view().menu(node);
        self.searching = false;
        self.menu = (!menu.is_empty()).then(|| self.open_menu(&menu, event.position, window, cx));
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A host that scrolls must not move under the wheel as well.
        cx.stop_propagation();
        self.menu = None;
        self.flight = None;
        if let Some(camera) = self.camera.as_mut() {
            camera.zoom_by(1.15_f32.powf(notches(event)));
            self.changed(window, cx);
        }
        self.update_hover(cx);
    }

    /// Names for the boxes on screen, in logical pixels, clear of the map and
    /// the panel.
    fn labels(&self, shown: &Request) -> Vec<(String, [f32; 2], bool)> {
        let font = LABEL_FONT.map(|value| value * shown.scale);
        let [width, height] = shown.size.map(|value| value as f32);
        let map = self.map().map(|map| map.area());
        let panel = self.panel_corner();
        self.state
            .view()
            .labels(&shown.camera, width, height, font, MAX_LABELS)
            .into_iter()
            .map(|label| {
                let position = label.position.map(|value| value / shown.scale);
                (label.text, position, self.state.is_dimmed(label.node))
            })
            .filter(|(text, [x, y], _)| {
                let right = x + text.chars().count() as f32 * LABEL_FONT[0];
                let under_map = map.is_some_and(|[left, top, edge, bottom]| {
                    right > left && *x < edge && y + LABEL_FONT[1] > top && *y < bottom
                });
                !under_map && !panel.is_some_and(|corner| covers(corner, right, *y))
            })
            .collect()
    }

    /// The bottom left corner of the panel on the right, if one is open.
    fn panel_corner(&self) -> Option<[f32; 2]> {
        (self.searching || self.picker.is_some() || self.state.has_selection()).then(|| {
            [
                self.window.0[0] - self.panel_width() - PANEL_MARGIN,
                self.panel_bottom,
            ]
        })
    }
}

/// Whether a point, or a name starting at height `y` and reaching right to `x`,
/// is under the panel with this bottom left corner.
fn covers([left, bottom]: [f32; 2], x: f32, y: f32) -> bool {
    x >= left && y < bottom
}

/// The event telling a host what is now selected in a workflow; `None` for a
/// schema.
fn selection_event(state: &GraphState) -> Option<ViewerEvent> {
    let workflow = state.view().workflow()?;
    let path = |node: usize| Some(workflow.nodes.get(node)?.path.clone());
    if !state.group().is_empty() {
        let paths = state
            .group()
            .iter()
            .filter_map(|&node| path(node))
            .collect();
        return Some(ViewerEvent::NodesSelected { paths });
    }
    Some(match state.selection() {
        None => ViewerEvent::SelectionCleared,
        Some(Selection::Node(node)) => ViewerEvent::NodeSelected { path: path(node)? },
        Some(Selection::Link(link)) => {
            let (from, to) = state.view().link(link)?;
            ViewerEvent::ConnectionSelected {
                from: path(from)?,
                to: path(to)?,
            }
        }
    })
}

/// What the inspector says: the description, then the step's script or
/// request body file if it has one. Inline sources are among the inputs.
fn inspector_lines(path: &Path, state: &GraphState) -> Vec<String> {
    let mut lines = state.describe();
    if let (Some(workflow), Some(node)) = (state.view().workflow(), state.selected_node()) {
        for (title, preview) in load_preview(path, workflow, node, PREVIEW_SIZE) {
            if !title.ends_with("inline") {
                lines.push(String::new());
                lines.push(title);
                lines.extend(preview.into_iter().map(|line| format!("  {line}")));
            }
        }
    }
    lines
}

/// Wheel movement in notches, up positive.
fn notches(event: &ScrollEvent) -> f32 {
    match event.delta {
        ScrollDelta::Lines(lines) => lines.y,
        ScrollDelta::Pixels(pixels) => pixels.y.as_f32() / 40.0,
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let building = Instant::now();
        let palette = self.palette();
        // Nothing is under a pointer that has left the window.
        if !window.is_window_hovered() {
            self.hovered = None;
            self.hovered_link = None;
            self.grip = None;
        }
        // The first frame, and a new one after the window is resized.
        self.request_frame(window, cx);
        let [_, height] = self.window.0;
        // However the search or a menu was closed, the keys belong to the
        // view again. Otherwise they are left where the host has put them.
        let lent = self.searching || self.menu.is_some();
        if !lent && self.keys_lent && !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        self.keys_lent = lent;
        let mut root = div()
            .id("forge-reality-viewer")
            // Nothing is under a pointer that has left the viewer.
            .on_hover(cx.listener(|host, over: &bool, _, cx| {
                if !over && host.press.is_none() {
                    host.hovered = None;
                    host.hovered_link = None;
                    host.grip = None;
                    cx.notify();
                }
            }))
            .child(Self::surface(cx))
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .bg(rgb(palette.graph.background))
            .text_color(rgb(palette.text))
            .text_size(px(12.0))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::left_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_down))
            // A drag is followed by the surface, wherever it goes.
            .on_mouse_move(cx.listener(|host, event, window, cx| {
                if host.press.is_none() {
                    host.mouse_move(event, window, cx);
                }
            }))
            .on_scroll(cx.listener(Self::scroll));
        if let (Some(frame), Some(shown)) = (self.frames.current(), self.shown) {
            let [wide, tall] = shown.size.map(|value| value as f32 / shown.scale);
            root = root.child(
                img(ImageSource::Render(frame))
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(wide))
                    .h(px(tall)),
            );
            let size = shown.size.map(|value| value as f32);
            let shapes = self.handles(&shown.camera, size, shown.scale);
            if !shapes.is_empty() {
                let active = match self.press.map(|press| press.drag) {
                    Some(Drag::Handle { drag, .. }) => Some(drag.handle()),
                    _ => self.grip,
                };
                root = root.child(handle_overlay(shapes, active, shown.scale));
            }
            // Names are GPUI text over the picture, sharp at any distance.
            if self.show_names {
                root = root.children(self.labels(&shown).into_iter().map(
                    |(text, position, dimmed)| label_element(text, position, dimmed, palette),
                ));
            }
            if let Some(node) = self.state.selected_node() {
                let [width, height] = shown.size.map(|value| value as f32);
                let captions = self
                    .state
                    .view()
                    .cardinalities(node, &shown.camera, width, height);
                root = root.children(captions.into_iter().map(|(text, at)| {
                    let [x, y] = at.map(|value| value / shown.scale);
                    caption_element(text, [x, y], palette)
                }));
            }
            self.update_map_image(window);
            if let (Some(map), Some(image)) = (self.map(), self.map_images.current()) {
                let [left, top, right, bottom] = map.area();
                root = root
                    .child(
                        img(ImageSource::Render(image))
                            .absolute()
                            .left(px(left))
                            .top(px(top))
                            .w(px(right - left))
                            .h(px(bottom - top)),
                    )
                    .child(map_overlay(self.map_view(&map, &shown.camera), palette));
            }
        }
        // The key help stays clear of the map, and the panels on the right
        // end above it.
        let map_edge = self.map().map_or(0.0, |map| map.area()[2]);
        let help_width = (self.window.0[0] - map_edge - 2.0 * PANEL_MARGIN).max(120.0);
        let above_help = height - help_room(help_width);
        if let Some(cursor) = self.picker {
            root = root.child(self.picker_element(cursor, above_help, cx));
        } else if self.searching {
            root = root.child(self.search_element(above_help, cx));
        } else if self.state.has_selection() {
            root = root.child(self.inspector_element(above_help, cx));
        }
        if let Some(press) = self.press
            && matches!(press.drag, Drag::Box)
            && press.moved
        {
            let (from, to) = (press.origin, self.pointer);
            root = root.child(
                div()
                    .absolute()
                    .left(px(from[0].min(to[0])))
                    .top(px(from[1].min(to[1])))
                    .w(px((from[0] - to[0]).abs()))
                    .h(px((from[1] - to[1]).abs()))
                    .border_1()
                    .border_color(rgb(palette.accent))
                    .bg(rgba((palette.accent << 8) | 0x22)),
            );
        }
        if let Some(shown) = self.shown
            && let Some(node) = self.hovered
        {
            let [width, height] = shown.size.map(|value| value as f32);
            let bounds = self
                .state
                .view()
                .screen_bounds(node, &shown.camera, width, height)
                .map(|bounds| bounds.map(|value| value / shown.scale));
            if let Some(ring) = bounds.and_then(ring_around) {
                let [left, top, size] = ring;
                root = root.child(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .size(px(size))
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(palette.text)),
                );
            }
        }
        // The whole name of the box under the pointer (those on the boxes are
        // often cut short), or the two ends of the connection there.
        let view = self.state.view();
        let name = self
            .hovered
            .and_then(|node| view.label(node).map(str::to_owned))
            .or_else(|| self.hovered_link.and_then(|link| view.link_title(link)));
        if let Some(name) = name {
            let [x, y] = self.pointer;
            let wide = self.window.0[0];
            let tip = div()
                .absolute()
                .top(px(y + 18.0))
                .px_2()
                .py_1()
                .rounded_sm()
                .whitespace_nowrap()
                .bg(rgba(palette.backing))
                .child(name);
            // Toward the middle, so that it stays inside the window.
            root = root.child(if x < wide * 0.6 {
                tip.left(px(x + 14.0))
            } else {
                tip.right(px(wide - x + 6.0))
            });
        }
        let message = if self.status.is_empty() {
            &self.notice
        } else {
            &self.status
        };
        let mut top_left = div().absolute().left_3().top_3().flex().flex_col().gap_1();
        if let Some(flow) = self.flows.get(self.current) {
            top_left = top_left.child(format!(
                "{}  ({} of {}){}",
                flow.name,
                self.current + 1,
                self.flows.len(),
                if self.flows.len() > 1 {
                    "   [ ] switch   O list"
                } else {
                    ""
                }
            ));
        }
        if let Some(label) = self
            .state
            .scope()
            .and_then(|node| self.state.view().label(node))
        {
            top_left = top_left.child(format!("Inside: {label}   Esc to leave"));
        }
        if !message.is_empty() {
            top_left = top_left.child(message.clone());
        }
        root = root.child(top_left);
        let root = root
            .child(
                div()
                    .absolute()
                    .right_3()
                    .bottom_2()
                    .max_w(px(help_width))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(rgba(palette.backing))
                    .text_color(rgb(palette.muted))
                    .child(HELP),
            )
            .children(self.menu_element());
        if let Some(measurement) = self.measurement.as_mut() {
            measurement.last_build = building.elapsed();
        }
        root
    }
}

/// The ring around a small box at `[left, top, right, bottom]`, as its left,
/// top and size; `None` for a box big enough to be seen without one.
fn ring_around([left, top, right, bottom]: [f32; 4]) -> Option<[f32; 3]> {
    let across = (right - left).max(bottom - top);
    if across >= RING_BELOW {
        return None;
    }
    let size = (across + 2.0 * RING_MARGIN).max(RING_SIZE);
    Some([
        (left + right - size) / 2.0,
        (top + bottom - size) / 2.0,
        size,
    ])
}

/// The height the key help takes at the bottom when it has this much width:
/// it wraps onto more lines in less.
fn help_room(width: f32) -> f32 {
    let lines = (HELP_ONE_LINE / width).ceil().clamp(1.0, 6.0);
    16.0 + 24.0 * lines
}

fn is_light(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Light | WindowAppearance::VibrantLight
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_covers_only_what_is_beside_and_above_its_bottom_edge() {
        let corner = [800.0, 300.0];
        assert!(covers(corner, 850.0, 100.0), "under the panel");
        assert!(!covers(corner, 850.0, 300.0), "below it");
        assert!(!covers(corner, 799.0, 100.0), "left of it");
    }

    fn example() -> GraphState {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/workflows/Order_Processing.flow.json");
        load(&path).expect("example workflow")
    }

    #[test]
    fn the_renderer_is_given_every_box_and_connection() {
        let state = example();
        let upload = Upload::of(&state).expect("upload");
        assert_eq!(upload.boxes.len(), state.view().node_count());
        assert_eq!(upload.batch.len(), state.view().link_count());
    }

    #[test]
    fn menu_views_ask_for_a_direction_and_nothing_else_does() {
        let current = Camera::top();
        assert_eq!(view_of(&MenuAction::WholeGraph, current), Some(current));
        assert_eq!(
            view_of(&MenuAction::FrontView, current),
            Some(Camera::front())
        );
        assert_eq!(view_of(&MenuAction::Focus(0), current), None);
    }

    #[test]
    fn a_folder_opens_its_first_workflow_that_loads() {
        let dir = std::env::temp_dir().join(format!("forge-graph-flows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let good = include_str!("../../../examples/workflows/Order_Processing.flow.json");
        std::fs::write(dir.join("a.flow.json"), "not json").expect("write");
        std::fs::write(dir.join("b.flow.json"), good).expect("write");
        std::fs::write(dir.join("c.flow.json"), good).expect("write");
        let opened = open(&dir).expect("one loads");
        assert_eq!((opened.current, opened.flows.len()), (1, 3));
        // A file asked for by name is opened or reported, never replaced.
        assert!(open(&dir.join("a.flow.json")).is_err());
        let third = open(&dir.join("c.flow.json")).expect("loads");
        assert_eq!(third.current, 2);
        // A schema offers no workflows to switch to.
        std::fs::write(
            dir.join("s.json"),
            r#"{"tables":[{"name":"t","columns":[]}]}"#,
        )
        .expect("write");
        assert!(open(&dir.join("s.json")).expect("schema").flows.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn selections_in_a_workflow_become_host_events() {
        let mut state = example();
        let (from, to) = state.view().link(0).expect("link");
        let path = |state: &GraphState, node: usize| {
            state.view().workflow().expect("workflow").nodes[node]
                .path
                .clone()
        };
        assert_eq!(selection_event(&state), Some(ViewerEvent::SelectionCleared));
        state.select(Some(Selection::Node(from)));
        assert_eq!(
            selection_event(&state),
            Some(ViewerEvent::NodeSelected {
                path: path(&state, from)
            })
        );
        state.select(Some(Selection::Link(0)));
        assert_eq!(
            selection_event(&state),
            Some(ViewerEvent::ConnectionSelected {
                from: path(&state, from),
                to: path(&state, to)
            })
        );
        state.select_group(&[from, to]);
        let mut both = [from, to];
        both.sort_unstable();
        assert_eq!(
            selection_event(&state),
            Some(ViewerEvent::NodesSelected {
                paths: both.map(|node| path(&state, node)).to_vec()
            })
        );
    }

    #[test]
    fn only_small_boxes_get_a_ring_centred_on_them() {
        assert_eq!(
            ring_around([100.0, 50.0, 104.0, 52.0]),
            Some([91.0, 40.0, RING_SIZE])
        );
        assert_eq!(
            ring_around([0.0, 0.0, 30.0, 10.0]),
            Some([-8.0, -18.0, 46.0])
        );
        assert_eq!(ring_around([0.0, 0.0, 80.0, 10.0]), None);
    }

    #[test]
    fn only_right_asks_for_a_sideways_flow() {
        use forge_reality_engine::FlowDirection::{Down, Right};
        assert_eq!(flows::direction(Some("RIGHT")), Right);
        for other in [None, Some("down"), Some("left"), Some("")] {
            assert_eq!(flows::direction(other), Down);
        }
    }

    #[test]
    fn stepping_through_workflows_goes_round() {
        assert_eq!(neighbour(3, 2, true), 0);
        assert_eq!(neighbour(3, 0, false), 2);
        assert_eq!(neighbour(3, 0, true), 1);
        assert_eq!(neighbour(1, 0, false), 0);
    }

    #[test]
    fn the_inspector_adds_companion_files_once() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/workflows/Order_Processing.flow.json");
        let mut state = example();
        let node = |state: &GraphState, name: &str| {
            (0..state.view().node_count())
                .find(|&n| state.view().label(n) == Some(name))
                .expect("node")
        };
        let script = node(&state, "Validate Order");
        state.select(Some(Selection::Node(script)));
        let lines = inspector_lines(&path, &state);
        let file = lines
            .iter()
            .position(|l| l.starts_with("Script - "))
            .expect("file");
        assert!(lines.len() > file + 1);
        // Without the file beside it, the inputs already show the source.
        let elsewhere = inspector_lines(Path::new("elsewhere.flow.json"), &state);
        assert_eq!(elsewhere, state.describe());
    }

    #[test]
    fn the_map_image_holds_every_box_even_a_hair_thin_one() {
        let square = |[x0, y0, x1, y1]: [f32; 4]| [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let blocks = [
            (square([10.0, 20.0, 12.0, 22.0]), 0xff8000),
            // Thinner than a pixel, and one hanging off the edge.
            (square([13.0, 23.0, 13.1, 23.1]), 0x00ff00),
            (square([0.0, 0.0, 99.0, 21.0]), 0x0000ff),
        ];
        let pixels = map_pixels([10.0, 20.0], 2.0, [8, 8], &blocks, 0x090e17);
        let at = |x: usize, y: usize| &pixels[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4];
        // Blue, green, red, alpha.
        assert_eq!(at(0, 3), [0, 128, 255, 255]);
        assert_eq!(at(6, 6), [0, 255, 0, 255]);
        assert_eq!(at(7, 0), [255, 0, 0, 255]);
        assert_eq!(at(7, 7), [0x17, 0x0e, 0x09, 255]);
        assert_eq!(pixels.len(), 8 * 8 * 4);
    }

    #[test]
    fn a_turned_box_fills_its_own_shape_on_the_map() {
        let diamond = [[4.0, 0.0], [8.0, 4.0], [4.0, 8.0], [0.0, 4.0]];
        let pixels = map_pixels([0.0, 0.0], 1.0, [8, 8], &[(diamond, 0xffffff)], 0);
        let lit = |x: usize, y: usize| pixels[(y * 8 + x) * 4] == 255;
        assert!(lit(4, 4) && lit(1, 4) && lit(4, 1));
        assert!(!lit(0, 0) && !lit(7, 7) && !lit(1, 1));
    }

    #[test]
    fn a_frame_of_the_wrong_size_is_refused() {
        assert!(to_image(vec![0; 16], [2, 2]).is_ok());
        assert!(to_image(vec![0; 12], [2, 2]).is_err());
    }
}
