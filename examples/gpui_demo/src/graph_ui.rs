// SPDX-License-Identifier: GPL-3.0-or-later
//! The GPUI parts drawn over the rendered picture: names, inspector, search,
//! map and menu.

use forge_reality_engine::{Camera, MARKED_LINK_COLOR, MenuAction};
use gpui::{
    AnyElement, Context, IntoElement, MouseButton, PathBuilder, canvas, div, point, prelude::*, px,
    rgb, rgba,
};
use gpui_component::{
    Icon, IconName, Sizable as _,
    input::{Enter, Escape, Input, MoveDown, MovePageDown, MovePageUp, MoveUp},
};

use crate::Host;

const PANEL_BACKGROUND: u32 = 0x0b121df5;
const ACCENT: u32 = 0x2fb8e6;
const RIM: u32 = 0x2f6f8f;
const TITLE: u32 = 0x4dd1fa;
const HIGHLIGHT: u32 = 0x1f5f86;
const DIVIDER: u32 = 0x2a3a50;
const MAP_BACKGROUND: u32 = 0x090e17;

pub(crate) const PANEL_WIDTH: f32 = 400.0;
pub(crate) const PANEL_MARGIN: f32 = 12.0;
pub(crate) const LINE_HEIGHT: f32 = 18.0;
/// The map's width, height, inner padding and distance from the corner.
pub(crate) const MAP_SIZE: [f32; 2] = [240.0, 190.0];
pub(crate) const MAP_PADDING: f32 = 8.0;
pub(crate) const MENU_ROW: f32 = 22.0;
const MENU_SEPARATOR: f32 = 9.0;
const MENU_PADDING: f32 = 6.0;
/// Roughly a character of the menu's font.
const MENU_CHARACTER: f32 = 7.4;

/// A rectangle in window pixels and its color.
pub(crate) type Block = ([f32; 4], u32);

/// The part of the map that does not follow the camera: background and
/// boxes, as an image of `size` device pixels. Painting thousands of boxes
/// one by one on every frame costs more than the whole 3D picture.
pub(crate) fn map_pixels(
    [left, top]: [f32; 2],
    scale: f32,
    [width, height]: [u32; 2],
    blocks: &[Block],
) -> Vec<u8> {
    let bgra = |color: u32| {
        let [_, red, green, blue] = color.to_be_bytes();
        [blue, green, red, 255]
    };
    let mut pixels = bgra(MAP_BACKGROUND).repeat(width as usize * height as usize);
    let across = |value: f32, origin: f32, limit: u32| {
        (((value - origin) * scale).round().max(0.0) as u32).min(limit)
    };
    for &([x0, y0, x1, y1], color) in blocks {
        let (x0, x1) = (across(x0, left, width), across(x1, left, width));
        let (y0, y1) = (across(y0, top, height), across(y1, top, height));
        // Never so thin that rounding loses a box.
        let x1 = x1.max(x0 + 1).min(width);
        let y1 = y1.max(y0 + 1).min(height);
        let color = bgra(color);
        for y in y0..y1 {
            let row = (y * width) as usize;
            for pixel in pixels[(row + x0 as usize) * 4..(row + x1 as usize) * 4]
                .as_chunks_mut::<4>()
                .0
            {
                *pixel = color;
            }
        }
    }
    pixels
}

/// What of the map follows the camera.
pub(crate) struct MapView {
    pub area: [f32; 4],
    pub outline: Vec<[f32; 2]>,
    /// The point looked at.
    pub cross: Option<[f32; 2]>,
}

/// The camera's outline and the map's rim, painted over the map image in
/// window coordinates.
pub(crate) fn map_overlay(view: MapView) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let origin = bounds.origin;
            let [left, top, right, bottom] = view.area;
            let mut line = |points: &[[f32; 2]], closed: bool, color: u32| {
                let Some((first, rest)) = points.split_first() else {
                    return;
                };
                let at = |p: [f32; 2]| point(origin.x + px(p[0]), origin.y + px(p[1]));
                let mut path = PathBuilder::stroke(px(1.5));
                path.move_to(at(*first));
                for &next in rest {
                    path.line_to(at(next));
                }
                if closed {
                    path.line_to(at(*first));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(color));
                }
            };
            line(&view.outline, true, 0xe8eefc);
            if let Some([x, y]) = view.cross {
                line(&[[x - 4.0, y], [x + 4.0, y]], false, MARKED_LINK_COLOR);
                line(&[[x, y - 4.0], [x, y + 4.0]], false, MARKED_LINK_COLOR);
            }
            let rim = [[left, top], [right, top], [right, bottom], [left, bottom]];
            line(&rim, true, RIM);
        },
    )
    .absolute()
    .size_full()
}

