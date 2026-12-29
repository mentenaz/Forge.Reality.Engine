// SPDX-License-Identifier: GPL-3.0-or-later
//! Shows frames from the WGPU renderer inside a GPUI window.

mod bounded_read;
#[path = "gpu_frames.rs"]
mod gpu_frames;

use std::time::Duration;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context as _, ensure};
use forge_reality_engine::{Camera, Mesh, StressSceneObject, Transform, limits, parse_obj};
use forge_reality_renderer_wgpu::GpuMeshRenderer;
use gpu_frames::Frames;
use gpui::{
    App, AppContext as _, Bounds, ClickEvent, Context, FocusHandle, Focusable, FontWeight,
    ImageSource, IntoElement, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Render, RenderImage, ScrollEvent, Window, WindowBounds, WindowOptions, actions,
    div, img, prelude::*, px, rgb, size,
};
use gpui_platform::application;
use image::{Frame, RgbaImage};

const FRAME_WIDTH: u32 = 640;
const FRAME_HEIGHT: u32 = 480;
const INITIAL_ROTATION_SPEED: f32 = 0.54;
const ROTATION_SPEED_STEP: f32 = 0.2;
const MAX_ROTATION_SPEED: f32 = 2.0;

actions!(
    wgpu_host,
    [
        /// Pause or resume the animation.
        TogglePause,
        /// Turn the view left.
        RotateLeft,
        /// Turn the view right.
        RotateRight,
        /// Rotate faster.
        IncreaseRotationSpeed,
        /// Rotate more slowly.
        DecreaseRotationSpeed,
        /// Put the view back as it started.
        ResetView,
        /// Look from the front.
        FrontView,
        /// Look from above.
        TopView,
        /// Look from the isometric angle.
        IsometricView
    ]
);

struct WgpuHost {
    focus_handle: FocusHandle,
    camera: Camera,
    scene: Arc<Vec<StressSceneObject>>,
    frames: Frames,
    status: String,
    paused: bool,
    rotation_speed: f32,
    last_pointer_position: Option<[f32; 2]>,
}

