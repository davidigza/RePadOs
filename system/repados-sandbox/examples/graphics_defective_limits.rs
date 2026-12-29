#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn run() -> std::io::Result<()> {
    use repados_sandbox::{SandboxPlan, install_graphics_filter, isolate_child};

    use repados_security::Capability;

    use repados_surface_linux::retina_layout;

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

        // Diagnostic fixture: stricter but incorrect policy.
        let limit = libc::rlimit {
            rlim_cur: 16,
            rlim_max: 16,
        };

        if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
            return Err(std::io::Error::last_os_error());
        }

        install_graphics_filter()?;

        eprintln!("DEFECTIVE_LIMITS_READY nofile=16");
    }

    assert_eq!(unsafe { libc::getuid() }, 20001);
    assert_eq!(unsafe { libc::getgid() }, 20001);

    eprintln!("RUST_GRAPHICS_SURFACE_SANDBOX_ACTIVE");

    let mut authorization = 0u8;

    let received = unsafe { libc::read(0, (&mut authorization as *mut u8).cast(), 1) };

    if received != 1 || authorization != 0xA5 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }

    eprintln!("SECURITY_FAILURE_UNEXPECTED_AUTHORIZATION");

    Err(std::io::ErrorKind::PermissionDenied.into())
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
