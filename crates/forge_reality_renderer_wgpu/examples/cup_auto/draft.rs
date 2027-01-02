// SPDX-License-Identifier: GPL-3.0-or-later
//! Writes what was found in a photo as a file of numbers to carry on from.

use std::fmt::Write as _;

use crate::projection::{Cup, Material};

/// The text of `mug_draft.rs`, which the `mug` example reads.
pub fn text(size: [u32; 2], cup: &Cup, handle: &[[f32; 3]], material: &Material) -> String {
    let three = |v: &[f32]| format!("[{:.5}, {:.5}, {:.5}]", v[0], v[1], v[2]);
    let list = |values: &mut dyn Iterator<Item = String>| {
        values.fold(String::new(), |mut all, v| {
            let _ = writeln!(all, "        {v},");
            all
        })
    };
    let points = list(&mut handle.iter().map(|p| three(p)));
    let radii = list(&mut cup.profile.iter().map(|r| format!("{r:.5}")));
    let [outside, inside] = material.map(|side| list(&mut side.iter().map(|c| three(c))));
    format!(
        "// SPDX-License-Identifier: GPL-3.0-or-later
//! Made by cup_auto from a photo. Make changes in mug.rs, not here: writing
//! the draft again replaces this file.

use crate::shape::Draft;

#[rustfmt::skip]
pub const DRAFT: Draft = Draft {{
    // The photo's width and height, for the camera that opens on it.
    picture: [{}, {}],
    // The middle of the mouth, seen from that camera, and the way to the base.
    mouth: {},
    axis: {},
    // The height, and the radius at even steps from the mouth to the base.
    height: {:.5},
    profile: [
{radii}    ],
    // The handle's middle line: out from the axis, down from the mouth, radius.
    handle: &[
{points}    ],
    // The colour by how far right a surface faces, as light.
    outside: [
{outside}    ],
    inside: [
{inside}    ],
}};
",
        size[0],
        size[1],
        three(&cup.mouth),
        three(&cup.axis),
        cup.long,
    )
}
