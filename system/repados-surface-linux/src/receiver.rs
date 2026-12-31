use crate::SealedSurface;
use repados_surface::SurfaceLayout;

use std::io;
use std::mem::{size_of, zeroed};
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};

const SURFACE_TAG: u8 = 0x53;

#[repr(C)]
struct ControlBuffer {
    alignment: [libc::cmsghdr; 0],
    bytes: [u8; 128],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerIdentity {
    pub pid: libc::pid_t,
    pub uid: libc::uid_t,
    pub gid: libc::gid_t,
}

pub fn enable_credentials(socket: BorrowedFd<'_>) -> io::Result<()> {
    let enabled: libc::c_int = 1;

    let result = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PASSCRED,
            (&enabled as *const libc::c_int).cast(),
            size_of::<libc::c_int>() as libc::socklen_t,
        )
    };

    if result != 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}

pub fn receive_descriptor(socket: BorrowedFd<'_>) -> io::Result<OwnedFd> {
    receive_packet(socket, None)
}

pub fn receive_authenticated_descriptor(
    socket: BorrowedFd<'_>,
    expected: PeerIdentity,
) -> io::Result<OwnedFd> {
    if expected.pid <= 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }

    receive_packet(socket, Some(expected))
}

fn receive_packet(socket: BorrowedFd<'_>, expected: Option<PeerIdentity>) -> io::Result<OwnedFd> {
    let mut tag = 0u8;

    let mut iov = libc::iovec {
        iov_base: (&mut tag as *mut u8).cast(),
        iov_len: 1,
    };

    let mut control = ControlBuffer {
        alignment: [],
        bytes: [0; 128],
    };

    let mut message: libc::msghdr = unsafe { zeroed() };

    message.msg_iov = &mut iov;
    message.msg_iovlen = 1;

    message.msg_control = control.bytes.as_mut_ptr().cast();

    message.msg_controllen = control
        .bytes
        .len()
        .try_into()
        .map_err(|_| io::ErrorKind::InvalidData)?;

    let received = unsafe {
        libc::recvmsg(
            socket.as_raw_fd(),
            &mut message,
            libc::MSG_CMSG_CLOEXEC | libc::MSG_DONTWAIT,
        )
    };

    if received < 0 {
        return Err(io::Error::last_os_error());
    }

    // Acquire ownership before rejecting the packet.
    // Every received descriptor must be released on error.
    let mut descriptor: Option<OwnedFd> = None;

    let mut valid = true;
    let mut headers = 0usize;
    let mut credentials: Option<PeerIdentity> = None;

    let minimum = unsafe { libc::CMSG_LEN(0) } as usize;

    let control_len = message.msg_controllen as usize;

    if control_len > control.bytes.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }

    unsafe {
        let mut header = libc::CMSG_FIRSTHDR(&message);

        while !header.is_null() {
            headers += 1;

            let offset = header as usize - control.bytes.as_ptr() as usize;

            let length = (*header).cmsg_len as usize;

            if length < minimum || offset > control_len || length > control_len - offset {
                valid = false;
                break;
            }

            if (*header).cmsg_level == libc::SOL_SOCKET && (*header).cmsg_type == libc::SCM_RIGHTS {
                let payload = length - minimum;

                if !payload.is_multiple_of(size_of::<libc::c_int>()) {
                    valid = false;
                }

                let count = payload / size_of::<libc::c_int>();

                let data = libc::CMSG_DATA(header).cast::<libc::c_int>();

                for index in 0..count {
                    let fd = std::ptr::read_unaligned(data.add(index));

                    if fd < 0 {
                        valid = false;
                    } else {
                        let owned = OwnedFd::from_raw_fd(fd);

                        if descriptor.is_some() {
                            // Reject additional descriptors but keep
                            // consuming ancillary data so every
                            // received descriptor is closed.
                            valid = false;
                            drop(owned);
                        } else {
                            descriptor = Some(owned);
                        }
                    }
                }
            } else if (*header).cmsg_level == libc::SOL_SOCKET
                && (*header).cmsg_type == libc::SCM_CREDENTIALS
            {
                if credentials.is_some() || length != minimum + size_of::<libc::ucred>() {
                    valid = false;
                } else {
                    let peer =
                        std::ptr::read_unaligned(libc::CMSG_DATA(header).cast::<libc::ucred>());

                    credentials = Some(PeerIdentity {
                        pid: peer.pid,
                        uid: peer.uid,
                        gid: peer.gid,
                    });
                }
            } else {
                valid = false;
            }

            header = libc::CMSG_NXTHDR(&message, header);
        }
    }

    // A zero-length SOCK_SEQPACKET message can still carry credentials.
    // Only a genuinely empty control buffer denotes EOF on this channel.
    if received == 0
        && control_len == 0
        && message.msg_flags & (libc::MSG_TRUNC | libc::MSG_CTRUNC) == 0
    {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }

    if !valid
        || received != 1
        || tag != SURFACE_TAG
        || headers != if expected.is_some() { 2 } else { 1 }
        || descriptor.is_none()
        || message.msg_flags & (libc::MSG_TRUNC | libc::MSG_CTRUNC) != 0
    {
        return Err(io::ErrorKind::InvalidData.into());
    }

    if credentials != expected {
        return Err(io::ErrorKind::PermissionDenied.into());
    }

    descriptor.ok_or_else(|| io::ErrorKind::InvalidData.into())
}

