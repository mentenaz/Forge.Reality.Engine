// SPDX-License-Identifier: GPL-3.0-or-later
//! A database schema or a workflow in the WGPU renderer: named boxes and
//! arrows that can be searched, selected and moved, with an inspector for the
//! selection.
//!
//! ```text
//! cargo run --release -p forge-reality-renderer-wgpu --example graph_viewer -- <file> [--measure]
//! ```
//!
//! A `*.flow.json` file is read as a workflow (with the `*.flow.layout.json`
//! beside it, if any), anything else as a schema. `--measure` checks that
//! moving things in place draws the same pixels as rebuilding, times the
//! operations offscreen, then times frames in a window, still and while
//! orbiting and moving a node every frame, and exits.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, ensure};
use forge_reality_engine::{
    Camera, CameraFlight, ConnectionBatch, GraphMap, GraphView, Menu, MenuAction, Projection,
    SchemaScene, ScrollPanel, SearchBox, WorkflowScene, glam::Vec3, parse_schema, parse_workflow,
    parse_workflow_layout,
};
use forge_reality_renderer_wgpu::{
    CHARACTER_SIZE, GpuMeshRenderer, Overlay, Popup, ScreenShape, TextLabel,
};
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{Window, WindowId},
};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
const MARKED_COLOR: u32 = 0xffc71f;
/// How near, in pixels, a click must be to a connection.
const LINK_REACH: f32 = 6.0;
/// Pointer travel beyond which a press is a drag, not a click.
const CLICK_SLOP: f64 = 4.0;
const FLIGHT_SECONDS: f32 = 0.6;
/// Connection width in pixels at a display scale of 1.
const LINE_WIDTH: f32 = 2.0;
const MAX_LABELS: usize = 400;
/// How strongly other connections show while a node is selected, and how
/// strongly all of them do in a graph with more than `DENSE` connections.
const UNRELATED_STRENGTH: f32 = 0.25;
const DENSE_STRENGTH: f32 = 0.5;
const DENSE: usize = 3000;
/// Panel lines per notch of the scroll wheel.
const SCROLL_LINES: f32 = 3.0;
const PAGE_LINES: f32 = 20.0;
/// The map's size and inner margin in pixels at a display scale of 1.
const MAP_SIZE: [f32; 2] = [240.0, 190.0];
const MAP_PADDING: f32 = 8.0;
const MAP_MARGIN: f32 = 12.0;
/// Two clicks closer together than this fly to what was clicked.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const KEY_STEP: f32 = 0.2;
/// Where `--measure` saves a picture of the whole graph.
const IMAGE_PATH: &str = "target/graph.ppm";
/// And of one node, selected and focused.
const CLOSE_IMAGE_PATH: &str = "target/graph-focus.ppm";
/// And with a search open.
const SEARCH_IMAGE_PATH: &str = "target/graph-search.ppm";
/// And with a node's menu open.
const MENU_IMAGE_PATH: &str = "target/graph-menu.ppm";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Selection {
    Node(usize),
    Link(usize),
}

/// The graph being shown and what has been done to it. The renderer is kept
/// up to date by every change, without rebuilding.
struct Session {
    view: GraphView,
    batch: ConnectionBatch,
    selection: Option<Selection>,
    /// What the inspector says about the selection.
    inspector: ScrollPanel,
    /// The last search; it is on screen while `searching`.
    search: SearchBox,
    searching: bool,
    show_map: bool,
    /// The open right-click menu and where it was asked for.
    menu: Option<(Menu, [f32; 2])>,
}

impl Session {
    fn load(path: &Path) -> anyhow::Result<Self> {
        let read = |path: &Path| {
            std::fs::read_to_string(path)
                .with_context(|| format!("Could not read {}", path.display()))
        };
        let text = read(path)?;
        let name = path.to_string_lossy();
        let view = match name.strip_suffix(".flow.json") {
            Some(stem) => {
                let layout_path = PathBuf::from(format!("{stem}.flow.layout.json"));
                let layout = layout_path
                    .exists()
                    .then(|| anyhow::Ok(parse_workflow_layout(&read(&layout_path)?)?))
                    .transpose()?;
                GraphView::from_workflow(WorkflowScene::new(
                    parse_workflow(&text)?,
                    layout.as_ref(),
                ))
            }
            None => GraphView::from_schema(SchemaScene::new(parse_schema(&text)?)),
        };
        Self::new(view)
    }

    fn new(view: GraphView) -> anyhow::Result<Self> {
        ensure!(view.node_count() > 0, "There is nothing to show");
        let batch = view
            .batch(|link| view.link_color(link))
            .context("A connection has a non-finite position")?;
        Ok(Self {
            view,
            batch,
            selection: None,
            inspector: ScrollPanel::default(),
            search: SearchBox::new(),
            searching: false,
            show_map: true,
            menu: None,
        })
    }

    /// Sends everything to the renderer.
    fn upload(&self, renderer: &mut GpuMeshRenderer) -> anyhow::Result<()> {
        let transforms: Vec<_> = (0..self.view.node_count())
            .map(|node| self.view.transform(node).context("Node has no transform"))
            .collect::<anyhow::Result<_>>()?;
        let meshes: Vec<_> = transforms
            .iter()
            .enumerate()
            .map(|(node, transform)| {
                Ok((self.view.mesh(node).context("Node has no box")?, transform))
            })
            .collect::<anyhow::Result<_>>()?;
        renderer.set_scene(&meshes)?;
        renderer.set_edges_visible(true);
        renderer.set_smoothing(true);
        renderer.set_connections(&self.batch)?;
        self.show_selection(renderer)
    }

    fn color(view: &GraphView, selection: Option<Selection>, link: usize) -> u32 {
        match selection {
            Some(Selection::Node(node))
                if view
                    .link(link)
                    .is_some_and(|(from, to)| from == node || to == node) =>
            {
                MARKED_COLOR
            }
            _ => view.link_color(link),
        }
    }

    fn show_selection(&self, renderer: &mut GpuMeshRenderer) -> anyhow::Result<()> {
        let (node, link) = match self.selection {
            Some(Selection::Node(node)) => (Some(node), None),
            Some(Selection::Link(link)) => (None, Some(link)),
            None => (None, None),
        };
        renderer.set_selected_object(node)?;
        renderer.set_selected_connection(link)?;
        let strength = if self.selection.is_some() {
            UNRELATED_STRENGTH
        } else if self.view.link_count() > DENSE {
            DENSE_STRENGTH
        } else {
            1.0
        };
        renderer.set_connection_fade(strength, Some(MARKED_COLOR));
        Ok(())
    }

    fn refresh(&mut self, renderer: &mut GpuMeshRenderer, links: &[usize]) -> anyhow::Result<()> {
        let (view, selection) = (&self.view, self.selection);
        view.refresh(&mut self.batch, links, |link| {
            Self::color(view, selection, link)
        });
        renderer.update_connections(&self.batch, links)?;
        Ok(())
    }

    /// Records the selection and what the inspector says about it. Choosing
    /// the same thing again keeps the inspector where it was scrolled to.
    fn set_selection(&mut self, selection: Option<Selection>) {
        if selection == self.selection {
            return;
        }
        self.selection = selection;
        self.inspector = ScrollPanel::new(match selection {
            Some(Selection::Node(node)) => self.view.describe_node(node),
            Some(Selection::Link(link)) => self.view.describe_link(link),
            None => Vec::new(),
        });
    }

