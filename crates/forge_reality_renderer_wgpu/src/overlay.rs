// SPDX-License-Identifier: GPL-3.0-or-later
//! Text drawn over a frame: names at screen positions and a side panel.

use crate::inspector::{FONT_ATLAS_HEIGHT, FONT_ATLAS_WIDTH, InspectorVertex, push_inspector_quad};

/// Width and height of one character at scale 1, in pixels.
pub const CHARACTER_SIZE: f32 = 8.0;
/// Panel width and the space around it at scale 1, in pixels.
pub const PANEL_WIDTH: f32 = 400.0;
pub const PANEL_MARGIN: f32 = 12.0;
const PANEL_PADDING: f32 = 12.0;
const LINE_HEIGHT: f32 = 14.0;

/// A piece of text with its top-left corner at `position`, in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLabel {
    pub text: String,
    pub position: [f32; 2],
}

/// A flat shape in window pixels, colored 0xRRGGBB with an opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScreenShape {
    /// Left, top, right, bottom.
    Rect {
        bounds: [f32; 4],
        color: u32,
        alpha: f32,
    },
    Line {
        from: [f32; 2],
        to: [f32; 2],
        width: f32,
        color: u32,
        alpha: f32,
    },
}

impl ScreenShape {
    /// The four corners in order, and the color; `None` for a shape with no
    /// area or a position that is not finite.
    fn quad(&self) -> Option<([[f32; 2]; 4], [f32; 4])> {
        let (corners, color, alpha) = match *self {
            Self::Rect {
                bounds: [left, top, right, bottom],
                color,
                alpha,
            } => {
                if !(right > left && bottom > top) {
                    return None;
                }
                let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
                (corners, color, alpha)
            }
            Self::Line {
                from,
                to,
                width,
                color,
                alpha,
            } => {
                let along = [to[0] - from[0], to[1] - from[1]];
                let length = along[0].hypot(along[1]);
                if !(length > 0.0 && width > 0.0) {
                    return None;
                }
                let half = width / (2.0 * length);
                let [ox, oy] = [-along[1] * half, along[0] * half];
                let corners = [
                    [from[0] + ox, from[1] + oy],
                    [to[0] + ox, to[1] + oy],
                    [to[0] - ox, to[1] - oy],
                    [from[0] - ox, from[1] - oy],
                ];
                (corners, color, alpha)
            }
        };
        let finite = corners.iter().flatten().all(|value| value.is_finite());
        let channel = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.0;
        finite.then(|| (corners, [channel(16), channel(8), channel(0), alpha]))
    }
}

fn push_shape(vertices: &mut Vec<InspectorVertex>, shape: &ScreenShape, [width, height]: [u32; 2]) {
    let Some((corners, color)) = shape.quad() else {
        return;
    };
    // Texel 0 of the atlas is solid.
    let uv = [
        0.5 / FONT_ATLAS_WIDTH as f32,
        0.5 / FONT_ATLAS_HEIGHT as f32,
    ];
    for index in [0, 1, 2, 0, 2, 3] {
        let [x, y] = corners[index];
        vertices.push(InspectorVertex {
            position: [x / width as f32 * 2.0 - 1.0, 1.0 - y / height as f32 * 2.0],
            uv,
            color,
        });
    }
}

/// Padding around and height of the rows of a pop-up list, at scale 1.
const POPUP_PADDING: f32 = 8.0;
const POPUP_ROW: f32 = 16.0;

/// A list over everything else, such as a context menu.
#[derive(Clone, Copy, Debug)]
pub struct Popup<'a> {
    /// Where it was asked for; it moves as needed to stay in the window.
    pub position: [f32; 2],
    /// One row each; an empty string is a dividing line.
    pub rows: &'a [String],
    pub highlighted: Option<usize>,
}

