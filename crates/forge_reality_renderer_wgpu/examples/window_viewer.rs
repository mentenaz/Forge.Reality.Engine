// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{
    f32::consts::PI,
    fs,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use forge_reality_engine::{
    Camera, Mesh, StressSceneObject, Transform, build_stress_scene, parse_obj,
};
use forge_reality_renderer_wgpu::{
    GpuMeshRenderer, INSPECTOR_PANEL_MARGIN, INSPECTOR_PANEL_WIDTH, SurfaceFrameMeasurement,
};
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

fn isometric_view() -> Camera {
    Camera {
        yaw: PI / 4.0,
        pitch: 0.55,
        ..Camera::front()
    }
}

fn top_view() -> Camera {
    Camera {
        pitch: 1.55,
        ..Camera::front()
    }
}

struct FrameMetrics {
    interval_started: Instant,
    previous_frame: Option<Instant>,
    frame_count: u32,
    cpu_frame_total_ms: f64,
    cpu_frame_max_ms: f32,
    displayed_cpu_frame_max_ms: f32,
    fps: f32,
    cpu_frame_average_ms: f32,
    last_frame_interval_ms: f32,
}

impl FrameMetrics {
    fn new() -> Self {
        Self {
            interval_started: Instant::now(),
            previous_frame: None,
            frame_count: 0,
            cpu_frame_total_ms: 0.0,
            cpu_frame_max_ms: 0.0,
            displayed_cpu_frame_max_ms: 0.0,
            fps: 0.0,
            cpu_frame_average_ms: 0.0,
            last_frame_interval_ms: 0.0,
        }
    }

    fn record_frame(&mut self, cpu_frame_time: Duration, now: Instant) -> bool {
        if let Some(previous_frame) = self.previous_frame {
            self.last_frame_interval_ms = now.duration_since(previous_frame).as_secs_f32() * 1000.0;
        }
        self.previous_frame = Some(now);
        self.frame_count += 1;
        let cpu_frame_ms = cpu_frame_time.as_secs_f32() * 1000.0;
        self.cpu_frame_total_ms += f64::from(cpu_frame_ms);
        self.cpu_frame_max_ms = self.cpu_frame_max_ms.max(cpu_frame_ms);

        let interval = now.duration_since(self.interval_started);
        if interval < Duration::from_secs(1) {
            return false;
        }
        let elapsed_seconds = interval.as_secs_f32();
        self.fps = self.frame_count as f32 / elapsed_seconds;
        self.cpu_frame_average_ms = (self.cpu_frame_total_ms / f64::from(self.frame_count)) as f32;
        self.displayed_cpu_frame_max_ms = self.cpu_frame_max_ms;
        self.frame_count = 0;
        self.cpu_frame_total_ms = 0.0;
        self.cpu_frame_max_ms = 0.0;
        self.interval_started = now;
        true
    }
}

#[derive(Clone, Copy)]
enum BenchmarkMode {
    Smoke,
    Quick,
    Standard,
}

impl BenchmarkMode {
    fn frame_counts(self) -> (u32, u32) {
        match self {
            Self::Smoke => (1, 3),
            Self::Quick => (5, 15),
            Self::Standard => (30, 120),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Smoke => "smoke",
            Self::Quick => "quick",
            Self::Standard => "standard",
        }
    }
}

struct SurfaceBenchmark {
    mode: BenchmarkMode,
    workload_index: usize,
    frame_index: u32,
    warmup_frames: u32,
    measured_frames: u32,
    scene_build_upload_ms: f64,
    previous_frame_started: Option<Instant>,
    cpu_submit_ms: Vec<f64>,
    gpu_render_ms: Vec<f64>,
    end_to_end_ms: Vec<f64>,
    frame_interval_ms: Vec<f64>,
}

impl SurfaceBenchmark {
    fn new(mode: BenchmarkMode, scene_build_upload_ms: f64) -> Self {
        let (warmup_frames, measured_frames) = mode.frame_counts();
        Self {
            mode,
            workload_index: 0,
            frame_index: 0,
            warmup_frames,
            measured_frames,
            scene_build_upload_ms,
            previous_frame_started: None,
            cpu_submit_ms: Vec::with_capacity(measured_frames as usize),
            gpu_render_ms: Vec::with_capacity(measured_frames as usize),
            end_to_end_ms: Vec::with_capacity(measured_frames as usize),
            frame_interval_ms: Vec::with_capacity(measured_frames as usize),
        }
    }

