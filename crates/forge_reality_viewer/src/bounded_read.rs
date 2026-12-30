// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading a file no further than the parsers accept, so that a huge one is
//! refused before it fills memory.

use std::io::Read as _;
use std::path::Path;

use anyhow::{Context as _, ensure};

/// The file's text, or an error if it is longer than `limit` bytes.
///
/// # Errors
///
/// When the file cannot be read, is not text or is too long.
pub fn read_text(path: &Path, limit: usize) -> anyhow::Result<String> {
    let context = || format!("Could not read {}", path.display());
    let mut text = String::new();
    std::fs::File::open(path)
        .with_context(context)?
        .take(limit as u64 + 1)
        .read_to_string(&mut text)
        .with_context(context)?;
    ensure!(
        text.len() <= limit,
        "{} is too large: more than {limit} bytes",
        path.display()
    );
    Ok(text)
}