impl WgpuHost {
    fn new(window: &mut Window, cx: &mut Context<Self>, obj_path: Option<PathBuf>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let initial_status = obj_path.as_ref().map_or_else(
            || "Starting WGPU renderer...".to_owned(),
            |path| format!("Loading OBJ {}...", path.display()),
        );
        let host = Self {
            focus_handle,
            camera: Camera::isometric(),
            scene: Arc::new(default_scene()),
            frames: Frames::default(),
            status: initial_status,
            paused: false,
            rotation_speed: INITIAL_ROTATION_SPEED,
            last_pointer_position: None,
        };

        cx.spawn_in(window, async move |this, cx| {
            if let Some(path) = obj_path {
                let scene = match cx
                    .background_spawn(async move { load_obj_scene(&path) })
                    .await
                {
                    Ok(scene) => scene,
                    Err(error) => {
                        let message = format!("Could not load OBJ: {error:#}");
                        if this
                            .update(cx, |host, cx| {
                                host.status = message;
                                cx.notify();
                            })
                            .is_err()
                        {
                            return;
                        }
                        return;
                    }
                };
                if this
                    .update(cx, |host, cx| {
                        host.scene = Arc::new(scene);
                        host.status = "Starting WGPU renderer...".to_owned();
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }

            let mut renderer = match cx
                .background_spawn(async move { GpuMeshRenderer::new().await })
                .await
            {
                Ok(renderer) => renderer,
                Err(error) => {
                    let message = format!("Could not start WGPU renderer: {error:#}");
                    if this
                        .update(cx, |host, cx| {
                            host.status = message;
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                    return;
                }
            };
            let adapter_name = renderer.adapter_name().to_owned();
            if this
                .update(cx, |host, cx| {
                    host.status = format!("Rendering on {adapter_name}");
                    cx.notify();
                })
                .is_err()
            {
                return;
            }

            loop {
                let (camera, scene, paused, rotation_speed) = match this.update(cx, |host, _| {
                    (
                        host.camera,
                        host.scene.clone(),
                        host.paused,
                        host.rotation_speed,
                    )
                }) {
                    Ok(snapshot) => snapshot,
                    Err(_) => return,
                };
                let camera = if paused {
                    camera
                } else {
                    let mut camera = camera;
                    camera.orbit(rotation_speed / 30.0, 0.0);
                    camera
                };
                let (next_renderer, rendered_frame) = cx
                    .background_spawn(async move {
                        let scene_meshes = scene
                            .iter()
                            .map(|object| (&object.mesh, &object.transform))
                            .collect::<Vec<_>>();
                        let frame =
                            renderer.render_rgba(&scene_meshes, &camera, FRAME_WIDTH, FRAME_HEIGHT);
                        (renderer, frame)
                    })
                    .await;
                renderer = next_renderer;

                match rendered_frame
                    .map_err(anyhow::Error::from)
                    .and_then(rgba_frame_to_gpui)
                {
                    Ok(frame) => {
                        if this
                            .update_in(cx, |host, window, cx| {
                                host.frames.show(frame, window);
                                if !host.paused {
                                    host.camera = camera;
                                }
                                cx.notify();
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                    Err(error) => {
                        let message = format!("WGPU frame failed: {error:#}");
                        if this
                            .update(cx, |host, cx| {
                                host.status = message;
                                cx.notify();
                            })
                            .is_err()
                        {
                            return;
                        }
                        return;
                    }
                }

                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
            }
        })
        .detach();
        host
    }

    fn toggle_pause(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_paused(cx);
    }

    fn front_view(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::front();
        self.paused = true;
        cx.notify();
    }

    fn top_view(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::top();
        self.paused = true;
        cx.notify();
    }

    fn isometric_view(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::isometric();
        self.paused = true;
        cx.notify();
    }

    fn rotate_left(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.rotate_by(-0.2, cx);
    }

    fn rotate_right(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.rotate_by(0.2, cx);
    }

    fn zoom_in(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera.zoom_by(1.15);
        cx.notify();
    }

    fn zoom_out(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera.zoom_by(1.0 / 1.15);
        cx.notify();
    }

    fn slower(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.change_rotation_speed(-ROTATION_SPEED_STEP, cx);
    }

    fn faster(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.change_rotation_speed(ROTATION_SPEED_STEP, cx);
    }

    fn toggle_pause_action(
        &mut self,
        _: &TogglePause,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_paused(cx);
    }

    fn rotate_left_action(&mut self, _: &RotateLeft, _window: &mut Window, cx: &mut Context<Self>) {
        self.rotate_by(-0.2, cx);
    }

    fn rotate_right_action(
        &mut self,
        _: &RotateRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rotate_by(0.2, cx);
    }

    fn increase_rotation_speed_action(
        &mut self,
        _: &IncreaseRotationSpeed,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_rotation_speed(ROTATION_SPEED_STEP, cx);
    }

    fn decrease_rotation_speed_action(
        &mut self,
        _: &DecreaseRotationSpeed,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_rotation_speed(-ROTATION_SPEED_STEP, cx);
    }

    fn reset_view_action(&mut self, _: &ResetView, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::isometric();
        self.rotation_speed = INITIAL_ROTATION_SPEED;
        self.paused = false;
        cx.notify();
    }

    fn front_view_action(&mut self, _: &FrontView, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::front();
        self.paused = true;
        cx.notify();
    }

    fn top_view_action(&mut self, _: &TopView, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::top();
        self.paused = true;
        cx.notify();
    }

    fn isometric_view_action(
        &mut self,
        _: &IsometricView,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.camera = Camera::isometric();
        self.paused = true;
        cx.notify();
    }

    fn toggle_paused(&mut self, cx: &mut Context<Self>) {
        self.paused = !self.paused;
        cx.notify();
    }

    fn rotate_by(&mut self, horizontal_delta: f32, cx: &mut Context<Self>) {
        self.camera.orbit(horizontal_delta, 0.0);
        self.paused = true;
        cx.notify();
    }

    fn change_rotation_speed(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.rotation_speed = adjusted_rotation_speed(self.rotation_speed, delta);
        cx.notify();
    }

    fn begin_orbit(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Left {
            self.last_pointer_position =
                Some([event.position.x.as_f32(), event.position.y.as_f32()]);
        }
    }

    fn orbit_pointer(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.last_pointer_position = None;
            return;
        }

        let current_position = [event.position.x.as_f32(), event.position.y.as_f32()];
        if let Some(previous_position) = self.last_pointer_position {
            let [horizontal_delta, vertical_delta] =
                pointer_orbit_delta(previous_position, current_position);
            self.camera.orbit(horizontal_delta, vertical_delta);
            self.paused = true;
            cx.notify();
        }
        self.last_pointer_position = Some(current_position);
    }

    fn end_orbit(&mut self, _: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<Self>) {
        self.last_pointer_position = None;
    }

    fn zoom_camera(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(40.0)).y.as_f32();
        self.camera.zoom_by((-delta * 0.002).exp());
        cx.notify();
    }
}

impl Focusable for WgpuHost {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for WgpuHost {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.frames.current();
        let status = self.status.clone();
        let paused = self.paused;
        let rotation_speed = self.rotation_speed;

        div()
            .flex()
            .flex_col()
            .size_full()
            .key_context("WgpuHost")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::toggle_pause_action))
            .on_action(cx.listener(Self::rotate_left_action))
            .on_action(cx.listener(Self::rotate_right_action))
            .on_action(cx.listener(Self::increase_rotation_speed_action))
            .on_action(cx.listener(Self::decrease_rotation_speed_action))
            .on_action(cx.listener(Self::reset_view_action))
            .on_action(cx.listener(Self::front_view_action))
            .on_action(cx.listener(Self::top_view_action))
            .on_action(cx.listener(Self::isometric_view_action))
            .bg(rgb(0x07111f))
            .text_color(rgb(0xdcecff))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_5()
                    .py_3()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Forge Reality | WGPU hosted in GPUI"),
                    )
                    .child(div().text_sm().text_color(rgb(0x8db8da)).child(format!(
                        "{} | speed {rotation_speed:.1} rad/s",
                        if paused { "Paused" } else { "Rotating" }
                    ))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_5()
                    .py_2()
                    .child(toolbar_button("Front", cx.listener(Self::front_view)))
                    .child(toolbar_button(
                        "Isometric",
                        cx.listener(Self::isometric_view),
                    ))
                    .child(toolbar_button("Top", cx.listener(Self::top_view)))
                    .child(toolbar_button(
                        "Rotate left",
                        cx.listener(Self::rotate_left),
                    ))
                    .child(toolbar_button(
                        "Rotate right",
                        cx.listener(Self::rotate_right),
                    ))
                    .child(toolbar_button("Zoom in", cx.listener(Self::zoom_in)))
                    .child(toolbar_button("Zoom out", cx.listener(Self::zoom_out)))
                    .child(toolbar_button("Slower", cx.listener(Self::slower)))
                    .child(toolbar_button("Faster", cx.listener(Self::faster)))
                    .child(toolbar_button(
                        if paused { "Resume" } else { "Pause" },
                        cx.listener(Self::toggle_pause),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_4()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::begin_orbit))
                    .on_mouse_move(cx.listener(Self::orbit_pointer))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::end_orbit))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end_orbit))
                    .on_scroll(cx.listener(Self::zoom_camera))
                    .child(frame.map_or_else(
                        || {
                            div()
                                .text_color(rgb(0x8db8da))
                                .child(status.clone())
                                .into_any_element()
                        },
                        |frame| {
                            img(ImageSource::Render(frame))
                                .size_full()
                                .into_any_element()
                        },
                    )),
            )
            .child(
                div()
                    .px_5()
                    .py_3()
                    .text_sm()
                    .text_color(rgb(0x8db8da))
                    .child(format!(
                        "{status} | WGPU renders offscreen; GPUI presents the read-back frame"
                    )),
            )
            .child(
                div()
                    .px_5()
                    .pb_3()
                    .text_xs()
                    .text_color(rgb(0x8db8da))
                    .child(
                        "Keys: Space pause | Left/Right rotate | Up/Down speed | F/T/I views | R reset",
                    ),
            )
    }
}

