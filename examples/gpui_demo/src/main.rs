// SPDX-License-Identifier: GPL-3.0-or-later
//! The CPU-projected GPUI demo.

use std::rc::Rc;
use std::time::Duration;

use forge_reality_engine::{Camera, Mesh, ProjectedMesh, Transform};
use gpui::{
    App, AppContext as _, Bounds, Context, FocusHandle, Focusable, FontWeight, IntoElement,
    KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Render,
    ScrollEvent, Window, WindowBounds, WindowOptions, actions, canvas, div, point, prelude::*, px,
    rgb, size,
};
use gpui_platform::application;

actions!(
    cube_demo,
    [
        /// Start or stop the automatic rotation.
        ToggleRotation,
        /// Turn the view left.
        RotateLeft,
        /// Turn the view right.
        RotateRight,
        /// Rotate faster.
        IncreaseRotationSpeed,
        /// Rotate more slowly.
        DecreaseRotationSpeed,
        /// Put the view back as it started.
        ResetCube,
        /// Look from the front.
        FrontView,
        /// Look from above.
        TopView,
        /// Look from the isometric angle.
        IsometricView,
        /// Show or hide the grid.
        ToggleGrid
    ]
);

struct CubeDemo {
    focus_handle: FocusHandle,
    camera: Camera,
    scene: Rc<Vec<SceneObject>>,
    rotation_speed: f32,
    paused: bool,
    show_grid: bool,
    last_pointer_position: Option<[f32; 2]>,
}

#[derive(Clone)]
struct SceneObject {
    mesh: Mesh,
    transform: Transform,
}

impl CubeDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                if this
                    .update(cx, |demo, cx| {
                        if !demo.paused {
                            demo.camera.orbit(demo.rotation_speed / 60.0, 0.0);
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

        Self {
            focus_handle,
            camera: Camera::default(),
            scene: Rc::new(vec![
                SceneObject {
                    mesh: Mesh::cube(),
                    transform: Transform::new([-1.25, 0.0, 0.0], [0.0, 0.0, 0.0], [0.6, 0.6, 0.6]),
                },
                SceneObject {
                    mesh: Mesh::pyramid(),
                    transform: Transform::new([1.25, -0.3, 0.0], [0.0, 0.3, 0.0], [0.6, 0.6, 0.6]),
                },
            ]),
            rotation_speed: 0.8,
            paused: false,
            show_grid: true,
            last_pointer_position: None,
        }
    }

    fn toggle_rotation(
        &mut self,
        _: &ToggleRotation,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.paused = !self.paused;
        cx.notify();
    }

    fn rotate_left(&mut self, _: &RotateLeft, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera.orbit(-0.2, 0.0);
        cx.notify();
    }

    fn rotate_right(&mut self, _: &RotateRight, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera.orbit(0.2, 0.0);
        cx.notify();
    }

    fn increase_rotation_speed(
        &mut self,
        _: &IncreaseRotationSpeed,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rotation_speed = (self.rotation_speed + 0.2).min(2.0);
        cx.notify();
    }

    fn decrease_rotation_speed(
        &mut self,
        _: &DecreaseRotationSpeed,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rotation_speed = (self.rotation_speed - 0.2).max(-2.0);
        cx.notify();
    }

    fn reset_cube(&mut self, _: &ResetCube, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::default();
        self.rotation_speed = 0.8;
        self.paused = false;
        cx.notify();
    }

    fn set_front_view(&mut self, _: &FrontView, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::front();
        self.paused = true;
        cx.notify();
    }

    fn set_top_view(&mut self, _: &TopView, _window: &mut Window, cx: &mut Context<Self>) {
        self.camera = Camera::top();
        self.paused = true;
        cx.notify();
    }

    fn set_isometric_view(
        &mut self,
        _: &IsometricView,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.camera = Camera::isometric();
        self.paused = true;
        cx.notify();
    }

    fn toggle_grid(&mut self, _: &ToggleGrid, _window: &mut Window, cx: &mut Context<Self>) {
        self.show_grid = !self.show_grid;
        cx.notify();
    }

    fn begin_orbit(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Left {
            self.last_pointer_position =
                Some([event.position.x.as_f32(), event.position.y.as_f32()]);
        }
        cx.notify();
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
            let horizontal_delta = (current_position[0] - previous_position[0]) * 0.01;
            let vertical_delta = (current_position[1] - previous_position[1]) * 0.01;
            self.camera.orbit(horizontal_delta, vertical_delta);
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

impl Focusable for CubeDemo {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for CubeDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let camera = self.camera;
        let rotation_speed = self.rotation_speed;
        let paused = self.paused;
        let show_grid = self.show_grid;
        let scene = Rc::clone(&self.scene);

        div()
            .id("cube-demo")
            .key_context("CubeDemo")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::toggle_rotation))
            .on_action(cx.listener(Self::rotate_left))
            .on_action(cx.listener(Self::rotate_right))
            .on_action(cx.listener(Self::increase_rotation_speed))
            .on_action(cx.listener(Self::decrease_rotation_speed))
            .on_action(cx.listener(Self::reset_cube))
            .on_action(cx.listener(Self::set_front_view))
            .on_action(cx.listener(Self::set_top_view))
            .on_action(cx.listener(Self::set_isometric_view))
            .on_action(cx.listener(Self::toggle_grid))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x07111f))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_6()
                    .py_4()
                    .text_color(rgb(0xdcecff))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Forge Reality Engine | Mesh + Transform"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0x8db8da))
                            .child(format!(
                                "{} | speed {rotation_speed:.1} rad/s | zoom {:.0}%",
                                if paused { "Paused" } else { "Rotating" },
                                camera.zoom * 100.0
                            )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::begin_orbit))
                    .on_mouse_move(cx.listener(Self::orbit_pointer))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::end_orbit))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end_orbit))
                    .on_scroll(cx.listener(Self::zoom_camera))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                let width = bounds.size.width.as_f32();
                                let height = bounds.size.height.as_f32();
                                let projected = scene
                                    .iter()
                                    .map(|object| {
                                        object.mesh.project(
                                            &camera,
                                            &object.transform,
                                            width,
                                            height,
                                        )
                                    })
                                    .collect();
                                (projected, camera, show_grid)
                            },
                            paint_viewport,
                        )
                        .size_full(),
                    ),
            )
            .child(
                div()
                    .px_6()
                    .py_3()
                    .text_sm()
                    .text_color(rgb(0x8db8da))
                    .child(
                        "Cube + pyramid | Drag: orbit | Wheel: zoom | F/T/I: view | G: grid | Space: pause | Up/Down: speed | R: reset",
                    ),
            )
    }
}

