// SPDX-License-Identifier: GPL-3.0-or-later
//! The GPUI parts drawn over the rendered picture: names, inspector, search,
//! map and menu.

use forge_reality_engine::{
    Camera, GraphTheme, Handle, HandleShape, MARKED_LINK_COLOR, Menu, MenuAction,
};
use gpui::{
    AnyElement, Context, DismissEvent, Entity, Focusable as _, IntoElement, MouseButton,
    PathBuilder, Pixels, Point, Subscription, Window, anchored, canvas, deferred, div, point,
    prelude::*, px, rgb, rgba,
};
use gpui_component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    clipboard::Clipboard,
    input::{Enter, Escape, Input, MoveDown, MovePageDown, MovePageUp, MoveUp},
    menu::{PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    separator::Separator,
    tag::Tag,
};

use crate::Viewer;

/// The handles of the x, y and z axes, and the ring that turns.
const AXIS_COLORS: [u32; 3] = [0xe5484d, 0x46a758, 0x3b82f6];
const TURN_COLOR: u32 = 0xf5a524;

/// Everything the viewer colors itself; the gpui-kit parts follow the kit's
/// own theme.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub graph: GraphTheme,
    pub text: u32,
    pub muted: u32,
    /// Behind the key help and the cardinalities, with alpha.
    pub backing: u32,
    panel: u32,
    pub accent: u32,
    rim: u32,
    title: u32,
    chosen: u32,
    hover: u32,
    pub map_background: u32,
    map_outline: u32,
    caption: u32,
    /// Names of dimmed boxes and their shadow, with alpha.
    dimmed_name: [u32; 2],
    /// Names are outlined all round: a shadow on one side is not enough where
    /// they run off their box onto a pale background.
    outline_names: bool,
}

impl Palette {
    pub const DARK: Self = Self {
        graph: GraphTheme::DARK,
        text: 0xf2f6ff,
        muted: 0x9fb4cc,
        backing: 0x07111fd8,
        panel: 0x0b121df5,
        accent: 0x2fb8e6,
        rim: 0x2f6f8f,
        title: 0x4dd1fa,
        chosen: 0x1f5f86,
        hover: 0x2a3a50,
        map_background: 0x090e17,
        map_outline: 0xe8eefc,
        caption: MARKED_LINK_COLOR,
        dimmed_name: [0x00000070, 0xf2f6ff55],
        outline_names: false,
    };
    pub const LIGHT: Self = Self {
        graph: GraphTheme::LIGHT,
        text: 0x142033,
        muted: 0x4a5a70,
        backing: 0xf7f9fce8,
        panel: 0xfbfcfef7,
        accent: 0x1478a8,
        rim: 0x8fb4c8,
        title: 0x0b6391,
        chosen: 0xc4e3f5,
        hover: 0xdde5ee,
        map_background: 0xf7f9fc,
        map_outline: 0x33465f,
        caption: 0x9a4f00,
        dimmed_name: [0xffffff00, 0x14203366],
        outline_names: true,
    };
}

pub(crate) const PANEL_WIDTH: f32 = 400.0;
pub(crate) const PANEL_MARGIN: f32 = 12.0;
pub(crate) const LINE_HEIGHT: f32 = 18.0;
/// The map's width, height, inner padding and distance from the corner.
pub(crate) const MAP_SIZE: [f32; 2] = [240.0, 190.0];
pub(crate) const MAP_PADDING: f32 = 8.0;

/// A rectangle in window pixels and its color.
pub(crate) type Block = ([[f32; 2]; 4], u32);