fn toolbar_button<F>(label: &'static str, handler: F) -> impl IntoElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    div()
        .id(label)
        .rounded_md()
        .bg(rgb(0x163047))
        .hover(|style| style.bg(rgb(0x214563)))
        .px_3()
        .py_2()
        .text_sm()
        .child(label)
        .on_click(handler)
}

fn adjusted_rotation_speed(speed: f32, delta: f32) -> f32 {
    (speed + delta).clamp(0.0, MAX_ROTATION_SPEED)
}

fn pointer_orbit_delta(previous_position: [f32; 2], current_position: [f32; 2]) -> [f32; 2] {
    [
        (current_position[0] - previous_position[0]) * 0.01,
        (current_position[1] - previous_position[1]) * 0.01,
    ]
}

fn rgba_frame_to_gpui(mut pixels: Vec<u8>) -> anyhow::Result<Arc<RenderImage>> {
    let expected_length = u64::from(FRAME_WIDTH)
        .checked_mul(u64::from(FRAME_HEIGHT))
        .and_then(|pixel_count| pixel_count.checked_mul(4))
        .context("WGPU image dimensions overflowed")?;
    ensure!(
        u64::try_from(pixels.len()).context("WGPU image size exceeds address space")?
            == expected_length,
        "WGPU returned an image buffer with an unexpected size"
    );
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image = RgbaImage::from_raw(FRAME_WIDTH, FRAME_HEIGHT, pixels)
        .context("Could not construct the GPUI image from WGPU pixels")?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(image)])))
}

fn default_scene() -> Vec<StressSceneObject> {
    vec![
        StressSceneObject {
            name: "Cube".to_owned(),
            mesh: Mesh::cube(),
            transform: Transform::new([-0.75, 0.0, 0.0], [0.0, 0.0, 0.0], [0.55, 0.55, 0.55]),
        },
        StressSceneObject {
            name: "Pyramid".to_owned(),
            mesh: Mesh::pyramid(),
            transform: Transform::new([0.75, -0.15, 0.0], [0.0, 0.3, 0.0], [0.55, 0.55, 0.55]),
        },
    ]
}

