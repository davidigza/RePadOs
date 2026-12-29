#[cfg(target_os = "linux")]
fn main() {
    use repados_sandbox::{SandboxPlan, isolate_child};
    use repados_security::Capability;
    use std::io::ErrorKind;

    assert_eq!(unsafe { libc::geteuid() }, 0);
    assert_ne!(unsafe { libc::getpid() }, 1);

    let plan = SandboxPlan::new(
        "org.repados.system",
        "/usr/bin/repados-system",
        &[Capability::Display],
    )
    .unwrap();

    // Deliberately inherit an unauthorized descriptor.
    let fd = unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_RDONLY) };

    assert!(fd >= 3);

    unsafe { isolate_child(&plan) }.expect("Isolation failed");

    println!("RUST_ISOLATION_ACTIVE");

    assert_eq!(unsafe { libc::geteuid() }, 20001);
    assert_eq!(unsafe { libc::getegid() }, 20001);

    println!("RUST_ISOLATION_IDENTITY_OK");

    for descriptor in 3..32 {
        assert_eq!(unsafe { libc::fcntl(descriptor, libc::F_GETFD) }, -1);

        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::EBADF)
        );
    }

    println!("RUST_INHERITED_DESCRIPTORS_CLOSED");

    for capability in 0..64 {
        let result = unsafe {
            libc::prctl(
                libc::PR_CAPBSET_READ,
                capability as libc::c_ulong,
                0usize,
                0usize,
                0usize,
            )
        };

        if result == -1 {
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::EINVAL)
            );
        } else {
            assert_eq!(result, 0);
        }
    }

    println!("RUST_BOUNDING_CAPABILITIES_EMPTY");

    for path in [
        "/dev/null",
        "/proc/self/status",
        "/sys/kernel",
        "/usr/bin/repados-system",
        "/../../tmp/repados-rust-secret",
    ] {
        let error = std::fs::metadata(path).expect_err("Unexpected visible path");

        assert_eq!(error.kind(), ErrorKind::NotFound);
    }

    println!("RUST_SYSTEM_PATHS_HIDDEN");

    std::fs::write("/data/test.txt", b"RePadOS").unwrap();

    assert_eq!(std::fs::read("/data/test.txt").unwrap(), b"RePadOS");

    std::fs::write("/tmp/test.txt", b"temporary").unwrap();

    println!("RUST_PRIVATE_STORAGE_RW_OK");

    let error = std::fs::write("/unauthorized.txt", b"denied").unwrap_err();

    assert_eq!(error.kind(), ErrorKind::PermissionDenied);

    println!("RUST_ROOT_WRITE_DENIED");

    let mut info: libc::statvfs = unsafe { std::mem::zeroed() };

    assert_eq!(unsafe { libc::statvfs(c"/".as_ptr(), &mut info) }, 0);

    for flag in [libc::ST_NOSUID, libc::ST_NODEV, libc::ST_NOEXEC] {
        assert_ne!(info.f_flag & flag, 0);
    }

    println!("RUST_TMPFS_FLAGS_OK");

    assert_eq!(unsafe { libc::chroot(c"/".as_ptr()) }, -1);

    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::EPERM)
    );

    assert_eq!(unsafe { libc::unshare(libc::CLONE_NEWNS) }, -1);

    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::EPERM)
    );

    println!("RUST_ISOLATION_ESCAPE_DENIED");

    std::fs::remove_file("/data/test.txt").unwrap();
    std::fs::remove_file("/tmp/test.txt").unwrap();

    println!("RUST_PRIVATE_STORAGE_CLEANED");
    println!("RUST_ISOLATION_PASS");
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Linux diagnostic only");
    std::process::exit(1);
}