pub fn receive_surface(socket: BorrowedFd<'_>, layout: SurfaceLayout) -> io::Result<SealedSurface> {
    let descriptor = receive_descriptor(socket)?;

    SealedSurface::from_descriptor(layout, descriptor)
}

pub fn receive_authenticated_surface(
    socket: BorrowedFd<'_>,
    layout: SurfaceLayout,
    expected: PeerIdentity,
) -> io::Result<SealedSurface> {
    let descriptor = receive_authenticated_descriptor(socket, expected)?;
    SealedSurface::from_descriptor(layout, descriptor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::send_descriptor;
    use std::fs::File;
    use std::os::fd::AsFd;

    fn pair() -> (OwnedFd, OwnedFd) {
        let mut fds = [-1; 2];

        assert_eq!(
            unsafe {
                libc::socketpair(
                    libc::AF_UNIX,
                    libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                    0,
                    fds.as_mut_ptr(),
                )
            },
            0
        );

        unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) }
    }

    fn send_bytes(socket: &OwnedFd, bytes: &[u8]) {
        assert_eq!(
            unsafe {
                libc::send(
                    socket.as_raw_fd(),
                    bytes.as_ptr().cast(),
                    bytes.len(),
                    libc::MSG_NOSIGNAL,
                )
            },
            bytes.len() as isize
        );
    }

    #[test]
    fn receives_valid_surface() {
        let (sender, receiver) = pair();

        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[10, 20, 30, 255]).unwrap();

        send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

        drop(surface);

        let received = receive_surface(receiver.as_fd(), layout).unwrap();

        received.verify().unwrap();

        assert_eq!(received.read_pixels().unwrap(), [10, 20, 30, 255]);
    }

    #[test]
    fn rejects_missing_descriptor() {
        let (sender, receiver) = pair();

        send_bytes(&sender, &[SURFACE_TAG]);

        assert!(receive_descriptor(receiver.as_fd()).is_err());
    }

    #[test]
    fn rejects_wrong_tag() {
        let (sender, receiver) = pair();

        send_bytes(&sender, &[0x99]);

        assert!(receive_descriptor(receiver.as_fd()).is_err());
    }

    #[test]
    fn rejects_truncated_payload() {
        let (sender, receiver) = pair();

        send_bytes(&sender, &[SURFACE_TAG, 0x01]);

        assert!(receive_descriptor(receiver.as_fd()).is_err());
    }

    #[test]
    fn handles_empty_socket() {
        let (_sender, receiver) = pair();

        let error = receive_descriptor(receiver.as_fd()).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
    }

    #[test]
    fn handles_disconnection() {
        let (sender, receiver) = pair();

        drop(sender);

        let error = receive_descriptor(receiver.as_fd()).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn rejects_unsealed_descriptor() {
        let (sender, receiver) = pair();

        let fd = unsafe {
            libc::memfd_create(
                c"unsealed".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
            )
        };

        assert!(fd >= 0);

        let file = unsafe { File::from_raw_fd(fd) };

        file.set_len(4).unwrap();

        send_descriptor(sender.as_fd(), file.as_fd()).unwrap();

        let layout = SurfaceLayout::new(1, 1).unwrap();

        assert!(receive_surface(receiver.as_fd(), layout,).is_err());
    }

    #[test]
    fn rejects_wrong_surface_size() {
        let (sender, receiver) = pair();

        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[1, 2, 3, 255]).unwrap();

        send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

        let wrong = SurfaceLayout::new(2, 2).unwrap();

        assert!(receive_surface(receiver.as_fd(), wrong,).is_err());
    }

    #[test]
    fn receives_full_retina_surface() {
        let (sender, receiver) = pair();

        let layout = crate::retina_layout();

        let pixels = vec![255; layout.bytes()];

        let surface = SealedSurface::create(layout, &pixels).unwrap();

        send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

        drop(surface);

        let received = receive_surface(receiver.as_fd(), layout).unwrap();

        assert_eq!(received.read_pixels().unwrap(), pixels);
    }
}