fn parse_arguments(arguments: impl IntoIterator<Item = String>) -> anyhow::Result<Option<PathBuf>> {
    let arguments: Vec<_> = arguments.into_iter().collect();
    match arguments.as_slice() {
        [] => Ok(None),
        [flag, path] if flag == "--obj" && !path.trim().is_empty() => Ok(Some(PathBuf::from(path))),
        _ => anyhow::bail!("Usage: forge-reality-wgpu-gpui [--obj <file.obj>]"),
    }
}

fn load_obj_scene(path: &Path) -> anyhow::Result<Vec<StressSceneObject>> {
    let source = bounded_read::read_text(path, limits::MAX_OBJ_BYTES)?;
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
    ensure!(
        largest_extent.is_finite() && largest_extent > f32::EPSILON,
        "OBJ mesh has no measurable size"
    );
    let scale = 2.0 / largest_extent;
    let translation =
        std::array::from_fn(|axis| -(minimum[axis] * 0.5 + maximum[axis] * 0.5) * scale);
    ensure!(
        scale.is_finite() && translation.iter().all(|coordinate| coordinate.is_finite()),
        "OBJ mesh bounds cannot be normalized"
    );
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

fn main() -> anyhow::Result<()> {
    let obj_path = parse_arguments(std::env::args().skip(1))?;
    application().run(|cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("space", TogglePause, Some("WgpuHost")),
            KeyBinding::new("left", RotateLeft, Some("WgpuHost")),
            KeyBinding::new("right", RotateRight, Some("WgpuHost")),
            KeyBinding::new("up", IncreaseRotationSpeed, Some("WgpuHost")),
            KeyBinding::new("down", DecreaseRotationSpeed, Some("WgpuHost")),
            KeyBinding::new("r", ResetView, Some("WgpuHost")),
            KeyBinding::new("f", FrontView, Some("WgpuHost")),
            KeyBinding::new("t", TopView, Some("WgpuHost")),
            KeyBinding::new("i", IsometricView, Some("WgpuHost")),
        ]);
        let bounds = Bounds::centered(None, size(px(1100.0), px(760.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| WgpuHost::new(window, cx, obj_path)),
        );
        cx.spawn(async move |cx| match window.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => eprintln!("Could not open WGPU-in-GPUI preview: {error}"),
        })
        .detach();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use forge_reality_engine::{Mesh, parse_obj};

    use super::{adjusted_rotation_speed, obj_scene, parse_arguments, pointer_orbit_delta};

    #[test]
    fn obj_option_builds_a_centered_and_normalized_scene_object() {
        let (_, mesh) =
            parse_obj("v -4 0 0\nv 4 0 0\nv 0 2 0\nf 1 2 3\n").expect("valid OBJ should parse");
        let scene = obj_scene(mesh, "Imported OBJ", "sample").expect("mesh should normalize");

        assert_eq!(scene.len(), 1);
        assert_eq!(scene[0].name, "sample");
        assert_eq!(
            scene[0].transform.transform_point([0.0, 1.0, 0.0]),
            [0.0, 0.0, 0.0]
        );
        assert_eq!(
            parse_arguments(["--obj".to_owned(), "model.obj".to_owned()])
                .expect("OBJ option should parse"),
            Some(PathBuf::from("model.obj"))
        );
    }

    #[test]
    fn rejects_obj_meshes_without_a_measurable_size() {
        let mesh = Mesh::new(
            vec![[1.0, 1.0, 1.0]; 3],
            vec![forge_reality_engine::MeshFace::new(vec![0, 1, 2], 0xffffff)],
        )
        .expect("face indices should be valid");

        assert!(obj_scene(mesh, "point", "point").is_err());
    }

    #[test]
    fn rejects_invalid_command_line_arguments() {
        assert!(parse_arguments(["--obj".to_owned()]).is_err());
        assert!(parse_arguments(["--obj".to_owned(), " ".to_owned()]).is_err());
        assert_eq!(
            parse_arguments([]).expect("no arguments should be valid"),
            None
        );
    }

    #[test]
    fn rotation_speed_changes_stay_within_supported_range() {
        assert_eq!(adjusted_rotation_speed(0.1, -0.2), 0.0);
        assert_eq!(adjusted_rotation_speed(1.9, 0.2), 2.0);
        assert_eq!(adjusted_rotation_speed(1.0, 0.2), 1.2);
    }

    #[test]
    fn pointer_motion_maps_to_horizontal_and_vertical_orbit() {
        let [horizontal, vertical] = pointer_orbit_delta([20.0, 30.0], [40.0, 10.0]);
        assert!((horizontal - 0.2).abs() < f32::EPSILON);
        assert!((vertical + 0.2).abs() < f32::EPSILON);
    }
}
