// SPDX-License-Identifier: GPL-3.0-or-later
//! A window for looking around a scene, with picking, an inspector and benchmarks.

use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{
    f32::consts::PI,
    fs,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use forge_reality_engine::{
    Arrow, Camera, CameraFlight, Connection, ConnectionBatch, ConnectionPath, Material, Mesh,
    ObjectId, SceneFile, SceneGraph, SceneObject, StressSceneObject, Transform, build_stress_scene,
    glam::Vec3, limits, parse_obj, pick_stress_scene, stress_scene_graph,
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

/// How far one press of the up or down arrow moves the selected object.
const LIFT_STEP: f32 = 0.05;

/// How long a flight to another view takes.
const FLIGHT_SECONDS: f32 = 0.6;
/// The zoom a flight to the selected object ends at.
const FOCUS_ZOOM: f32 = 3.0;

/// `camera` moved to look at `object` from the same side, closer up.
fn focus_view(camera: Camera, object: &StressSceneObject) -> Camera {
    Camera {
        target: object.transform.translation,
        zoom: FOCUS_ZOOM,
        ..camera
    }
}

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

/// What the command line asked to have opened.
#[derive(Clone, Debug, PartialEq)]
enum Input {
    Obj(PathBuf),
    Scene(PathBuf),
}

/// The materials `M` goes through.
const MATERIALS: [(&str, Material); 5] = [
    ("DEFAULT", Material::DEFAULT),
    ("GLASS", Material::GLASS),
    ("METAL", Material::METAL),
    ("GLOWING", Material::GLOWING),
    ("MATTE", Material::MATTE),
];

/// The name of one of `MATERIALS`; a file can hold others.
fn material_name(material: Material) -> &'static str {
    MATERIALS
        .iter()
        .find(|&&(_, known)| known == material)
        .map_or("CUSTOM", |&(name, _)| name)
}

/// The material after this one; anything unknown starts over.
fn next_material(material: Material) -> Material {
    let next = MATERIALS
        .iter()
        .position(|&(_, known)| known == material)
        .map_or(0, |index| (index + 1) % MATERIALS.len());
    MATERIALS[next].1
}

/// Where `S` saves a scene that was not opened from a scene file.
const SAVE_PATH: &str = "viewer.scene.json";

struct WindowState {
    _instance: wgpu::Instance,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    configuration: wgpu::SurfaceConfiguration,
    renderer: GpuMeshRenderer,
    scene: Vec<StressSceneObject>,
    /// The material of each object of `scene`.
    materials: Vec<Material>,
    scene_build_upload_ms: f64,
    camera: Camera,
    paused: bool,
    dragging: bool,
    drag_origin: Option<PhysicalPosition<f64>>,
    drag_moved: bool,
    last_cursor_position: Option<PhysicalPosition<f64>>,
    /// The scene as a graph, rebuilt whenever the scene changes.
    graph: SceneGraph<usize>,
    /// The selected object, by its stable graph id.
    selection: Option<ObjectId>,
    /// Whether each object is joined to the next one (the `C` key).
    show_connections: bool,
    /// Connections read from a scene file; they are shown in place of the
    /// ones from each object to the next.
    file_connections: Option<Vec<Connection>>,
    /// The file `S` writes.
    save_path: PathBuf,
    /// The move in progress, if any, and when it last advanced.
    flight: Option<CameraFlight>,
    last_tick: Instant,
    /// Views kept with `V`, and the one `B` flies to next.
    saved_views: Vec<Camera>,
    next_view: usize,
    panning: bool,
    metrics: FrameMetrics,
    benchmark: Option<SurfaceBenchmark>,
    benchmark_finished: bool,
}

impl WindowState {
    fn new(
        event_loop: &ActiveEventLoop,
        benchmark_mode: Option<BenchmarkMode>,
        input: Option<&Input>,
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
        let mut file_connections = None;
        let mut file_camera = None;
        let mut file_materials = None;
        let mut save_path = PathBuf::from(SAVE_PATH);
        let scene = match input {
            Some(Input::Obj(path)) => load_obj_scene(path)?,
            Some(Input::Scene(path)) => {
                let opened = load_scene_file(path)?;
                file_connections = Some(opened.connections);
                file_camera = opened.camera;
                file_materials = Some(opened.materials);
                save_path = path.clone();
                opened.objects
            }
            None => build_stress_scene(5)?,
        };
        renderer.set_scene(&scene_meshes(&scene))?;
        let materials = file_materials.unwrap_or_else(|| vec![Material::DEFAULT; scene.len()]);
        for (index, material) in materials.iter().enumerate() {
            renderer.set_object_material(index, material)?;
        }
        let selected_object = matches!(input, Some(Input::Obj(_))).then_some(0);
        renderer.set_selected_object(selected_object)?;
        let graph = stress_scene_graph(&scene);
        let selection = selected_object.and_then(|index| object_id(&graph, index));
        let scene_build_upload_ms = scene_started.elapsed().as_secs_f64() * 1000.0;

        println!("WGPU stress viewer running on {}", renderer.adapter_name());
        println!(
            "GPU timestamps supported: {}",
            renderer.supports_gpu_timestamps()
        );
        println!("1/2/3: 25/100/400 objects | Space: pause | R: reset");
        println!("Drag: orbit | Right drag: pan | Scroll: zoom | F/T/I: view | Esc: close");
        println!(
            "G: fly to the selected object | V: save this view | B: fly to the next saved view"
        );
        println!(
            "CPU frame time includes queue submission; cached world-space scene geometry is uploaded only on workload changes."
        );
        println!("Left/Right: select previous/next object | Backspace: clear selection");
        println!("Up/Down: raise or lower the selected object (R keeps it; 1/2/3 reload)");
        println!("C: show connections from each object to the next; the selected one's is gold");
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

        println!("M: change the selected object's material");
        println!("S: save the scene and view to {}", save_path.display());
        let show_connections = file_connections
            .as_ref()
            .is_some_and(|connections| !connections.is_empty());

        let mut state = Self {
            _instance: instance,
            window,
            surface,
            configuration,
            renderer,
            scene,
            materials,
            scene_build_upload_ms,
            camera: file_camera.unwrap_or_else(isometric_view),
            // A saved view is kept still.
            paused: benchmark_mode.is_some() || file_camera.is_some(),
            dragging: false,
            drag_origin: None,
            drag_moved: false,
            last_cursor_position: None,
            graph,
            selection,
            show_connections,
            file_connections,
            save_path,
            flight: None,
            last_tick: Instant::now(),
            saved_views: Vec::new(),
            next_view: 0,
            panning: false,
            metrics: FrameMetrics::new(),
            benchmark: benchmark_mode
                .map(|mode| SurfaceBenchmark::new(mode, scene_build_upload_ms)),
            benchmark_finished: false,
        };
        state.refresh_connections()?;
        Ok(state)
    }

    /// Writes the scene and the view, keeping the file that is there if the
    /// new one cannot be written.
    fn save_scene(&self) {
        let connections = match &self.file_connections {
            Some(connections) => Ok(connections.clone()),
            None if self.show_connections => scene_connection_list(&self.scene),
            None => Ok(Vec::new()),
        };
        let saved = connections.and_then(|connections| {
            let file = scene_file(&self.scene, &self.materials, connections, self.camera);
            write_scene(&self.save_path, &file)
        });
        match saved {
            Ok(()) => println!("Saved {}", self.save_path.display()),
            Err(error) => eprintln!("Could not save the scene: {error:#}"),
        }
    }

    fn select_scene(&mut self, per_side: usize) -> anyhow::Result<()> {
        let started = Instant::now();
        let scene = build_stress_scene(per_side)?;
        self.renderer.set_scene(&scene_meshes(&scene))?;
        self.renderer.set_selected_object(None)?;
        self.graph = stress_scene_graph(&scene);
        self.materials = vec![Material::DEFAULT; scene.len()];
        self.scene = scene;
        self.selection = None;
        // No longer what was opened, so do not write over it.
        self.file_connections = None;
        self.save_path = PathBuf::from(SAVE_PATH);
        self.refresh_connections()?;
        self.scene_build_upload_ms = started.elapsed().as_secs_f64() * 1000.0;
        self.window.request_redraw();
        Ok(())
    }

    /// Flies to `view`, stopping the automatic rotation.
    fn fly_to(&mut self, view: Camera) {
        self.flight = Some(CameraFlight::new(self.camera, view, FLIGHT_SECONDS));
        self.last_tick = Instant::now();
        self.paused = true;
    }

    fn fly_to_selected(&mut self) {
        let object = self
            .selected_object()
            .and_then(|index| self.scene.get(index));
        if let Some(view) = object.map(|object| focus_view(self.camera, object)) {
            self.fly_to(view);
        }
    }

    fn save_view(&mut self) {
        self.saved_views.push(self.camera);
        println!("Saved view {}", self.saved_views.len());
    }

    fn fly_to_next_view(&mut self) {
        match self.saved_views.get(self.next_view).copied() {
            Some(view) => {
                self.next_view = (self.next_view + 1) % self.saved_views.len();
                self.fly_to(view);
            }
            None => println!("No saved views yet: press V to save one"),
        }
    }

    /// One animation step: a flight if one is under way, else the rotation.
    fn tick(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        if let Some(flight) = self.flight.as_mut() {
            self.camera = flight.advance(elapsed);
            if flight.is_finished() {
                self.flight = None;
            }
        } else if !self.paused && !self.dragging {
            self.camera.orbit(0.4 / 60.0, 0.0);
        }
    }

    fn reset(&mut self) {
        self.flight = None;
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
            .selected_object()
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
            .selected_object()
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
            format!(
                "MATERIAL {}",
                self.materials
                    .get(index)
                    .map_or("", |&material| material_name(material))
            ),
        ]
    }

    /// Uploads the current scene's connections, or none when they are off.
    fn refresh_connections(&mut self) -> anyhow::Result<()> {
        let batch = match &self.file_connections {
            _ if !self.show_connections => ConnectionBatch::new(),
            Some(connections) => connection_batch(connections)?,
            None => scene_connections(&self.scene)?,
        };
        self.renderer.set_connections(&batch)?;
        self.highlight_connection()
    }

    /// Highlights the connection leaving the selected object, if it is shown.
    /// Connection `n` leaves object `n`; the last object has none.
    fn highlight_connection(&mut self) -> anyhow::Result<()> {
        let count = self.scene.len().saturating_sub(1);
        let selected = self.selected_object().filter(|&index| {
            self.show_connections && self.file_connections.is_none() && index < count
        });
        Ok(self.renderer.set_selected_connection(selected)?)
    }

    /// Gives the selected object the next material.
    fn change_material(&mut self) -> anyhow::Result<()> {
        let Some(index) = self.selected_object() else {
            println!("Select an object first, then press M");
            return Ok(());
        };
        if let Some(material) = self.materials.get_mut(index) {
            let next = next_material(*material);
            self.renderer.set_object_material(index, &next)?;
            *material = next;
            self.window.request_redraw();
        }
        Ok(())
    }

    /// Raises or lowers the selected object, updating only that object on
    /// the GPU.
    fn lift_selected(&mut self, height: f32) -> anyhow::Result<()> {
        let (Some(id), Some(index)) = (self.selection, self.selected_object()) else {
            return Ok(());
        };
        let Some(object) = self.scene.get_mut(index) else {
            return Ok(());
        };
        let mut transform = object.transform;
        transform.translation[1] += height;
        self.renderer.set_object_transform(index, &transform)?;
        object.transform = transform;
        anyhow::ensure!(
            self.graph.set_local(id, transform),
            "The selected object is not in the scene graph"
        );
        self.graph.update();
        if self.show_connections {
            self.refresh_connections()?;
        }
        self.update_title();
        Ok(())
    }

    /// The selected object's index in the current scene.
    fn selected_object(&self) -> Option<usize> {
        self.selection.and_then(|id| self.graph.get(id).copied())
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
            adjacent_object_index(self.scene.len(), self.selected_object(), forward);
        self.set_selected_object(selected_object)
    }

    fn set_selected_object(&mut self, selected_object: Option<usize>) -> anyhow::Result<()> {
        self.renderer.set_selected_object(selected_object)?;
        self.selection = selected_object.and_then(|index| object_id(&self.graph, index));
        self.highlight_connection()?;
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
            Key::Named(NamedKey::ArrowUp) => self.lift_selected(LIFT_STEP)?,
            Key::Named(NamedKey::ArrowDown) => self.lift_selected(-LIFT_STEP)?,
            Key::Named(NamedKey::Backspace) => self.set_selected_object(None)?,
            Key::Named(NamedKey::Space) => self.paused = !self.paused,
            Key::Character(character) if character.eq_ignore_ascii_case("r") => self.reset(),
            Key::Character(character) if character.eq_ignore_ascii_case("g") => {
                self.fly_to_selected();
            }
            Key::Character(character) if character.eq_ignore_ascii_case("v") => self.save_view(),
            Key::Character(character) if character.eq_ignore_ascii_case("b") => {
                self.fly_to_next_view();
            }
            Key::Character(character) if character.eq_ignore_ascii_case("c") => {
                self.show_connections = !self.show_connections;
                self.refresh_connections()?;
            }
            Key::Character(character) if character.eq_ignore_ascii_case("s") => self.save_scene(),
            Key::Character(character) if character.eq_ignore_ascii_case("m") => {
                self.change_material()?
            }
            Key::Character(character) if character == "1" => self.select_scene(5)?,
            Key::Character(character) if character == "2" => self.select_scene(10)?,
            Key::Character(character) if character == "3" => self.select_scene(20)?,
            Key::Character(character) if character.eq_ignore_ascii_case("f") => {
                self.fly_to(Camera::front());
            }
            Key::Character(character) if character.eq_ignore_ascii_case("t") => {
                self.fly_to(top_view());
            }
            Key::Character(character) if character.eq_ignore_ascii_case("i") => {
                self.fly_to(isometric_view());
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
                    self.flight = None;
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
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } if self.benchmark.is_none() => {
                self.panning = state == ElementState::Pressed;
                if self.panning {
                    self.flight = None;
                    self.paused = true;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.panning
                    && let Some(previous) = self.last_cursor_position
                {
                    self.camera.pan_pixels(
                        (position.x - previous.x) as f32,
                        (position.y - previous.y) as f32,
                        self.configuration.width as f32,
                        self.configuration.height as f32,
                    );
                    self.window.request_redraw();
                }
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
                self.flight = None;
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
    input: Option<Input>,
    benchmark_started: Option<Instant>,
    benchmark_timed_out: bool,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        match WindowState::new(event_loop, self.benchmark_mode, self.input.as_ref()) {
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
            state.tick();
            state.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(16),
            ));
        }
    }
}

