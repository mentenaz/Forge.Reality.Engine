// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the viewer keeps how a file's boxes were rearranged: beside the file,
//! which itself is never written to.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use forge_reality_engine::{Arrangement, limits};

use crate::bounded_read::read_text;

/// `X.flow.json` keeps its arrangement in `X.flow.arrangement.json`.
pub(crate) fn path_for(shown: &Path) -> PathBuf {
    shown.with_extension("arrangement.json")
}

/// The saved arrangement of the file shown; `None` if there is none.
pub(crate) fn read(shown: &Path) -> anyhow::Result<Option<Arrangement>> {
    let path = path_for(shown);
    if !path.exists() {
        return Ok(None);
    }
    let text = read_text(&path, limits::MAX_JSON_BYTES)?;
    let arrangement =
        Arrangement::parse(&text).with_context(|| format!("Could not use {}", path.display()))?;
    Ok(Some(arrangement))
}

/// Saves it, replacing the old file whole. Nothing is created for an
/// arrangement that changes nothing and was never saved.
pub(crate) fn write(shown: &Path, arrangement: &Arrangement) -> anyhow::Result<()> {
    let path = path_for(shown);
    if arrangement.is_empty() && !path.exists() {
        return Ok(());
    }
    let context = || format!("Could not save {}", path.display());
    let text = arrangement.to_json().with_context(context)?;
    let new = path.with_extension("json.new");
    std::fs::write(&new, text).with_context(context)?;
    std::fs::rename(&new, &path).with_context(context)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_reality_engine::{GraphView, SchemaScene, parse_schema};

    #[test]
    fn an_arrangement_is_kept_beside_the_file_once_there_is_something_to_keep() {
        let dir = std::env::temp_dir().join(format!("forge-arrangement-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let shown = dir.join("shop.schema.json");
        assert_eq!(path_for(&shown), dir.join("shop.schema.arrangement.json"));

        let json = r#"{"tables":[{"name":"a","columns":[{"name":"id","type":"int"}]}],
            "relations":[]}"#;
        let mut view =
            GraphView::from_schema(SchemaScene::new(parse_schema(json).expect("schema")));
        write(&shown, &view.arrangement()).expect("nothing to do");
        assert!(read(&shown).expect("none").is_none());

        view.move_node(0, [1.0, 0.0, 0.0]).expect("moved");
        write(&shown, &view.arrangement()).expect("saved");
        assert_eq!(read(&shown).expect("read"), Some(view.arrangement()));

        // Putting things back is saved too.
        view.restore_layout().expect("restored");
        write(&shown, &view.arrangement()).expect("saved");
        assert!(read(&shown).expect("read").expect("a file").is_empty());

        std::fs::write(path_for(&shown), "nonsense").expect("write");
        assert!(read(&shown).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
