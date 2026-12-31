use crate::{SealedSurface, receive_descriptor, receive_surface, send_descriptor};

use repados_surface::SurfaceLayout;

use std::fs::{self, File};
use std::io::{self, Write};
use std::mem::{size_of, zeroed};
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};

const TAG: u8 = 0x53;

#[repr(C)]
struct ControlBuffer {
    alignment: [libc::cmsghdr; 0],
    bytes: [u8; 1024],
}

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

fn fd_count() -> usize {
    fs::read_dir("/proc/self/fd").unwrap().count()
}

fn surface() -> SealedSurface {
    SealedSurface::create(SurfaceLayout::new(1, 1).unwrap(), &[16, 27, 51, 255]).unwrap()
}

fn send_packet(socket: &OwnedFd, payload: &[u8], descriptors: &[libc::c_int]) {
    assert!(!payload.is_empty());
    assert!(!descriptors.is_empty());

    let mut control = ControlBuffer {
        alignment: [],
        bytes: [0; 1024],
    };

    let descriptor_bytes = std::mem::size_of_val(descriptors);

    let space = unsafe { libc::CMSG_SPACE(descriptor_bytes.try_into().unwrap()) } as usize;

    assert!(space <= control.bytes.len());

    let mut iov = libc::iovec {
        iov_base: payload.as_ptr().cast_mut().cast(),
        iov_len: payload.len(),
    };

    let mut message: libc::msghdr = unsafe { zeroed() };

    message.msg_iov = &mut iov;
    message.msg_iovlen = 1;

    message.msg_control = control.bytes.as_mut_ptr().cast();

    message.msg_controllen = space.try_into().unwrap();

    unsafe {
        let header = libc::CMSG_FIRSTHDR(&message);

        assert!(!header.is_null());

        (*header).cmsg_level = libc::SOL_SOCKET;

        (*header).cmsg_type = libc::SCM_RIGHTS;

        (*header).cmsg_len =
            crate::control_length(libc::CMSG_LEN(descriptor_bytes.try_into().unwrap())).unwrap();

        std::ptr::copy_nonoverlapping(
            descriptors.as_ptr().cast::<u8>(),
            libc::CMSG_DATA(header),
            descriptor_bytes,
        );

        let sent = libc::sendmsg(
            socket.as_raw_fd(),
            &message,
            libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT,
        );

        assert_eq!(
            sent,
            payload.len() as isize,
            "{}",
            io::Error::last_os_error()
        );
    }
}

fn assert_rejected(receiver: &OwnedFd) {
    let error = receive_descriptor(receiver.as_fd()).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

fn assert_channel_recovers(sender: &OwnedFd, receiver: &OwnedFd, source: &SealedSurface) {
    send_descriptor(sender.as_fd(), source.descriptor()).unwrap();

    let received = receive_surface(receiver.as_fd(), source.layout()).unwrap();

    assert_eq!(received.read_pixels().unwrap(), [16, 27, 51, 255]);
}

#[test]
fn rejects_multiple_descriptors_without_leaks() {
    let (sender, receiver) = pair();
    let source = surface();

    let fd = source.descriptor().as_raw_fd();

    let before = fd_count();

    send_packet(&sender, &[TAG], &[fd, fd]);

    assert_rejected(&receiver);

    assert_eq!(fd_count(), before);

    assert_channel_recovers(&sender, &receiver, &source);

    assert_eq!(fd_count(), before);
}

#[test]
fn rejects_truncated_control_without_leaks() {
    let (sender, receiver) = pair();
    let source = surface();

    let fd = source.descriptor().as_raw_fd();

    let descriptors = [fd; 64];

    assert!(descriptors.len() * size_of::<libc::c_int>() > 128);

    let before = fd_count();

    send_packet(&sender, &[TAG], &descriptors);

    assert_rejected(&receiver);

    assert_eq!(fd_count(), before);

    assert_channel_recovers(&sender, &receiver, &source);

    assert_eq!(fd_count(), before);
}

#[test]
fn rejects_wrong_tag_with_descriptor() {
    let (sender, receiver) = pair();
    let source = surface();

    let before = fd_count();

    send_packet(&sender, &[0x99], &[source.descriptor().as_raw_fd()]);

    assert_rejected(&receiver);

    assert_eq!(fd_count(), before);
}

#[test]
fn rejects_truncated_payload_with_descriptor() {
    let (sender, receiver) = pair();
    let source = surface();

    let before = fd_count();

    send_packet(&sender, &[TAG, 0x01], &[source.descriptor().as_raw_fd()]);

    assert_rejected(&receiver);

    assert_eq!(fd_count(), before);
}

#[test]
fn rejects_sealed_transparent_pixels() {
    let (sender, receiver) = pair();

    let fd = unsafe {
        libc::memfd_create(
            c"invalid-pixels".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING | 0x0008,
        )
    };

    assert!(fd >= 0);

    let mut file = unsafe { File::from_raw_fd(fd) };

    file.set_len(4).unwrap();

    file.write_all(&[16, 27, 51, 0]).unwrap();

    let seals =
        libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL | 0x0020;

    assert_eq!(
        unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals,) },
        0
    );

    use std::os::unix::fs::MetadataExt;

    let actual_seals = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GET_SEALS) };

    assert!(actual_seals >= 0);
    assert_eq!(actual_seals & seals, seals);
    assert_eq!(file.metadata().unwrap().len(), 4);
    assert_eq!(file.metadata().unwrap().mode() & 0o111, 0);

    let before = fd_count();

    send_descriptor(sender.as_fd(), file.as_fd()).unwrap();

    assert!(receive_surface(receiver.as_fd(), SurfaceLayout::new(1, 1).unwrap(),).is_err());

    assert_eq!(fd_count(), before);
}

