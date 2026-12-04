// SPDX-License-Identifier: GPL-3.0-or-later
//! A trial of the WGPU graph rendering inside a GPUI window: the scene is
//! drawn offscreen, read back to the CPU and shown as a GPUI image, with
//! GPUI's own text for the names and the inspector.
//!
//! ```text
//! cargo run --release -p forge-reality-engine-demo --bin forge-reality-graph-gpui -- <file> [--measure] [--maximized]
//! ```
//!
//! A `*.flow.json` file is a workflow (with the layout file beside it, if
//! any), anything else a schema. `--measure` turns the view on every frame,
//! prints what each step costs and quits.

#[path = "gpu_frames.rs"]
mod gpu_frames;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, ensure};
use forge_reality_engine::{
    Camera, ConnectionBatch, GraphView, Projection, SchemaScene, WorkflowScene, glam::Vec3,
    parse_schema, parse_workflow, parse_workflow_layout,
};
use forge_reality_renderer_wgpu::{FrameTarget, GpuMeshRenderer};
use gpu_frames::Frames;
use gpui::{
    App, AppContext as _, Bounds, Context, ImageSource, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Render, RenderImage, ScrollDelta, ScrollEvent, Window,
    WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, rgba, size,
};
use gpui_platform::application;
use image::{Frame, RgbaImage};

const MARKED_COLOR: u32 = 0xffc71f;
/// Connection width in logical pixels.
const LINE_WIDTH: f32 = 2.0;
/// Roughly a character and a line of the label font, in logical pixels.
const LABEL_FONT: [f32; 2] = [7.0, 16.0];
const MAX_LABELS: usize = 150;
const PANEL_WIDTH: f32 = 380.0;
const CLICK_SLOP: f32 = 4.0;
const WARMUP_FRAMES: usize = 30;
const MEASURED_FRAMES: usize = 240;

fn load(path: &Path) -> anyhow::Result<GraphView> {
    let read = |path: &Path| {
        std::fs::read_to_string(path).with_context(|| format!("Could not read {}", path.display()))
    };
    let text = read(path)?;
    let view = match path.to_string_lossy().strip_suffix(".flow.json") {
        Some(stem) => {
            let layout_path = PathBuf::from(format!("{stem}.flow.layout.json"));
            let layout = layout_path
                .exists()
                .then(|| anyhow::Ok(parse_workflow_layout(&read(&layout_path)?)?))
                .transpose()?;
            GraphView::from_workflow(WorkflowScene::new(parse_workflow(&text)?, layout.as_ref()))
        }
        None => GraphView::from_schema(SchemaScene::new(parse_schema(&text)?)),
    };
    ensure!(view.node_count() > 0, "There is nothing to show");
    Ok(view)
}

/// A camera that sees the whole graph.
fn fitted(view: &GraphView, width: f32, height: f32) -> Camera {
    let corners = view.corners();
    let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
    for &corner in &corners {
        low = low.min(corner.into());
        high = high.max(corner.into());
    }
    let mut camera = Camera {
        projection: Projection::for_scene((high - low).length() / 2.0),
        ..Camera::isometric()
    };
    camera.fit_to_points(&corners, width, height, 0.08);
    camera
}

fn color(view: &GraphView, selected: Option<usize>, link: usize) -> u32 {
    let touches = |node| {
        view.link(link)
            .is_some_and(|(from, to)| from == node || to == node)
    };
    if selected.is_some_and(touches) {
        MARKED_COLOR
    } else {
        view.link_color(link)
    }
}

/// What a frame is asked to show.
#[derive(Clone, Copy, PartialEq)]
struct Request {
    camera: Camera,
    /// Physical pixels.
    size: [u32; 2],
    scale: f32,
    selected: Option<usize>,
}

/// The renderer and what it holds between frames. It moves to a background
/// thread for each frame and back.
struct Gpu {
    renderer: GpuMeshRenderer,
    target: Option<FrameTarget>,
    batch: ConnectionBatch,
    selected: Option<usize>,
}

