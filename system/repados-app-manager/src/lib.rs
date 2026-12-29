#![forbid(unsafe_code)]

pub mod manifest;
pub mod registry;

pub use manifest::{Capability, Manifest};
pub use registry::Registry;

pub mod process;
pub use process::{ProcessExit, ProcessManager};

#[cfg(unix)]
pub mod ipc;