impl Popup<'_> {
    /// Left, top, right, bottom on a window of this size; `None` without rows
    /// or with a position that is not finite.
    pub fn bounds(&self, width: u32, height: u32, scale: u32) -> Option<[f32; 4]> {
        let factor = scale.clamp(1, 4) as f32;
        let [x, y] = self.position;
        if self.rows.is_empty() || !(x.is_finite() && y.is_finite()) {
            return None;
        }
        let longest = self.rows.iter().map(|row| row.chars().count()).max()?;
        let wide = (longest as f32 * CHARACTER_SIZE + 2.0 * POPUP_PADDING) * factor;
        let tall = (self.rows.len() as f32 * POPUP_ROW + 2.0 * POPUP_PADDING) * factor;
        let left = x.min(width as f32 - wide).max(0.0);
        let top = y.min(height as f32 - tall).max(0.0);
        Some([left, top, left + wide, top + tall])
    }

    /// The row under a pixel; `None` outside the list.
    pub fn row_at(&self, width: u32, height: u32, scale: u32, [x, y]: [f32; 2]) -> Option<usize> {
        let [left, top, right, bottom] = self.bounds(width, height, scale)?;
        let factor = scale.clamp(1, 4) as f32;
        let down = (y - top) / factor - POPUP_PADDING;
        if !((left..right).contains(&x) && y < bottom && down >= 0.0) {
            return None;
        }
        let row = (down / POPUP_ROW) as usize;
        (row < self.rows.len()).then_some(row)
    }
}

fn push_popup(
    vertices: &mut Vec<InspectorVertex>,
    popup: &Popup<'_>,
    scale: u32,
    [width, height]: [u32; 2],
) {
    let Some([left, top, right, bottom]) = popup.bounds(width, height, scale) else {
        return;
    };
    let factor = scale.clamp(1, 4) as f32;
    let mut rect = |bounds, color, alpha| {
        let shape = ScreenShape::Rect {
            bounds,
            color,
            alpha,
        };
        push_shape(vertices, &shape, [width, height]);
    };
    // A rim, then the face.
    let rim = factor;
    rect(
        [left - rim, top - rim, right + rim, bottom + rim],
        0x2f6f8f,
        1.0,
    );
    rect([left, top, right, bottom], 0x0b121d, 0.98);
    let row_top = |row: usize| top + (POPUP_PADDING + row as f32 * POPUP_ROW) * factor;
    for (row, text) in popup.rows.iter().enumerate() {
        let y = row_top(row);
        if text.is_empty() {
            let middle = y + POPUP_ROW * factor / 2.0;
            rect(
                [
                    left + 4.0 * factor,
                    middle,
                    right - 4.0 * factor,
                    middle + factor,
                ],
                0x2a3a50,
                1.0,
            );
        } else if popup.highlighted == Some(row) {
            rect([left, y, right, y + POPUP_ROW * factor], 0x1f5f86, 1.0);
        }
    }
    for (row, text) in popup.rows.iter().enumerate() {
        let position = [
            left + POPUP_PADDING * factor,
            row_top(row) + (POPUP_ROW - CHARACTER_SIZE) * factor / 2.0,
        ];
        push_text(
            vertices,
            text,
            position,
            CHARACTER_SIZE * factor,
            [0.92, 0.95, 1.0, 1.0],
            [width, height],
        );
    }
}

/// What to draw over a frame.
#[derive(Clone, Copy, Debug)]
pub struct Overlay<'a> {
    pub labels: &'a [TextLabel],
    /// Drawn over the labels and under the panel, in order.
    pub shapes: &'a [ScreenShape],
    /// Lines of the panel on the right; the first is its title. No panel when
    /// empty.
    pub panel: &'a [String],
    /// Drawn over all the rest.
    pub popup: Option<Popup<'a>>,
    /// Whole-number enlargement of the 8 pixel font, for dense displays.
    pub scale: u32,
}