fn paint_viewport(
    bounds: Bounds<gpui::Pixels>,
    (projected_meshes, camera, show_grid): (Vec<ProjectedMesh>, Camera, bool),
    window: &mut Window,
    _cx: &mut App,
) {
    let origin = bounds.origin;
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();

    if show_grid {
        paint_grid(origin, width, height, &camera, window);
    }

    let mut face_order = projected_meshes
        .iter()
        .enumerate()
        .flat_map(|(mesh_index, mesh)| {
            mesh.faces
                .iter()
                .enumerate()
                .map(move |(face_index, face)| (face.depth, mesh_index, face_index))
        })
        .collect::<Vec<_>>();
    face_order.sort_by(|left, right| left.0.total_cmp(&right.0));

    for (_, mesh_index, face_index) in face_order {
        let face = &projected_meshes[mesh_index].faces[face_index];
        let mut path = PathBuilder::fill();
        path.move_to(point(
            origin.x + px(face.points[0][0]),
            origin.y + px(face.points[0][1]),
        ));
        for vertex in face.points.iter().skip(1) {
            path.line_to(point(origin.x + px(vertex[0]), origin.y + px(vertex[1])));
        }
        path.close();

        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(face.color));
        }
    }

    for mesh in &projected_meshes {
        let mut outline = PathBuilder::stroke(px(2.0));
        for [start, end] in &mesh.edges {
            let Some(start_point) = mesh.vertices.get(*start) else {
                continue;
            };
            let Some(end_point) = mesh.vertices.get(*end) else {
                continue;
            };
            outline.move_to(point(
                origin.x + px(start_point[0]),
                origin.y + px(start_point[1]),
            ));
            outline.line_to(point(
                origin.x + px(end_point[0]),
                origin.y + px(end_point[1]),
            ));
        }

        if let Ok(path) = outline.build() {
            window.paint_path(path, rgb(0x79edff));
        }
    }
}

fn paint_grid(
    origin: gpui::Point<gpui::Pixels>,
    width: f32,
    height: f32,
    camera: &Camera,
    window: &mut Window,
) {
    let mut grid = PathBuilder::stroke(px(1.0));
    for step in -5..=5 {
        let coordinate = step as f32 * 0.5;
        let x_start = camera.project_point([-2.5, -1.05, coordinate], width, height);
        let x_end = camera.project_point([2.5, -1.05, coordinate], width, height);
        let z_start = camera.project_point([coordinate, -1.05, -2.5], width, height);
        let z_end = camera.project_point([coordinate, -1.05, 2.5], width, height);
        grid.move_to(point(origin.x + px(x_start[0]), origin.y + px(x_start[1])));
        grid.line_to(point(origin.x + px(x_end[0]), origin.y + px(x_end[1])));
        grid.move_to(point(origin.x + px(z_start[0]), origin.y + px(z_start[1])));
        grid.line_to(point(origin.x + px(z_end[0]), origin.y + px(z_end[1])));
    }

    if let Ok(path) = grid.build() {
        window.paint_path(path, rgb(0x173047));
    }
}

fn main() {
    application().run(|cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("space", ToggleRotation, Some("CubeDemo")),
            KeyBinding::new("left", RotateLeft, Some("CubeDemo")),
            KeyBinding::new("right", RotateRight, Some("CubeDemo")),
            KeyBinding::new("up", IncreaseRotationSpeed, Some("CubeDemo")),
            KeyBinding::new("down", DecreaseRotationSpeed, Some("CubeDemo")),
            KeyBinding::new("r", ResetCube, Some("CubeDemo")),
            KeyBinding::new("f", FrontView, Some("CubeDemo")),
            KeyBinding::new("t", TopView, Some("CubeDemo")),
            KeyBinding::new("i", IsometricView, Some("CubeDemo")),
            KeyBinding::new("g", ToggleGrid, Some("CubeDemo")),
        ]);
        let bounds = Bounds::centered(None, size(px(1000.0), px(720.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| CubeDemo::new(window, cx)),
        );
        cx.spawn(async move |cx| match window.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => eprintln!("Could not open Forge Reality Engine demo window: {error}"),
        })
        .detach();
    });
}
