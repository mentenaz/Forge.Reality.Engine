// SPDX-License-Identifier: GPL-3.0-or-later
//! What can go wrong while rendering.

use std::fmt;

/// The underlying failure reported by the GPU layer or the system.
type Source = Box<dyn std::error::Error + Send + Sync>;

/// Why the renderer could not do what it was asked. New kinds may be added,
/// so a `match` needs a `_` arm.
#[derive(Debug)]
#[non_exhaustive]
pub enum RenderError {
    /// No GPU adapter suits the request.
    NoAdapter {
        /// Which request found none.
        what: &'static str,
        /// What the GPU layer reported.
        source: wgpu::RequestAdapterError,
    },
    /// The adapter refused to give a device.
    NoDevice {
        /// Which request was refused.
        what: &'static str,
        /// What the GPU layer reported.
        source: wgpu::RequestDeviceError,
    },
    /// The window surface offers no color format to draw in.
    NoSurfaceFormat,
    /// A scene is needed and none has been uploaded.
    NoScene,
    /// A scene to upload has nothing to draw.
    EmptyScene,
    /// An object index the current scene does not have.
    UnknownObject(usize),
    /// A connection index the current batch does not have.
    UnknownConnection(usize),
    /// A mesh or transform that cannot be drawn.
    InvalidGeometry(&'static str),
    /// A material with a value outside its range.
    InvalidMaterial,
    /// Frame dimensions or a format this renderer cannot draw to.
    InvalidTarget(&'static str),
    /// More than the GPU, or the renderer's numbering, can hold.
    TooLarge(&'static str),
    /// The GPU did not finish the work or hand back its results.
    Gpu {
        /// What was being done.
        what: &'static str,
        /// What the GPU layer or the system reported, if anything.
        source: Option<Source>,
    },
    /// A state the renderer should never reach; a bug.
    Internal(&'static str),
}

impl RenderError {
    pub(crate) fn gpu<E: Into<Source>>(what: &'static str) -> impl FnOnce(E) -> Self {
        move |source| Self::Gpu {
            what,
            source: Some(source.into()),
        }
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter { what, .. }
            | Self::NoDevice { what, .. }
            | Self::Gpu { what, .. }
            | Self::InvalidGeometry(what)
            | Self::InvalidTarget(what)
            | Self::TooLarge(what)
            | Self::Internal(what) => formatter.write_str(what),
            Self::NoSurfaceFormat => {
                formatter.write_str("The window surface has no supported color formats")
            }
            Self::NoScene => formatter.write_str("No scene has been uploaded"),
            Self::InvalidMaterial => formatter.write_str("A material value is out of range"),
            Self::EmptyScene => formatter.write_str("Scene must contain at least one face"),
            Self::UnknownObject(index) => {
                write!(formatter, "Object {index} is outside the current scene")
            }
            Self::UnknownConnection(index) => {
                write!(formatter, "Connection {index} is outside the current batch")
            }
        }
    }
}

impl std::error::Error for RenderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NoAdapter { source, .. } => Some(source),
            Self::NoDevice { source, .. } => Some(source),
            Self::Gpu {
                source: Some(source),
                ..
            } => Some(source.as_ref()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RenderError;
    use std::error::Error as _;

    #[test]
    fn errors_can_cross_threads_and_keep_their_cause() {
        // What `anyhow` and most hosts need.
        fn usable<T: std::error::Error + Send + Sync + 'static>() {}
        usable::<RenderError>();

        let timeout = std::sync::mpsc::RecvTimeoutError::Timeout;
        let error = RenderError::gpu("Did not receive the result")(timeout);
        assert_eq!(error.to_string(), "Did not receive the result");
        assert_eq!(
            error.source().map(ToString::to_string),
            Some(timeout.to_string())
        );
        assert!(RenderError::NoScene.source().is_none());
        assert_eq!(
            RenderError::UnknownObject(7).to_string(),
            "Object 7 is outside the current scene"
        );
    }
}