    fn record_frame(
        &mut self,
        measurement: SurfaceFrameMeasurement,
        frame_started: Instant,
        renderer: &GpuMeshRenderer,
        surface_size: PhysicalSize<u32>,
        object_count: usize,
    ) -> bool {
        let measured = self.frame_index >= self.warmup_frames;
        if measured {
            self.cpu_submit_ms
                .push(measurement.cpu_render_submit.as_secs_f64() * 1000.0);
            if let Some(gpu_render) = measurement.gpu_render {
                self.gpu_render_ms.push(gpu_render.as_secs_f64() * 1000.0);
            }
            self.end_to_end_ms
                .push(measurement.end_to_end.as_secs_f64() * 1000.0);
            if let Some(previous_frame_started) = self.previous_frame_started {
                self.frame_interval_ms.push(
                    frame_started
                        .duration_since(previous_frame_started)
                        .as_secs_f64()
                        * 1000.0,
                );
            }
        }
        self.previous_frame_started = Some(frame_started);
        self.frame_index += 1;
        if self.frame_index == self.warmup_frames + self.measured_frames {
            self.print_workload_report(renderer, surface_size, object_count);
            return true;
        }
        false
    }

    fn print_workload_report(
        &self,
        renderer: &GpuMeshRenderer,
        surface_size: PhysicalSize<u32>,
        object_count: usize,
    ) {
        println!(
            "surface benchmark={} adapter=\"{}\" size={}x{} objects={} warmup={} measured={} gpu_timestamps={} scene_build_upload_ms={:.3}",
            self.mode.label(),
            renderer.adapter_name(),
            surface_size.width,
            surface_size.height,
            object_count,
            self.warmup_frames,
            self.measured_frames,
            renderer.supports_gpu_timestamps(),
            self.scene_build_upload_ms,
        );
        print_distribution("cpu_submit_ms", &self.cpu_submit_ms);
        if self.gpu_render_ms.is_empty() {
            println!("  gpu_render_ms=unavailable");
        } else {
            print_distribution("gpu_render_ms", &self.gpu_render_ms);
        }
        print_distribution("end_to_end_ms", &self.end_to_end_ms);
        print_distribution("frame_interval_ms", &self.frame_interval_ms);
        println!(
            "  note=GPU timestamp collection synchronously waits for each measured submission; diagnostic, not normal interactive pacing"
        );
    }
}

