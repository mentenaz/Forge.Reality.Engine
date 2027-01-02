// SPDX-License-Identifier: GPL-3.0-or-later
//! A photo of one upright tapered cup on a white background, made into a 3D
//! cup with the photo painted on it. The cup is found by itself: nothing is
//! marked or typed in.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example cup_auto -- <cup.png or .jpg>`
//!
//! It opens as the camera saw it. Drag to turn, scroll to come nearer, R to go
//! back, Esc to close. A mug's handle is found if it is seen from the side. A
//! second cup, a dark shadow or a background that is not white will stop it,
//! and it says so.

mod fit;
mod handle;
#[allow(dead_code)]
#[path = "../cup_photo/projection.rs"]
mod projection;
#[path = "../cup_photo/window.rs"]
mod window;

use anyhow::Context as _;

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .context("give the photo: -- <cup.png or .jpg>")?;
    let mut photo = window::photo(&path)?;
    let found = fit::find(&mut photo)?;
    println!(
        "found a cup: base {:.2} and length {:.2} of its mouth's width, outline off by {:.1} pixels",
        found.cup.narrow / found.cup.wide,
        found.cup.long / (2.0 * found.cup.wide),
        found.off
    );
    let handle = found.handle.map(|handle| {
        println!("and its handle");
        let built = handle.build(&photo, &found.cup);
        handle.mark(&mut photo);
        built
    });
    window::run(&photo, vec![found.cup], handle)
}