    /// Scrolls the search results or the inspector, whichever is showing, by
    /// `lines` (down is positive) on a window of this size.
    fn scroll_panel(&mut self, lines: isize, width: f32, height: f32, scale: u32) {
        if self.searching {
            self.search.step(lines.signum());
        } else {
            self.inspector.scroll_by(
                lines,
                Overlay::panel_columns(width as u32, scale),
                Overlay::panel_capacity(height as u32, scale),
            );
        }
    }

    /// Changes the selection, recoloring only the connections it touches.
    fn select(
        &mut self,
        renderer: &mut GpuMeshRenderer,
        selection: Option<Selection>,
    ) -> anyhow::Result<()> {
        let mut links = Vec::new();
        for choice in [self.selection, selection] {
            if let Some(Selection::Node(node)) = choice {
                links.extend_from_slice(self.view.links_of(node));
            }
        }
        links.sort_unstable();
        links.dedup();
        self.set_selection(selection);
        self.refresh(renderer, &links)?;
        self.show_selection(renderer)
    }

    /// The node under a pixel, else the connection.
    fn pick(&self, camera: &Camera, pixel: [f32; 2], width: f32, height: f32) -> Option<Selection> {
        self.view
            .pick_node(camera, pixel, width, height)
            .map(Selection::Node)
            .or_else(|| {
                self.batch
                    .pick(camera, pixel, width, height, LINK_REACH)
                    .map(Selection::Link)
            })
    }

    fn move_node(
        &mut self,
        renderer: &mut GpuMeshRenderer,
        node: usize,
        offset: [f32; 3],
    ) -> anyhow::Result<()> {
        let Some(moved) = self.view.move_node(node, offset) else {
            return Ok(());
        };
        for &changed in &moved.nodes {
            let transform = self
                .view
                .transform(changed)
                .context("Moved node vanished")?;
            renderer.set_object_transform(changed, &transform)?;
        }
        self.refresh(renderer, &moved.links)
    }

    /// The map in the lower left corner, when it is on and there is room.
    fn map(&self, width: f32, height: f32, scale: u32) -> Option<GraphMap> {
        let factor = scale.max(1) as f32;
        let wide = (MAP_SIZE[0] * factor).min(width * 0.35);
        let tall = (MAP_SIZE[1] * factor).min(height * 0.35);
        let margin = MAP_MARGIN * factor;
        if !(self.show_map && wide >= 80.0 && tall >= 60.0) {
            return None;
        }
        let area = [
            margin,
            height - margin - tall,
            margin + wide,
            height - margin,
        ];
        self.view.map(area, MAP_PADDING * factor)
    }

    /// The map's background, boxes, selection and view outline.
    fn map_shapes(&self, camera: &Camera, width: f32, height: f32, scale: u32) -> Vec<ScreenShape> {
        let Some(map) = self.map(width, height, scale) else {
            return Vec::new();
        };
        let factor = scale.max(1) as f32;
        let rect = |bounds, color, alpha| ScreenShape::Rect {
            bounds,
            color,
            alpha,
        };
        let line = |from, to, color| ScreenShape::Line {
            from,
            to,
            width: 1.5 * factor,
            color,
            alpha: 1.0,
        };
        let [left, top, right, bottom] = map.area();
        let mut shapes = vec![rect(map.area(), 0x090e17, 0.94)];
        for node in 0..self.view.node_count() {
            let color = self
                .view
                .mesh(node)
                .and_then(|mesh| mesh.faces().first())
                .map(|face| face.color);
            if let (Some(color), Some(bounds)) = (color, map.footprint(&self.view, node, 0.0)) {
                shapes.push(rect(bounds, color, 1.0));
            }
        }
        // The selection last, large enough to find.
        let selected = match self.selection {
            Some(Selection::Node(node)) => Some(node),
            _ => None,
        };
        if let Some(bounds) =
            selected.and_then(|node| map.footprint(&self.view, node, 6.0 * factor))
        {
            shapes.push(rect(bounds, MARKED_COLOR, 1.0));
        }
        let outline = map.view_outline(camera, width, height);
        for (number, &from) in outline.iter().enumerate() {
            shapes.push(line(from, outline[(number + 1) % outline.len()], 0xe8eefc));
        }
        // Always show what is being looked at, however small the outline.
        let [x, y] = map.to_window([camera.target[0], camera.target[2]]);
        if map.contains([x, y]) {
            let arm = 4.0 * factor;
            shapes.push(line([x - arm, y], [x + arm, y], MARKED_COLOR));
            shapes.push(line([x, y - arm], [x, y + arm], MARKED_COLOR));
        }
        let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
        for (number, &from) in corners.iter().enumerate() {
            shapes.push(line(from, corners[(number + 1) % 4], 0x2f6f8f));
        }
        shapes
    }

    /// The names that fit on screen, and the inspector panel's lines.
    fn text(&self, camera: &Camera, width: f32, height: f32, scale: u32) -> Text {
        let size = CHARACTER_SIZE * scale as f32;
        let map = self.map(width, height, scale);
        let labels = self
            .view
            .labels(camera, width, height, [size, size + 2.0], MAX_LABELS)
            .into_iter()
            // Names would run over the map.
            .filter(|label| {
                let wide = label.text.chars().count() as f32 * size;
                map.is_none_or(|map| {
                    let [left, top, right, bottom] = map.area();
                    let [x, y] = label.position;
                    x + wide <= left || x >= right || y + size <= top || y >= bottom
                })
            })
            .map(|label| TextLabel {
                text: label.text,
                position: label.position,
            })
            .collect();
        let rows = Overlay::panel_capacity(height as u32, scale);
        let panel = if self.searching {
            self.search.lines(rows)
        } else {
            self.inspector
                .view(Overlay::panel_columns(width as u32, scale), rows)
        };
        Text {
            labels,
            shapes: self.map_shapes(camera, width, height, scale),
            menu: self
                .menu
                .as_ref()
                .map(|(menu, position)| (menu.labels(), *position, menu.cursor())),
            panel,
            scale,
        }
    }

    /// Opens the menu for `node`, or for the background, at a pixel.
    fn open_menu(&mut self, node: Option<usize>, position: [f32; 2]) {
        let menu = self.view.menu(node);
        self.searching = false;
        self.menu = (!menu.is_empty()).then_some((menu, position));
    }

    /// `camera` moved to put the selected node in the middle of the space
    /// beside the panel, without coming closer.
    fn centred(&self, camera: Camera, width: f32, height: f32, scale: u32) -> Option<Camera> {
        let zoomed = self.focus(camera, width, height, scale)?;
        let covered = self
            .text(&camera, width, height, scale)
            .overlay()
            .panel_bounds(width as u32, height as u32)
            .map_or(0.0, |bounds| width - bounds[0]);
        let Some(Selection::Node(node)) = self.selection else {
            return Some(zoomed);
        };
        let point = self.view.transform(node)?.translation;
        let mut goal = Camera {
            target: point,
            ..camera
        };
        goal.target = goal.target_for_screen_offset(point, [-covered / 2.0, 0.0], width, height);
        Some(goal)
    }

