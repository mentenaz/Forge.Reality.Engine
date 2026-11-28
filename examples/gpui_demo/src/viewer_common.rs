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
        && corners.len() == 4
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
