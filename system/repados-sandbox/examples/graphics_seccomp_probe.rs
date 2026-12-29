#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn main() {
    use repados_sandbox::{SandboxPlan, install_graphics_filter, isolate_child};

    use repados_security::Capability;

    const SIZE: usize = 12 * 1024 * 1024;
    const FLAGS: u32 = 0x000b;
    const SEALS: u32 = 0x002f;

    fn denied(result: libc::c_long, name: &str) {
        assert_eq!(result, -1, "{name}");

        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::EPERM),
            "{name}"
        );

        println!("GRAPHICS_DENIED {name}");
    }

    let plan = SandboxPlan::new(
        "org.repados.system",
        "/usr/bin/repados-system",
        &[Capability::Display],
    )
    .unwrap();

    unsafe {
        isolate_child(&plan).unwrap();
        // Observe EFBIG rather than terminating on SIGXFSZ
        // in this diagnostic process only.
        assert_ne!(libc::signal(libc::SIGXFSZ, libc::SIG_IGN), libc::SIG_ERR);

        install_graphics_filter().unwrap();
    }

    println!("GRAPHICS_FILTER_ACTIVE");

    unsafe {
        denied(
            libc::syscall(libc::SYS_close, 1u64),
            "CLOSE_GRAPHICS_DESCRIPTOR",
        );

        denied(
            libc::syscall(libc::SYS_close, 0x100000001u64),
            "CLOSE_GRAPHICS_DESCRIPTOR_HIGH_BITS",
        );
    }

    println!("GRAPHICS_DESCRIPTOR_STABLE");

    assert_eq!(unsafe { libc::getuid() }, 20001);

    unsafe {
        let fd = libc::syscall(
            libc::SYS_memfd_create,
            c"graphics-probe".as_ptr(),
            FLAGS as u64,
        );

        assert!(fd >= 0);

        println!("GRAPHICS_MEMFD_OK");

        for flags in [0u64, 1, 3, 8, 0x13, 0x10000000b] {
            denied(
                libc::syscall(libc::SYS_memfd_create, c"invalid".as_ptr(), flags),
                "MEMFD_FLAGS",
            );
        }

        assert_eq!(libc::syscall(libc::SYS_ftruncate, fd, SIZE as u64,), 0);

        println!("GRAPHICS_RETINA_SIZE_OK");

        for size in [0u64, SIZE as u64 + 1, u64::MAX, 0x100000004] {
            denied(libc::syscall(libc::SYS_ftruncate, fd, size), "SURFACE_SIZE");
        }

        let pixels = vec![255u8; SIZE];

        let mut written = 0;

        while written < pixels.len() {
            let count = libc::write(
                fd as libc::c_int,
                pixels[written..].as_ptr().cast(),
                pixels.len() - written,
            );

            assert!(count > 0);

            written += count as usize;
        }

        println!("GRAPHICS_PIXEL_WRITE_OK");

        // The current file offset is exactly 12 MiB.
        // An additional byte must be rejected even
        // before the surface has been sealed.
        let extra = [255u8];

        let result = libc::write(fd as libc::c_int, extra.as_ptr().cast(), extra.len());

        assert_eq!(result, -1);

        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::EFBIG),
        );

        println!("GRAPHICS_WRITE_GROWTH_DENIED");

        let mut size_check: libc::stat = std::mem::zeroed();

        assert_eq!(libc::syscall(libc::SYS_fstat, fd, &mut size_check,), 0);

        assert_eq!(size_check.st_size as usize, SIZE);

        println!("GRAPHICS_FILE_SIZE_PRESERVED");

        denied(
            libc::syscall(libc::SYS_fcntl, fd, libc::F_ADD_SEALS, libc::F_SEAL_WRITE),
            "INCOMPLETE_SEALS",
        );

        assert_eq!(
            libc::syscall(libc::SYS_fcntl, fd, libc::F_ADD_SEALS, SEALS as u64,),
            0
        );

        let seals = libc::syscall(libc::SYS_fcntl, fd, libc::F_GET_SEALS, 0usize);

        assert!(seals >= 0);
        assert_eq!(seals as u32 & SEALS, SEALS);

        let descriptor_flags = libc::syscall(libc::SYS_fcntl, fd, libc::F_GETFD, 0usize);

        assert!(descriptor_flags >= 0);

        assert_ne!(descriptor_flags & libc::FD_CLOEXEC as i64, 0);

        println!("GRAPHICS_SEALS_OK");

        denied(
            libc::syscall(libc::SYS_fcntl, fd, libc::F_DUPFD, 0usize),
            "DUPLICATE_DESCRIPTOR",
        );

        let mut metadata: libc::stat = std::mem::zeroed();

        assert_eq!(libc::syscall(libc::SYS_fstat, fd, &mut metadata,), 0);

        assert_eq!(metadata.st_size as usize, SIZE);
        assert_eq!(metadata.st_mode & 0o111, 0);

        println!("GRAPHICS_METADATA_OK");

        let mapping = libc::mmap(
            std::ptr::null_mut(),
            SIZE,
            libc::PROT_READ,
            libc::MAP_SHARED,
            fd as libc::c_int,
            0,
        );

        assert_ne!(mapping, libc::MAP_FAILED);

        let bytes = std::slice::from_raw_parts(mapping.cast::<u8>(), SIZE);

        assert!(bytes.iter().all(|&byte| byte == 255));

        println!("GRAPHICS_READ_MAPPING_OK");

        denied(
            libc::syscall(
                libc::SYS_mprotect,
                mapping,
                SIZE,
                libc::PROT_READ | libc::PROT_EXEC,
            ),
            "EXECUTABLE_MPROTECT",
        );

        assert_eq!(libc::munmap(mapping, SIZE), 0);

        for protection in [
            libc::PROT_EXEC,
            libc::PROT_READ | libc::PROT_EXEC,
            libc::PROT_WRITE | libc::PROT_EXEC,
        ] {
            denied(
                libc::syscall(
                    libc::SYS_mmap,
                    0usize,
                    4096usize,
                    protection,
                    libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                    -1i64,
                    0usize,
                ),
                "EXECUTABLE_MMAP",
            );
        }

        denied(
            libc::syscall(libc::SYS_socket, libc::AF_INET, libc::SOCK_STREAM, 0),
            "NETWORK",
        );

        denied(
            libc::syscall(libc::SYS_socket, libc::AF_UNIX, libc::SOCK_SEQPACKET, 0),
            "NEW_UNIX_SOCKET",
        );

        denied(
            libc::syscall(
                libc::SYS_openat,
                libc::AT_FDCWD,
                c"/dev/null".as_ptr(),
                libc::O_RDONLY,
                0,
            ),
            "FILESYSTEM",
        );

        denied(
            libc::syscall(libc::SYS_recvmsg, 1, 0usize, 0),
            "RECEIVE_DESCRIPTOR",
        );

        denied(
            libc::syscall(
                libc::SYS_sendmsg,
                2,
                0usize,
                libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT,
            ),
            "WRONG_GRAPHICS_CHANNEL",
        );

        denied(
            libc::syscall(libc::SYS_sendmsg, 1, 0usize, 0),
            "WRONG_SEND_FLAGS",
        );

        denied(
            libc::syscall(
                libc::SYS_prctl,
                libc::PR_SET_NO_NEW_PRIVS,
                0usize,
                0usize,
                0usize,
                0usize,
            ),
            "POLICY_CHANGE",
        );

        assert_eq!(libc::close(fd as libc::c_int), 0);
    }

    println!("GRAPHICS_SECCOMP_PROBE_PASS");
}

#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
fn main() {
    eprintln!("Linux ARM64 diagnostic only");
    std::process::exit(1);
}
