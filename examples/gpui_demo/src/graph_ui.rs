// SPDX-License-Identifier: GPL-3.0-or-later
//! The GPUI parts drawn over the rendered picture: names, inspector, search,
//! map and menu.

use forge_reality_engine::{Camera, MARKED_LINK_COLOR, MenuAction};
use gpui::{
    AnyElement, Bounds, Context, IntoElement, MouseButton, PathBuilder, Pixels, canvas, div, fill,
    point, prelude::*, px, rgb, rgba, size,
};

use crate::Host;

const PANEL_BACKGROUND: u32 = 0x0b121df5;
const ACCENT: u32 = 0x2fb8e6;
const RIM: u32 = 0x2f6f8f;
const TITLE: u32 = 0x4dd1fa;
const HIGHLIGHT: u32 = 0x1f5f86;
const DIVIDER: u32 = 0x2a3a50;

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
type Block = ([f32; 4], u32);

/// What the map shows.
pub(crate) struct MapPicture {
    pub area: [f32; 4],
    pub blocks: Vec<Block>,
    pub outline: Vec<[f32; 2]>,
    /// The point looked at.
    pub cross: Option<[f32; 2]>,
}

fn bounds_of(origin: gpui::Point<Pixels>, [left, top, right, bottom]: [f32; 4]) -> Bounds<Pixels> {
    Bounds::new(
        point(origin.x + px(left), origin.y + px(top)),
        size(px(right - left), px(bottom - top)),
    )
}

/// The map, painted over the whole window in window coordinates.
pub(crate) fn map_element(picture: MapPicture) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let origin = bounds.origin;
            let [left, top, right, bottom] = picture.area;
            window.paint_quad(fill(bounds_of(origin, picture.area), rgba(0x090e17f0)));
            for &(area, color) in &picture.blocks {
                window.paint_quad(fill(bounds_of(origin, area), rgb(color)));
            }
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
            line(&picture.outline, true, 0xe8eefc);
            if let Some([x, y]) = picture.cross {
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
pub(crate) fn label_element(text: String, [x, y]: [f32; 2]) -> impl IntoElement {
    let copy = |offset: f32, color: u32| {
        div()
            .absolute()
            .left(px(x + offset))
            .top(px(y + offset))
            .whitespace_nowrap()
            .text_color(rgba(color))
            .child(text.clone())
    };
    div()
        .child(copy(1.0, 0x000000e0))
        .child(copy(0.0, 0xf2f6ffff))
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
        let rows = Self::search_rows(height);
        let lines = self.search.lines(rows);
        panel(("search", 0), height)
            .overflow_hidden()
            .on_scroll(cx.listener(Self::scroll_search))
            .children(lines.into_iter().enumerate().map(|(number, line)| {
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
                row
            }))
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