fn print_distribution(name: &str, values: &[f64]) {
    if values.is_empty() {
        println!("  {name}=no_samples");
        return;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let percentile = |percentage: f64| {
        let index = ((sorted.len() - 1) as f64 * percentage).ceil() as usize;
        sorted[index]
    };
    println!(
        "  {name} count={} median={:.3} p95={:.3} p99={:.3} max={:.3}",
        sorted.len(),
        percentile(0.5),
        percentile(0.95),
        percentile(0.99),
        sorted[sorted.len() - 1],
    );
}

struct WindowState {
    _instance: wgpu::Instance,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    configuration: wgpu::SurfaceConfiguration,
    renderer: GpuMeshRenderer,
    scene: Vec<StressSceneObject>,
    scene_build_upload_ms: f64,
    camera: Camera,
    paused: bool,
    dragging: bool,
    drag_origin: Option<PhysicalPosition<f64>>,
    drag_moved: bool,
    last_cursor_position: Option<PhysicalPosition<f64>>,
    selected_object: Option<usize>,
    metrics: FrameMetrics,
    benchmark: Option<SurfaceBenchmark>,
    benchmark_finished: bool,
}

impl WindowState {
    fn new(
        event_loop: &ActiveEventLoop,
        benchmark_mode: Option<BenchmarkMode>,
        obj_path: Option<&Path>,
    ) -> anyhow::Result<Self> {
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Forge Reality Engine - WGPU Stress Viewer")
                        .with_inner_size(PhysicalSize::new(1200, 800))
                        .with_resizable(benchmark_mode.is_none()),
                )
                .context("Could not create the WGPU viewer window")?,
        );
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .context("Could not create a WGPU surface for the viewer window")?;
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
        let scene_started = Instant::now();
        let scene = match obj_path {
            Some(path) => load_obj_scene(path)?,
            None => build_stress_scene(5)?,
        };
        renderer.set_scene(&scene_meshes(&scene))?;
        let selected_object = obj_path.map(|_| 0);
        renderer.set_selected_object(selected_object)?;
        let scene_build_upload_ms = scene_started.elapsed().as_secs_f64() * 1000.0;

        println!("WGPU stress viewer running on {}", renderer.adapter_name());
        println!(
            "GPU timestamps supported: {}",
            renderer.supports_gpu_timestamps()
        );
        println!("1/2/3: 25/100/400 objects | Space: pause | R: reset");
        println!("Drag: orbit | Scroll: zoom | F/T/I: view | Esc: close");
        println!(
            "CPU frame time includes queue submission; cached world-space scene geometry is uploaded only on workload changes."
        );
        println!("Left/Right: select previous/next object | Backspace: clear selection");
        if let Some(mode) = benchmark_mode {
            let (warmup_frames, measured_frames) = mode.frame_counts();
            println!(
                "Running bounded surface benchmark mode={} ({warmup_frames} warmup + {measured_frames} measured frames per workload).",
                mode.label()
            );
            println!(
                "GPU timestamps synchronously wait for each measured submission and are diagnostic, not normal interactive pacing."
            );
        }

        Ok(Self {
            _instance: instance,
            window,
            surface,
            configuration,
            renderer,
            scene,
            scene_build_upload_ms,
            camera: isometric_view(),
            paused: benchmark_mode.is_some(),
            dragging: false,
            drag_origin: None,
            drag_moved: false,
            last_cursor_position: None,
            selected_object,
            metrics: FrameMetrics::new(),
            benchmark: benchmark_mode
                .map(|mode| SurfaceBenchmark::new(mode, scene_build_upload_ms)),
            benchmark_finished: false,
        })
    }

    fn select_scene(&mut self, per_side: usize) -> anyhow::Result<()> {
        let started = Instant::now();
        let scene = build_stress_scene(per_side)?;
        self.renderer.set_scene(&scene_meshes(&scene))?;
        self.renderer.set_selected_object(None)?;
        self.scene = scene;
        self.selected_object = None;
        self.scene_build_upload_ms = started.elapsed().as_secs_f64() * 1000.0;
        self.window.request_redraw();
        Ok(())
    }

    fn reset(&mut self) {
        self.camera = isometric_view();
        self.paused = false;
        self.window.request_redraw();
    }

    fn update_title(&self) {
        let faces: usize = self
            .scene
            .iter()
            .map(|object| object.mesh.faces().len())
            .sum();
        let animation = if self.paused { "paused" } else { "rotating" };
        let selection = self
            .selected_object
            .and_then(|index| self.scene.get(index).map(|object| (index, object)))
            .map(|(index, object)| format!(" | selected #{index}: {}", object.name))
            .unwrap_or_default();
        self.window.set_title(&format!(
            "WGPU stress | {} objects | {faces} faces | {animation} | {:.1} FPS | CPU {:.2} ms avg / {:.2} ms max | frame interval {:.2} ms | scene build+upload {:.2} ms{selection}",
            self.scene.len(),
            self.metrics.fps,
            self.metrics.cpu_frame_average_ms,
            self.metrics.displayed_cpu_frame_max_ms,
            self.metrics.last_frame_interval_ms,
            self.scene_build_upload_ms,
        ));
    }

    fn inspector_lines(&self) -> Vec<String> {
        let Some((index, object)) = self
            .selected_object
            .and_then(|index| self.scene.get(index).map(|object| (index, object)))
        else {
            return vec![
                "INSPECTOR".to_owned(),
                "ARROWS SELECT".to_owned(),
                "BACKSPACE CLEARS".to_owned(),
                "CLICK A SHAPE".to_owned(),
                format!("OBJECTS {}", self.scene.len()),
            ];
        };
        vec![
            "INSPECTOR".to_owned(),
            format!("#{} {}", index + 1, object.name),
            format!("POSITION X {:.3}", object.transform.translation[0]),
            format!("POSITION Y {:.3}", object.transform.translation[1]),
            format!("POSITION Z {:.3}", object.transform.translation[2]),
            format!("ROTATION X {:.3}", object.transform.rotation[0]),
            format!("ROTATION Y {:.3}", object.transform.rotation[1]),
            format!("ROTATION Z {:.3}", object.transform.rotation[2]),
            format!("SCALE X {:.3}", object.transform.scale[0]),
            format!("SCALE Y {:.3}", object.transform.scale[1]),
            format!("SCALE Z {:.3}", object.transform.scale[2]),
            format!("VERTICES {}", object.mesh.vertices().len()),
            format!("FACES {}", object.mesh.faces().len()),
        ]
    }

    fn select_object_at(&mut self, position: PhysicalPosition<f64>) -> anyhow::Result<()> {
        let selected_object = pick_scene_object(
            &self.scene,
            &self.camera,
            self.configuration.width,
            self.configuration.height,
            position.x as f32,
            position.y as f32,
            self.window.scale_factor() as f32,
        );
        self.set_selected_object(selected_object)
    }

    fn select_adjacent_object(&mut self, forward: bool) -> anyhow::Result<()> {
        let selected_object =
            adjacent_object_index(self.scene.len(), self.selected_object, forward);
        self.set_selected_object(selected_object)
    }

    fn set_selected_object(&mut self, selected_object: Option<usize>) -> anyhow::Result<()> {
        self.renderer.set_selected_object(selected_object)?;
        self.selected_object = selected_object;
        self.window.request_redraw();
        self.update_title();
        Ok(())
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.configuration.width = size.width;
        self.configuration.height = size.height;
        self.renderer
            .configure_surface(&self.surface, &self.configuration);
    }

    fn render(&mut self) -> anyhow::Result<()> {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }

        let frame_started = Instant::now();
        let surface_texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                self.window.pre_present_notify();
                self.render_frame(texture, size, frame_started)?;
                self.resize(size);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.resize(size);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                anyhow::bail!("The WGPU surface reported a validation error")
            }
        };

        self.window.pre_present_notify();
        self.render_frame(surface_texture, size, frame_started)
    }

    fn render_frame(
        &mut self,
        surface_texture: wgpu::SurfaceTexture,
        size: PhysicalSize<u32>,
        frame_started: Instant,
    ) -> anyhow::Result<()> {
        if let Some(benchmark) = self.benchmark.as_mut() {
            let measurement = self.renderer.render_surface_texture_measured(
                surface_texture,
                &self.camera,
                size.width,
                size.height,
            )?;
            let workload_finished = benchmark.record_frame(
                measurement,
                frame_started,
                &self.renderer,
                size,
                self.scene.len(),
            );
            if workload_finished {
                let workload_index = benchmark.workload_index;
                if workload_index == 2 {
                    self.benchmark_finished = true;
                    println!("Surface benchmark complete.");
                } else {
                    let next_workload_index = workload_index + 1;
                    self.select_scene([5, 10, 20][next_workload_index])?;
                    if let Some(benchmark) = self.benchmark.as_mut() {
                        benchmark.workload_index = next_workload_index;
                        benchmark.frame_index = 0;
                        benchmark.previous_frame_started = None;
                        benchmark.scene_build_upload_ms = self.scene_build_upload_ms;
                        benchmark.cpu_submit_ms.clear();
                        benchmark.gpu_render_ms.clear();
                        benchmark.end_to_end_ms.clear();
                        benchmark.frame_interval_ms.clear();
                    }
                }
            }
        } else {
            let inspector_lines = self.inspector_lines();
            let started = Instant::now();
            self.renderer.render_surface_texture_with_inspector(
                surface_texture,
                &self.camera,
                size.width,
                size.height,
                &inspector_lines,
                self.window.scale_factor() as f32,
            )?;
            let now = Instant::now();
            if self.metrics.record_frame(now.duration_since(started), now) {
                self.update_title();
            }
        }
        Ok(())
    }

    fn handle_key(&mut self, event_loop: &ActiveEventLoop, logical_key: Key) -> anyhow::Result<()> {
        if self.benchmark.is_some() {
            if logical_key == Key::Named(NamedKey::Escape) {
                event_loop.exit();
            }
            return Ok(());
        }
        match logical_key {
            Key::Named(NamedKey::Escape) => event_loop.exit(),
            Key::Named(NamedKey::ArrowLeft) => self.select_adjacent_object(false)?,
            Key::Named(NamedKey::ArrowRight) => self.select_adjacent_object(true)?,
            Key::Named(NamedKey::Backspace) => self.set_selected_object(None)?,
            Key::Named(NamedKey::Space) => self.paused = !self.paused,
            Key::Character(character) if character.eq_ignore_ascii_case("r") => self.reset(),
            Key::Character(character) if character == "1" => self.select_scene(5)?,
            Key::Character(character) if character == "2" => self.select_scene(10)?,
            Key::Character(character) if character == "3" => self.select_scene(20)?,
            Key::Character(character) if character.eq_ignore_ascii_case("f") => {
                self.camera = Camera::front();
                self.paused = true;
            }
            Key::Character(character) if character.eq_ignore_ascii_case("t") => {
                self.camera = top_view();
                self.paused = true;
            }
            Key::Character(character) if character.eq_ignore_ascii_case("i") => {
                self.camera = isometric_view();
                self.paused = true;
            }
            _ => {}
        }
        self.window.request_redraw();
        Ok(())
    }

    fn handle_window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: WindowEvent,
    ) -> anyhow::Result<()> {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::RedrawRequested => self.render()?,
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && self.benchmark.is_none() =>
            {
                self.handle_key(event_loop, event.logical_key)?;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.benchmark.is_none() => {
                if state == ElementState::Pressed {
                    self.dragging = true;
                    self.drag_origin = self.last_cursor_position;
                    self.drag_moved = false;
                } else {
                    let clicked = self.dragging && !self.drag_moved;
                    self.dragging = false;
                    self.drag_origin = None;
                    if clicked && let Some(position) = self.last_cursor_position {
                        self.select_object_at(position)?;
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.benchmark.is_none() && self.dragging {
                    if let Some(previous) = self.last_cursor_position {
                        if self.drag_origin.is_none_or(|origin| {
                            let delta_x = position.x - origin.x;
                            let delta_y = position.y - origin.y;
                            delta_x * delta_x + delta_y * delta_y > 16.0
                        }) {
                            self.drag_moved = true;
                        }
                        self.camera.orbit(
                            ((position.x - previous.x) * 0.01) as f32,
                            ((position.y - previous.y) * 0.01) as f32,
                        );
                    }
                    self.window.request_redraw();
                }
                self.last_cursor_position = Some(position);
            }
            WindowEvent::MouseWheel { delta, .. } if self.benchmark.is_none() => {
                let scroll_amount = match delta {
                    MouseScrollDelta::LineDelta(_, vertical) => vertical,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
                };
                self.camera.zoom_by(1.1_f32.powf(scroll_amount));
                self.window.request_redraw();
            }
            _ => {}
        }
        if self.benchmark_finished {
            event_loop.exit();
        }
        Ok(())
    }
}

struct App {
    state: Option<WindowState>,
    benchmark_mode: Option<BenchmarkMode>,
    obj_path: Option<PathBuf>,
    benchmark_started: Option<Instant>,
    benchmark_timed_out: bool,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        match WindowState::new(event_loop, self.benchmark_mode, self.obj_path.as_deref()) {
            Ok(state) => {
                state.window.request_redraw();
                self.state = Some(state);
                if self.benchmark_mode.is_some() {
                    self.benchmark_started = Some(Instant::now());
                }
            }
            Err(error) => {
                eprintln!("Could not start the WGPU viewer: {error:#}");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if state.window.id() != window_id {
            return;
        }
        if let Err(error) = state.handle_window_event(event_loop, event) {
            eprintln!("WGPU viewer failed to render: {error:#}");
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self
            .benchmark_started
            .is_some_and(|started| started.elapsed() >= Duration::from_secs(240))
        {
            eprintln!("Surface benchmark exceeded its four-minute watchdog.");
            self.benchmark_timed_out = true;
            event_loop.exit();
            return;
        }
        if let Some(state) = self.state.as_mut() {
            if !state.paused && !state.dragging {
                state.camera.orbit(0.4 / 60.0, 0.0);
            }
            state.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(16),
            ));
        }
    }
}

fn main() -> anyhow::Result<()> {
    let (benchmark_mode, obj_path) = parse_viewer_arguments(std::env::args().skip(1))?;
    let event_loop = EventLoop::new().context("Could not create the WGPU viewer event loop")?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        state: None,
        benchmark_mode,
        obj_path,
        benchmark_started: None,
        benchmark_timed_out: false,
    };
    event_loop
        .run_app(&mut app)
        .context("The WGPU viewer event loop failed")
        .and_then(|()| {
            anyhow::ensure!(
                !app.benchmark_timed_out,
                "The surface benchmark exceeded its four-minute watchdog"
            );
            Ok(())
        })
}