impl Gpu {
    async fn new(view: &GraphView) -> anyhow::Result<Self> {
        let mut renderer = GpuMeshRenderer::new_bgra().await?;
        let transforms: Vec<_> = (0..view.node_count())
            .map(|node| view.transform(node).context("Node has no transform"))
            .collect::<anyhow::Result<_>>()?;
        let meshes: Vec<_> = transforms
            .iter()
            .enumerate()
            .map(|(node, transform)| Ok((view.mesh(node).context("Node has no box")?, transform)))
            .collect::<anyhow::Result<_>>()?;
        renderer.set_scene(&meshes)?;
        renderer.set_edges_visible(true);
        renderer.set_smoothing(true);
        let batch = view
            .batch(|link| view.link_color(link))
            .context("A connection has a non-finite position")?;
        renderer.set_connections(&batch)?;
        Ok(Self {
            renderer,
            target: None,
            batch,
            selected: None,
        })
    }

    fn render(&mut self, view: &GraphView, request: Request) -> anyhow::Result<Vec<u8>> {
        if request.selected != self.selected {
            let links: Vec<usize> = [self.selected, request.selected]
                .into_iter()
                .flatten()
                .flat_map(|node| view.links_of(node).iter().copied())
                .collect();
            self.selected = request.selected;
            let selected = self.selected;
            view.refresh(&mut self.batch, &links, |link| color(view, selected, link));
            self.renderer.update_connections(&self.batch, &links)?;
            self.renderer.set_selected_object(selected)?;
            let strength = if selected.is_some() { 0.25 } else { 1.0 };
            self.renderer
                .set_connection_fade(strength, Some(MARKED_COLOR));
        }
        self.renderer
            .set_connection_width(LINE_WIDTH * request.scale);
        let [width, height] = request.size;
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
            .render_scene_into(&request.camera, target)?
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

struct Host {
    view: Arc<GraphView>,
    /// `None` while a frame is being rendered.
    gpu: Option<Gpu>,
    frames: Frames,
    shown: Option<Request>,
    camera: Option<Camera>,
    selected: Option<usize>,
    pointer: [f32; 2],
    pressed: Option<[f32; 2]>,
    dragged: bool,
    status: String,
    measurement: Option<Measurement>,
}

impl Host {
    fn new(view: GraphView, measure: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let view = Arc::new(view);
        let scene = view.clone();
        cx.spawn_in(window, async move |this, cx| {
            let gpu = cx
                .background_spawn(async move { Gpu::new(&scene).await })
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
        Self {
            view,
            gpu: None,
            frames: Frames::default(),
            shown: None,
            camera: None,
            selected: None,
            pointer: [0.0; 2],
            pressed: None,
            dragged: false,
            status: "Starting the renderer...".to_owned(),
            measurement: measure.then(Measurement::default),
        }
    }

    /// What the window should be showing now.
    fn wanted(&mut self, window: &Window) -> Option<Request> {
        let viewport = window.viewport_size();
        let scale = window.scale_factor();
        let size = [
            (viewport.width.as_f32() * scale).round() as u32,
            (viewport.height.as_f32() * scale).round() as u32,
        ];
        if size[0] == 0 || size[1] == 0 {
            return None;
        }
        let camera = *self
            .camera
            .get_or_insert_with(|| fitted(&self.view, size[0] as f32, size[1] as f32));
        Some(Request {
            camera,
            size,
            scale,
            selected: self.selected,
        })
    }

    /// Starts rendering if the picture is out of date and nothing is being
    /// rendered already.
    fn request_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(request) = self.wanted(window) else {
            return;
        };
        if self.shown == Some(request) {
            return;
        }
        let Some(mut gpu) = self.gpu.take() else {
            return;
        };
        let view = self.view.clone();
        cx.spawn_in(window, async move |this, cx| {
            let started = Instant::now();
            let (gpu, frame) = cx
                .background_spawn(async move {
                    let frame = gpu
                        .render(&view, request)
                        .and_then(|pixels| to_image(pixels, request.size));
                    (gpu, frame)
                })
                .await;
            let rendered = started.elapsed();
            this.update_in(cx, |host, window, cx| {
                host.gpu = Some(gpu);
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
        let Some(measurement) = self.measurement.as_mut() else {
            return;
        };
        let now = Instant::now();
        if measurement.frames >= WARMUP_FRAMES
            && let Some(previous) = measurement.previous
        {
            measurement.intervals.push(now.duration_since(previous));
            measurement.renders.push(rendered);
        }
        measurement.previous = Some(now);
        measurement.frames += 1;
        if measurement.intervals.len() >= MEASURED_FRAMES {
            let count = measurement.intervals.len();
            let mean = measurement.intervals.iter().sum::<Duration>() / count as u32;
            println!(
                "{} nodes in GPUI at {}x{}: frame interval mean {:.2} ms, median {:.2} ms, p99 {:.2} ms | render and read back median {:.2} ms, p99 {:.2} ms",
                self.view.node_count(),
                size[0],
                size[1],
                mean.as_secs_f64() * 1000.0,
                percentile(&mut measurement.intervals, 0.5),
                percentile(&mut measurement.intervals, 0.99),
                percentile(&mut measurement.renders, 0.5),
                percentile(&mut measurement.renders, 0.99),
            );
            cx.quit();
            return;
        }
        if let Some(camera) = self.camera.as_mut() {
            camera.orbit(0.004, 0.0);
        }
        self.request_frame(window, cx);
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {
        self.pointer = [event.position.x.as_f32(), event.position.y.as_f32()];
        self.pressed = Some(self.pointer);
        self.dragged = false;
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.pointer;
        self.pointer = [event.position.x.as_f32(), event.position.y.as_f32()];
        let Some(origin) = self.pressed else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.pressed = None;
            return;
        }
        self.dragged |=
            (self.pointer[0] - origin[0]).hypot(self.pointer[1] - origin[1]) > CLICK_SLOP;
        if self.dragged
            && let Some(camera) = self.camera.as_mut()
        {
            camera.orbit(
                (self.pointer[0] - previous[0]) * 0.01,
                (self.pointer[1] - previous[1]) * 0.01,
            );
            self.request_frame(window, cx);
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.pressed.take().is_some()
            && !self.dragged
            && let Some(request) = self.wanted(window)
        {
            let pixel = self.pointer.map(|value| value * request.scale);
            let [width, height] = request.size.map(|value| value as f32);
            self.selected = self.view.pick_node(&request.camera, pixel, width, height);
            self.request_frame(window, cx);
            cx.notify();
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let notches = match event.delta {
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => pixels.y.as_f32() / 40.0,
        };
        if let Some(camera) = self.camera.as_mut() {
            camera.zoom_by(1.15_f32.powf(notches));
            self.request_frame(window, cx);
        }
    }
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The first frame, and a new one after the window is resized.
        self.request_frame(window, cx);
        let mut root = div()
            .size_full()
            .relative()
            .bg(rgb(0x07111f))
            .text_color(rgb(0xf2f6ff))
            .text_size(px(12.0))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll));
        if let (Some(frame), Some(shown)) = (self.frames.current(), self.shown) {
            let [width, height] = shown.size.map(|value| value as f32 / shown.scale);
            root = root.child(
                img(ImageSource::Render(frame))
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(width))
                    .h(px(height)),
            );
            // Names are GPUI text over the picture, sharp at any distance.
            let font = LABEL_FONT.map(|value| value * shown.scale);
            let labels = self.view.labels(
                &shown.camera,
                shown.size[0] as f32,
                shown.size[1] as f32,
                font,
                MAX_LABELS,
            );
            root = root.children(labels.into_iter().map(|label| {
                div()
                    .absolute()
                    .left(px(label.position[0] / shown.scale))
                    .top(px(label.position[1] / shown.scale))
                    .whitespace_nowrap()
                    .child(label.text)
            }));
        }
        if let Some(node) = self.selected {
            root = root.child(
                div()
                    .id("inspector")
                    .absolute()
                    .top(px(12.0))
                    .right(px(12.0))
                    .w(px(PANEL_WIDTH))
                    .max_h(px(520.0))
                    .overflow_y_scroll()
                    .p_3()
                    .rounded_md()
                    .bg(rgba(0x0b121df2))
                    // Wheel and clicks here are not for the scene.
                    .occlude()
                    .children(
                        self.view
                            .describe_node(node)
                            .into_iter()
                            .map(|line| div().min_h(px(16.0)).child(line)),
                    ),
            );
        }
        if !self.status.is_empty() {
            root = root.child(div().absolute().left_3().top_3().child(self.status.clone()));
        }
        root
    }
}

#[derive(Debug, PartialEq)]
struct Arguments {
    path: PathBuf,
    measure: bool,
    maximized: bool,
}

fn parse_arguments(arguments: &[String]) -> anyhow::Result<Arguments> {
    let mut parsed = Arguments {
        path: PathBuf::new(),
        measure: false,
        maximized: false,
    };
    let mut paths = 0;
    for argument in arguments {
        match argument.as_str() {
            "--measure" => parsed.measure = true,
            "--maximized" => parsed.maximized = true,
            flag if flag.starts_with("--") => anyhow::bail!("Unknown option {flag}"),
            path => {
                parsed.path = path.into();
                paths += 1;
            }
        }
    }
    ensure!(
        paths == 1,
        "Usage: forge-reality-graph-gpui <schema.json | name.flow.json> [--measure] [--maximized]"
    );
    Ok(parsed)
}

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let Arguments {
        path,
        measure,
        maximized,
    } = parse_arguments(&arguments)?;
    let view = load(&path)?;
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(if maximized {
                    WindowBounds::Maximized(bounds)
                } else {
                    WindowBounds::Windowed(bounds)
                }),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Host::new(view, measure, window, cx)),
        );
        if let Err(error) = opened {
            eprintln!("Could not open the window: {error:#}");
            cx.quit();
        }
        cx.activate(true);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> GraphView {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../workflows/Order_Processing.flow.json");
        load(&path).expect("example workflow")
    }

    #[test]
    fn arguments_name_one_file_and_options() {
        let parse = |list: &[&str]| {
            parse_arguments(&list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
        };
        let both = parse(&["a.json", "--maximized", "--measure"]).expect("options");
        assert!(both.measure && both.maximized && both.path == Path::new("a.json"));
        assert!(!parse(&["a.json"]).expect("file").measure);
        assert!(parse(&[]).is_err() && parse(&["a", "b"]).is_err());
        assert!(parse(&["a", "--nonsense"]).is_err());
    }

    #[test]
    fn only_the_selected_node_s_connections_are_marked() {
        let view = example();
        let (from, _) = view.link(0).expect("a connection");
        for link in 0..view.link_count() {
            let marked = color(&view, Some(from), link) == MARKED_COLOR;
            assert_eq!(marked, view.links_of(from).contains(&link));
            assert_ne!(color(&view, None, link), MARKED_COLOR);
        }
    }

    #[test]
    fn the_fitted_camera_sees_every_box() {
        let view = example();
        let camera = fitted(&view, 800.0, 600.0);
        for corner in view.corners() {
            let [x, y] = camera.project_point(corner, 800.0, 600.0);
            assert!((0.0..=800.0).contains(&x) && (0.0..=600.0).contains(&y));
        }
    }

    #[test]
    fn a_frame_of_the_wrong_size_is_refused() {
        assert!(to_image(vec![0; 16], [2, 2]).is_ok());
        assert!(to_image(vec![0; 12], [2, 2]).is_err());
    }
}
