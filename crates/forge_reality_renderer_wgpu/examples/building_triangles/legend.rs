// SPDX-License-Identifier: GPL-3.0-or-later
//! A list of the keys, laid over the top left corner of the picture. It is
//! written into a small picture once, and that is drawn over each frame.

use font8x8::{BASIC_FONTS, UnicodeFonts as _};

/// What the keys do while looking on from outside.
pub const LOOKING: &[[&str; 2]] = &[
    ["Tab", "walk about"],
    ["Drag", "look round"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["Click", "open or shut"],
    ["O", "open or shut all"],
    ["P", "wall finish"],
    ["F", "fire on or off"],
    ["L", "lamp on or off"],
    ["N", "night or day"],
    ["G", "garden on or off"],
    ["C", "roof on, open, off"],
    ["B", "low sun"],
    ["R", "start again"],
    ["H", "hide this"],
];

/// And while walking.
pub const WALKING: &[[&str; 2]] = &[
    ["W A S D", "walk"],
    ["Shift", "run"],
    ["Drag, < >", "look"],
    ["Right drag", "move the sun"],
    ["Click", "open or shut"],
    ["Tab", "look from outside"],
    ["O", "open or shut all"],
    ["P", "wall finish"],
    ["F", "fire on or off"],
    ["L", "lamp on or off"],
    ["N", "night or day"],
    ["G", "garden on or off"],
    ["C", "roof on, open, off"],
    ["B", "low sun"],
    ["R", "start again"],
    ["H", "hide this"],
];

/// How many characters the keys take, with the space after them.
const KEYS: usize = 12;
/// Space round the writing, and the height of a line.
const PAD: usize = 6;
const LINE: usize = 11;

/// The picture of a list, as its size and four bytes a pixel.
pub fn picture(list: &[[&str; 2]]) -> ([u32; 2], Vec<u8>) {
    let longest = list.iter().map(|line| line[1].len()).max().unwrap_or(0);
    let width = 2 * PAD + 8 * (KEYS + longest);
    let height = 2 * PAD + LINE * list.len();
    // A dark pane, part seen through.
    let mut pixels = [12, 14, 20, 170].repeat(width * height);
    for (row, [key, does]) in list.iter().enumerate() {
        for (text, from, color) in [(key, 0, [255, 205, 110]), (does, KEYS, [236, 236, 236])] {
            for (column, letter) in text.chars().enumerate() {
                let Some(glyph) = BASIC_FONTS.get(letter) else {
                    continue;
                };
                for (y, bits) in glyph.into_iter().enumerate() {
                    for x in (0..8).filter(|x| bits & (1 << x) != 0) {
                        let at = (PAD + row * LINE + y + 1) * width + PAD + (from + column) * 8 + x;
                        pixels[at * 4..at * 4 + 4]
                            .copy_from_slice(&[color[0], color[1], color[2], 255]);
                    }
                }
            }
        }
    }
    ([width as u32, height as u32], pixels)
}

/// Draws the picture at twice its size, in from the corner.
pub const SHADER: &str = "
@group(0) @binding(0) var list: texture_2d<f32>;

@vertex
fn legend_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u)) * 2.0 - 1.0;
    return vec4<f32>(corner, 0.0, 1.0);
}

@fragment
fn legend_fragment(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(floor((pixel.xy - 12.0) / 2.0));
    if any(at < vec2<i32>(0)) || any(at >= vec2<i32>(textureDimensions(list))) {
        discard;
    }
    return textureLoad(list, at, 0);
}
";

#[cfg(test)]
mod tests {
    use super::{LOOKING, SHADER, WALKING, picture};

    #[test]
    fn every_key_is_written() {
        for list in [LOOKING, WALKING] {
            let ([width, height], pixels) = picture(list);
            assert_eq!(pixels.len(), (4 * width * height) as usize);
            assert!(list.iter().all(|[key, _]| key.len() < super::KEYS));
        }
    }

    #[test]
    fn its_shader_is_valid() -> Result<(), String> {
        let module =
            naga::front::wgsl::parse_str(SHADER).map_err(|error| error.emit_to_string(SHADER))?;
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .map_err(|error| error.emit_to_string(SHADER))?;
        Ok(())
    }
}