/// A name over its box, with a shadow so it reads on any face.
pub(crate) fn label_element(text: String, [x, y]: [f32; 2], dimmed: bool) -> impl IntoElement {
    let copy = |offset: f32, color: u32| {
        div()
            .absolute()
            .left(px(x + offset))
            .top(px(y + offset))
            .whitespace_nowrap()
            .text_color(rgba(color))
            .child(text.clone())
    };
    let [shadow, face] = if dimmed {
        [0x00000070, 0xf2f6ff55]
    } else {
        [0x000000e0, 0xf2f6ffff]
    };
    div().child(copy(1.0, shadow)).child(copy(0.0, face))
}

/// A relation's cardinality, centred on a point of its line.
pub(crate) fn caption_element(text: String, [x, y]: [f32; 2]) -> impl IntoElement {
    div()
        .absolute()
        .left(px(x - 14.0))
        .top(px(y - 9.0))
        .px_1()
        .rounded_sm()
        .bg(rgba(0x07111fe0))
        .whitespace_nowrap()
        .text_color(rgb(MARKED_LINK_COLOR))
        .child(text)
}

/// The frame shared by the inspector and the search list.
fn panel(id: (&'static str, usize), height: f32) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .absolute()
        .top(px(PANEL_MARGIN))
        .right(px(PANEL_MARGIN))
        .w(px(PANEL_WIDTH))
        .max_h(px((height - 2.0 * PANEL_MARGIN).max(80.0)))
        .p_3()
        .bg(rgba(PANEL_BACKGROUND))
        .border_1()
        .border_l_4()
        .border_color(rgb(ACCENT))
        .rounded_sm()
        // Clicks and the wheel here are not for the scene.
        .occlude()
}

pub(crate) fn inspector_element(
    lines: &[String],
    revision: usize,
    height: f32,
) -> impl IntoElement {
    // A new selection gets a new id, so it starts at the top.
    panel(("inspector", revision), height)
        .overflow_y_scroll()
        .children(lines.iter().enumerate().map(|(number, line)| {
            let indent = line.len() - line.trim_start_matches(' ').len();
            let row = div()
                .min_h(px(LINE_HEIGHT))
                .pl(px(indent as f32 * 7.0))
                .child(line.trim_start().to_owned());
            if number == 0 {
                row.text_color(rgb(TITLE))
            } else {
                row
            }
        }))
}

impl Host {
    pub(crate) fn search_element(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        // One line less, as the text field is taller than a line.
        let rows = Self::search_rows(height).saturating_sub(1);
        let lines = self.search.lines(rows);
        panel(("search", 0), height)
            .overflow_hidden()
            .on_scroll(cx.listener(Self::scroll_search))
            // These keys work the list, so take them before the text field.
            .capture_action(cx.listener(|host, _: &MoveUp, _, cx| host.step_search(-1, cx)))
            .capture_action(cx.listener(|host, _: &MoveDown, _, cx| host.step_search(1, cx)))
            .capture_action(cx.listener(|host, _: &MovePageUp, _, cx| host.step_search(-10, cx)))
            .capture_action(cx.listener(|host, _: &MovePageDown, _, cx| host.step_search(10, cx)))
            .capture_action(cx.listener(|host, _: &Enter, window, cx| {
                cx.stop_propagation();
                host.take_result(window, cx);
            }))
            .capture_action(cx.listener(|host, _: &Escape, _, cx| {
                cx.stop_propagation();
                host.searching = false;
                cx.notify();
            }))
            .children(lines.into_iter().enumerate().map(|(number, line)| {
                // The second line is the query: a real text field.
                if number == 1 {
                    return div()
                        .py_1()
                        .child(
                            Input::new(&self.query_input)
                                .small()
                                .prefix(Icon::new(IconName::Search))
                                .cleanable(true),
                        )
                        .into_any_element();
                }
                let result = self.search.result_at(number, rows);
                let chosen = line.starts_with("> ");
                let mut row = div()
                    .id(("result", number))
                    .h(px(LINE_HEIGHT))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(line);
                if number == 0 {
                    row = row.text_color(rgb(TITLE));
                }
                if let Some(result) = result {
                    row = row
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(DIVIDER)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |host, _, window, cx| {
                                if host.search.choose(result) {
                                    host.take_result(window, cx);
                                }
                            }),
                        );
                    if chosen {
                        row = row.bg(rgb(HIGHLIGHT));
                    }
                }
                row.into_any_element()
            }))
            .into_any_element()
    }

    pub(crate) fn picker_element(
        &self,
        cursor: usize,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = Self::search_rows(height).saturating_sub(3).max(1);
        // Scrolled only as far as keeps the highlight in sight.
        let first = (cursor + 1).saturating_sub(rows);
        panel(("flows", 0), height)
            .overflow_hidden()
            .child(div().text_color(rgb(TITLE)).child("WORKFLOWS"))
            .children(
                self.flows
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take(rows)
                    .map(|(number, flow)| {
                        let mut row = div()
                            .id(("flow", number))
                            .h(px(LINE_HEIGHT))
                            .px_1()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(DIVIDER)))
                            .child(flow.name.clone())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |host, _, window, cx| {
                                    host.picker = None;
                                    host.switch_to(number, window, cx);
                                }),
                            );
                        if number == cursor {
                            row = row.bg(rgb(HIGHLIGHT));
                        }
                        row
                    }),
            )
            .child(
                div()
                    .pt_2()
                    .child("Enter: open  Up/Down: choose  Esc: close"),
            )
            .into_any_element()
    }

    pub(crate) fn menu_element(&self, window_size: [f32; 2], cx: &mut Context<Self>) -> AnyElement {
        let Some((menu, position)) = &self.menu else {
            return div().into_any_element();
        };
        let labels = menu.labels();
        let longest = labels.iter().map(|label| label.chars().count()).max();
        let wide = (longest.unwrap_or(0) as f32 * MENU_CHARACTER + 32.0).max(160.0);
        let tall: f32 = labels
            .iter()
            .map(|label| {
                if label.is_empty() {
                    MENU_SEPARATOR
                } else {
                    MENU_ROW
                }
            })
            .sum::<f32>()
            + 2.0 * MENU_PADDING;
        let left = position[0].min(window_size[0] - wide).max(0.0);
        let top = position[1].min(window_size[1] - tall).max(0.0);
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(wide))
            .py(px(MENU_PADDING))
            .bg(rgba(PANEL_BACKGROUND))
            .border_1()
            .border_color(rgb(RIM))
            .rounded_md()
            .shadow_lg()
            .occlude()
            .children(labels.into_iter().enumerate().map(|(number, label)| {
                if label.is_empty() {
                    // As tall as `MENU_SEPARATOR` with its margins.
                    return div()
                        .h(px(1.0))
                        .my(px((MENU_SEPARATOR - 1.0) / 2.0))
                        .mx_2()
                        .bg(rgb(DIVIDER))
                        .into_any_element();
                }
                let mut row = div()
                    .id(("menu", number))
                    .h(px(MENU_ROW))
                    .px_3()
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .child(label)
                    .on_mouse_move(cx.listener(move |host, _, _, cx| {
                        if let Some((menu, _)) = host.menu.as_mut()
                            && menu.cursor() != number
                            && menu.choose(number)
                        {
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |host, _, window, cx| {
                            if let Some((mut menu, _)) = host.menu.take()
                                && menu.choose(number)
                                && let Some(action) = menu.chosen().cloned()
                            {
                                host.run(action, window, cx);
                            }
                            cx.notify();
                        }),
                    );
                if menu.cursor() == number {
                    row = row.bg(rgb(HIGHLIGHT));
                }
                row.into_any_element()
            }))
            .into_any_element()
    }
}

/// The view direction a menu or key asks for, if it asks for one.
pub(crate) fn view_of(action: &MenuAction, current: Camera) -> Option<Camera> {
    match action {
        MenuAction::WholeGraph => Some(current),
        MenuAction::FrontView => Some(Camera::front()),
        MenuAction::TopView => Some(Camera::top()),
        MenuAction::IsometricView => Some(Camera::isometric()),
        _ => None,
    }
}
