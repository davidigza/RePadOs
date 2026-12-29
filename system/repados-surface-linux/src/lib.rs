#![deny(unsafe_op_in_unsafe_fn)]

use repados_surface::SurfaceLayout;

pub const WIDTH: u32 = 1536;
pub const HEIGHT: u32 = 2048;

pub fn retina_layout() -> SurfaceLayout {
    SurfaceLayout::new(WIDTH, HEIGHT).expect("valid Retina layout")
}

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
pub use linux::SealedSurface;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retina_dimensions() {
        let layout = retina_layout();
        assert_eq!(layout.width(), 1536);
        assert_eq!(layout.height(), 2048);
        assert_eq!(layout.stride(), 6144);
        assert_eq!(layout.bytes(), 12_582_912);
    }
}

#[cfg(target_os = "linux")]
mod transport;

#[cfg(target_os = "linux")]
pub use transport::send_descriptor;

#[cfg(target_os = "linux")]
mod receiver;

#[cfg(target_os = "linux")]
pub use receiver::{
    PeerIdentity, enable_credentials, receive_authenticated_descriptor,
    receive_authenticated_surface, receive_descriptor, receive_surface,
};

#[cfg(all(test, target_os = "linux"))]
mod adversarial;

#[cfg(all(test, target_os = "linux"))]
mod authentication_tests;

// Linux musl and glibc expose different cmsghdr length field types.
#[cfg(target_os = "linux")]
fn control_length<T: TryFrom<u32>>(length: u32) -> std::io::Result<T> {
    T::try_from(length).map_err(|_| std::io::ErrorKind::InvalidData.into())
}