fn main() -> anyhow::Result<()> {
    let (benchmark_mode, input) = parse_viewer_arguments(std::env::args().skip(1))?;
    let event_loop = EventLoop::new().context("Could not create the WGPU viewer event loop")?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        state: None,
        benchmark_mode,
        input,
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
) -> anyhow::Result<(Option<BenchmarkMode>, Option<Input>)> {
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
            Ok((None, Some(Input::Obj(PathBuf::from(path)))))
        }
        [flag, path] if flag == "--scene" && !path.trim().is_empty() => {
            Ok((None, Some(Input::Scene(PathBuf::from(path)))))
        }
        _ => anyhow::bail!(
            "Usage: window_viewer [--benchmark smoke|quick|standard | --obj <file.obj> | --scene <file.json>]"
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

/// An arched arrow from the top of each object to the top of the next.
fn scene_connections(scene: &[StressSceneObject]) -> anyhow::Result<ConnectionBatch> {
    connection_batch(&scene_connection_list(scene)?)
}

fn connection_batch(connections: &[Connection]) -> anyhow::Result<ConnectionBatch> {
    let mut batch = ConnectionBatch::new();
    for connection in connections {
        batch
            .push(connection, 0.002)
            .context("A connection has a non-finite position")?;
    }
    Ok(batch)
}

fn scene_connection_list(scene: &[StressSceneObject]) -> anyhow::Result<Vec<Connection>> {
    let tops: Vec<Vec3> = scene
        .iter()
        .map(|object| {
            let height = object
                .mesh
                .vertices()
                .iter()
                .map(|&vertex| object.transform.transform_point(vertex)[1])
                .fold(object.transform.translation[1], f32::max);
            let [x, _, z] = object.transform.translation;
            Vec3::new(x, height, z)
        })
        .collect();
    Ok(tops
        .windows(2)
        .map(|pair| {
            let length = pair[0].distance(pair[1]);
            let path = ConnectionPath::arched(pair[0], pair[1], length * 0.35);
            let arrow = Arrow {
                length: (length * 0.15).min(0.08),
                width: (length * 0.1).min(0.055),
            };
            Connection::new(path, 0x4ab8d8).with_arrow(arrow)
        })
        .collect())
}

/// A scene file as this viewer shows one.
struct OpenedScene {
    objects: Vec<StressSceneObject>,
    /// The material of each object.
    materials: Vec<Material>,
    connections: Vec<Connection>,
    camera: Option<Camera>,
}

fn load_scene_file(path: &Path) -> anyhow::Result<OpenedScene> {
    let context = || format!("Could not open the scene {}", path.display());
    let length = fs::metadata(path).with_context(context)?.len();
    anyhow::ensure!(
        length <= limits::MAX_JSON_BYTES as u64,
        "{}: the file is too large",
        context()
    );
    let text = fs::read_to_string(path).with_context(context)?;
    opened_scene(SceneFile::parse(&text).with_context(context)?).with_context(context)
}

fn opened_scene(file: SceneFile) -> anyhow::Result<OpenedScene> {
    let materials = file.objects.iter().map(|object| object.material).collect();
    let objects = file
        .objects
        .into_iter()
        .map(|object| {
            anyhow::ensure!(
                object.parent.is_none(),
                "this viewer cannot show nested objects, and {:?} is inside another",
                object.name
            );
            let mesh = object
                .mesh
                .and_then(|mesh| file.meshes.get(mesh))
                .with_context(|| format!("{:?} has no shape to show", object.name))?;
            Ok(StressSceneObject {
                name: object.name,
                mesh: mesh.clone(),
                transform: object.transform,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    anyhow::ensure!(!objects.is_empty(), "the scene has no objects");
    Ok(OpenedScene {
        objects,
        materials,
        connections: file.connections,
        camera: file.camera,
    })
}

/// The objects as a scene file, with each different shape stored once.
fn scene_file(
    scene: &[StressSceneObject],
    materials: &[Material],
    connections: Vec<Connection>,
    camera: Camera,
) -> SceneFile {
    let mut meshes: Vec<Mesh> = Vec::new();
    let objects = scene
        .iter()
        .enumerate()
        .map(|(index, object)| {
            let mesh = meshes
                .iter()
                .position(|mesh| *mesh == object.mesh)
                .unwrap_or_else(|| {
                    meshes.push(object.mesh.clone());
                    meshes.len() - 1
                });
            SceneObject {
                name: object.name.clone(),
                mesh: Some(mesh),
                transform: object.transform,
                parent: None,
                material: materials.get(index).copied().unwrap_or_default(),
            }
        })
        .collect();
    SceneFile {
        meshes,
        objects,
        connections,
        camera: Some(camera),
    }
}

fn write_scene(path: &Path, file: &SceneFile) -> anyhow::Result<()> {
    let text = file.to_json()?;
    let new = path.with_extension("new");
    fs::write(&new, text).with_context(|| format!("Could not write {}", new.display()))?;
    fs::rename(&new, path).with_context(|| format!("Could not write {}", path.display()))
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

/// The graph id of the object at `index`.
fn object_id(graph: &SceneGraph<usize>, index: usize) -> Option<ObjectId> {
    graph
        .iter()
        .find(|&(_, &held)| held == index)
        .map(|(id, _)| id)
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
    let ray = camera.pixel_ray([screen_x, screen_y], width as f32, height as f32)?;
    pick_stress_scene(&stress_scene_graph(scene), scene, &ray)
}

#[cfg(test)]
mod tests {
    #[test]
    fn focusing_an_object_puts_it_in_the_middle() {
        let scene = super::build_stress_scene(5).expect("valid workload");
        let view = super::focus_view(super::isometric_view(), &scene[7]);
        let [x, y] = view.project_point(scene[7].transform.translation, 800.0, 600.0);
        assert!((x - 400.0).abs() < 1.0e-3 && (y - 300.0).abs() < 1.0e-3);
        assert!(view.zoom > super::isometric_view().zoom);
    }

    #[test]
    fn connections_join_each_object_to_the_next() {
        let scene = super::build_stress_scene(5).expect("valid workload");
        let batch = super::scene_connections(&scene).expect("finite scene");
        assert_eq!(batch.len(), scene.len() - 1);
        assert!(batch.segment_count() > batch.len() * 5, "curves and arrows");
    }

    use std::path::PathBuf;

    use super::{
        BenchmarkMode, Input, adjacent_object_index, isometric_view, obj_scene,
        parse_viewer_arguments, pick_scene_object,
    };
    use forge_reality_engine::{
        Camera, Mesh, StressSceneObject, Transform, build_stress_scene, parse_obj,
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
            Some(Input::Obj(PathBuf::from("model.obj")))
        );
    }

    #[test]
    fn a_saved_scene_opens_as_it_was() {
        let scene = build_stress_scene(5).expect("valid scene");
        let connections = super::scene_connection_list(&scene).expect("finite scene");
        let camera = super::isometric_view();
        let mut materials = vec![super::Material::DEFAULT; scene.len()];
        materials[3] = super::Material::GLASS;
        let file = super::scene_file(&scene, &materials, connections.clone(), camera);
        assert!(file.meshes.len() < scene.len(), "shapes are shared");
        let text = file.to_json().expect("writes");
        let opened =
            super::opened_scene(super::SceneFile::parse(&text).expect("reads")).expect("shows");
        assert_eq!(opened.materials, materials);
        assert_eq!(opened.connections, connections);
        assert_eq!(opened.camera, Some(camera));
        assert_eq!(opened.objects.len(), scene.len());
        for (opened, object) in opened.objects.iter().zip(&scene) {
            assert_eq!(opened.name, object.name);
            assert_eq!(opened.mesh, object.mesh);
            assert_eq!(opened.transform, object.transform);
        }
    }

    #[test]
    fn m_goes_through_every_material_and_back() {
        let mut material = super::Material::DEFAULT;
        let mut names = Vec::new();
        for _ in 0..super::MATERIALS.len() {
            material = super::next_material(material);
            names.push(super::material_name(material));
        }
        assert_eq!(names, ["GLASS", "METAL", "GLOWING", "MATTE", "DEFAULT"]);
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
}