    /// Where to fly to look closely at the selection, keeping it clear of
    /// the panel on the right.
    fn focus(&self, camera: Camera, width: f32, height: f32, scale: u32) -> Option<Camera> {
        let panel = self.text(&camera, width, height, scale);
        let covered = panel
            .overlay()
            .panel_bounds(width as u32, height as u32)
            .map_or(0.0, |bounds| width - bounds[0]);
        let free = width - covered;
        let (point, zoom) = match self.selection? {
            Selection::Node(node) => (
                self.view.transform(node)?.translation,
                self.view.focus_zoom(node, free, height)?,
            ),
            Selection::Link(link) => {
                // Both ends in view.
                let (from, to) = self.view.link_ends(link)?;
                let length = from.distance(to).max(0.01);
                let zoom = 0.6 * free.min(height) / (length * width.min(height) * 0.34);
                (from.midpoint(to).to_array(), zoom.clamp(0.05, 20.0))
            }
        };
        let mut goal = Camera { zoom, ..camera };
        goal.target = point;
        goal.target = goal.target_for_screen_offset(point, [-covered / 2.0, 0.0], width, height);
        Some(goal)
    }

    /// Starts a new search.
    fn open_search(&mut self) {
        self.search = SearchBox::new();
        self.searching = true;
    }

    /// Selects a search result and closes the search. Returns whether there
    /// was one to select.
    fn take_result(&mut self, renderer: &mut GpuMeshRenderer) -> anyhow::Result<bool> {
        self.searching = false;
        let Some(node) = self.search.chosen().map(|hit| hit.node) else {
            return Ok(false);
        };
        self.select(renderer, Some(Selection::Node(node)))?;
        Ok(true)
    }

    /// Handles a key while searching. Returns whether to fly to what is now
    /// selected.
    fn search_key(
        &mut self,
        renderer: &mut GpuMeshRenderer,
        key: &Key,
        text: Option<&str>,
    ) -> anyhow::Result<bool> {
        match key {
            Key::Named(NamedKey::Escape) => self.searching = false,
            Key::Named(NamedKey::Enter) => return self.take_result(renderer),
            Key::Named(NamedKey::ArrowUp) => self.search.step(-1),
            Key::Named(NamedKey::ArrowDown) => self.search.step(1),
            Key::Named(NamedKey::PageUp) => self.search.step(-10),
            Key::Named(NamedKey::PageDown) => self.search.step(10),
            Key::Named(NamedKey::Backspace) => self.search.backspace(&self.view),
            _ => {
                if let Some(text) = text {
                    self.search.type_text(&self.view, text);
                }
            }
        }
        Ok(false)
    }

    /// A camera that sees the whole graph from the `view` direction.
    fn fitted(&self, view: Camera, width: f32, height: f32) -> Camera {
        let corners = self.view.corners();
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for &corner in &corners {
            low = low.min(corner.into());
            high = high.max(corner.into());
        }
        let mut camera = Camera {
            projection: Projection::for_scene((high - low).length() / 2.0),
            ..view
        };
        camera.fit_to_points(&corners, width, height, 0.08);
        camera
    }

    /// The node with the most connections, counting those of what it holds.
    fn busiest_node(&mut self) -> usize {
        (0..self.view.node_count())
            .max_by_key(|&node| {
                self.view
                    .move_node(node, [0.0; 3])
                    .map_or(0, |moved| moved.nodes.len() + moved.links.len())
            })
            .unwrap_or(0)
    }
}

/// The text of one frame.
struct Text {
    labels: Vec<TextLabel>,
    shapes: Vec<ScreenShape>,
    panel: Vec<String>,
    /// The menu's rows, position and highlighted row.
    menu: Option<(Vec<String>, [f32; 2], usize)>,
    scale: u32,
}

impl Text {
    fn overlay(&self) -> Overlay<'_> {
        Overlay {
            labels: &self.labels,
            shapes: &self.shapes,
            popup: self
                .menu
                .as_ref()
                .map(|(rows, position, highlighted)| Popup {
                    position: *position,
                    rows,
                    highlighted: Some(*highlighted),
                }),
            panel: &self.panel,
            scale: self.scale,
        }
    }
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples.get(samples.len() / 2).copied().unwrap_or_default()
}