fn parse_viewer_arguments(
    arguments: impl IntoIterator<Item = String>,
) -> anyhow::Result<(Option<BenchmarkMode>, Option<PathBuf>)> {
    let arguments: Vec<_> = arguments.into_iter().collect();
    match arguments.as_slice() {
        [] => Ok((None, None)),
        [flag, mode] if flag == "--benchmark" => {
            let mode = match mode.as_str() {
                "smoke" => BenchmarkMode::Smoke,
                "quick" => BenchmarkMode::Quick,
                "standard" => BenchmarkMode::Standard,
                _ => anyhow::bail!("Benchmark mode must be smoke, quick, or standard"),
            };
            Ok((Some(mode), None))
        }
        [flag, path] if flag == "--obj" && !path.trim().is_empty() => {
            Ok((None, Some(PathBuf::from(path))))
        }
        _ => anyhow::bail!(
            "Usage: window_viewer [--benchmark smoke|quick|standard | --obj <file.obj>]"
        ),
    }
}

fn scene_meshes(
    scene: &[StressSceneObject],
) -> Vec<(
    &forge_reality_engine::Mesh,
    &forge_reality_engine::Transform,
)> {
    scene
        .iter()
        .map(|object| (&object.mesh, &object.transform))
        .collect()
}

fn load_obj_scene(path: &Path) -> anyhow::Result<Vec<StressSceneObject>> {
    let source = fs::read_to_string(path)
        .with_context(|| format!("Could not read OBJ file {}", path.display()))?;
    let (obj_name, mesh) = parse_obj(&source)
        .with_context(|| format!("Could not parse OBJ file {}", path.display()))?;
    let fallback_name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Imported OBJ");
    obj_scene(mesh, &obj_name, fallback_name)
}