/// The part of the map that does not follow the camera: background and
/// boxes, as an image of `size` device pixels. Painting thousands of boxes
/// one by one on every frame costs more than the whole 3D picture.
pub(crate) fn map_pixels(
    [left, top]: [f32; 2],
    scale: f32,
    [width, height]: [u32; 2],
    blocks: &[Block],
    background: u32,
) -> Vec<u8> {
    let bgra = |color: u32| {
        let [_, red, green, blue] = color.to_be_bytes();
        [blue, green, red, 255]
    };
    let mut pixels = bgra(background).repeat(width as usize * height as usize);
    for &(corners, color) in blocks {
        let corners = corners.map(|[x, y]| [(x - left) * scale, (y - top) * scale]);
        let ys = corners.map(|corner| corner[1]);
        let low = ys.into_iter().fold(f32::MAX, f32::min);
        let high = ys.into_iter().fold(f32::MIN, f32::max);
        let cut = |value: f32, limit: u32| (value.round().max(0.0) as u32).min(limit);
        let first = cut(low, height);
        // Never so thin that rounding loses a box.
        let last = cut(high, height).max(first + 1).min(height);
        let color = bgra(color);
        for y in first..last {
            // How far across the box reaches along the middle of this row.
            let at = (y as f32 + 0.5).clamp(low, high);
            let mut span = [f32::MAX, f32::MIN];
            for side in 0..4 {
                let (a, b) = (corners[side], corners[(side + 1) % 4]);
                if at < a[1].min(b[1]) || at > a[1].max(b[1]) {
                    continue;
                }
                let ends = if (b[1] - a[1]).abs() < 1.0e-6 {
                    [a[0], b[0]]
                } else {
                    [a[0] + (b[0] - a[0]) * (at - a[1]) / (b[1] - a[1]); 2]
                };
                span = [
                    span[0].min(ends[0]).min(ends[1]),
                    span[1].max(ends[0]).max(ends[1]),
                ];
            }
            if span[0] > span[1] {
                continue;
            }
            let x0 = cut(span[0], width);
            let x1 = cut(span[1], width).max(x0 + 1).min(width);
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
pub(crate) fn map_overlay(view: MapView, palette: Palette) -> impl IntoElement {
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
            line(&view.outline, true, palette.map_outline);
            if let Some([x, y]) = view.cross {
                line(&[[x - 4.0, y], [x + 4.0, y]], false, palette.graph.marked);
                line(&[[x, y - 4.0], [x, y + 4.0]], false, palette.graph.marked);
            }
            let rim = [[left, top], [right, top], [right, bottom], [left, bottom]];
            line(&rim, true, palette.rim);
        },
    )
    .absolute()
    .size_full()
}

/// The handles of the selected box, `scale` being the picture's pixels in one
/// of the window's. The one under the pointer, or being dragged, is white.
pub(crate) fn handle_overlay(
    shapes: Vec<HandleShape>,
    active: Option<Handle>,
    scale: f32,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let origin = bounds.origin;
            let at = |[x, y]: [f32; 2]| point(origin.x + px(x / scale), origin.y + px(y / scale));
            for shape in &shapes {
                let axis = match shape.handle {
                    Handle::Move(axis) | Handle::Size(axis) => Some(axis),
                    Handle::Turn => None,
                };
                let color = if active == Some(shape.handle) {
                    0xffffff
                } else {
                    axis.and_then(|axis| AXIS_COLORS.get(axis))
                        .copied()
                        .unwrap_or(TURN_COLOR)
                };
                if let Some((first, rest)) = shape.line.split_first() {
                    let width = if axis.is_some() { 3.0 } else { 2.0 };
                    let mut path = PathBuilder::stroke(px(width));
                    path.move_to(at(*first));
                    for &next in rest {
                        path.line_to(at(next));
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(color));
                    }
                }
                let Some([x, y]) = shape.tip else {
                    continue;
                };
                // An arrowhead pointing along its line, or a square knob.
                let corners = match (shape.handle, shape.line.first()) {
                    (Handle::Move(_), Some(&[from_x, from_y])) => {
                        let (dx, dy) = (x - from_x, y - from_y);
                        let length = dx.hypot(dy).max(1.0);
                        let (dx, dy) = (dx / length * scale, dy / length * scale);
                        vec![
                            [x + dx * 6.0, y + dy * 6.0],
                            [x - dx * 6.0 - dy * 6.0, y - dy * 6.0 + dx * 6.0],
                            [x - dx * 6.0 + dy * 6.0, y - dy * 6.0 - dx * 6.0],
                        ]
                    }
                    _ => {
                        let half = 5.0 * scale;
                        vec![
                            [x - half, y - half],
                            [x + half, y - half],
                            [x + half, y + half],
                            [x - half, y + half],
                        ]
                    }
                };
                let mut path = PathBuilder::fill();
                let mut corners = corners.into_iter();
                if let Some(first) = corners.next() {
                    path.move_to(at(first));
                    for next in corners {
                        path.line_to(at(next));
                    }
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(color));
                    }
                }
            }
        },
    )
    .absolute()
    .size_full()
}

