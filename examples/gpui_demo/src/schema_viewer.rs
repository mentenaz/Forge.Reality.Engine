// SPDX-License-Identifier: GPL-3.0-or-later
//! Interactive 3D navigation of a database schema using the Forge Reality
//! Engine. Projection and picking come from the engine crate; this file only
//! paints and handles GPUI input.

use std::rc::Rc;
use std::time::Duration;

use forge_reality_engine::{
    Camera, Minimap, ProjectedMesh, SchemaMatch, SchemaScene, box_screen_bounds, parse_schema,
};
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, FontWeight, IntoElement, KeyBinding,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Render,
    ScrollEvent, Window, WindowBounds, WindowOptions, actions, canvas, div, point, prelude::*, px,
    rgb, size,
};
use gpui_platform::application;

#[path = "viewer_common.rs"]
mod viewer_common;

use viewer_common::{
    MINIMAP_PADDING, MiniRect, SearchKey, dim, edit_query, minimap_rect, paint_minimap, truncate,
};

const DEFAULT_SCHEMA: &str = "examples/schemas/memory.json";
const CLICK_SLOP: f32 = 4.0;
const SELECTED_COLOR: u32 = 0xffd24a;
const LINK_COLOR: u32 = 0x79edff;
const DIMMED_LINK_COLOR: u32 = 0x1f3b52;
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
    selected: Option<usize>,
    last_pointer: Option<[f32; 2]>,
    press_origin: Option<[f32; 2]>,
    drag_mode: Option<DragMode>,
    focus_goal: Option<[f32; 3]>,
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
            selected: None,
            last_pointer: None,
            press_origin: None,
            drag_mode: None,
            focus_goal: None,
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
        self.selected = None;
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

    fn focus_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(center) = self
            .selected
            .and_then(|index| self.scene.node_center(index))
        {
            self.focus_goal = Some(center);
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
                    self.camera.pan_pixels(
                        delta[0],
                        delta[1],
                        viewport.width.as_f32(),
                        viewport.height.as_f32(),
                    );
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
        self.selected = self.scene.pick(
            &self.camera,
            position[0],
            position[1],
            viewport.width.as_f32(),
            viewport.height.as_f32(),
        );
        if event.click_count >= 2 {
            self.focus_selected(cx);
        }
        cx.notify();
    }

    /// Minimap and world bounds for the current window size.
    fn minimap_for(&self, window: &Window) -> Option<(Minimap, [f32; 2], [f32; 2], f32, f32)> {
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
                    self.selected = Some(table);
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
        match self.selected {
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
            self.selected = Some(self.selected.map_or(0, |index| (index + 1) % count));
            self.focus_selected(cx);
            cx.notify();
        }
    }

    fn focus_selected_action(&mut self, _: &FocusSelected, _: &mut Window, cx: &mut Context<Self>) {
        self.focus_selected(cx);
    }

    fn clear_selection(&mut self, _: &ClearSelection, _: &mut Window, cx: &mut Context<Self>) {
        self.selected = None;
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
        let selected = self.selected;
        let scene = Rc::clone(&self.scene);
        let viewport = window.viewport_size();
        let (width, height) = (viewport.width.as_f32(), viewport.height.as_f32());

        let emphases = self.emphases();

        // One index per frame answers every label-occlusion question quickly.
        let screen_index = scene.screen_index(&camera, width, height);

        let labels = scene
            .nodes()
            .iter()
            .filter_map(|node| {
                let mut top = node.transform.translation;
                top[1] += node.transform.scale[1] + 0.12;
                let [x, y] = camera.project_point(top, width, height);
                if !(x >= -100.0 && x <= width + 100.0 && y >= -20.0 && y <= height + 20.0) {
                    return None;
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
                    return None;
                }
                let color = match emphases[node.table_index] {
                    Emphasis::Selected => SELECTED_COLOR,
                    Emphasis::Dimmed => 0x4a6580,
                    Emphasis::Normal | Emphasis::Related => 0xdcecff,
                };
                Some(
                    div()
                        .absolute()
                        .left(px(x - 90.0))
                        .top(px(y - 18.0))
                        .w(px(180.0))
                        .text_center()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .child(scene.schema().tables[node.table_index].name.clone()),
                )
            })
            .collect::<Vec<_>>();

        let link_labels = scene
            .links()
            .iter()
            .zip(&scene.schema().relations)
            .enumerate()
            .filter_map(|(link_index, (&(from, to), relation))| {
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
                let color = match selected {
                    Some(index) if index == from || index == to => SELECTED_COLOR,
                    Some(_) => DIMMED_LINK_COLOR,
                    None => LINK_COLOR,
                };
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

        let detail = selected.and_then(|index| {
            let table = scene.schema().tables.get(index)?;
            let column_links = scene.column_links(index);
            Some(
                div()
                    .absolute()
                    .right(px(16.0))
                    .top(px(16.0))
                    .w(px(340.0))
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

            let lines: Vec<([f32; 2], [f32; 2], u32)> = scene
                .links()
                .iter()
                .filter_map(|&(from, to)| {
                    let a = scene.node_center(from)?;
                    let b = scene.node_center(to)?;
                    let dimmed =
                        emphases[from] == Emphasis::Dimmed || emphases[to] == Emphasis::Dimmed;
                    Some((
                        map.to_panel([a[0], a[2]]),
                        map.to_panel([b[0], b[2]]),
                        if dimmed { dim(LINK_COLOR) } else { LINK_COLOR },
                    ))
                })
                .collect();

            // The ground area currently on screen, when the view looks down.
            let view_area: Option<Vec<[f32; 2]>> =
                [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]]
                    .iter()
                    .map(|corner| {
                        camera
                            .unproject_to_plane(*corner, width, height, 0.0)
                            .map(|ground| {
                                let at = map.to_panel([ground[0], ground[2]]);
                                [
                                    at[0].clamp(0.0, panel_width),
                                    at[1].clamp(0.0, panel_height),
                                ]
                            })
                    })
                    .collect();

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
                        // Off-screen tables are not projected or painted.
                        paint_scene
                            .nodes()
                            .iter()
                            .filter_map(|node| {
                                let [x0, y0, x1, y1] =
                                    box_screen_bounds(&camera, &node.transform, w, h);
                                if x1 < 0.0 || y1 < 0.0 || x0 > w || y0 > h {
                                    return None;
                                }
                                Some((
                                    node.table_index,
                                    paint_scene.box_mesh().project(&camera, &node.transform, w, h),
                                ))
                            })
                            .collect::<Vec<_>>()
                    },
                    move |bounds, projected, window, _| {
                        paint_viewport(
                            bounds,
                            &projected,
                            &scene,
                            &camera,
                            selected,
                            &emphases,
                            window,
                        )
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
                    .left(px(16.0))
                    .bottom(px(12.0))
                    .text_sm()
                    .text_color(rgb(0x8db8da))
                    .child(
                        "Drag: orbit | Right/Shift/Ctrl-drag: pan | Wheel: zoom | Click: select | Double-click/Enter/N: focus | Esc: clear | Minimap: click, drag or scroll | /: search | A: fit all | F/T/I: views | R: reset",
                    ),
            )
    }
}

fn paint_viewport(
    bounds: Bounds<gpui::Pixels>,
    projected: &[(usize, ProjectedMesh)],
    scene: &SchemaScene,
    camera: &Camera,
    selected: Option<usize>,
    emphases: &[Emphasis],
    window: &mut Window,
) {
    let origin = bounds.origin;
    let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
    let to_point = |p: [f32; 2]| point(origin.x + px(p[0]), origin.y + px(p[1]));

    // Relation links first so table boxes cover anything behind them. Links
    // touching the selection are highlighted and the rest are dimmed.
    let mut normal = PathBuilder::stroke(px(1.5));
    let mut dimmed = PathBuilder::stroke(px(1.0));
    let mut highlighted = PathBuilder::stroke(px(2.5));
    for (link_index, &(from, to)) in scene.links().iter().enumerate() {
        let Some((start, end)) = scene.link_anchors(link_index) else {
            continue;
        };
        let start = camera.project_point(start, width, height);
        let end = camera.project_point(end, width, height);
        let builder = match selected {
            Some(index) if index == from || index == to => &mut highlighted,
            Some(_) => &mut dimmed,
            None => &mut normal,
        };
        builder.move_to(to_point(start));
        builder.line_to(to_point(end));

        // Arrowhead at the `to` end, pointing along from -> to.
        let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
        let length = dx.hypot(dy);
        if length > ARROW_LENGTH {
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
    for (builder, color) in [
        (dimmed, DIMMED_LINK_COLOR),
        (normal, LINK_COLOR),
        (highlighted, SELECTED_COLOR),
    ] {
        if let Ok(path) = builder.build() {
            window.paint_path(path, rgb(color));
        }
    }

    // Paint each table as a unit (faces, then outline), far to near, so the
    // edges of a box behind another are covered by the nearer box.
    let mut order = projected.iter().collect::<Vec<_>>();
    let mesh_depth = |mesh: &ProjectedMesh| {
        mesh.faces.iter().map(|face| face.depth).sum::<f32>() / mesh.faces.len().max(1) as f32
    };
    order.sort_by(|left, right| mesh_depth(&left.1).total_cmp(&mesh_depth(&right.1)));

    for (index, mesh) in order {
        let emphasis = emphases[*index];
        let mut faces = mesh.faces.iter().collect::<Vec<_>>();
        faces.sort_by(|left, right| left.depth.total_cmp(&right.depth));
        for face in faces {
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
                    face.color
                };
                window.paint_path(path, rgb(color));
            }
        }

        let (width_px, color) = match emphasis {
            Emphasis::Selected => (3.0, SELECTED_COLOR),
            Emphasis::Related => (2.5, LINK_COLOR),
            Emphasis::Dimmed => (1.0, dim(LINK_COLOR)),
            Emphasis::Normal => (1.5, LINK_COLOR),
        };
        let mut outline = PathBuilder::stroke(px(width_px));
        for [start, end] in &mesh.edges {
            let (Some(start), Some(end)) = (mesh.vertices.get(*start), mesh.vertices.get(*end))
            else {
                continue;
            };
            outline.move_to(to_point(*start));
            outline.line_to(to_point(*end));
        }
        if let Ok(path) = outline.build() {
            window.paint_path(path, rgb(color));
        }
    }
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