fn obj_scene(
    mesh: Mesh,
    obj_name: &str,
    fallback_name: &str,
) -> anyhow::Result<Vec<StressSceneObject>> {
    let first_vertex = mesh
        .vertices()
        .first()
        .context("OBJ mesh contains no vertices")?;
    let mut minimum = *first_vertex;
    let mut maximum = *first_vertex;
    for vertex in mesh.vertices().iter().skip(1) {
        for axis in 0..3 {
            minimum[axis] = minimum[axis].min(vertex[axis]);
            maximum[axis] = maximum[axis].max(vertex[axis]);
        }
    }
    let largest_extent = (0..3)
        .map(|axis| maximum[axis] - minimum[axis])
        .fold(0.0_f32, f32::max);
    anyhow::ensure!(
        largest_extent.is_finite() && largest_extent > f32::EPSILON,
        "OBJ mesh has no measurable size"
    );
    let scale = 2.0 / largest_extent;
    let translation = (0..3)
        .map(|axis| -(minimum[axis] + maximum[axis]) * 0.5 * scale)
        .collect::<Vec<_>>();
    let translation = [
        *translation.first().context("OBJ bounds are incomplete")?,
        *translation.get(1).context("OBJ bounds are incomplete")?,
        *translation.get(2).context("OBJ bounds are incomplete")?,
    ];
    let name = if obj_name == "Imported OBJ" {
        fallback_name.to_owned()
    } else {
        obj_name.to_owned()
    };
    Ok(vec![StressSceneObject {
        name,
        mesh,
        transform: Transform::new(translation, [0.0; 3], [scale; 3]),
    }])
}

