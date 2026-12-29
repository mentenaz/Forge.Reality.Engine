// SPDX-License-Identifier: GPL-3.0-or-later
//! Stress scene: a floor 5x wider than the main demo, filled with shapes.
//!
//! cargo run -p forge-reality-engine-demo --example stress --release

use std::cell::Cell;
use std::f32::consts::PI;
use std::rc::Rc;
use std::time::{Duration, Instant};

use forge_reality_engine::{Camera, ProjectedMesh, StressSceneObject, build_stress_scene};
use gpui::{
    App, AppContext as _, Bounds, Context, FocusHandle, IntoElement, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point, Render, ScrollEvent, Window,
    WindowBounds, WindowOptions, actions, canvas, div, point, prelude::*, px, rgb, size,
};
use gpui_platform::application;

actions!(
    stress_demo,
    [
        /// Start or stop the automatic rotation.
        ToggleRotation,
        /// Look from the front.
        FrontView,
        /// Look from above.
        TopView,
        /// Look from the isometric angle.
        IsometricView,
        /// Show or hide the grid.
        ToggleGrid,
        /// Put the view back as it started.
        ResetView,
        /// Show 25 objects.
        Small,
        /// Show 100 objects.
        Medium,
        /// Show 400 objects.
        Large
    ]
);

const WORLD_SCALE: f32 = 5.0;
/// Half the floor width, in world units (the main demo uses 2.5).
const FLOOR_HALF: f32 = 12.5;

// The engine's presets use negative pitch, which looks from underneath, so
// this demo defines its own views from above.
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

struct StressDemo {
    focus_handle: FocusHandle,
    camera: Camera,
    scene: Rc<Vec<StressSceneObject>>,
    paused: bool,
    show_grid: bool,
    last_pointer: Option<[f32; 2]>,
    /// CPU time of the previous frame: projection, sorting and path building.
    /// GPU time is not included.
    frame_ms: Rc<Cell<f32>>,
}

impl StressDemo {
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
                            demo.camera.orbit(0.4 / 60.0, 0.0);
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

        let mut demo = Self {
            focus_handle,
            camera: isometric_view(),
            scene: Rc::new(Vec::new()),
            paused: false,
            show_grid: true,
            last_pointer: None,
            frame_ms: Rc::new(Cell::new(0.0)),
        };
        demo.load(5, cx);
        demo
    }

    fn load(&mut self, per_side: usize, cx: &mut Context<Self>) {
        match build_stress_scene(per_side) {
            Ok(scene) => self.scene = Rc::new(scene),
            Err(error) => eprintln!("Could not build the scene: {error}"),
        }
        cx.notify();
    }

    fn set_view(&mut self, camera: Camera, cx: &mut Context<Self>) {
        self.camera = camera;
        self.paused = true;
        cx.notify();
    }
}

impl Render for StressDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let camera = self.camera;
        let show_grid = self.show_grid;
        let scene = Rc::clone(&self.scene);
        let frame_ms = Rc::clone(&self.frame_ms);
        let faces: usize = scene.iter().map(|object| object.mesh.faces().len()).sum();
        let status = format!(
            "{} shapes | {faces} faces | CPU {:.1} ms | zoom {:.0}%",
            scene.len(),
            self.frame_ms.get(),
            camera.zoom * 100.0
        );

        div()
            .key_context("StressDemo")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|demo, _: &ToggleRotation, _, cx| {
                demo.paused = !demo.paused;
                cx.notify();
            }))
            .on_action(cx.listener(|demo, _: &FrontView, _, cx| demo.set_view(Camera::front(), cx)))
            .on_action(cx.listener(|demo, _: &TopView, _, cx| demo.set_view(top_view(), cx)))
            .on_action(cx.listener(|demo, _: &IsometricView, _, cx| {
                demo.set_view(isometric_view(), cx)
            }))
            .on_action(cx.listener(|demo, _: &ToggleGrid, _, cx| {
                demo.show_grid = !demo.show_grid;
                cx.notify();
            }))
            .on_action(cx.listener(|demo, _: &ResetView, _, cx| {
                demo.camera = isometric_view();
                demo.paused = false;
                cx.notify();
            }))
            .on_action(cx.listener(|demo, _: &Small, _, cx| demo.load(5, cx)))
            .on_action(cx.listener(|demo, _: &Medium, _, cx| demo.load(10, cx)))
            .on_action(cx.listener(|demo, _: &Large, _, cx| demo.load(20, cx)))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x07111f))
            .text_color(rgb(0x8db8da))
            .text_sm()
            .child(div().px_6().py_3().child(status))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|demo, event: &MouseDownEvent, _, _| {
                            demo.last_pointer =
                                Some([event.position.x.as_f32(), event.position.y.as_f32()]);
                        }),
                    )
                    .on_mouse_move(cx.listener(|demo, event: &MouseMoveEvent, _, cx| {
                        if event.pressed_button != Some(MouseButton::Left) {
                            demo.last_pointer = None;
                            return;
                        }
                        let current = [event.position.x.as_f32(), event.position.y.as_f32()];
                        if let Some(previous) = demo.last_pointer {
                            demo.camera.orbit(
                                (current[0] - previous[0]) * 0.01,
                                (current[1] - previous[1]) * 0.01,
                            );
                            cx.notify();
                        }
                        demo.last_pointer = Some(current);
                    }))
                    .on_scroll(cx.listener(|demo, event: &ScrollEvent, _, cx| {
                        let delta = event.delta.pixel_delta(px(40.0)).y.as_f32();
                        demo.camera.zoom_by((-delta * 0.002).exp());
                        cx.notify();
                    }))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                let started = Instant::now();
                                let width = bounds.size.width.as_f32();
                                let height = bounds.size.height.as_f32();
                                let projected: Vec<ProjectedMesh> = scene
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
                                (projected, started)
                            },
                            move |bounds, (projected, started), window, _| {
                                paint_scene(bounds, &projected, &camera, show_grid, window);
                                frame_ms.set(started.elapsed().as_secs_f32() * 1000.0);
                            },
                        )
                        .size_full(),
                    ),
            )
            .child(div().px_6().py_3().child(
                "1/2/3: 25, 100, 400 shapes | Drag: orbit | Wheel: zoom | F/T/I: view | G: grid | Space: pause | R: reset",
            ))
    }
}

