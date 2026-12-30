// SPDX-License-Identifier: GPL-3.0-or-later
//! The viewer as one part of an application's window, beside a heading and a
//! sidebar with a text field of its own and a button that changes the
//! application's theme, which the viewer follows.
//!
//! ```text
//! cargo run --release -p forge-reality-engine-demo --example embedded [-- <file or folder>]
//! ```

use std::path::PathBuf;

use forge_reality_viewer::{Viewer, ViewerOptions, open};
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, IntoElement, Render, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, size,
};
use gpui_component::{
    ActiveTheme as _, Root, Theme, ThemeMode,
    button::Button,
    input::{Input, InputState},
};
use gpui_platform::application;

/// Opened when no file is named, from the repository root.
const DEFAULT_FILE: &str = "examples/workflows/Order_Processing.flow.json";

/// The application around the viewer.
struct Host {
    viewer: Entity<Viewer>,
    notes: Entity<InputState>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(div().h(px(48.0)).p_3().child("The host's heading"))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .w(px(260.0))
                            .p_3()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child("The host's sidebar")
                            .child(Input::new(&self.notes))
                            .child(Button::new("theme").label("Light / dark").on_click(
                                |_, window, cx| {
                                    let mode = if cx.theme().mode.is_dark() {
                                        ThemeMode::Light
                                    } else {
                                        ThemeMode::Dark
                                    };
                                    Theme::change(mode, Some(window), cx);
                                },
                            )),
                    )
                    // The viewer fills this element and no more.
                    .child(div().flex_1().min_w_0().h_full().child(self.viewer.clone())),
            )
    }
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from(DEFAULT_FILE), PathBuf::from);
    let opened = open(&path)?;
    let options = ViewerOptions {
        map: true,
        names: true,
        theme_key: false,
        measure: false,
    };
    let app = application().with_assets(gpui_component_assets::Assets);
    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                let viewer = cx.new(|cx| Viewer::new(opened, options, window, cx));
                let notes =
                    cx.new(|cx| InputState::new(window, cx).placeholder("The host's text field"));
                let host = cx.new(|_| Host { viewer, notes });
                cx.new(|cx| Root::new(host, window, cx))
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