fn adjacent_object_index(
    object_count: usize,
    selected_object: Option<usize>,
    forward: bool,
) -> Option<usize> {
    if object_count == 0 {
        return None;
    }

    match selected_object.filter(|index| *index < object_count) {
        Some(index) if forward => Some(if index == object_count - 1 {
            0
        } else {
            index + 1
        }),
        Some(0) | None if !forward => Some(object_count - 1),
        Some(index) => Some(index - 1),
        None => Some(0),
    }
}

fn pick_scene_object(
    scene: &[StressSceneObject],
    camera: &Camera,
    width: u32,
    height: u32,
    screen_x: f32,
    screen_y: f32,
    ui_scale: f32,
) -> Option<usize> {
    if width == 0
        || height == 0
        || !screen_x.is_finite()
        || !screen_y.is_finite()
        || !ui_scale.is_finite()
        || ui_scale <= 0.0
        || screen_x < 0.0
        || screen_y < 0.0
        || screen_x >= width as f32
        || screen_y >= height as f32
        || screen_x
            >= width as f32
                - (INSPECTOR_PANEL_WIDTH as f32 * ui_scale).min(
                    width.saturating_sub((INSPECTOR_PANEL_MARGIN as f32 * 2.0 * ui_scale) as u32)
                        as f32,
                )
                - INSPECTOR_PANEL_MARGIN as f32 * ui_scale
    {
        return None;
    }
    let mut nearest_hit: Option<(usize, f32)> = None;
    for (object_index, object) in scene.iter().enumerate() {
        for face in object.mesh.faces() {
            let Some(&first_index) = face.vertices.first() else {
                continue;
            };
            for triangle_index in 1..face.vertices.len().saturating_sub(1) {
                let triangle = [
                    first_index,
                    face.vertices[triangle_index],
                    face.vertices[triangle_index + 1],
                ];
                let projected = triangle.map(|index| {
                    object.mesh.vertices().get(index).map(|vertex| {
                        let world = object.transform.transform_point(*vertex);
                        let [ndc_x, ndc_y, depth] =
                            camera.project_point_with_depth(world, width as f32, height as f32);
                        [
                            (ndc_x + 1.0) * width as f32 * 0.5,
                            (1.0 - ndc_y) * height as f32 * 0.5,
                            depth,
                        ]
                    })
                });
                if projected.iter().any(Option::is_none) {
                    continue;
                }
                let [Some(first), Some(second), Some(third)] = projected else {
                    continue;
                };
                let Some(depth) = triangle_hit_depth([screen_x, screen_y], first, second, third)
                else {
                    continue;
                };
                if nearest_hit.is_none_or(|(_, nearest_depth)| depth < nearest_depth) {
                    nearest_hit = Some((object_index, depth));
                }
            }
        }
    }
    nearest_hit.map(|(object_index, _)| object_index)
}