fn percentile(samples: &mut [Duration], fraction: f64) -> Duration {
    samples.sort_unstable();
    let index = ((samples.len() as f64 * fraction).ceil() as usize).saturating_sub(1);
    samples.get(index).copied().unwrap_or_default()
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// A spread of distinct positions for repeated measurements.
fn nth(sample: usize, count: usize) -> usize {
    sample.wrapping_mul(7919) % count.max(1)
}

/// Writes RGBA pixels of a `WIDTH` by `HEIGHT` frame as a PPM image.
fn write_image(path: &Path, pixels: &[u8]) -> anyhow::Result<()> {
    let mut data = format!(
        "P6
{WIDTH} {HEIGHT}
255
"
    )
    .into_bytes();
    for pixel in pixels.as_chunks::<4>().0 {
        data.extend_from_slice(&pixel[..3]);
    }
    std::fs::write(path, data).with_context(|| format!("Could not write {}", path.display()))
}

/// Offscreen: correctness of in-place changes, then timings.
fn measure_offscreen(path: &Path) -> anyhow::Result<()> {
    let mut renderer = pollster::block_on(GpuMeshRenderer::new())?;
    println!("Adapter: {}", renderer.adapter_name());
    let started = Instant::now();
    let mut session = Session::load(path)?;
    let load = started.elapsed();
    let started = Instant::now();
    session.upload(&mut renderer)?;
    renderer.set_connection_width(LINE_WIDTH);
    let upload = started.elapsed();
    println!(
        "{}: {} nodes, {} connections, {} segments | load {:.1} ms | upload {:.1} ms",
        path.display(),
        session.view.node_count(),
        session.view.link_count(),
        session.batch.segment_count(),
        ms(load),
        ms(upload),
    );
    let (width, height) = (WIDTH as f32, HEIGHT as f32);
    let fitted = session.fitted(Camera::isometric(), width, height);
    let busiest = session.busiest_node();

    let busiest_for_picture = (0..session.view.node_count())
        .filter(|&node| !session.view.is_container(node))
        .max_by_key(|&node| session.view.links_of(node).len())
        .unwrap_or(0);
    for (path, selection) in [
        (IMAGE_PATH, None),
        (CLOSE_IMAGE_PATH, Some(Selection::Node(busiest_for_picture))),
    ] {
        session.select(&mut renderer, selection)?;
        let camera = session.focus(fitted, width, height, 1).unwrap_or(fitted);
        let text = session.text(&camera, width, height, 1);
        let image =
            renderer.render_scene_rgba_with_overlay(&camera, WIDTH, HEIGHT, &text.overlay())?;
        write_image(Path::new(path), &image)?;
        println!("Wrote {path}");
    }
    session.open_search();
    let query = session
        .view
        .label(busiest_for_picture)
        .map(|name| name.chars().take(4).collect::<String>())
        .unwrap_or_default();
    let mut samples = Vec::new();
    for character in query.chars() {
        let started = Instant::now();
        session
            .search
            .type_text(&session.view, &character.to_string());
        samples.push(started.elapsed());
    }
    println!(
        "  search, per key typing {query:?}: median {:.2} ms | max {:.2} ms ({} matches)",
        ms(median(samples.clone())),
        ms(percentile(&mut samples, 1.0)),
        session.search.hits().len()
    );
    let text = session.text(&fitted, width, height, 1);
    let image = renderer.render_scene_rgba_with_overlay(&fitted, WIDTH, HEIGHT, &text.overlay())?;
    write_image(Path::new(SEARCH_IMAGE_PATH), &image)?;
    session.searching = false;
    session.select(&mut renderer, Some(Selection::Node(busiest_for_picture)))?;
    let camera = session.focus(fitted, width, height, 1).unwrap_or(fitted);
    session.open_menu(Some(busiest_for_picture), [width * 0.2, height * 0.45]);
    let text = session.text(&camera, width, height, 1);
    let image = renderer.render_scene_rgba_with_overlay(&camera, WIDTH, HEIGHT, &text.overlay())?;
    write_image(Path::new(MENU_IMAGE_PATH), &image)?;
    session.menu = None;
    session.select(&mut renderer, None)?;

    // Select and move things, then compare with a rebuild from scratch.
    let count = session.view.node_count();
    session.select(&mut renderer, Some(Selection::Node(busiest)))?;
    for sample in 0..25 {
        session.move_node(&mut renderer, nth(sample, count), [0.4, 0.3, -0.2])?;
    }
    session.move_node(&mut renderer, busiest, [1.0, 0.5, 1.0])?;
    let close = Camera {
        target: session
            .view
            .transform(busiest)
            .context("Busiest node has no transform")?
            .translation,
        zoom: session
            .view
            .focus_zoom(busiest, width, height)
            .unwrap_or(1.0),
        ..fitted
    };
    let in_place = [
        renderer.render_scene_rgba(&fitted, WIDTH, HEIGHT)?,
        renderer.render_scene_rgba(&close, WIDTH, HEIGHT)?,
    ];
    session.batch = session
        .view
        .batch(|link| Session::color(&session.view, session.selection, link))
        .context("A connection has a non-finite position")?;
    session.upload(&mut renderer)?;
    for (camera, before) in [fitted, close].iter().zip(&in_place) {
        ensure!(
            renderer.render_scene_rgba(camera, WIDTH, HEIGHT)? == *before,
            "Changes made in place differ from a rebuild"
        );
    }
    println!("Verified: selecting and moving in place matches a rebuild, pixel for pixel.");

    for (name, camera) in [("whole graph", fitted), ("close up", close)] {
        let (mut cpu, mut gpu) = (Vec::new(), Vec::new());
        for frame in 0..70 {
            let mut turned = camera;
            turned.orbit(frame as f32 * 0.005, 0.0);
            let measured = renderer.render_scene_rgba_measured(&turned, WIDTH, HEIGHT)?;
            if frame >= 10 {
                cpu.push(measured.cpu_render_submit);
                gpu.extend(measured.gpu_render);
            }
        }
        println!(
            "  frame, {name}: CPU submit {:.2} ms | GPU pass {:.2} ms (medians)",
            ms(median(cpu)),
            ms(median(gpu))
        );
    }

    for (name, camera) in [("whole graph", fitted), ("close up", close)] {
        let mut samples = Vec::with_capacity(30);
        let mut shown = 0;
        for _ in 0..30 {
            let started = Instant::now();
            shown = session.text(&camera, width, height, 1).labels.len();
            samples.push(started.elapsed());
        }
        println!(
            "  place names, {name}: median {:.3} ms ({shown} shown)",
            ms(median(samples))
        );
    }

    for (name, camera) in [("whole graph", fitted), ("close up", close)] {
        let mut samples = Vec::with_capacity(30);
        let mut count = 0;
        for _ in 0..30 {
            let started = Instant::now();
            count = session.map_shapes(&camera, width, height, 1).len();
            samples.push(started.elapsed());
        }
        println!(
            "  draw the map, {name}: median {:.3} ms ({count} shapes)",
            ms(median(samples))
        );
    }

    let timed = |action: &mut dyn FnMut(usize) -> anyhow::Result<()>| {
        let mut samples = Vec::with_capacity(60);
        for sample in 0..60 {
            let started = Instant::now();
            action(sample)?;
            samples.push(started.elapsed());
        }
        let worst = percentile(&mut samples, 1.0);
        anyhow::Ok(format!(
            "median {:.3} ms | max {:.3} ms",
            ms(median(samples)),
            ms(worst)
        ))
    };
    let line = timed(&mut |s| session.move_node(&mut renderer, nth(s, count), [0.01, 0.0, 0.0]))?;
    println!("  move a node: {line}");
    let line = timed(&mut |_| session.move_node(&mut renderer, busiest, [0.01, 0.0, 0.0]))?;
    let size = session
        .view
        .move_node(busiest, [0.0; 3])
        .unwrap_or_default();
    println!(
        "  move the busiest ({} nodes, {} connections): {line}",
        size.nodes.len(),
        size.links.len()
    );
    let line = timed(&mut |s| {
        let target = Some(Selection::Node(nth(s, count)));
        session.select(&mut renderer, target)
    })?;
    println!("  change the selection: {line}");
    for (name, camera) in [("whole graph", fitted), ("close up", close)] {
        let mut hits = 0;
        let line = timed(&mut |s| {
            let pixel = [
                (nth(s + 1, 997) as f32 / 997.0) * width,
                (nth(s + 31, 991) as f32 / 991.0) * height,
            ];
            hits += usize::from(session.pick(&camera, pixel, width, height).is_some());
            Ok(())
        })?;
        println!("  click, {name}: {line} ({hits}/60 hit something)");
    }
    Ok(())
}

/// What a timed run of window frames does.
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Nothing changes: shows how even the display's own pacing is.
    Still,
    /// The view turns and a node moves every frame, in step with the display.
    Busy,
    /// The same without waiting for the display: shows the headroom.
    Free,
}

/// Frames timed in the window, one phase after another.
struct Measurement {
    phase: Phase,
    frame: usize,
    previous: Option<Instant>,
    intervals: Vec<Duration>,
    work: Vec<Duration>,
}

impl Measurement {
    fn new(phase: Phase) -> Self {
        Self {
            phase,
            frame: 0,
            previous: None,
            intervals: Vec::new(),
            work: Vec::new(),
        }
    }

    fn report(&mut self, width: u32, height: u32) {
        let count = self.intervals.len();
        let mean = self.intervals.iter().sum::<Duration>() / count.max(1) as u32;
        let late = self
            .intervals
            .iter()
            .filter(|interval| **interval > Duration::from_micros(17_500))
            .count();
        let name = match self.phase {
            Phase::Still => "vsync, nothing changing",
            Phase::Busy => "vsync, orbiting and moving a node",
            Phase::Free => "not waiting for the display, orbiting and moving a node",
        };
        // With vsync the time inside the frame includes waiting, so it is
        // only reported when running free.
        let work = if self.phase == Phase::Free {
            format!(
                " | CPU per frame median {:.2} ms, p99 {:.2} ms",
                ms(median(self.work.clone())),
                ms(percentile(&mut self.work, 0.99))
            )
        } else {
            String::new()
        };
        println!(
            "  window {width}x{height}, {name}: frame interval mean {:.2} ms, median {:.2} ms, p99 {:.2} ms, over 17.5 ms {late}/{count}{work}",
            ms(mean),
            ms(median(self.intervals.clone())),
            ms(percentile(&mut self.intervals, 0.99)),
        );
    }
}