impl Overlay<'_> {
    fn factor(&self) -> f32 {
        self.scale.clamp(1, 4) as f32
    }

    /// How many characters a panel line can hold on a window `width` pixels
    /// wide.
    pub fn panel_columns(width: u32, scale: u32) -> usize {
        let factor = scale.clamp(1, 4) as f32;
        let wide = (PANEL_WIDTH * factor).min(width as f32 * 0.5);
        ((wide - 2.0 * PANEL_PADDING * factor) / (CHARACTER_SIZE * factor)).max(0.0) as usize
    }

    /// How many lines the panel can show on a window `height` pixels high.
    pub fn panel_capacity(height: u32, scale: u32) -> usize {
        let factor = scale.clamp(1, 4) as f32;
        let room = height as f32 / factor - 2.0 * (PANEL_MARGIN + PANEL_PADDING);
        (room / LINE_HEIGHT + 0.01).max(0.0) as usize
    }

    /// The panel line under a pixel, counting from 0 at the title.
    pub fn panel_line_at(&self, width: u32, height: u32, [x, y]: [f32; 2]) -> Option<usize> {
        let [left, top, right, bottom] = self.panel_bounds(width, height)?;
        let factor = self.factor();
        let down = (y - top) / factor - PANEL_PADDING;
        if !((left..right).contains(&x) && y < bottom && down >= 0.0) {
            return None;
        }
        let line = (down / LINE_HEIGHT) as usize;
        // The padding below the last whole line holds no text.
        let rows = ((bottom - top) / factor - 2.0 * PANEL_PADDING) / LINE_HEIGHT + 0.01;
        (line < self.panel.len() && line < rows as usize).then_some(line)
    }

    /// Where the panel is on a window of this size, as left, top, right,
    /// bottom; `None` when there is no panel or no room for it.
    pub fn panel_bounds(&self, width: u32, height: u32) -> Option<[f32; 4]> {
        let factor = self.factor();
        let (width, height) = (width as f32, height as f32);
        let margin = PANEL_MARGIN * factor;
        let wide = (PANEL_WIDTH * factor).min(width * 0.5);
        if self.panel.is_empty() || wide < 120.0 || height < 80.0 {
            return None;
        }
        let tall = (2.0 * PANEL_PADDING + self.panel.len() as f32 * LINE_HEIGHT) * factor;
        Some([
            width - margin - wide,
            margin,
            width - margin,
            margin + tall.min(height - 2.0 * margin),
        ])
    }
}

fn push_text(
    vertices: &mut Vec<InspectorVertex>,
    text: &str,
    [mut x, y]: [f32; 2],
    size: f32,
    color: [f32; 4],
    [width, height]: [u32; 2],
) {
    for character in text.chars() {
        let code = if character.is_ascii() {
            character as u32
        } else {
            u32::from(b'?')
        };
        if character != ' ' {
            let left = (code % 16 * 8) as f32 / FONT_ATLAS_WIDTH as f32;
            let top = (code / 16 * 8) as f32 / FONT_ATLAS_HEIGHT as f32;
            let right = left + 8.0 / FONT_ATLAS_WIDTH as f32;
            let bottom = top + 8.0 / FONT_ATLAS_HEIGHT as f32;
            push_inspector_quad(
                vertices,
                [x, y, x + size, y + size],
                [[left, top], [right, top], [right, bottom], [left, bottom]],
                color,
                width,
                height,
            );
        }
        x += size;
    }
}

pub(crate) fn overlay_vertices(
    overlay: &Overlay<'_>,
    width: u32,
    height: u32,
) -> Vec<InspectorVertex> {
    let mut vertices = Vec::new();
    if width == 0 || height == 0 {
        return vertices;
    }
    let factor = overlay.factor();
    let size = CHARACTER_SIZE * factor;
    let panel = overlay.panel_bounds(width, height);
    for label in overlay.labels {
        let [x, y] = label.position;
        let end = x + label.text.chars().count() as f32 * size;
        if !(x.is_finite() && y.is_finite()) {
            continue;
        }
        // Names would show through the panel.
        if panel.is_some_and(|[left, top, right, bottom]| {
            end > left && x < right && y + size > top && y < bottom
        }) {
            continue;
        }
        // A dark offset copy keeps names readable on light faces and lines.
        let shadow = [x + factor, y + factor];
        push_text(
            &mut vertices,
            &label.text,
            shadow,
            size,
            [0.0, 0.0, 0.0, 0.85],
            [width, height],
        );
        push_text(
            &mut vertices,
            &label.text,
            [x, y],
            size,
            [0.95, 0.97, 1.0, 1.0],
            [width, height],
        );
    }
    for shape in overlay.shapes {
        push_shape(&mut vertices, shape, [width, height]);
    }
    if let Some([left, top, right, bottom]) = panel {
        // Texel 0 of the atlas is solid.
        let solid = [
            0.5 / FONT_ATLAS_WIDTH as f32,
            0.5 / FONT_ATLAS_HEIGHT as f32,
        ];
        for (area, color) in [
            ([left, top, right, bottom], [0.035, 0.055, 0.09, 0.94]),
            (
                [left, top, left + 3.0 * factor, bottom],
                [0.18, 0.72, 0.9, 1.0],
            ),
        ] {
            push_inspector_quad(&mut vertices, area, [solid; 4], color, width, height);
        }
        let columns = ((right - left - 2.0 * PANEL_PADDING * factor) / size) as usize;
        let rows = ((bottom - top - 2.0 * PANEL_PADDING * factor) / (LINE_HEIGHT * factor) + 0.01)
            as usize;
        for (row, line) in overlay.panel.iter().take(rows).enumerate() {
            let shown: String = if line.chars().count() > columns {
                line.chars()
                    .take(columns.saturating_sub(2))
                    .chain("..".chars())
                    .collect()
            } else {
                line.clone()
            };
            let color = if row == 0 {
                [0.3, 0.82, 0.98, 1.0]
            } else {
                [0.88, 0.91, 0.96, 1.0]
            };
            let position = [
                left + PANEL_PADDING * factor,
                top + (PANEL_PADDING + row as f32 * LINE_HEIGHT) * factor,
            ];
            push_text(
                &mut vertices,
                &shown,
                position,
                size,
                color,
                [width, height],
            );
        }
    }
    if let Some(popup) = &overlay.popup {
        push_popup(&mut vertices, popup, overlay.scale, [width, height]);
    }
    vertices
}