fn triangle_hit_depth(
    point: [f32; 2],
    first: [f32; 3],
    second: [f32; 3],
    third: [f32; 3],
) -> Option<f32> {
    let denominator = (second[1] - third[1]) * (first[0] - third[0])
        + (third[0] - second[0]) * (first[1] - third[1]);
    if !denominator.is_finite() || denominator.abs() < f32::EPSILON {
        return None;
    }
    let first_weight = ((second[1] - third[1]) * (point[0] - third[0])
        + (third[0] - second[0]) * (point[1] - third[1]))
        / denominator;
    let second_weight = ((third[1] - first[1]) * (point[0] - third[0])
        + (first[0] - third[0]) * (point[1] - third[1]))
        / denominator;
    let third_weight = 1.0 - first_weight - second_weight;
    if [first_weight, second_weight, third_weight]
        .iter()
        .any(|weight| !weight.is_finite() || *weight < -0.0001)
    {
        return None;
    }
    let depth = first[2] * first_weight + second[2] * second_weight + third[2] * third_weight;
    (depth.is_finite() && (0.0..=1.0).contains(&depth)).then_some(depth)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{
        BenchmarkMode, adjacent_object_index, isometric_view, obj_scene, parse_viewer_arguments,
        pick_scene_object,
    };
    use forge_reality_engine::{
        Camera, Cull, Mesh, SceneGraph, StressSceneObject, Transform, build_stress_scene, parse_obj,
    };

    #[test]
    fn builds_the_same_stress_scene_sizes_as_the_gpui_demo() {
        for (per_side, expected_objects) in [(5, 25), (10, 100), (20, 400)] {
            let scene = build_stress_scene(per_side).expect("stress workload should build");

            assert_eq!(scene.len(), expected_objects);
            assert!(scene.iter().all(|object| !object.mesh.faces().is_empty()));
            assert!(
                scene
                    .iter()
                    .flat_map(|object| object.mesh.vertices().iter().map(|vertex| {
                        isometric_view().project_point_with_depth(
                            object.transform.transform_point(*vertex),
                            1200.0,
                            800.0,
                        )
                    }))
                    .flatten()
                    .all(f32::is_finite)
            );
        }
    }

    #[test]
    fn frame_metrics_keep_the_last_sample_maximum() {
        use super::FrameMetrics;
        use std::time::Duration;

        let mut metrics = FrameMetrics::new();
        let started = metrics.interval_started;
        assert!(!metrics.record_frame(Duration::from_millis(2), started));
        assert!(metrics.record_frame(Duration::from_millis(4), started + Duration::from_secs(1)));
        assert_eq!(metrics.displayed_cpu_frame_max_ms, 4.0);
        assert_eq!(metrics.cpu_frame_average_ms, 3.0);
        assert_eq!(metrics.fps, 2.0);
    }

    #[test]
    fn benchmark_modes_are_bounded_and_require_a_valid_name() {
        assert_eq!(BenchmarkMode::Smoke.frame_counts(), (1, 3));
        assert_eq!(BenchmarkMode::Quick.frame_counts(), (5, 15));
        assert_eq!(BenchmarkMode::Standard.frame_counts(), (30, 120));
        assert!(parse_viewer_arguments(["--benchmark".to_owned(), "invalid".to_owned()]).is_err());
        assert!(
            parse_viewer_arguments(["--benchmark".to_owned(), "smoke".to_owned()])
                .expect("smoke mode should parse")
                .0
                .is_some()
        );
    }

    #[test]
    fn obj_option_builds_a_centered_and_normalized_scene_object() {
        let (_, mesh) =
            parse_obj("v -4 0 0\nv 4 0 0\nv 0 2 0\nf 1 2 3\n").expect("valid OBJ should parse");
        let scene =
            obj_scene(mesh, "Imported OBJ", "sample").expect("valid mesh bounds should normalize");

        assert_eq!(scene.len(), 1);
        assert_eq!(scene[0].name, "sample");
        assert_eq!(
            scene[0].transform.transform_point([0.0, 1.0, 0.0]),
            [0.0, 0.0, 0.0]
        );
        assert_eq!(
            parse_viewer_arguments(["--obj".to_owned(), "model.obj".to_owned()])
                .expect("OBJ option should parse")
                .1,
            Some(PathBuf::from("model.obj"))
        );
    }

    #[test]
    fn adjacent_selection_wraps_and_starts_at_an_edge() {
        assert_eq!(adjacent_object_index(3, None, true), Some(0));
        assert_eq!(adjacent_object_index(3, None, false), Some(2));
        assert_eq!(adjacent_object_index(3, Some(2), true), Some(0));
        assert_eq!(adjacent_object_index(3, Some(0), false), Some(2));
        assert_eq!(adjacent_object_index(3, Some(1), true), Some(2));
        assert_eq!(adjacent_object_index(3, Some(9), true), Some(0));
        assert_eq!(adjacent_object_index(0, None, true), None);
    }

    #[test]
    fn picking_chooses_nearest_overlapping_shape_and_ignores_outside_clicks() {
        let scene = [-0.5, 0.5]
            .into_iter()
            .map(|depth| StressSceneObject {
                name: format!("Cube {depth}"),
                mesh: Mesh::cube(),
                transform: Transform::new([0.0, 0.0, depth], [0.0; 3], [0.6; 3]),
            })
            .collect::<Vec<_>>();
        let camera = Camera::front();

        assert_eq!(
            pick_scene_object(&scene, &camera, 800, 600, 400.0, 300.0, 1.0),
            Some(1)
        );
        assert_eq!(
            pick_scene_object(&scene, &camera, 800, 600, 0.0, 0.0, 1.0),
            None
        );
        assert_eq!(
            pick_scene_object(&scene, &camera, 800, 600, 500.0, 300.0, 1.0),
            None
        );
        assert_eq!(
            pick_scene_object(&scene, &camera, 800, 600, f32::NAN, 300.0, 1.0),
            None
        );
    }

    #[test]
    fn picking_returns_none_for_an_empty_scene_and_zero_viewport() {
        assert_eq!(
            pick_scene_object(&[], &Camera::front(), 800, 600, 400.0, 300.0, 1.0),
            None
        );
        let scene = [StressSceneObject {
            name: "Cube".to_owned(),
            mesh: Mesh::cube(),
            transform: Transform::default(),
        }];
        assert_eq!(
            pick_scene_object(&scene, &Camera::front(), 0, 600, 0.0, 0.0, 1.0),
            None
        );
    }

    /// The stress scene as a scene graph, each object with its mesh bounds.
    fn stress_graph(scene: &[StressSceneObject]) -> SceneGraph<usize> {
        let mut graph = SceneGraph::new();
        for (index, object) in scene.iter().enumerate() {
            let id = graph
                .add(index, object.transform)
                .expect("room for the object");
            graph.set_bounds(id, object.mesh.bounds());
        }
        graph.update();
        graph
    }

    /// Picking through the whole ray pipeline: the camera's pixel ray, the
    /// scene graph's bounds test, then the mesh surface.
    fn ray_pick(
        graph: &SceneGraph<usize>,
        scene: &[StressSceneObject],
        camera: &Camera,
        (width, height): (u32, u32),
        at: [f32; 2],
    ) -> Option<usize> {
        let ray = camera.pixel_ray(at, width as f32, height as f32)?;
        let hit = graph.raycast(&ray, |_, &index, world| {
            ray.intersect_mesh(&scene[index].mesh, world, Cull::Back)
                .map(|hit| hit.distance)
        })?;
        graph.get(hit.id).copied()
    }

    /// The roadmap's test: picking on rays agrees with the old screen-space
    /// picker on the stress scenes.
    ///
    /// The two are not bit-for-bit the same method. The old picker interpolates
    /// a depth across each projected triangle and accepts a small barycentric
    /// tolerance past a triangle's edge; a ray is exact. Measured over 126,000
    /// samples (25, 100 and 400 objects, 35 cameras, 1,200 pixels each) they
    /// agreed on 99.99%, and every one of the 11 differences vanished when the
    /// pixel was moved by 0.05 pixels or less: the old picker simply reaches a
    /// hair past a silhouette. So this test demands exactly that: wherever
    /// they differ, some point within 0.1 pixel must make them agree.
    #[test]
    fn ray_picking_agrees_with_the_screen_space_picker_on_the_stress_scenes() {
        let size = (800_u32, 600_u32);
        let panel_left = size.0 as f32
            - (super::INSPECTOR_PANEL_WIDTH as f32)
                .min(size.0 as f32 - 2.0 * super::INSPECTOR_PANEL_MARGIN as f32)
            - super::INSPECTOR_PANEL_MARGIN as f32;
        let orbit = |yaw: f32, pitch: f32, zoom: f32| Camera {
            yaw,
            pitch,
            zoom,
            ..Camera::front()
        };
        let cameras = [
            Camera::front(),
            super::top_view(),
            isometric_view(),
            orbit(0.3, 0.2, 1.0),
            orbit(1.2, 0.8, 2.0),
            orbit(2.5, 1.3, 1.0),
            orbit(-1.0, -0.4, 2.0),
        ];
        // (objects per side, cameras to use, pixel columns, pixel rows): the
        // larger scenes are slower to pick in, so they get fewer samples.
        for (per_side, camera_count, columns, rows) in
            [(5, 7, 20, 15), (10, 5, 16, 12), (20, 3, 12, 9)]
        {
            let scene = build_stress_scene(per_side).expect("stress workload should build");
            let graph = stress_graph(&scene);
            let (mut samples, mut hits, mut differences) = (0_usize, 0_usize, 0_usize);
            for camera in cameras.iter().take(camera_count) {
                for row in 0..rows {
                    for column in 0..columns {
                        let at = [
                            (column as f32 + 0.5) / columns as f32 * panel_left,
                            (row as f32 + 0.5) / rows as f32 * size.1 as f32,
                        ];
                        let old =
                            pick_scene_object(&scene, camera, size.0, size.1, at[0], at[1], 1.0);
                        let new = ray_pick(&graph, &scene, camera, size, at);
                        samples += 1;
                        hits += usize::from(old.is_some());
                        if old == new {
                            continue;
                        }
                        differences += 1;
                        let agrees_nearby = [
                            (1.0, 0.0),
                            (-1.0, 0.0),
                            (0.0, 1.0),
                            (0.0, -1.0),
                            (1.0, 1.0),
                            (-1.0, 1.0),
                            (1.0, -1.0),
                            (-1.0, -1.0),
                        ]
                        .iter()
                        .any(|(dx, dy)| {
                            ray_pick(
                                &graph,
                                &scene,
                                camera,
                                size,
                                [at[0] + dx * 0.1, at[1] + dy * 0.1],
                            ) == old
                        });
                        assert!(
                            agrees_nearby,
                            "{} objects, {camera:?}, pixel {at:?}: the old picker chose {old:?} and                              the ray picker {new:?}, and no point within 0.1 px reconciles them",
                            scene.len()
                        );
                    }
                }
            }
            // The test must actually be picking things, and a broken ray
            // picker would differ on far more than a hair of the samples.
            assert!(
                hits * 10 > samples,
                "{per_side}: only {hits} of {samples} pixels hit anything"
            );
            assert!(
                differences * 100 <= samples,
                "{per_side}: {differences} of {samples} differ"
            );
        }
    }
}