#[test]
fn rejects_directory_descriptor() {
    let (sender, receiver) = pair();

    let directory = File::open("/").unwrap();

    let before = fd_count();

    send_descriptor(sender.as_fd(), directory.as_fd()).unwrap();

    assert!(receive_surface(receiver.as_fd(), SurfaceLayout::new(1, 1).unwrap(),).is_err());

    assert_eq!(fd_count(), before);
}

#[test]
fn handles_backpressure_and_recovers() {
    let (sender, receiver) = pair();
    let source = surface();

    let size: libc::c_int = 4096;

    assert_eq!(
        unsafe {
            libc::setsockopt(
                sender.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_SNDBUF,
                (&size as *const libc::c_int).cast(),
                size_of::<libc::c_int>().try_into().unwrap(),
            )
        },
        0
    );

    let before = fd_count();

    let mut queued = 0usize;
    let mut saturated = false;

    for _ in 0..1024 {
        match send_descriptor(sender.as_fd(), source.descriptor()) {
            Ok(()) => queued += 1,

            Err(error) => {
                assert_eq!(error.kind(), io::ErrorKind::WouldBlock);

                saturated = true;
                break;
            }
        }
    }

    assert!(saturated);
    assert!(queued > 0);

    for _ in 0..queued {
        drop(receive_descriptor(receiver.as_fd()).unwrap());
    }

    assert_eq!(fd_count(), before);

    assert_channel_recovers(&sender, &receiver, &source);

    assert_eq!(fd_count(), before);
}

#[test]
fn rejects_one_thousand_packets_without_leaks() {
    let (sender, receiver) = pair();
    let source = surface();

    let fd = source.descriptor().as_raw_fd();

    let before = fd_count();

    for index in 0..1000 {
        match index % 4 {
            0 => send_packet(&sender, &[0x99], &[fd]),

            1 => send_packet(&sender, &[TAG, 0x01], &[fd]),

            2 => send_packet(&sender, &[TAG], &[fd, fd]),

            _ => send_packet(&sender, &[TAG], &[fd; 64]),
        }

        assert_rejected(&receiver);

        assert_eq!(fd_count(), before, "descriptor leak at iteration {index}");
    }

    assert_channel_recovers(&sender, &receiver, &source);

    assert_eq!(fd_count(), before);

    println!("ADVERSARIAL_1000_PACKETS_OK");
}

#[test]
fn authenticated_multiple_descriptors_stress() {
    use crate::{PeerIdentity, enable_credentials, receive_authenticated_descriptor};

    let (sender, receiver) = pair();

    enable_credentials(receiver.as_fd()).unwrap();

    let identity = PeerIdentity {
        pid: unsafe { libc::getpid() },
        uid: unsafe { libc::getuid() },
        gid: unsafe { libc::getgid() },
    };

    let source = surface();
    let fd = source.descriptor().as_raw_fd();
    let before = fd_count();

    for index in 0..1000 {
        if index % 2 == 0 {
            send_packet(&sender, &[TAG], &[fd, fd]);
        } else {
            send_packet(&sender, &[TAG], &[fd; 64]);
        }

        let error = receive_authenticated_descriptor(receiver.as_fd(), identity).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        assert_eq!(fd_count(), before, "descriptor leak at iteration {index}");

        send_descriptor(sender.as_fd(), source.descriptor()).unwrap();

        let received = receive_authenticated_descriptor(receiver.as_fd(), identity).unwrap();

        let flags = unsafe { libc::fcntl(received.as_raw_fd(), libc::F_GETFD) };

        assert!(flags >= 0);
        assert_ne!(flags & libc::FD_CLOEXEC, 0);

        let recovered = SealedSurface::from_descriptor(source.layout(), received).unwrap();

        assert_eq!(recovered.read_pixels().unwrap(), [16, 27, 51, 255]);

        drop(recovered);

        assert_eq!(fd_count(), before, "recovery leak at iteration {index}");
    }

    println!("AUTHENTICATED_MULTI_FD_1000_OK");
}
