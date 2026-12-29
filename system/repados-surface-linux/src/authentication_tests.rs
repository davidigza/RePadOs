use crate::{
    PeerIdentity, SealedSurface, enable_credentials, receive_authenticated_descriptor,
    receive_authenticated_surface, retina_layout, send_descriptor,
};

use repados_surface::SurfaceLayout;

use std::io;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};

fn pair(authenticated: bool) -> (OwnedFd, OwnedFd) {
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

    let sender = unsafe { OwnedFd::from_raw_fd(fds[0]) };

    let receiver = unsafe { OwnedFd::from_raw_fd(fds[1]) };

    if authenticated {
        enable_credentials(receiver.as_fd()).unwrap();
    }

    (sender, receiver)
}

fn identity() -> PeerIdentity {
    PeerIdentity {
        pid: unsafe { libc::getpid() },
        uid: unsafe { libc::getuid() },
        gid: unsafe { libc::getgid() },
    }
}

fn surface() -> SealedSurface {
    SealedSurface::create(SurfaceLayout::new(1, 1).unwrap(), &[16, 27, 51, 255]).unwrap()
}

fn fd_count() -> usize {
    std::fs::read_dir("/proc/self/fd").unwrap().count()
}

fn reject_identity(expected: PeerIdentity) {
    let (sender, receiver) = pair(true);
    let surface = surface();

    let before = fd_count();

    send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

    let error = receive_authenticated_descriptor(receiver.as_fd(), expected).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);

    assert_eq!(fd_count(), before);
}

#[test]
fn accepts_correct_credentials() {
    let (sender, receiver) = pair(true);
    let surface = surface();

    send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

    let received =
        receive_authenticated_surface(receiver.as_fd(), surface.layout(), identity()).unwrap();

    assert_eq!(received.read_pixels().unwrap(), [16, 27, 51, 255]);
}

#[test]
fn rejects_wrong_pid() {
    let mut expected = identity();

    expected.pid = expected.pid.checked_add(1).unwrap();

    reject_identity(expected);
}

#[test]
fn rejects_wrong_uid() {
    let mut expected = identity();

    expected.uid ^= 1;

    reject_identity(expected);
}

#[test]
fn rejects_wrong_gid() {
    let mut expected = identity();

    expected.gid ^= 1;

    reject_identity(expected);
}

#[test]
fn rejects_missing_credentials() {
    let (sender, receiver) = pair(false);
    let surface = surface();

    let before = fd_count();

    send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

    assert!(receive_authenticated_descriptor(receiver.as_fd(), identity(),).is_err());

    assert_eq!(fd_count(), before);
}

#[test]
fn handles_empty_authenticated_socket() {
    let (_sender, receiver) = pair(true);

    let error = receive_authenticated_descriptor(receiver.as_fd(), identity()).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
}

#[test]
fn handles_authenticated_disconnect() {
    let (sender, receiver) = pair(true);

    drop(sender);

    let error = receive_authenticated_descriptor(receiver.as_fd(), identity()).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
}

#[test]
fn accepts_authenticated_retina_surface() {
    let (sender, receiver) = pair(true);

    let layout = retina_layout();

    let pixels = vec![255; layout.bytes()];

    let surface = SealedSurface::create(layout, &pixels).unwrap();

    send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

    drop(surface);

    let received = receive_authenticated_surface(receiver.as_fd(), layout, identity()).unwrap();

    assert_eq!(received.read_pixels().unwrap(), pixels);

    println!("AUTHENTICATED_RETINA_OK");
}

#[test]
fn rejects_one_thousand_wrong_identities_without_leaks() {
    let (sender, receiver) = pair(true);
    let surface = surface();

    let before = fd_count();

    for index in 0..1000 {
        let mut expected = identity();

        match index % 3 {
            0 => expected.pid += 1,
            1 => expected.uid ^= 1,
            _ => expected.gid ^= 1,
        }

        send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

        let error = receive_authenticated_descriptor(receiver.as_fd(), expected).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);

        assert_eq!(fd_count(), before, "descriptor leak at packet {index}");
    }

    println!("AUTHENTICATION_1000_REJECTIONS_OK");
}

#[test]
fn recovers_after_rejected_identity() {
    let (sender, receiver) = pair(true);
    let surface = surface();

    let before = fd_count();

    let mut wrong = identity();

    wrong.uid ^= 1;

    send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

    assert!(receive_authenticated_descriptor(receiver.as_fd(), wrong,).is_err());

    send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();

    let received =
        receive_authenticated_surface(receiver.as_fd(), surface.layout(), identity()).unwrap();

    assert_eq!(received.read_pixels().unwrap(), [16, 27, 51, 255]);

    drop(received);

    assert_eq!(fd_count(), before);

    println!("AUTHENTICATION_RECOVERY_OK");
}

#[test]
fn empty_authenticated_packet_is_not_eof() {
    use std::os::fd::AsRawFd;
    let (sender, receiver) = pair(true);
    // SAFETY: zero bytes are read from this valid empty slice.
    let bytes: &[u8] = &[];
    assert_eq!(
        unsafe {
            libc::send(
                sender.as_raw_fd(),
                bytes.as_ptr().cast(),
                0,
                libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT,
            )
        },
        0
    );
    let source = surface();
    send_descriptor(sender.as_fd(), source.descriptor()).unwrap();
    drop(sender);
    let receive = || receive_authenticated_descriptor(receiver.as_fd(), identity());
    assert_eq!(receive().unwrap_err().kind(), io::ErrorKind::InvalidData);
    drop(receive().unwrap());
    assert_eq!(receive().unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
}
