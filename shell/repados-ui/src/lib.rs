mod art;
mod home;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod input;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod launcher;
mod status;
pub use home::Home;
pub use status::Status;
pub mod motion;
