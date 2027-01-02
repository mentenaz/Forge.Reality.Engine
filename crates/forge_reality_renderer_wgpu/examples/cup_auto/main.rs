// SPDX-License-Identifier: GPL-3.0-or-later
//! A photo of one upright tapered cup on a white background, made into a 3D
//! cup with the photo painted on it. The cup is found by itself: nothing is
//! marked or typed in.
//!
//! `cargo run --release -p forge-reality-renderer-wgpu --example cup_auto -- <cup.png or .jpg>`
//!
//! It opens from where the camera stood. Drag to turn, scroll to come nearer, R
//! to go back, Esc to close. A plain cup is painted by the engine, the same from
//! every side; P shows the photo on it instead, where the camera saw it. A mug's handle is found if it is seen from the side. A
//! second cup, a dark shadow or a background that is not white will stop it,
//! and it says so.
//!
//! With `--write <file>` after the photo, a plain cup is written out as a draft
//! for the `mug` example instead of being shown.
//!
//! With `--drink <file.png>` after the photo, the drink's surface is saved as a
//! picture instead. Saved as `target/cottage-drinks/coffee.png`, it is what the
//! coffees in `building_triangles` then hold. It is cut from your photo, so
//! keep it out of the repository unless the photo may be published.

mod draft;
mod fit;
mod handle;
mod liquid;
#[allow(dead_code)]
#[path = "../cup_photo/projection.rs"]
mod projection;
#[path = "../cup_photo/window.rs"]
mod window;

use anyhow::Context as _;

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let path = arguments
        .first()
        .context("give the photo: -- <cup.png or .jpg>")?;
    let (write, drink_file) = match arguments.get(1).map(String::as_str) {
        None => (None, None),
        Some("--write") => (
            Some(arguments.get(2).context("--write wants a file")?),
            None,
        ),
        Some("--drink") => (
            None,
            Some(arguments.get(2).context("--drink wants a file")?),
        ),
        Some(other) => anyhow::bail!("{other} is not understood"),
    };
    let mut photo = window::photo(path)?;
    let found = fit::find(&mut photo)?;
    println!(
        "found a cup: base {:.2} and length {:.2} of its mouth's width, outline off by {:.1} pixels",
        found.cup.narrow / found.cup.wide,
        found.cup.long / (2.0 * found.cup.wide),
        found.off
    );
    let mut line = Vec::new();
    let handle = found.handle.map(|mut handle| {
        println!("and its handle");
        handle.join(&photo, &found.cup);
        line = handle.in_cup(&photo, &found.cup);
        let built = handle.build(&photo, &found.cup);
        handle.mark(&mut photo);
        built
    });
    if let Some(file) = drink_file {
        let drink = liquid::find(&mut photo, &found.cup).context("no drink is seen in this cup")?;
        let side = liquid::ACROSS as u32;
        if let Some(folder) = std::path::Path::new(file).parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("cannot make {}", folder.display()))?;
        }
        image::RgbaImage::from_raw(side, side, drink.picture.concat())
            .context("the picture is the wrong size")?
            .save(file)
            .with_context(|| format!("cannot write {file}"))?;
        println!("wrote {file}");
        return Ok(());
    }
    let Some(file) = write else {
        let mut extras: Vec<_> = handle.into_iter().collect();
        let mut steam = None;
        if let Some(drink) = liquid::find(&mut photo, &found.cup) {
            println!("with a drink in it");
            extras.push(drink.surface);
            steam = drink.steam;
        }
        return window::run(&photo, vec![found.cup], extras, steam);
    };
    let material = projection::atlas(&photo, std::slice::from_ref(&found.cup))
        .1
        .context("only a plain thing, with no grain or print, can be written as a draft")?;
    std::fs::write(file, draft::text(photo.size, &found.cup, &line, &material))
        .with_context(|| format!("cannot write {file}"))?;
    println!("wrote {file}");
    Ok(())
}
