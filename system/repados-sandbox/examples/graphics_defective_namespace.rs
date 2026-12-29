// TEST FIXTURE ONLY. NEVER SHIP IN REPADOS.

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
mod fixture_linux {
    use repados_sandbox::SandboxPlan;
    use std::io;

    fn checked(result: libc::c_int) -> io::Result<()> {
        if result == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn denied() -> io::Error {
        io::ErrorKind::PermissionDenied.into()
    }

    fn set_limit(resource: libc::c_int, value: u64) -> io::Result<()> {
        let limit = libc::rlimit {
            rlim_cur: value as libc::rlim_t,
            rlim_max: value as libc::rlim_t,
        };

        // SAFETY: limit points to an initialized rlimit.
        checked(unsafe { libc::setrlimit(resource as _, &limit) })
    }

    fn apply_limits(plan: &SandboxPlan) -> io::Result<()> {
        let limits = plan.limits();

        limits.validate()?;

        set_limit(libc::RLIMIT_CORE as libc::c_int, 0)?;
        set_limit(libc::RLIMIT_AS as libc::c_int, limits.address_space_bytes)?;
        set_limit(libc::RLIMIT_NOFILE as libc::c_int, limits.open_files)?;
        set_limit(libc::RLIMIT_NPROC as libc::c_int, limits.processes)?;
        set_limit(libc::RLIMIT_CPU as libc::c_int, limits.cpu_seconds)?;

        Ok(())
    }

    fn apply_identity(plan: &SandboxPlan) -> io::Result<()> {
        let _identity = plan.identity();
        let uid: u32 = 20001;
        let gid: u32 = 20001;

        // SAFETY: identity operations affect the current process.
        unsafe {
            checked(libc::setgroups(0, std::ptr::null()))?;
            checked(libc::setresgid(gid, gid, gid))?;
            checked(libc::setresuid(uid, uid, uid))?;

            let (mut ruid, mut euid, mut suid) = (0, 0, 0);
            let (mut rgid, mut egid, mut sgid) = (0, 0, 0);

            checked(libc::getresuid(&mut ruid, &mut euid, &mut suid))?;

            checked(libc::getresgid(&mut rgid, &mut egid, &mut sgid))?;

            if (ruid, euid, suid) != (uid, uid, uid)
                || (rgid, egid, sgid) != (gid, gid, gid)
                || libc::getgroups(0, std::ptr::null_mut()) != 0
            {
                return Err(denied());
            }
        }

        Ok(())
    }

    fn no_new_privileges() -> io::Result<()> {
        // SAFETY: valid prctl operation with integer arguments.
        unsafe {
            checked(libc::prctl(
                libc::PR_SET_NO_NEW_PRIVS,
                1 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            ))?;

            if libc::prctl(
                libc::PR_GET_NO_NEW_PRIVS,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            ) != 1
            {
                return Err(denied());
            }
        }

        Ok(())
    }

    pub(super) fn restrict_child(plan: &SandboxPlan) -> io::Result<()> {
        // Refuse to modify PID 1 or a non-root process.
        if unsafe { libc::getpid() } == 1 || unsafe { libc::geteuid() } != 0 {
            return Err(denied());
        }

        plan.limits().validate()?;

        no_new_privileges()?;
        apply_limits(plan)?;
        apply_identity(plan)?;

        Ok(())
    }
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
#[allow(dead_code)]
mod fixture_isolation {
    use repados_sandbox::SandboxPlan;
    use std::ffi::CString;
    use std::io;

    fn checked(result: libc::c_int) -> io::Result<()> {
        if result == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn denied() -> io::Error {
        io::ErrorKind::PermissionDenied.into()
    }

    fn drop_bounding_capabilities() -> io::Result<()> {
        let last = std::fs::read_to_string("/proc/sys/kernel/cap_last_cap")?
            .trim()
            .parse::<u32>()
            .map_err(|_| io::ErrorKind::InvalidData)?;

        if last > 63 {
            return Err(io::ErrorKind::Unsupported.into());
        }

        for capability in 0..=last {
            checked(unsafe {
                libc::prctl(
                    libc::PR_CAPBSET_DROP,
                    capability as libc::c_ulong,
                    0usize,
                    0usize,
                    0usize,
                )
            })?;
        }

        for capability in 0..=last {
            if unsafe {
                libc::prctl(
                    libc::PR_CAPBSET_READ,
                    capability as libc::c_ulong,
                    0usize,
                    0usize,
                    0usize,
                )
            } != 0
            {
                return Err(denied());
            }
        }

        checked(unsafe {
            libc::prctl(
                libc::PR_CAP_AMBIENT,
                libc::PR_CAP_AMBIENT_CLEAR_ALL as libc::c_ulong,
                0usize,
                0usize,
                0usize,
            )
        })?;

        Ok(())
    }

    fn close_inherited_descriptors() -> io::Result<()> {
        let result = unsafe { libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) };

        if result == -1 {
            return Err(io::Error::last_os_error());
        }

        Ok(())
    }

    fn private_filesystem(plan: &SandboxPlan) -> io::Result<()> {
        let root = CString::new("/tmp/repados-rust-sandbox").unwrap();

        let identity = plan.identity();

        unsafe {
            checked(libc::unshare(libc::CLONE_NEWNS))?;

            checked(libc::mount(
                std::ptr::null(),
                c"/".as_ptr(),
                std::ptr::null(),
                libc::MS_REC | libc::MS_PRIVATE,
                std::ptr::null(),
            ))?;

            checked(libc::mount(
                c"tmpfs".as_ptr(),
                root.as_ptr(),
                c"tmpfs".as_ptr(),
                libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
                c"size=16m,mode=0755".as_ptr().cast(),
            ))?;

            checked(libc::chdir(root.as_ptr()))?;

            for directory in [c"data", c"tmp"] {
                checked(libc::mkdir(directory.as_ptr(), 0o700))?;

                checked(libc::chown(
                    directory.as_ptr(),
                    identity.uid(),
                    identity.gid(),
                ))?;
            }

            checked(libc::chroot(c".".as_ptr()))?;
            checked(libc::chdir(c"/".as_ptr()))?;
        }

        Ok(())
    }

    /// Irreversible diagnostic isolation.
    ///
    /// # Safety
    ///
    /// Only for a dedicated single-threaded Linux child.
    /// The parent must create a trusted empty mountpoint.
    /// On any error, terminate the child immediately.
    /// This is not a complete production sandbox.
    pub unsafe fn isolate_child(plan: &SandboxPlan) -> io::Result<()> {
        if unsafe { libc::getpid() } == 1 || unsafe { libc::geteuid() } != 0 {
            return Err(denied());
        }

        plan.limits().validate()?;

        drop_bounding_capabilities()?;
        close_inherited_descriptors()?;
        // Diagnostic only: omit private filesystem setup.
        // No mount or filesystem mutation in this fixture.

        super::fixture_linux::restrict_child(plan)?;

        Ok(())
    }
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn run() -> std::io::Result<()> {
    use fixture_isolation::isolate_child;
    use repados_sandbox::{SandboxPlan, install_graphics_filter};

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

        install_graphics_filter()?;

        eprintln!("DEFECTIVE_NAMESPACE_READY uid=20001 gid=20001 namespace_private=false");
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