fn paint_scene(
    bounds: Bounds<Pixels>,
    meshes: &[ProjectedMesh],
    camera: &Camera,
    show_grid: bool,
    window: &mut Window,
) {
    let origin = bounds.origin;
    if show_grid {
        paint_grid(bounds, camera, window);
    }

    // Every shape here is closed, so faces turned away are never seen.
    let mut faces: Vec<_> = meshes
        .iter()
        .flat_map(|mesh| mesh.faces.iter())
        .filter(|face| face.visible)
        .collect();
    faces.sort_by(|left, right| left.depth.total_cmp(&right.depth));

    // Outline each face straight after filling it, so nearer faces cover the
    // outlines of farther ones.
    for face in faces {
        let mut fill = PathBuilder::fill();
        let mut outline = PathBuilder::stroke(px(1.0));
        trace(&mut fill, origin, &face.points);
        trace(&mut outline, origin, &face.points);
        if let Ok(path) = fill.build() {
            window.paint_path(path, rgb(face.color));
        }
        if let Ok(path) = outline.build() {
            window.paint_path(path, rgb(0x79edff));
        }
    }
}

fn trace(path: &mut PathBuilder, origin: Point<Pixels>, points: &[[f32; 2]]) {
    let at = |[x, y]: [f32; 2]| point(origin.x + px(x), origin.y + px(y));
    let mut points = points.iter().copied();
    if let Some(first) = points.next() {
        path.move_to(at(first));
        for next in points {
            path.line_to(at(next));
        }
        path.close();
    }
}

fn paint_grid(bounds: Bounds<Pixels>, camera: &Camera, window: &mut Window) {
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    let half = FLOOR_HALF / WORLD_SCALE;
    let at = |x: f32, z: f32| {
        let [sx, sy] = camera.project_point([x, 0.0, z], width, height);
        point(bounds.origin.x + px(sx), bounds.origin.y + px(sy))
    };
    let mut grid = PathBuilder::stroke(px(1.0));
    for step in -10..=10 {
        let line = step as f32 * half / 10.0;
        grid.move_to(at(-half, line));
        grid.line_to(at(half, line));
        grid.move_to(at(line, -half));
        grid.line_to(at(line, half));
    }
    if let Ok(path) = grid.build() {
        window.paint_path(path, rgb(0x173047));
    }
}

fn main() {
    application().run(|cx: &mut App| {
        let context = Some("StressDemo");
        cx.bind_keys([
            KeyBinding::new("space", ToggleRotation, context),
            KeyBinding::new("f", FrontView, context),
            KeyBinding::new("t", TopView, context),
            KeyBinding::new("i", IsometricView, context),
            KeyBinding::new("g", ToggleGrid, context),
            KeyBinding::new("r", ResetView, context),
            KeyBinding::new("1", Small, context),
            KeyBinding::new("2", Medium, context),
            KeyBinding::new("3", Large, context),
        ]);
        let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| StressDemo::new(window, cx)),
        );
        cx.spawn(async move |cx| match window.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => eprintln!("Could not open the stress demo window: {error}"),
        })
        .detach();
    });
}
