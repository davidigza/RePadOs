#![forbid(unsafe_code)]

pub mod compositor;
pub mod geometry;

pub use compositor::{Compositor, Focus, InputTarget, Surface, SurfaceId};
pub use geometry::Rect;

#[cfg(unix)]
pub mod pixels;
