// SPDX-License-Identifier: GPL-3.0-or-later
//! The keys of the big house, for the cottage's legend to write out.

/// What the keys do while looking on from outside.
pub const LOOKING: &[[&str; 2]] = &[
    ["Tab", "walk about"],
    ["Drag", "look round"],
    ["W A S D", "move over"],
    ["Right drag", "move the sun"],
    ["Scroll", "nearer, further"],
    ["O", "all doors, gates"],
    ["C", "roof on or off"],
    ["N", "night or day"],
    ["L", "lights on or off"],
    ["G", "garden on or off"],
    ["P", "wall finish"],
    ["B", "low sun"],
    ["R", "start again"],
    ["H", "hide this"],
];

/// And while walking.
pub const WALKING: &[[&str; 2]] = &[
    ["W A S D", "walk"],
    ["Shift", "run"],
    ["Drag, < >", "look"],
    ["E or click", "nearest door"],
    ["Tab", "look from above"],
    ["O", "all doors, gates"],
    ["C", "roof on or off"],
    ["N", "night or day"],
    ["L", "lights on or off"],
    ["G", "garden on or off"],
    ["P", "wall finish"],
    ["H", "hide this"],
];
