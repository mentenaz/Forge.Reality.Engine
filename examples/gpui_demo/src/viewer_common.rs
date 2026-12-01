// SPDX-License-Identifier: GPL-3.0-or-later
//! Pieces shared by the schema and workflow viewers: the minimap painter,
//! the search-box text editing and a few small helpers. Each viewer includes
//! this file as a module, so some items are unused in one of them.
#![allow(dead_code)]

use gpui::{Bounds, KeyDownEvent, PathBuilder, Window, point, px, rgb};

pub const BACKGROUND_COLOR: u32 = 0x07111f;
pub const MINIMAP_WIDTH: f32 = 190.0;
pub const MINIMAP_MARGIN: f32 = 16.0;
pub const MINIMAP_BOTTOM: f32 = 44.0;
pub const MINIMAP_PADDING: f32 = 8.0;

/// Blends a colour most of the way toward the background.
pub fn dim(color: u32) -> u32 {
    let blend = |shift: u32| {
        let channel = ((color >> shift) & 0xff) as f32;
        let background = ((BACKGROUND_COLOR >> shift) & 0xff) as f32;
        ((channel * 0.3 + background * 0.7) as u32) & 0xff
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
}

/// Blends `color` toward the background; `strength` 1.0 keeps it unchanged.
pub fn fade_color(color: u32, strength: f32) -> u32 {
    let blend = |shift: u32| {
        let channel = ((color >> shift) & 0xff) as f32;
        let background = ((BACKGROUND_COLOR >> shift) & 0xff) as f32;
        ((channel * strength + background * (1.0 - strength)) as u32) & 0xff
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
}

/// Most a colour fades toward the background at the far end of the scene.
pub const FOG_MAX: f32 = 0.6;

/// Brightness (0..1) after distance fog: the nearest visible depth keeps full
/// strength, the farthest loses `FOG_MAX`. `range` is `(nearest, farthest)`.
pub fn fog_strength(depth: f32, range: (f32, f32)) -> f32 {
    let span = range.1 - range.0;
    if span <= f32::EPSILON {
        return 1.0;
    }
    1.0 - FOG_MAX * ((depth - range.0) / span).clamp(0.0, 1.0)
}

/// Shortens `text` to `limit` characters, ending with an ellipsis.
pub fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_string()
    } else {
        let mut shortened: String = text.chars().take(limit.saturating_sub(1)).collect();
        shortened.push('…');
        shortened
    }
}

/// Window-space rectangle `(left, top, width, height)` of the minimap panel.
pub fn minimap_rect(_width: f32, height: f32) -> (f32, f32, f32, f32) {
    let panel_height = (height - 230.0).clamp(120.0, 320.0);
    (
        MINIMAP_MARGIN,
        height - MINIMAP_BOTTOM - panel_height,
        MINIMAP_WIDTH,
        panel_height,
    )
}

/// A minimap fitted to the scene: the map, the world bounds it covers (`min`,
/// `max` on the ground plane), and the panel's window position (`left`, `top`).
pub type MinimapPlacement = (forge_reality_engine::Minimap, [f32; 2], [f32; 2], f32, f32);

/// One footprint on the minimap, in panel pixels.
pub struct MiniRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub fill: u32,
    pub outline: Option<u32>,
}

/// Paints the minimap contents: footprints, link lines and the view marker.
pub fn paint_minimap(
    bounds: Bounds<gpui::Pixels>,
    rects: &[MiniRect],
    lines: &[([f32; 2], [f32; 2], u32)],
    view_area: Option<&[[f32; 2]]>,
    window: &mut Window,
) {
    let origin = bounds.origin;
    let to_point = |p: [f32; 2]| point(origin.x + px(p[0]), origin.y + px(p[1]));

    // Containers come first in node order, so children paint over them.
    for rect in rects {
        let mut path = PathBuilder::fill();
        path.move_to(to_point([rect.x, rect.y]));
        path.line_to(to_point([rect.x + rect.w, rect.y]));
        path.line_to(to_point([rect.x + rect.w, rect.y + rect.h]));
        path.line_to(to_point([rect.x, rect.y + rect.h]));
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(rect.fill));
        }
        if let Some(color) = rect.outline {
            let mut outline = PathBuilder::stroke(px(1.5));
            outline.move_to(to_point([rect.x, rect.y]));
            outline.line_to(to_point([rect.x + rect.w, rect.y]));
            outline.line_to(to_point([rect.x + rect.w, rect.y + rect.h]));
            outline.line_to(to_point([rect.x, rect.y + rect.h]));
            outline.close();
            if let Ok(path) = outline.build() {
                window.paint_path(path, rgb(color));
            }
        }
    }

    // One stroke per distinct colour (dimmed links have their own colour).
    let mut colors: Vec<u32> = lines.iter().map(|line| line.2).collect();
    colors.sort_unstable();
    colors.dedup();
    for color in colors {
        let mut strokes = PathBuilder::stroke(px(1.0));
        for (start, end, line_color) in lines {
            if *line_color == color {
                strokes.move_to(to_point(*start));
                strokes.line_to(to_point(*end));
            }
        }
        if let Ok(path) = strokes.build() {
            window.paint_path(path, rgb(color));
        }
    }

    if let Some(corners) = view_area
        && corners.len() >= 3
    {
        let mut marker = PathBuilder::stroke(px(1.5));
        marker.move_to(to_point(corners[0]));
        for corner in &corners[1..] {
            marker.line_to(to_point(*corner));
        }
        marker.close();
        if let Ok(path) = marker.build() {
            window.paint_path(path, rgb(0xf5f7fa));
        }
    }
}