#[cfg(test)]
mod tests {
    use super::{Overlay, Popup, ScreenShape, TextLabel, overlay_vertices};

    fn label(text: &str, position: [f32; 2]) -> TextLabel {
        TextLabel {
            text: text.to_owned(),
            position,
        }
    }

    #[test]
    fn labels_make_a_quad_and_its_shadow_per_visible_character() {
        let labels = [label("ab c", [10.0, 10.0])];
        let overlay = Overlay {
            labels: &labels,
            shapes: &[],
            panel: &[],
            popup: None,
            scale: 1,
        };
        assert_eq!(overlay_vertices(&overlay, 800, 600).len(), 3 * 2 * 6);
        assert!(overlay.panel_bounds(800, 600).is_none());
        assert!(overlay_vertices(&overlay, 0, 600).is_empty());
    }

    #[test]
    fn panel_lines_are_found_under_the_pointer_and_fill_the_window() {
        let panel: Vec<String> = (0..100).map(|line| line.to_string()).collect();
        for scale in [1, 2] {
            let overlay = Overlay {
                labels: &[],
                shapes: &[],
                panel: &panel,
                popup: None,
                scale,
            };
            let [left, top, ..] = overlay.panel_bounds(1600, 900).expect("a panel");
            let factor = scale as f32;
            let at = |line: f32| [left + 5.0, top + (12.0 + line * 14.0 + 7.0) * factor];
            assert_eq!(overlay.panel_line_at(1600, 900, at(0.0)), Some(0));
            assert_eq!(overlay.panel_line_at(1600, 900, at(7.0)), Some(7));
            assert_eq!(
                overlay.panel_line_at(1600, 900, [left - 5.0, at(7.0)[1]]),
                None
            );
            assert_eq!(
                overlay.panel_line_at(1600, 900, [left + 5.0, top + 1.0]),
                None
            );
            // The last line that fits is inside the panel, the next is not.
            let fits = Overlay::panel_capacity(900, scale);
            assert_eq!(
                overlay.panel_line_at(1600, 900, at(fits as f32 - 1.0)),
                Some(fits - 1)
            );
            assert_eq!(
                overlay.panel_line_at(1600, 900, at(fits as f32 + 1.0)),
                None
            );
        }
        assert_eq!(Overlay::panel_capacity(10, 1), 0);
    }

    #[test]
    fn a_line_of_the_stated_width_is_not_cut() {
        for (width, scale) in [(1280, 1), (700, 1), (2560, 2)] {
            let columns = Overlay::panel_columns(width, scale);
            let panel = vec!["x".repeat(columns), "y".repeat(columns + 1)];
            let overlay = Overlay {
                labels: &[],
                shapes: &[],
                panel: &panel,
                popup: None,
                scale,
            };
            // The first fits; the second loses one character and gains two
            // dots in its place.
            let drawn = overlay_vertices(&overlay, width, 600).len() / 6 - 2;
            assert_eq!(drawn, 2 * columns, "{width} at {scale}");
        }
    }

