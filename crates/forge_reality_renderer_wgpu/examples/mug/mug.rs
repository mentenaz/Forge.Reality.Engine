// SPDX-License-Identifier: GPL-3.0-or-later
//! Your mug. It starts as the draft made from the photo; change it here, and
//! the draft can be made again without losing what you did.
//!
//! Lengths are in the draft's units: the mouth's radius is 0.34.

use crate::mug_draft::DRAFT;
use crate::shape::Mug;

pub fn mug() -> Mug {
    let mut mug = Mug::from(&DRAFT);
    // Refinements.
    mug.foot = 0.035; // how rounded the bottom edge is; 0 is sharp
    mug.wall = 0.022; // how thick the wall and the rounded lip are
    mug.shine = 0.75; // how glossy; 0 is matte, 1 is full
    // Additions and other changes go below. For example, a taller mug:
    // mug.height *= 1.2;
    mug
}
