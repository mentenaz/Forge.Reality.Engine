// SPDX-License-Identifier: GPL-3.0-or-later
//! `forge-reality-png <picture.png> [--out <folder>] [--name <module>]` writes
//! `<module>.rs` and `<module>.wgsl`, by default beside the picture and named
//! after it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use forge_reality_png::{MARK, convert};

const USAGE: &str = "forge-reality-png <picture.png> [--out <folder>] [--name <module>]";

fn run() -> Result<(), String> {
    let mut arguments = std::env::args_os().skip(1);
    let (mut picture, mut folder, mut name) = (None, None, None);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--out") => folder = Some(PathBuf::from(arguments.next().ok_or(USAGE)?)),
            Some("--name") => name = Some(arguments.next().ok_or(USAGE)?),
            Some(flag) if flag.starts_with('-') => return Err(USAGE.to_owned()),
            _ if picture.is_none() => picture = Some(PathBuf::from(argument)),
            _ => return Err(USAGE.to_owned()),
        }
    }
    let picture = picture.ok_or(USAGE)?;
    let beside = picture.parent().unwrap_or(Path::new("")).to_path_buf();
    let folder = folder.unwrap_or(beside);
    let name = name
        .or_else(|| picture.file_stem().map(ToOwned::to_owned))
        .ok_or(USAGE)?;

    let bytes = std::fs::read(&picture)
        .map_err(|error| format!("cannot read {}: {error}", picture.display()))?;
    let pair = convert(&bytes, &name.to_string_lossy()).map_err(|error| error.to_string())?;
    let files = [
        (folder.join(format!("{}.rs", pair.name)), &pair.rust),
        (folder.join(format!("{}.wgsl", pair.name)), &pair.wgsl),
    ];
    // Look at both before writing either, so that no hand-written file is lost.
    for (path, _) in &files {
        if let Ok(there) = std::fs::read_to_string(path)
            && !there.lines().take(2).any(|line| line.starts_with(MARK))
        {
            return Err(format!(
                "{} is there already and was not made by this tool",
                path.display()
            ));
        }
    }
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    for (path, text) in &files {
        std::fs::write(path, text)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        println!("{}", path.display());
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
