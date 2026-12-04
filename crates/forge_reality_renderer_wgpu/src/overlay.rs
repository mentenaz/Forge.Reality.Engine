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

/// What to draw over a frame.
#[derive(Clone, Copy, Debug)]
pub struct Overlay<'a> {
    pub labels: &'a [TextLabel],
    /// Lines of the panel on the right; the first is its title. No panel when
    /// empty.
    pub panel: &'a [String],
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
    vertices
}

#[cfg(test)]
mod tests {
    use super::{Overlay, TextLabel, overlay_vertices};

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
            panel: &[],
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
                panel: &panel,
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
                panel: &panel,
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
            panel: &panel,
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
}
