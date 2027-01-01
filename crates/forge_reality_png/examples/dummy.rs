// SPDX-License-Identifier: GPL-3.0-or-later
//! Draws the dummy picture the tests convert: a sun over hills, with clear
//! corners.
//!
//! `cargo run -p forge-reality-png --example dummy -- <file.png>`

use std::io::BufWriter;

const SIDE: u32 = 64;

fn pixel(x: u32, y: u32) -> [u8; 4] {
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    let side = SIDE as f32;
    // Round the corners off.
    let corner = 12.0;
    let dx = (corner - x).max(x - (side - corner)).max(0.0);
    let dy = (corner - y).max(y - (side - corner)).max(0.0);
    if dx.hypot(dy) > corner {
        return [0, 0, 0, 0];
    }
    if y > 44.0 + 7.0 * (x / 9.0).sin() {
        [60, 140, 60, 255]
    } else if (x - 44.0).hypot(y - 19.0) < 10.0 {
        [250, 205, 60, 255]
    } else {
        [120, 180, 235, 255]
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("name the file to write")?;
    let pixels: Vec<u8> = (0..SIDE)
        .flat_map(|y| (0..SIDE).flat_map(move |x| pixel(x, y)))
        .collect();
    let mut encoder = png::Encoder::new(BufWriter::new(std::fs::File::create(path)?), SIDE, SIDE);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}
