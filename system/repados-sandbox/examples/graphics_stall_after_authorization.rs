#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn run() -> std::io::Result<()> {
    use repados_sandbox::{SandboxPlan, install_graphics_filter, isolate_child};

    use repados_security::Capability;

    use repados_surface_linux::{SealedSurface, retina_layout};

    use repados_surface_linux::send_descriptor;
    use std::os::fd::{AsRawFd, BorrowedFd};

    // Validate the inherited channel before isolation.
    let mut socket_type: libc::c_int = 0;

    let mut length = std::mem::size_of_val(&socket_type) as libc::socklen_t;

    let result = unsafe {
        libc::getsockopt(
            1,
            libc::SOL_SOCKET,
            libc::SO_TYPE,
            (&mut socket_type as *mut libc::c_int).cast(),
            &mut length,
        )
    };

    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }

    assert_eq!(socket_type, libc::SOCK_SEQPACKET);

    let mut peer: libc::ucred = unsafe { std::mem::zeroed() };

    let mut peer_length = std::mem::size_of_val(&peer) as libc::socklen_t;

    let result = unsafe {
        libc::getsockopt(
            1,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut peer as *mut libc::ucred).cast(),
            &mut peer_length,
        )
    };

    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }

    assert_eq!(peer_length as usize, std::mem::size_of_val(&peer));

    assert_eq!(peer.uid, 0);
    assert_eq!(peer.gid, 0);
    assert_eq!(peer.pid, unsafe { libc::getppid() });

    eprintln!("GRAPHICS_CHANNEL_PEER_OK pid={}", peer.pid);

    let plan = SandboxPlan::new(
        "org.repados.system",
        "/usr/bin/repados-system",
        &[Capability::Display],
    )?;

    let layout = retina_layout();

    assert_eq!(layout.bytes(), 12_582_912);

    eprintln!("RUST_GRAPHICS_SURFACE_PLAN_OK");

    unsafe {
        isolate_child(&plan)?;
        install_graphics_filter()?;
    }

    assert_eq!(unsafe { libc::getuid() }, 20001);
    assert_eq!(unsafe { libc::getgid() }, 20001);

    eprintln!("RUST_GRAPHICS_SURFACE_SANDBOX_ACTIVE");

    let mut authorization = 0u8;

    let received = unsafe { libc::read(0, (&mut authorization as *mut u8).cast(), 1) };

    if received != 1 || authorization != 0xA5 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }

    eprintln!("INDEPENDENT_SANDBOX_AUTHORIZATION_OK");
    crate::fault_after_authorization();

    let mut pixels = vec![0u8; layout.bytes()];

    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        pixel.copy_from_slice(&[(index % 251) as u8, ((index / 1536) % 251) as u8, 51, 255]);
    }

    eprintln!("RUST_GRAPHICS_PIXELS_READY");

    let surface = SealedSurface::create(layout, &pixels).map_err(|error| {
        eprintln!("RUST_GRAPHICS_CREATE_ERROR {:?}", error);
        error
    })?;

    eprintln!("RUST_GRAPHICS_SURFACE_CREATED");

    surface.verify()?;

    eprintln!("RUST_GRAPHICS_SURFACE_VERIFIED");

    let fd = surface.descriptor().as_raw_fd();

    let seals = unsafe { libc::fcntl(fd, libc::F_GET_SEALS) };

    assert!(seals >= 0);
    assert_eq!(seals & 0x002f, 0x002f);

    eprintln!("RUST_GRAPHICS_FIVE_SEALS_OK");

    let mapping = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            layout.bytes(),
            libc::PROT_READ,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };

    if mapping == libc::MAP_FAILED {
        return Err(std::io::Error::last_os_error());
    }

    let equal = unsafe {
        let bytes = std::slice::from_raw_parts(mapping.cast::<u8>(), layout.bytes());

        bytes == pixels.as_slice()
    };

    assert_eq!(unsafe { libc::munmap(mapping, layout.bytes()) }, 0);

    assert!(equal);

    eprintln!("RUST_GRAPHICS_PIXEL_INTEGRITY_OK bytes={}", layout.bytes());

    let channel = unsafe { BorrowedFd::borrow_raw(1) };

    send_descriptor(channel, surface.descriptor()).map_err(|error| {
        eprintln!("GRAPHICS_DESCRIPTOR_SEND_ERROR {error:?}");

        error
    })?;

    eprintln!("GRAPHICS_DESCRIPTOR_SENT_UNDER_SECCOMP");

    drop(surface);
    drop(pixels);

    eprintln!("RUST_GRAPHICS_SURFACE_RELEASED");
    eprintln!("GRAPHICS_TRANSFER_PRODUCER_PASS");

    Ok(())
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn main() {
    match run() {
        Ok(()) => unsafe {
            libc::_exit(0);
        },
        Err(error) => {
            eprintln!("GRAPHICS_SURFACE_ERROR {error:?}");

            unsafe {
                libc::_exit(125);
            }
        }
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
fn main() {
    eprintln!("Linux ARM64 diagnostic only");
    std::process::exit(1);
}
#[cfg(target_os = "linux")]
fn stall() -> ! {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

#[cfg(target_os = "linux")]
fn fault_after_authorization() {
    eprintln!("FAULT_AFTER_AUTHORIZATION_READY");
    stall();
}