const WARMUP_FRAMES: usize = 30;
const MEASURED_FRAMES: usize = 240;

/// The whole-number enlargement of text for the window's display.
fn display_scale(window: &Window) -> u32 {
    (window.scale_factor().round() as u32).clamp(1, 4)
}

struct Viewer {
    window: Arc<Window>,
    _instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    configuration: wgpu::SurfaceConfiguration,
    renderer: GpuMeshRenderer,
    session: Session,
    camera: Camera,
    flight: Option<CameraFlight>,
    last_tick: Instant,
    pointer: [f64; 2],
    pressed: Option<[f64; 2]>,
    dragged: bool,
    /// The node being dragged, if the press began on the selected one.
    carrying: Option<usize>,
    panning: bool,
    /// Where the right button went down, while it is held.
    right_press: Option<[f64; 2]>,
    /// The last thing done from the menu, shown in the title.
    notice: Option<String>,
    /// Kept open: some systems drop the contents with it.
    clipboard: Option<arboard::Clipboard>,
    /// Whether the press under way began on the map.
    on_map: bool,
    modifiers: ModifiersState,
    last_click: Option<Instant>,
    measurement: Option<Measurement>,
}

impl Viewer {
    fn new(event_loop: &ActiveEventLoop, path: &Path, measure: bool) -> anyhow::Result<Self> {
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Forge Reality Engine - Graph Viewer")
                        .with_inner_size(PhysicalSize::new(WIDTH, HEIGHT))
                        .with_resizable(!measure),
                )
                .context("Could not create the window")?,
        );
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .context("Could not create a surface")?;
        let mut renderer =
            pollster::block_on(GpuMeshRenderer::new_for_surface(&instance, &surface))?;
        let size = window.inner_size();
        let configuration = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: renderer.surface_format(),
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        renderer.configure_surface(&surface, &configuration);
        let session = Session::load(path)?;
        session.upload(&mut renderer)?;
        renderer.set_connection_width(LINE_WIDTH * display_scale(&window) as f32);
        let camera = session.fitted(
            Camera::isometric(),
            configuration.width as f32,
            configuration.height as f32,
        );
        if !measure {
            println!(
                "{} nodes, {} connections",
                session.view.node_count(),
                session.view.link_count()
            );
            println!("Click: select | Double click or F: fly to it | Drag elsewhere: orbit");
            println!(
                "Drag the selected node: move it | Right drag: pan | Scroll: zoom | H/T: whole graph"
            );
            println!(
                "Arrows: move the selected node | PageUp/PageDown: raise, lower | Esc: deselect"
            );
            println!("/ or Ctrl+F: search | N / Shift+N: next or previous match");
            println!("Over the inspector: scroll or PageUp/PageDown to read on");
            println!("Map: click or drag to look there | M: hide or show it");
            println!("Right click: menu for the box or the view");
        }
        Ok(Self {
            window,
            _instance: instance,
            surface,
            configuration,
            renderer,
            session,
            camera,
            flight: None,
            last_tick: Instant::now(),
            pointer: [0.0; 2],
            pressed: None,
            dragged: false,
            carrying: None,
            panning: false,
            right_press: None,
            notice: None,
            clipboard: None,
            on_map: false,
            modifiers: ModifiersState::default(),
            last_click: None,
            measurement: measure.then(|| Measurement::new(Phase::Still)),
        })
    }

    fn size(&self) -> (f32, f32) {
        (
            self.configuration.width as f32,
            self.configuration.height as f32,
        )
    }

    fn pixel(&self) -> [f32; 2] {
        [self.pointer[0] as f32, self.pointer[1] as f32]
    }

    fn fly_to(&mut self, camera: Camera) {
        self.flight = Some(CameraFlight::new(self.camera, camera, FLIGHT_SECONDS));
        self.last_tick = Instant::now();
    }

    fn fly_to_selection(&mut self) {
        let (width, height) = self.size();
        let scale = display_scale(&self.window);
        if let Some(goal) = self.session.focus(self.camera, width, height, scale) {
            self.fly_to(goal);
        }
    }

    /// Whether the pointer is over the inspector panel.
    fn over_panel(&self) -> bool {
        let (width, height) = self.size();
        let text = self
            .session
            .text(&self.camera, width, height, display_scale(&self.window));
        let [x, y] = self.pixel();
        text.overlay()
            .panel_bounds(self.configuration.width, self.configuration.height)
            .is_some_and(|[left, top, right, bottom]| {
                (left..right).contains(&x) && (top..bottom).contains(&y)
            })
    }

    fn scroll_panel(&mut self, lines: f32) {
        let (width, height) = self.size();
        let scale = display_scale(&self.window);
        self.session
            .scroll_panel(lines.round() as isize, width, height, scale);
    }

    fn map(&self) -> Option<GraphMap> {
        let (width, height) = self.size();
        self.session.map(width, height, display_scale(&self.window))
    }

    /// The menu row under the pointer.
    fn menu_row(&self) -> Option<usize> {
        let (menu, position) = self.session.menu.as_ref()?;
        let rows = menu.labels();
        Popup {
            position: *position,
            rows: &rows,
            highlighted: None,
        }
        .row_at(
            self.configuration.width,
            self.configuration.height,
            display_scale(&self.window),
            self.pixel(),
        )
    }

    fn right_button(&mut self, state: ElementState) -> anyhow::Result<()> {
        if state == ElementState::Pressed {
            self.flight = None;
            self.session.menu = None;
            self.right_press = Some(self.pointer);
            self.panning = false;
        } else {
            let still = self.right_press.take().is_some() && !self.panning;
            self.panning = false;
            let on_map = self.map().is_some_and(|map| map.contains(self.pixel()));
            if still && !on_map && !self.over_panel() {
                let (width, height) = self.size();
                let node = self
                    .session
                    .view
                    .pick_node(&self.camera, self.pixel(), width, height);
                if let Some(node) = node {
                    self.session
                        .select(&mut self.renderer, Some(Selection::Node(node)))?;
                }
                let at = self.pixel();
                self.session.open_menu(node, at);
            }
        }
        self.window.request_redraw();
        Ok(())
    }

    /// Carries out a menu choice.
    fn run(&mut self, action: MenuAction) -> anyhow::Result<()> {
        let (width, height) = self.size();
        let scale = display_scale(&self.window);
        self.notice = None;
        let whole = |viewer: &Self, view| viewer.session.fitted(view, width, height);
        match action {
            MenuAction::Focus(node) => {
                self.session
                    .select(&mut self.renderer, Some(Selection::Node(node)))?;
                if let Some(goal) = self.session.centred(self.camera, width, height, scale) {
                    self.fly_to(goal);
                }
            }
            MenuAction::ZoomInto(node) | MenuAction::GoTo(node) => {
                self.session
                    .select(&mut self.renderer, Some(Selection::Node(node)))?;
                self.fly_to_selection();
            }
            MenuAction::Copy { what, text } => {
                self.notice = Some(match self.copy(text) {
                    Ok(()) => format!("copied {what}"),
                    Err(error) => format!("could not copy {what}: {error}"),
                });
            }
            MenuAction::Host(event) => {
                // There is no host application here to act on it.
                println!("event: {event:?}");
                self.notice = Some("request printed to the console".to_owned());
            }
            MenuAction::WholeGraph => self.fly_to(whole(self, self.camera)),
            MenuAction::FrontView => self.fly_to(whole(self, Camera::front())),
            MenuAction::TopView => self.fly_to(whole(self, Camera::top())),
            MenuAction::IsometricView => self.fly_to(whole(self, Camera::isometric())),
        }
        Ok(())
    }

    fn copy(&mut self, text: String) -> Result<(), arboard::Error> {
        let clipboard = match &mut self.clipboard {
            Some(clipboard) => clipboard,
            empty => empty.insert(arboard::Clipboard::new()?),
        };
        clipboard.set_text(text)
    }

    /// Takes the search result under the pointer, if there is one.
    fn click_result(&mut self) -> anyhow::Result<()> {
        let (width, height) = self.size();
        let scale = display_scale(&self.window);
        let line = self
            .session
            .text(&self.camera, width, height, scale)
            .overlay()
            .panel_line_at(
                self.configuration.width,
                self.configuration.height,
                self.pixel(),
            );
        let rows = Overlay::panel_capacity(self.configuration.height, scale);
        if let Some(result) = line.and_then(|line| self.session.search.result_at(line, rows))
            && self.session.search.choose(result)
            && self.session.take_result(&mut self.renderer)?
        {
            self.fly_to_selection();
        }
        self.window.request_redraw();
        Ok(())
    }

    fn nudge(&mut self, offset: [f32; 3]) -> anyhow::Result<()> {
        if let Some(Selection::Node(node)) = self.session.selection {
            self.session.move_node(&mut self.renderer, node, offset)?;
        }
        Ok(())
    }

    fn pointer_moved(&mut self, position: PhysicalPosition<f64>) -> anyhow::Result<()> {
        let previous = self.pointer;
        self.pointer = [position.x, position.y];
        let (width, height) = self.size();
        let delta = [
            (position.x - previous[0]) as f32,
            (position.y - previous[1]) as f32,
        ];
        if self.session.menu.is_some() {
            if let Some(row) = self.menu_row()
                && let Some((menu, _)) = self.session.menu.as_mut()
                && menu.choose(row)
            {
                self.window.request_redraw();
            }
            return Ok(());
        }
        // A right press that travels is a pan; one that does not opens the menu.
        if let Some(origin) = self.right_press {
            self.panning |= (position.x - origin[0]).hypot(position.y - origin[1]) > CLICK_SLOP;
        }
        if self.on_map {
            // Drag the view about; no easing, it follows the pointer.
            if let Some(map) = self.map() {
                let [x, z] = map.nearest_ground(self.pixel());
                self.flight = None;
                self.camera.target = [x, self.camera.target[1], z];
            }
        } else if self.panning {
            self.camera.pan_pixels(delta[0], delta[1], width, height);
        } else if let Some(origin) = self.pressed {
            self.dragged |= (position.x - origin[0]).hypot(position.y - origin[1]) > CLICK_SLOP;
            if !self.dragged {
                return Ok(());
            }
            match self.carrying {
                // Along the node's own height, so it stays under the pointer.
                Some(node) => {
                    let Some(transform) = self.session.view.transform(node) else {
                        return Ok(());
                    };
                    let level = transform.translation[1];
                    let ground =
                        |at: [f32; 2]| self.camera.unproject_to_plane(at, width, height, level);
                    let before = ground([previous[0] as f32, previous[1] as f32]);
                    if let (Some(before), Some(after)) = (before, ground(self.pixel())) {
                        let offset = [after[0] - before[0], 0.0, after[2] - before[2]];
                        self.session.move_node(&mut self.renderer, node, offset)?;
                    }
                }
                None => self.camera.orbit(delta[0] * 0.01, delta[1] * 0.01),
            }
        } else {
            return Ok(());
        }
        self.window.request_redraw();
        Ok(())
    }

    fn left_button(&mut self, state: ElementState) -> anyhow::Result<()> {
        let (width, height) = self.size();
        if state == ElementState::Pressed {
            // With a menu open a click only chooses from it or closes it.
            if self.session.menu.is_some() {
                let row = self.menu_row();
                if let Some((mut menu, _)) = self.session.menu.take()
                    && let Some(row) = row
                    && menu.choose(row)
                    && let Some(action) = menu.chosen()
                {
                    self.run(action.clone())?;
                }
                self.window.request_redraw();
                return Ok(());
            }
            if self.over_panel() {
                if self.session.searching {
                    self.click_result()?;
                }
                return Ok(());
            }
            if let Some([x, z]) = self.map().and_then(|map| map.ground_at(self.pixel())) {
                self.on_map = true;
                let mut goal = self.camera;
                goal.target = [x, goal.target[1], z];
                self.fly_to(goal);
                self.window.request_redraw();
                return Ok(());
            }
            self.session.searching = false;
            self.flight = None;
            self.pressed = Some(self.pointer);
            self.dragged = false;
            self.carrying = match self.session.selection {
                Some(Selection::Node(node))
                    if self
                        .session
                        .view
                        .pick_node(&self.camera, self.pixel(), width, height)
                        == Some(node) =>
                {
                    Some(node)
                }
                _ => None,
            };
        } else if self.on_map {
            self.on_map = false;
        } else if self.pressed.take().is_some() && !self.dragged {
            let picked = self.session.pick(&self.camera, self.pixel(), width, height);
            let again = picked.is_some()
                && picked == self.session.selection
                && self
                    .last_click
                    .is_some_and(|at| at.elapsed() < DOUBLE_CLICK);
            self.last_click = Some(Instant::now());
            self.session.select(&mut self.renderer, picked)?;
            if again {
                self.fly_to_selection();
            }
        }
        self.window.request_redraw();
        Ok(())
    }

    fn key(&mut self, key: &Key, text: Option<&str>) -> anyhow::Result<()> {
        let (width, height) = self.size();
        if let Some((menu, _)) = self.session.menu.as_mut() {
            match key {
                Key::Named(NamedKey::ArrowUp) => menu.step(false),
                Key::Named(NamedKey::ArrowDown) => menu.step(true),
                Key::Named(NamedKey::Enter) => {
                    let action = menu.chosen().cloned();
                    self.session.menu = None;
                    if let Some(action) = action {
                        self.run(action)?;
                    }
                }
                Key::Named(NamedKey::Escape) => self.session.menu = None,
                _ => {}
            }
            self.window.request_redraw();
            return Ok(());
        }
        if self.session.searching {
            if self.session.search_key(&mut self.renderer, key, text)? {
                self.fly_to_selection();
            }
            self.window.request_redraw();
            return Ok(());
        }
        let find = self.modifiers.control_key()
            && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("f"));
        match key {
            _ if find => self.session.open_search(),
            Key::Character(character) if character == "/" => self.session.open_search(),
            Key::Character(character) if character.eq_ignore_ascii_case("m") => {
                self.session.show_map = !self.session.show_map;
            }
            Key::Character(character) if character.eq_ignore_ascii_case("n") => {
                // Through the last search's results; Shift goes back.
                let forward = !self.modifiers.shift_key();
                let next = self.session.search.cycle(forward).map(|hit| hit.node);
                if let Some(node) = next {
                    self.session
                        .select(&mut self.renderer, Some(Selection::Node(node)))?;
                    self.fly_to_selection();
                }
            }
            Key::Named(NamedKey::Escape) => self.session.select(&mut self.renderer, None)?,
            Key::Named(NamedKey::ArrowLeft) => self.nudge([-KEY_STEP, 0.0, 0.0])?,
            Key::Named(NamedKey::ArrowRight) => self.nudge([KEY_STEP, 0.0, 0.0])?,
            Key::Named(NamedKey::ArrowUp) => self.nudge([0.0, 0.0, -KEY_STEP])?,
            Key::Named(NamedKey::ArrowDown) => self.nudge([0.0, 0.0, KEY_STEP])?,
            // Over the inspector these page through it; elsewhere they move.
            Key::Named(NamedKey::PageUp) if self.over_panel() => self.scroll_panel(-PAGE_LINES),
            Key::Named(NamedKey::PageDown) if self.over_panel() => self.scroll_panel(PAGE_LINES),
            Key::Named(NamedKey::PageUp) => self.nudge([0.0, KEY_STEP, 0.0])?,
            Key::Named(NamedKey::PageDown) => self.nudge([0.0, -KEY_STEP, 0.0])?,
            Key::Character(character)
                if character.eq_ignore_ascii_case("f") || character.eq_ignore_ascii_case("g") =>
            {
                self.fly_to_selection();
            }
            Key::Character(character) if character.eq_ignore_ascii_case("h") => {
                self.fly_to(self.session.fitted(Camera::isometric(), width, height));
            }
            Key::Character(character) if character.eq_ignore_ascii_case("t") => {
                self.fly_to(self.session.fitted(Camera::top(), width, height));
            }
            _ => {}
        }
        self.window.request_redraw();
        Ok(())
    }

    fn update_title(&self) {
        let selected = match self.session.selection {
            Some(Selection::Node(node)) => format!(
                " | {} ({} connections)",
                self.session.view.label(node).unwrap_or("?"),
                self.session.view.links_of(node).len()
            ),
            Some(Selection::Link(link)) => {
                let name = |node| self.session.view.label(node).unwrap_or("?");
                self.session
                    .view
                    .link(link)
                    .map_or_else(String::new, |(from, to)| {
                        format!(" | {} -> {}", name(from), name(to))
                    })
            }
            None => String::new(),
        };
        self.window.set_title(&format!(
            "Graph viewer | {} nodes, {} connections{selected}{}",
            self.session.view.node_count(),
            self.session.view.link_count(),
            self.notice
                .as_ref()
                .map_or_else(String::new, |notice| format!(" | {notice}")),
        ));
    }

    /// Draws one frame. Returns `false` when a measurement run is over.
    fn render(&mut self) -> anyhow::Result<bool> {
        let started = Instant::now();
        if let Some(flight) = self.flight.as_mut() {
            self.camera = flight.advance(started.duration_since(self.last_tick).as_secs_f32());
            if flight.is_finished() {
                self.flight = None;
            }
        }
        self.last_tick = started;
        let surface_texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.renderer
                    .configure_surface(&self.surface, &self.configuration);
                return Ok(true);
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                ensure!(
                    self.measurement.is_none(),
                    "The window was hidden during the measurement"
                );
                return Ok(true);
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                anyhow::bail!("The surface reported a validation error")
            }
        };
        // Waiting for the display is not work.
        let working = Instant::now();
        if self
            .measurement
            .as_ref()
            .is_some_and(|measurement| measurement.phase != Phase::Still)
        {
            // The worst kind of frame: the view turns and a node is dragged.
            let frame = self.measurement.as_ref().map_or(0, |m| m.frame);
            let node = nth(frame / 40, self.session.view.node_count());
            self.camera.orbit(0.004, 0.0);
            self.session
                .move_node(&mut self.renderer, node, [0.01, 0.0, 0.0])?;
        }
        self.window.pre_present_notify();
        let (width, height) = self.size();
        let text = self
            .session
            .text(&self.camera, width, height, display_scale(&self.window));
        self.renderer.render_surface_texture_with_overlay(
            surface_texture,
            &self.camera,
            self.configuration.width,
            self.configuration.height,
            &text.overlay(),
        )?;
        let work = working.elapsed();

        let Some(measurement) = self.measurement.as_mut() else {
            self.update_title();
            return Ok(true);
        };
        let now = Instant::now();
        if measurement.frame >= WARMUP_FRAMES
            && let Some(previous) = measurement.previous
        {
            measurement.intervals.push(now.duration_since(previous));
            measurement.work.push(work);
        }
        measurement.previous = Some(now);
        measurement.frame += 1;
        if measurement.frame < WARMUP_FRAMES + MEASURED_FRAMES {
            return Ok(true);
        }
        measurement.report(self.configuration.width, self.configuration.height);
        let next = match measurement.phase {
            Phase::Still => Phase::Busy,
            Phase::Busy => Phase::Free,
            Phase::Free => return Ok(false),
        };
        *measurement = Measurement::new(next);
        if next == Phase::Free {
            self.configuration.present_mode = wgpu::PresentMode::AutoNoVsync;
            self.renderer
                .configure_surface(&self.surface, &self.configuration);
        }
        Ok(true)
    }

    fn event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) -> anyhow::Result<()> {
        let interactive = self.measurement.is_none();
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                self.configuration.width = size.width;
                self.configuration.height = size.height;
                self.renderer
                    .configure_surface(&self.surface, &self.configuration);
                self.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                if !self.render()? {
                    event_loop.exit();
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if interactive && event.state == ElementState::Pressed =>
            {
                self.key(&event.logical_key, event.text.as_deref())?;
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::CursorMoved { position, .. } if interactive => {
                self.pointer_moved(position)?;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if interactive => self.left_button(state)?,
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } if interactive => self.right_button(state)?,
            WindowEvent::MouseWheel { delta, .. } if interactive => {
                self.session.menu = None;
                let scroll = match delta {
                    MouseScrollDelta::LineDelta(_, vertical) => vertical,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
                };
                if self.over_panel() {
                    self.scroll_panel(-scroll * SCROLL_LINES);
                } else {
                    self.flight = None;
                    self.camera.zoom_by(1.15_f32.powf(scroll));
                }
                self.window.request_redraw();
            }
            _ => {}
        }
        Ok(())
    }
}