    #[test]
    fn the_panel_cuts_long_lines_and_hides_labels_beneath_it() {
        let panel = vec!["TITLE".to_owned(), "x".repeat(500)];
        let labels = [label("under", [700.0, 20.0]), label("clear", [10.0, 300.0])];
        let overlay = Overlay {
            labels: &labels,
            shapes: &[],
            panel: &panel,
            popup: None,
            scale: 1,
        };
        let [left, _, right, bottom] = overlay.panel_bounds(1000, 600).expect("a panel");
        assert_eq!((left, right, bottom), (588.0, 988.0, 64.0));
        // Panel and stripe, 5 title characters, 47 of the long line, and one
        // label with its shadow.
        assert_eq!(
            overlay_vertices(&overlay, 1000, 600).len(),
            (2 + 5 + 47 + 5 * 2) * 6
        );
    }

    #[test]
    fn shapes_become_quads_and_empty_ones_nothing() {
        let rect = |bounds| ScreenShape::Rect {
            bounds,
            color: 0xff8000,
            alpha: 0.5,
        };
        let line = |to| ScreenShape::Line {
            from: [100.0, 100.0],
            to,
            width: 2.0,
            color: 0xffffff,
            alpha: 1.0,
        };
        let shapes = [
            rect([0.0, 0.0, 400.0, 300.0]),
            line([200.0, 100.0]),
            rect([5.0, 5.0, 5.0, 9.0]),
            line([100.0, 100.0]),
            line([f32::NAN, 0.0]),
        ];
        let overlay = Overlay {
            labels: &[],
            shapes: &shapes,
            panel: &[],
            popup: None,
            scale: 1,
        };
        let vertices = overlay_vertices(&overlay, 800, 600);
        assert_eq!(vertices.len(), 2 * 6);
        // The rectangle covers the upper left quarter of the window.
        assert_eq!(vertices[0].position, [-1.0, 1.0]);
        assert_eq!(vertices[2].position, [0.0, 0.0]);
        assert_eq!(vertices[0].color, [1.0, 128.0 / 255.0, 0.0, 0.5]);
        // A level line two pixels wide: one pixel either side.
        let heights: Vec<f32> = vertices[6..].iter().map(|v| v.position[1]).collect();
        let (low, high) = heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        assert!((high - low - 4.0 / 600.0).abs() < 1.0e-5);
    }

    #[test]
    fn a_popup_stays_in_the_window_and_finds_the_row_under_the_pointer() {
        let rows = ["Fit all".to_owned(), String::new(), "Top view".to_owned()];
        let popup = |position| Popup {
            position,
            rows: &rows,
            highlighted: Some(2),
        };
        // Eight characters wide plus padding; three rows plus padding.
        assert_eq!(
            popup([100.0, 50.0]).bounds(800, 600, 1),
            Some([100.0, 50.0, 180.0, 114.0])
        );
        let corner = popup([795.0, 595.0]).bounds(800, 600, 1).expect("bounds");
        assert_eq!(corner, [720.0, 536.0, 800.0, 600.0]);
        let shown = popup([100.0, 50.0]);
        assert_eq!(shown.row_at(800, 600, 1, [110.0, 60.0]), Some(0));
        assert_eq!(shown.row_at(800, 600, 1, [110.0, 92.0]), Some(2));
        assert_eq!(shown.row_at(800, 600, 1, [110.0, 52.0]), None);
        assert_eq!(shown.row_at(800, 600, 1, [99.0, 60.0]), None);
        assert_eq!(popup([f32::NAN, 0.0]).bounds(800, 600, 1), None);
        let overlay = Overlay {
            labels: &[],
            shapes: &[],
            panel: &[],
            popup: Some(shown),
            scale: 1,
        };
        // Rim, face, divider, highlight, and a quad for each letter.
        assert_eq!(overlay_vertices(&overlay, 800, 600).len(), (4 + 6 + 7) * 6);
    }
}