/// Clips `polygon` to the rectangle `[0, width] x [0, height]` (Sutherland-
/// Hodgman). Unlike clamping each corner, this keeps the true shape of the
/// part that lies inside, so a tilted view's outline stays meaningful.
pub fn clip_polygon_to_rect(polygon: &[[f32; 2]], width: f32, height: f32) -> Vec<[f32; 2]> {
    // Each edge: (axis, limit, keep the side where value >= limit?)
    let edges = [
        (0, 0.0, true),
        (0, width, false),
        (1, 0.0, true),
        (1, height, false),
    ];
    let mut points = polygon.to_vec();
    for (axis, limit, keep_greater) in edges {
        let inside = |p: [f32; 2]| {
            if keep_greater {
                p[axis] >= limit
            } else {
                p[axis] <= limit
            }
        };
        let mut clipped = Vec::with_capacity(points.len() + 2);
        for (index, &current) in points.iter().enumerate() {
            let previous = points[(index + points.len() - 1) % points.len()];
            let crossing = || {
                let t = (limit - previous[axis]) / (current[axis] - previous[axis]);
                [
                    previous[0] + (current[0] - previous[0]) * t,
                    previous[1] + (current[1] - previous[1]) * t,
                ]
            };
            match (inside(previous), inside(current)) {
                (true, true) => clipped.push(current),
                (true, false) => clipped.push(crossing()),
                (false, true) => {
                    clipped.push(crossing());
                    clipped.push(current);
                }
                (false, false) => {}
            }
        }
        points = clipped;
        if points.is_empty() {
            break;
        }
    }
    points
}

/// What a key press meant to the search box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKey {
    Close,
    Commit,
    Up,
    Down,
    /// The query text changed.
    Edited,
    Ignored,
}

/// Applies a key press to a search query: typed characters, `Space` and
/// `Backspace` edit it, and the other keys are reported to the caller.
pub fn edit_query(event: &KeyDownEvent, query: &mut String) -> SearchKey {
    let modifiers = &event.keystroke.modifiers;
    match event.keystroke.key.as_str() {
        "escape" => SearchKey::Close,
        "enter" => SearchKey::Commit,
        "up" => SearchKey::Up,
        "down" => SearchKey::Down,
        "backspace" => {
            if query.pop().is_some() {
                SearchKey::Edited
            } else {
                SearchKey::Ignored
            }
        }
        "space" => {
            query.push(' ');
            SearchKey::Edited
        }
        _ => {
            if modifiers.control || modifiers.platform || modifiers.alt {
                return SearchKey::Ignored;
            }
            let Some(text) = &event.keystroke.key_char else {
                return SearchKey::Ignored;
            };
            let typed: String = text.chars().filter(|c| !c.is_control()).collect();
            // Paths and names never start with `/`, so a leading one is the key
            // that opened the box, not part of the query.
            if typed.is_empty() || (query.is_empty() && typed == "/") {
                return SearchKey::Ignored;
            }
            query.push_str(&typed);
            SearchKey::Edited
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clip_polygon_to_rect;

    #[test]
    fn clipping_keeps_inside_shape_instead_of_clamping_corners() {
        // A diamond centred in a 100x100 panel but much larger than it.
        let diamond = [[50.0, -100.0], [200.0, 50.0], [50.0, 200.0], [-100.0, 50.0]];
        let clipped = clip_polygon_to_rect(&diamond, 100.0, 100.0);
        assert!(clipped.len() >= 3);
        for p in &clipped {
            assert!((0.0..=100.0).contains(&p[0]) && (0.0..=100.0).contains(&p[1]));
        }
        // The diamond covers the whole panel, so every corner survives.
        for corner in [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]] {
            assert!(
                clipped
                    .iter()
                    .any(|p| (p[0] - corner[0]).abs() < 1e-3 && (p[1] - corner[1]).abs() < 1e-3)
            );
        }
    }

    #[test]
    fn polygon_fully_outside_clips_to_nothing() {
        let outside = [[200.0, 200.0], [300.0, 200.0], [300.0, 300.0]];
        assert!(clip_polygon_to_rect(&outside, 100.0, 100.0).is_empty());
    }
}