struct App {
    path: PathBuf,
    measure: bool,
    viewer: Option<Viewer>,
    failure: Option<anyhow::Error>,
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        self.failure = Some(error);
        event_loop.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.viewer.is_some() {
            return;
        }
        match Viewer::new(event_loop, &self.path, self.measure) {
            Ok(viewer) => {
                viewer.window.request_redraw();
                self.viewer = Some(viewer);
            }
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(viewer) = self.viewer.as_mut()
            && let Err(error) = viewer.event(event_loop, event)
        {
            self.fail(event_loop, error);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let animating = self
            .viewer
            .as_ref()
            .is_some_and(|viewer| viewer.flight.is_some() || viewer.measurement.is_some());
        if animating && let Some(viewer) = &self.viewer {
            viewer.window.request_redraw();
        }
        event_loop.set_control_flow(if animating {
            ControlFlow::Poll
        } else {
            ControlFlow::Wait
        });
    }
}

fn parse_arguments(arguments: &[String]) -> anyhow::Result<(PathBuf, bool)> {
    match arguments {
        [path] if !path.starts_with("--") => Ok((path.into(), false)),
        [path, flag] if !path.starts_with("--") && flag == "--measure" => Ok((path.into(), true)),
        _ => anyhow::bail!("Usage: graph_viewer <schema.json | name.flow.json> [--measure]"),
    }
}

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (path, measure) = parse_arguments(&arguments)?;
    if measure {
        measure_offscreen(&path)?;
    }
    let event_loop = EventLoop::new().context("Could not create the event loop")?;
    let mut app = App {
        path,
        measure,
        viewer: None,
        failure: None,
    };
    event_loop
        .run_app(&mut app)
        .context("The event loop failed")?;
    app.failure.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/workflows/Order_Processing.flow.json");
        Session::load(&path).expect("example workflow")
    }

    #[test]
    fn the_fitted_camera_sees_every_box() {
        let session = session();
        let camera = session.fitted(Camera::isometric(), 800.0, 600.0);
        for corner in session.view.corners() {
            let [x, y] = camera.project_point(corner, 800.0, 600.0);
            assert!((0.0..=800.0).contains(&x) && (0.0..=600.0).contains(&y));
        }
    }

    #[test]
    fn only_the_selected_node_s_connections_are_marked() {
        let session = session();
        let (from, _) = session.view.link(0).expect("a connection");
        let selection = Some(Selection::Node(from));
        for link in 0..session.view.link_count() {
            let marked = Session::color(&session.view, selection, link) == MARKED_COLOR;
            assert_eq!(marked, session.view.links_of(from).contains(&link));
        }
    }

    #[test]
    fn focusing_zooms_in_and_keeps_the_node_clear_of_the_panel() {
        let mut session = session();
        let (width, height) = (1280.0, 800.0);
        let whole = session.fitted(Camera::isometric(), width, height);
        assert!(session.focus(whole, width, height, 1).is_none());
        let node = (0..session.view.node_count())
            .find(|&node| !session.view.is_container(node))
            .expect("an action");
        session.set_selection(Some(Selection::Node(node)));
        let goal = session.focus(whole, width, height, 1).expect("selected");
        assert!(goal.zoom > whole.zoom * 2.0, "{} {}", goal.zoom, whole.zoom);
        let text = session.text(&goal, width, height, 1);
        assert!(!text.panel.is_empty() && !text.labels.is_empty());
        let [left, ..] = text.overlay().panel_bounds(1280, 800).expect("panel");
        let centre = session.view.transform(node).expect("node").translation;
        let [x, y] = goal.project_point(centre, width, height);
        assert!(
            (x - left / 2.0).abs() < 12.0 && (y - height / 2.0).abs() < 1.0,
            "{x} {y}"
        );
    }

    #[test]
    fn the_search_panel_replaces_the_inspector_while_open() {
        let mut session = session();
        session.set_selection(Some(Selection::Node(0)));
        let camera = Camera::isometric();
        assert_eq!(session.text(&camera, 1280.0, 800.0, 1).panel[0], "NODE");
        session.open_search();
        session.search.type_text(&session.view, "fetch");
        let panel = session.text(&camera, 1280.0, 800.0, 1).panel;
        assert_eq!(panel[0], "SEARCH");
        assert!(
            panel.iter().any(|line| line.starts_with("> Fetch")),
            "{panel:?}"
        );
        session.searching = false;
        assert_eq!(session.text(&camera, 1280.0, 800.0, 1).panel[0], "NODE");
    }

    #[test]
    fn the_inspector_scrolls_and_keeps_its_place_until_something_else_is_chosen() {
        let mut session = session();
        let camera = Camera::isometric();
        // The node with the most to say, in a window too short for it.
        let node = (0..session.view.node_count())
            .max_by_key(|&node| session.view.describe_node(node).len())
            .expect("nodes");
        session.set_selection(Some(Selection::Node(node)));
        let panel = |session: &Session| session.text(&camera, 1280.0, 200.0, 1).panel;
        let top = panel(&session);
        assert!(
            top.last()
                .is_some_and(|line| line.starts_with("-- lines 1-"))
        );
        session.scroll_panel(4, 1280.0, 200.0, 1);
        let lower = panel(&session);
        assert_eq!(lower[0], top[0]);
        assert_ne!(lower[1], top[1]);
        session.set_selection(Some(Selection::Node(node)));
        assert_eq!(panel(&session), lower);
        session.set_selection(None);
        session.set_selection(Some(Selection::Node(node)));
        assert_eq!(panel(&session), top);
    }

    #[test]
    fn the_map_sits_in_the_corner_marks_the_selection_and_can_be_hidden() {
        let mut session = session();
        let camera = session.fitted(Camera::isometric(), 1280.0, 800.0);
        let map = session.map(1280.0, 800.0, 1).expect("a map");
        assert_eq!(map.area(), [12.0, 598.0, 252.0, 788.0]);
        let plain = session.map_shapes(&camera, 1280.0, 800.0, 1).len();
        session.set_selection(Some(Selection::Node(0)));
        assert_eq!(
            session.map_shapes(&camera, 1280.0, 800.0, 1).len(),
            plain + 1
        );
        let text = session.text(&camera, 1280.0, 800.0, 1);
        for label in &text.labels {
            assert!(!map.contains(label.position), "{label:?}");
        }
        session.show_map = false;
        assert!(session.map_shapes(&camera, 1280.0, 800.0, 1).is_empty());
        session.show_map = true;
        assert!(session.map(100.0, 100.0, 1).is_none(), "too small a window");
    }

    #[test]
    fn the_menu_is_drawn_where_asked_and_focusing_keeps_the_zoom() {
        let mut session = session();
        let (width, height) = (1280.0, 800.0);
        let camera = session.fitted(Camera::isometric(), width, height);
        session.open_menu(None, [40.0, 50.0]);
        let text = session.text(&camera, width, height, 1);
        let popup = text.overlay().popup.expect("a menu");
        assert_eq!((popup.position, popup.highlighted), ([40.0, 50.0], Some(0)));
        assert_eq!(popup.rows[0], "Fit all");
        session.open_menu(Some(session.view.node_count()), [0.0, 0.0]);
        assert!(session.menu.is_none(), "nothing to offer");

        session.set_selection(Some(Selection::Node(0)));
        let goal = session.centred(camera, width, height, 1).expect("selected");
        assert_eq!(goal.zoom, camera.zoom);
        let at = session.view.transform(0).expect("node").translation;
        let [_, y] = goal.project_point(at, width, height);
        assert!((y - height / 2.0).abs() < 1.0, "{y}");
    }

    #[test]
    fn arguments_name_a_file_and_optionally_measure() {
        let parse = |list: &[&str]| {
            parse_arguments(&list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(parse(&["a.json"]).expect("file"), ("a.json".into(), false));
        assert!(parse(&["a.json", "--measure"]).expect("measure").1);
        assert!(parse(&[]).is_err() && parse(&["--measure"]).is_err());
    }
}
