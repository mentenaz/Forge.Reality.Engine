// SPDX-License-Identifier: GPL-3.0-or-later
//! The pair checked in, which the `show` example compiles and draws, is what
//! the converter writes today.

use forge_reality_png::convert;

#[test]
fn the_checked_in_pair_is_up_to_date() {
    let pair = convert(include_bytes!("generated/dummy.png"), "dummy");
    assert!(pair.is_ok());
    let Ok(pair) = pair else { return };
    // Git may have given the files Windows line endings.
    let plain = |text: &str| text.replace("\r\n", "\n");
    assert!(pair.rust == plain(include_str!("generated/dummy.rs")));
    assert!(pair.wgsl == plain(include_str!("generated/dummy.wgsl")));
}
