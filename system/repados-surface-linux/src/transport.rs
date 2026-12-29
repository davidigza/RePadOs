use std::io;
use std::mem::{size_of, zeroed};
use std::os::fd::{AsRawFd, BorrowedFd};

const SURFACE_TAG: u8 = 0x53;

#[repr(C)]
struct ControlBuffer {
    alignment: [libc::cmsghdr; 0],
    bytes: [u8; 64],
}

pub fn send_descriptor(socket: BorrowedFd<'_>, descriptor: BorrowedFd<'_>) -> io::Result<()> {
    let mut tag = SURFACE_TAG;

    let mut iov = libc::iovec {
        iov_base: (&mut tag as *mut u8).cast(),
        iov_len: 1,
    };

    let mut control = ControlBuffer {
        alignment: [],
        bytes: [0; 64],
    };

    let mut message: libc::msghdr = unsafe { zeroed() };

    let space = unsafe { libc::CMSG_SPACE(size_of::<libc::c_int>() as u32) } as usize;

    if space > control.bytes.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }

    message.msg_iov = &mut iov;
    message.msg_iovlen = 1;

    message.msg_control = control.bytes.as_mut_ptr().cast();

    message.msg_controllen = space.try_into().map_err(|_| io::ErrorKind::InvalidData)?;

    unsafe {
        let header = libc::CMSG_FIRSTHDR(&message);

        if header.is_null() {
            return Err(io::ErrorKind::InvalidData.into());
        }

        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;

        (*header).cmsg_len =
            crate::control_length(libc::CMSG_LEN(size_of::<libc::c_int>() as u32))?;

        std::ptr::write_unaligned(
            libc::CMSG_DATA(header).cast::<libc::c_int>(),
            descriptor.as_raw_fd(),
        );
    }

    loop {
        let result = unsafe {
            libc::sendmsg(
                socket.as_raw_fd(),
                &message,
                libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT,
            )
        };

        if result == 1 {
            return Ok(());
        }

        if result < 0 {
            let error = io::Error::last_os_error();

            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }

            return Err(error);
        }

        return Err(io::ErrorKind::WriteZero.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SealedSurface;
    use repados_surface::SurfaceLayout;
    use std::fs::File;
    use std::os::fd::{AsFd, FromRawFd, OwnedFd};
    use std::os::unix::fs::FileExt;

    fn socket_pair() -> (OwnedFd, OwnedFd) {
        let mut fds = [-1; 2];

        let result = unsafe {
            libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                0,
                fds.as_mut_ptr(),
            )
        };

        assert_eq!(result, 0);

        unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) }
    }

    fn receive_for_test(socket: &OwnedFd) -> OwnedFd {
        let mut tag = 0u8;

        let mut iov = libc::iovec {
            iov_base: (&mut tag as *mut u8).cast(),
            iov_len: 1,
        };

        let mut control = ControlBuffer {
            alignment: [],
            bytes: [0; 64],
        };

        let mut message: libc::msghdr = unsafe { zeroed() };

        message.msg_iov = &mut iov;
        message.msg_iovlen = 1;

        message.msg_control = control.bytes.as_mut_ptr().cast();

        message.msg_controllen = control
            .bytes
            .len()
            .try_into()
            .expect("control buffer length fits ABI");

        let received = unsafe {
            libc::recvmsg(
                socket.as_raw_fd(),
                &mut message,
                libc::MSG_CMSG_CLOEXEC | libc::MSG_DONTWAIT,
            )
        };

        assert_eq!(received, 1);
        assert_eq!(tag, SURFACE_TAG);

        assert_eq!(message.msg_flags & (libc::MSG_TRUNC | libc::MSG_CTRUNC), 0);

        unsafe {
            let header = libc::CMSG_FIRSTHDR(&message);

            assert!(!header.is_null());

            assert_eq!((*header).cmsg_level, libc::SOL_SOCKET);

            assert_eq!((*header).cmsg_type, libc::SCM_RIGHTS);

            assert_eq!(
                (*header).cmsg_len,
                libc::CMSG_LEN(size_of::<libc::c_int>() as u32) as _
            );

            let fd = std::ptr::read_unaligned(libc::CMSG_DATA(header).cast::<libc::c_int>());

            assert!(fd >= 0);

            OwnedFd::from_raw_fd(fd)
        }
    }

    #[test]
    fn descriptor_roundtrip() {
        let (sender, receiver) = socket_pair();

        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[10, 20, 30, 255]).unwrap();

        send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

        let received = receive_for_test(&receiver);

        drop(surface);

        let file = File::from(received);

        let mut pixels = [0; 4];

        file.read_exact_at(&mut pixels, 0).unwrap();

        assert_eq!(pixels, [10, 20, 30, 255]);

        let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFD) };

        assert!(flags >= 0);

        assert_ne!(flags & libc::FD_CLOEXEC, 0);
    }

    #[test]
    fn transferred_surface_remains_sealed() {
        let (sender, receiver) = socket_pair();

        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[1, 2, 3, 255]).unwrap();

        send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

        let file = File::from(receive_for_test(&receiver));

        let seals = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GET_SEALS) };

        let required =
            libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;

        assert!(seals >= 0);

        assert_eq!(seals & required, required);

        let error = file.write_at(&[9], 0).unwrap_err();

        assert_eq!(error.raw_os_error(), Some(libc::EPERM));
    }

    #[test]
    fn disconnected_receiver_is_handled() {
        let (sender, receiver) = socket_pair();

        drop(receiver);

        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[1, 2, 3, 255]).unwrap();

        assert!(send_descriptor(sender.as_fd(), surface.descriptor(),).is_err());
    }

    #[test]
    fn full_retina_descriptor_transfer() {
        let (sender, receiver) = socket_pair();

        let layout = crate::retina_layout();

        let mut pixels = vec![255; layout.bytes()];

        for pixel in pixels.as_chunks_mut::<4>().0.iter_mut() {
            pixel.copy_from_slice(&[16, 27, 51, 255]);
        }

        let surface = SealedSurface::create(layout, &pixels).unwrap();

        send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

        let file = File::from(receive_for_test(&receiver));

        drop(surface);

        assert_eq!(file.metadata().unwrap().len(), 12_582_912);

        let mut received = vec![0; layout.bytes()];

        file.read_exact_at(&mut received, 0).unwrap();

        assert_eq!(received, pixels);
    }
}
