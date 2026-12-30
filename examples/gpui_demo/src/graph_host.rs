// SPDX-License-Identifier: GPL-3.0-or-later
//! The standalone viewer: a window around `forge_reality_viewer`, which is the
//! view itself.
//!
//! ```text
//! cargo run --release -p forge-reality-engine-demo --bin forge-reality-graph-gpui -- <file> [--measure] [--maximized] [--no-map] [--no-names] [--light | --dark]
//! ```
//!
//! Without a file, the example workflow opens. Setting
//! `FORGE_REALITY_LOG_EVENTS` prints each selection as the event a hosting
//! application would be sent. `--measure` turns the view on every frame, prints
//! what each step costs and quits. `--no-map` and `--no-names` leave those out,
//! for finding what a frame's time goes on. The theme is the system's until `L`
//! chooses the other one, which is remembered; `--light` and `--dark` set the
//! theme for one run without changing what is remembered.

mod settings;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use anyhow::ensure;
use forge_reality_viewer::{Viewer, ViewerOptions, ViewerOutput, open};
use gpui::{
    App, AppContext as _, Bounds, Entity, Window, WindowAppearance, WindowBounds, WindowOptions,
    px, size,
};
use gpui_component::{Root, Theme, ThemeMode};
use gpui_platform::application;

/// Opened when no file is named, from the repository root.
const DEFAULT_FILE: &str = "examples/workflows/Order_Processing.flow.json";

#[derive(Debug, PartialEq)]
struct Arguments {
    path: PathBuf,
    measure: bool,
    maximized: bool,
    /// Left out while looking for what costs frame time.
    no_map: bool,
    no_names: bool,
    /// The theme asked for, if any; otherwise the remembered one.
    light: Option<bool>,
}

fn parse_arguments(arguments: &[String]) -> anyhow::Result<Arguments> {
    let mut parsed = Arguments {
        path: PathBuf::new(),
        measure: false,
        maximized: false,
        no_map: false,
        no_names: false,
        light: None,
    };
    let mut paths = 0;
    for argument in arguments {
        match argument.as_str() {
            "--measure" => parsed.measure = true,
            "--maximized" => parsed.maximized = true,
            "--no-map" => parsed.no_map = true,
            "--no-names" => parsed.no_names = true,
            "--light" => parsed.light = Some(true),
            "--dark" => parsed.light = Some(false),
            flag if flag.starts_with("--") => anyhow::bail!("Unknown option {flag}"),
            path => {
                parsed.path = path.into();
                paths += 1;
            }
        }
    }
    if paths == 0 {
        parsed.path = DEFAULT_FILE.into();
    }
    ensure!(
        paths <= 1,
        "Usage: forge-reality-graph-gpui [schema.json | name.flow.json | folder] [--measure] [--maximized] [--no-map] [--no-names] [--light | --dark]"
    );
    Ok(parsed)
}

fn is_light(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Light | WindowAppearance::VibrantLight
    )
}

/// Makes the application light or dark: as chosen, or else as the system is.
/// The viewer follows.
fn apply_theme(choice: Option<bool>, window: &mut Window, cx: &mut App) {
    let mode = if choice.unwrap_or_else(|| is_light(window.appearance())) {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(mode, Some(window), cx);
}

/// Does what the viewer asks of its application. `choice` is the theme chosen,
/// `None` while the system's is followed.
fn answer(
    viewer: Entity<Viewer>,
    output: &ViewerOutput,
    choice: &Cell<Option<bool>>,
    window: &mut Window,
    cx: &mut App,
) {
    match output {
        ViewerOutput::Requested(event) => {
            // There is no host application here to act on it.
            println!("event: {event:?}");
            viewer.update(cx, |viewer, cx| {
                viewer.set_notice("Request printed to the console", cx);
            });
        }
        ViewerOutput::Selected(event) => {
            if std::env::var_os("FORGE_REALITY_LOG_EVENTS").is_some() {
                eprintln!("[viewer-event] {event:?}");
            }
        }
        ViewerOutput::ThemeRequested(light) => {
            // Choosing what the system has goes back to following it.
            let chosen = (*light != is_light(window.appearance())).then_some(*light);
            choice.set(chosen);
            apply_theme(chosen, window, cx);
            if let Some(path) = settings::file()
                && let Err(error) = settings::save_theme(&path, chosen)
            {
                viewer.update(cx, |viewer, cx| {
                    viewer.set_notice(format!("{error:#}"), cx);
                });
            }
        }
        ViewerOutput::Measured(report) => {
            println!("{report}");
            cx.quit();
        }
    }
}

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let Arguments {
        path,
        measure,
        maximized,
        no_map,
        no_names,
        light,
    } = parse_arguments(&arguments)?;
    let opened = open(&path)?;
    let options = ViewerOptions {
        map: !no_map,
        names: !no_names,
        theme_key: true,
        measure,
    };
    let chosen = light.or_else(|| settings::load_light(&settings::file()?));
    let choice = Rc::new(Cell::new(chosen));
    let app = application().with_assets(gpui_component_assets::Assets);
    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(if maximized {
                    WindowBounds::Maximized(bounds)
                } else {
                    WindowBounds::Windowed(bounds)
                }),
                ..Default::default()
            },
            move |window, cx| {
                apply_theme(choice.get(), window, cx);
                let followed = choice.clone();
                window
                    .observe_window_appearance(move |window, cx| {
                        if followed.get().is_none() {
                            apply_theme(None, window, cx);
                        }
                    })
                    .detach();
                let viewer = cx.new(|cx| Viewer::new(opened, options, window, cx));
                window
                    .subscribe(&viewer, cx, move |viewer, output, window, cx| {
                        answer(viewer, output, &choice, window, cx);
                    })
                    .detach();
                cx.new(|cx| Root::new(viewer, window, cx))
            },
        );
        cx.spawn(async move |cx| match window.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => {
                eprintln!("Could not open the window: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn arguments_name_one_file_and_options() {
        let parse = |list: &[&str]| {
            parse_arguments(&list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
        };
        let both = parse(&["a.json", "--maximized", "--measure"]).expect("options");
        assert!(both.measure && both.maximized && both.path == Path::new("a.json"));
        assert!(!parse(&["a.json"]).expect("file").measure);
        let bare = parse(&["a.json", "--no-map", "--no-names"]).expect("switches");
        assert!(bare.no_map && bare.no_names && !both.no_map);
        assert_eq!(both.light, None);
        assert_eq!(parse(&["--light"]).expect("light").light, Some(true));
        assert_eq!(parse(&["--dark"]).expect("dark").light, Some(false));
        assert_eq!(parse(&[]).expect("default").path, Path::new(DEFAULT_FILE));
        assert!(parse(&["a", "b"]).is_err());
        assert!(parse(&["a", "--nonsense"]).is_err());
    }
}
