// SPDX-License-Identifier: GPL-3.0-or-later
//! Showing a stream of rendered frames in GPUI.
//!
//! GPUI keeps every image it has painted in its sprite atlas until told to
//! drop it. A host that makes a new image for each frame must release the old
//! ones, or GPU memory grows by a frame's size every frame.

use std::sync::Arc;

use gpui::{RenderImage, Window};

/// The frame on screen and the one before it.
#[derive(Default)]
pub struct Frames {
    current: Option<Arc<RenderImage>>,
    previous: Option<Arc<RenderImage>>,
}

impl Frames {
    /// The frame to paint now, if one has been shown.
    pub fn current(&self) -> Option<Arc<RenderImage>> {
        self.current.clone()
    }

    /// Shows `next` from the following draw on. The frame two back is
    /// released: the last one may still be referenced by what is on screen.
    pub fn show(&mut self, next: Arc<RenderImage>, window: &mut Window) {
        if let Some(old) = std::mem::replace(&mut self.previous, self.current.replace(next))
            && let Err(error) = window.drop_image(old)
        {
            eprintln!("Could not release an old frame: {error:#}");
        }
    }
}
