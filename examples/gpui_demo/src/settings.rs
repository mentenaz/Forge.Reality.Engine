// SPDX-License-Identifier: GPL-3.0-or-later
//! What the viewer remembers between runs: for now, the light or dark theme,
//! as `{"theme": "light"}` in a small file of the user's.

use std::path::{Path, PathBuf};

use anyhow::Context as _;

use forge_reality_viewer::read_text;

/// A longer file than this is not one the viewer wrote.
const MAX_BYTES: usize = 4096;

/// Where the settings are kept: under `%APPDATA%` on Windows, otherwise
/// `$XDG_CONFIG_HOME` or `~/.config`. `None` if none of those is set.
pub(crate) fn file() -> Option<PathBuf> {
    let directory = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let base = if cfg!(windows) {
        directory("APPDATA")
    } else {
        directory("XDG_CONFIG_HOME").or_else(|| Some(directory("HOME")?.join(".config")))
    };
    Some(base?.join("forge-reality").join("viewer.json"))
}

/// Whether the light theme was last chosen. `None` if nothing usable is saved,
/// which is never an error: the viewer then starts as usual.
pub(crate) fn load_light(path: &Path) -> Option<bool> {
    let text = read_text(path, MAX_BYTES).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    match value.get("theme")?.as_str()? {
        "light" => Some(true),
        "dark" => Some(false),
        _ => None,
    }
}

/// Remembers the theme chosen, or that the system's is followed (`None`),
/// creating the file's folder if needed.
pub(crate) fn save_theme(path: &Path, light: Option<bool>) -> anyhow::Result<()> {
    let context = || format!("Could not save {}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).with_context(context)?;
    }
    let theme = match light {
        Some(true) => "light",
        Some(false) => "dark",
        None => "system",
    };
    let text = serde_json::json!({ "theme": theme }).to_string();
    std::fs::write(path, text).with_context(context)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_is_remembered_and_bad_files_are_ignored() {
        let dir = std::env::temp_dir().join(format!("forge-settings-{}", std::process::id()));
        let path = dir.join("new-folder").join("viewer.json");
        assert_eq!(load_light(&path), None);
        for light in [true, false] {
            save_theme(&path, Some(light)).expect("saved");
            assert_eq!(load_light(&path), Some(light));
        }
        let long = " ".repeat(MAX_BYTES + 1);
        for bad in ["", "not json", "{}", r#"{"theme": "blue"}"#, &long] {
            std::fs::write(&path, bad).expect("write");
            assert_eq!(load_light(&path), None);
        }
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