/// A name over its box, with a shadow so it reads on any face.
pub(crate) fn label_element(
    text: String,
    [x, y]: [f32; 2],
    dimmed: bool,
    palette: Palette,
) -> impl IntoElement {
    let copy = |[right, down]: [f32; 2], color: u32| {
        div()
            .absolute()
            .left(px(x + right))
            .top(px(y + down))
            .whitespace_nowrap()
            .text_color(rgba(color))
            .child(text.clone())
    };
    let [shadow, face] = if dimmed {
        palette.dimmed_name
    } else {
        [0x000000e0, 0xf2f6ffff]
    };
    let shadows: &[[f32; 2]] = if palette.outline_names && !dimmed {
        &[[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [0.0, 1.0]]
    } else {
        &[[1.0, 1.0]]
    };
    div()
        .children(shadows.iter().map(|&offset| copy(offset, shadow)))
        .child(copy([0.0, 0.0], face))
}

/// A relation's cardinality, centred on a point of its line.
pub(crate) fn caption_element(
    text: String,
    [x, y]: [f32; 2],
    palette: Palette,
) -> impl IntoElement {
    div()
        .absolute()
        .left(px(x - 14.0))
        .top(px(y - 9.0))
        .px_1()
        .rounded_sm()
        .bg(rgba(palette.backing))
        .whitespace_nowrap()
        .text_color(rgb(palette.caption))
        .child(text)
}

/// The frame shared by the inspector and the search list.
fn panel(
    id: (&'static str, usize),
    [width, height]: [f32; 2],
    palette: Palette,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .absolute()
        .top(px(PANEL_MARGIN))
        .right(px(PANEL_MARGIN))
        .w(px(width))
        .max_h(px((height - 2.0 * PANEL_MARGIN).max(80.0)))
        .p_3()
        .bg(rgba(palette.panel))
        .border_1()
        .border_l_4()
        .border_color(rgb(palette.accent))
        .rounded_sm()
        // Clicks and the wheel here are not for the scene.
        .occlude()
}

/// How a line of the inspector's description is shown.
#[derive(Debug, PartialEq)]
pub(crate) enum InspectorLine<'a> {
    /// A break between sections.
    Divider,
    /// The first line of a section.
    Heading(&'a str),
    /// `name: value`, the name shown quieter.
    Field {
        indent: usize,
        name: &'a str,
        value: &'a str,
    },
    Text {
        indent: usize,
        text: &'a str,
    },
}

/// Sorts out the lines below the inspector's title.
pub(crate) fn inspector_rows(lines: &[String]) -> Vec<InspectorLine<'_>> {
    let mut starts_section = false;
    lines
        .iter()
        .map(|line| {
            let text = line.trim_start_matches(' ');
            let indent = line.len() - text.len();
            // A section break is wholly empty; a blank line of a script keeps
            // its indent.
            if line.is_empty() {
                starts_section = true;
                return InspectorLine::Divider;
            }
            if std::mem::take(&mut starts_section) && indent == 0 {
                return InspectorLine::Heading(text);
            }
            // Only a single plain word counts as a name, so code is left alone.
            match text.split_once(": ") {
                Some((name, value))
                    if name
                        .chars()
                        .all(|c| c.is_alphanumeric() || "_-$".contains(c)) =>
                {
                    InspectorLine::Field {
                        indent,
                        name,
                        value: value.trim_start(),
                    }
                }
                _ => InspectorLine::Text { indent, text },
            }
        })
        .collect()
}

impl Viewer {
    /// An unseen child that notes how far down its panel reaches, so that the
    /// scene below the panel keeps its names and its hover.
    fn panel_measure(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let host = cx.entity();
        canvas(
            move |bounds, _, cx| {
                // The child fills the panel up to its border.
                let bottom = bounds.bottom().as_f32() + 1.0;
                // Once this frame is laid out, and only if it moved.
                cx.defer(move |cx| {
                    host.update(cx, |host, cx| {
                        let bottom = bottom - host.origin[1];
                        if host.panel_bottom != bottom {
                            host.panel_bottom = bottom;
                            cx.notify();
                        }
                    });
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    pub(crate) fn inspector_element(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.palette();
        // The first line says what is selected; a node's second is its name.
        let kind = self.details.first().cloned().unwrap_or_default();
        let named = kind != "CONNECTION";
        let title = named.then(|| self.details.get(1)).flatten().cloned();
        let body = &self.details[self.details.len().min(if named { 2 } else { 1 })..];
        let muted = cx.theme().muted_foreground;
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(Tag::info().outline().small().child(kind))
            .child(div().flex_1())
            .child(
                Clipboard::new("copy-details")
                    .value(self.details.join("\n"))
                    .tooltip("Copy all of this"),
            )
            .child(
                Button::new("close-inspector")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip("Close (Esc)")
                    .on_click(cx.listener(|host, _, window, cx| {
                        // The button goes with the panel, and the keys with it.
                        window.focus(&host.focus, cx);
                        host.select(None, window, cx);
                    })),
            );
        let rows = inspector_rows(body).into_iter().map(|line| {
            let row = |indent: usize| div().min_h(px(LINE_HEIGHT)).pl(px(indent as f32 * 7.0));
            match line {
                InspectorLine::Divider => div().py_1().child(Separator::horizontal()),
                InspectorLine::Heading(text) => {
                    row(0).text_color(rgb(palette.title)).child(text.to_owned())
                }
                InspectorLine::Field {
                    indent,
                    name,
                    value,
                } => row(indent)
                    .flex()
                    .items_start()
                    .gap_1()
                    .child(
                        div()
                            .flex_none()
                            .text_color(muted)
                            .child(format!("{name}:")),
                    )
                    .child(div().flex_1().min_w_0().child(value.to_owned())),
                InspectorLine::Text { indent, text } => row(indent).child(text.to_owned()),
            }
        });
        panel(("inspector", 0), [self.panel_width(), height], palette)
            .flex()
            .flex_col()
            .gap_1()
            .child(Self::panel_measure(cx))
            .child(header)
            .children(title.map(|title| div().text_size(px(15.0)).child(title)))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .child(
                        div()
                            .id("inspector-body")
                            .min_h_0()
                            .pr_3()
                            .overflow_y_scroll()
                            .track_scroll(&self.inspector_scroll)
                            .children(rows),
                    )
                    .vertical_scrollbar(&self.inspector_scroll),
            )
            .into_any_element()
    }

    pub(crate) fn search_element(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.palette();
        // One line less, as the text field is taller than a line.
        let rows = Self::search_rows(height).saturating_sub(1);
        let lines = self.search.lines(rows);
        panel(("search", 0), [self.panel_width(), height], palette)
            .overflow_hidden()
            .child(Self::panel_measure(cx))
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
                    row = row.text_color(rgb(palette.title));
                }
                if let Some(result) = result {
                    row = row
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(palette.hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |host, _, window, cx| {
                                if host.search.choose(result) {
                                    host.take_result(window, cx);
                                }
                            }),
                        );
                    if chosen {
                        row = row.bg(rgb(palette.chosen));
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
        let palette = self.palette();
        let rows = Self::search_rows(height).saturating_sub(3).max(1);
        // Scrolled only as far as keeps the highlight in sight.
        let first = (cursor + 1).saturating_sub(rows);
        panel(("flows", 0), [self.panel_width(), height], palette)
            .overflow_hidden()
            .child(Self::panel_measure(cx))
            .child(div().text_color(rgb(palette.title)).child("WORKFLOWS"))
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
                            .hover(|style| style.bg(rgb(palette.hover)))
                            .child(flow.name.clone())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |host, _, window, cx| {
                                    host.picker = None;
                                    host.switch_to(number, window, cx);
                                }),
                            );
                        if number == cursor {
                            row = row.bg(rgb(palette.chosen));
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

    /// A popup menu offering the rows of `menu`, with the keyboard on it.
    pub(crate) fn open_menu(
        &self,
        menu: &Menu,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> OpenMenu {
        let host = cx.entity().downgrade();
        let view = PopupMenu::build(window, cx, |mut popup, _, _| {
            popup = popup.action_context(self.focus.clone());
            for (number, label) in menu.labels().into_iter().enumerate() {
                let mut chooser = menu.clone();
                let action = chooser
                    .choose(number)
                    .then(|| chooser.chosen().cloned())
                    .flatten();
                let Some(action) = action else {
                    popup = popup.separator();
                    continue;
                };
                let host = host.clone();
                popup = popup.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    // The window can only be gone if nobody is left to tell.
                    let _ = host.update(cx, |host, cx| host.run(action.clone(), window, cx));
                }));
            }
            popup
        });
        let dismissed = cx.subscribe(&view, |host, _, _: &DismissEvent, cx| {
            host.menu = None;
            cx.notify();
        });
        view.focus_handle(cx).focus(window, cx);
        OpenMenu {
            view,
            position,
            _dismissed: dismissed,
        }
    }

    pub(crate) fn menu_element(&self) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        Some(
            deferred(
                anchored()
                    .position(menu.position)
                    .snap_to_window_with_margin(px(8.0))
                    .child(menu.view.clone()),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

/// The right-click menu while it is shown.
pub(crate) struct OpenMenu {
    view: Entity<PopupMenu>,
    position: Point<Pixels>,
    _dismissed: Subscription,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_lines_are_sorted_into_sections_and_fields() {
        let lines = [
            "Type: script",
            "",
            "Columns (1)",
            "  id: uuid",
            "      -> orders.id  1:N",
            "  call({ a: 1 })",
            "  ",
        ]
        .map(str::to_owned);
        let field = |indent, name, value| InspectorLine::Field {
            indent,
            name,
            value,
        };
        assert_eq!(
            inspector_rows(&lines),
            [
                field(0, "Type", "script"),
                InspectorLine::Divider,
                InspectorLine::Heading("Columns (1)"),
                field(2, "id", "uuid"),
                InspectorLine::Text {
                    indent: 6,
                    text: "-> orders.id  1:N"
                },
                InspectorLine::Text {
                    indent: 2,
                    text: "call({ a: 1 })"
                },
                InspectorLine::Text {
                    indent: 2,
                    text: ""
                },
            ]
        );
    }
}
