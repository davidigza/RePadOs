#[cfg(target_os = "linux")]
mod probe {
    use repados_surface_linux::{
        PeerIdentity, enable_credentials, receive_authenticated_descriptor,
    };
    use repados_surface_linux::{receive_authenticated_surface, retina_layout};

    use repados_sandbox::ChildGuard;
    use std::fs;
    use std::io;
    use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CYCLES: usize = 6;
    const CHILD_SOCKET: libc::c_int = 1;

    fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
        let mut fds = [-1; 2];

        let result = unsafe {
            libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                0,
                fds.as_mut_ptr(),
            )
        };

        if result != 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
    }

    fn fd_count() -> io::Result<usize> {
        Ok(fs::read_dir("/proc/self/fd")?.count())
    }

    fn pattern(index: usize, _cycle: usize) -> [u8; 4] {
        [(index % 251) as u8, ((index / 1536) % 251) as u8, 51, 255]
    }

    fn wait_readable(socket: &OwnedFd) -> io::Result<()> {
        let mut pollfd = libc::pollfd {
            fd: socket.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };

        let result = unsafe { libc::poll(&mut pollfd, 1, 5000) };

        if result < 0 {
            return Err(io::Error::last_os_error());
        }

        if result == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }

        if pollfd.revents & libc::POLLIN == 0 {
            return Err(io::ErrorKind::BrokenPipe.into());
        }

        Ok(())
    }

    fn require(condition: bool, reason: &str) -> io::Result<()> {
        if condition {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                reason.to_owned(),
            ))
        }
    }

    fn status_field<'a>(status: &'a str, name: &str) -> io::Result<&'a str> {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .map(str::trim)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("Missing status field: {name}"),
                )
            })
    }

    fn inspect_sandbox(pid: u32) -> io::Result<()> {
        let path = format!("/proc/{pid}");

        let deadline = Instant::now() + Duration::from_secs(5);

        loop {
            let status = fs::read_to_string(format!("{path}/status"))?;

            if status_field(&status, "Seccomp:")? == "2" {
                for name in ["Uid:", "Gid:"] {
                    let values: Vec<_> = status_field(&status, name)?.split_whitespace().collect();

                    require(values == vec!["20001"; 4], name)?;
                }

                require(
                    status_field(&status, "Groups:")?.is_empty(),
                    "Supplementary groups detected",
                )?;

                require(
                    status_field(&status, "NoNewPrivs:")? == "1",
                    "NoNewPrivs disabled",
                )?;

                require(
                    status_field(&status, "Threads:")? == "1",
                    "Unexpected thread count",
                )?;

                for name in ["CapInh:", "CapPrm:", "CapEff:", "CapBnd:", "CapAmb:"] {
                    let value = u64::from_str_radix(status_field(&status, name)?, 16)
                        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

                    require(value == 0, name)?;
                }

                break;
            }

            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Sandbox activation timeout",
                ));
            }

            std::thread::sleep(Duration::from_millis(1));
        }

        println!("LIVE_IDENTITY_OK pid={pid}");
        println!("LIVE_CAPABILITIES_ZERO pid={pid}");
        println!("LIVE_SECCOMP_OK pid={pid}");

        let child_namespace = fs::read_link(format!("{path}/ns/mnt"))?;

        let parent_namespace = fs::read_link("/proc/self/ns/mnt")?;

        require(
            child_namespace != parent_namespace,
            "Mount namespace is not isolated",
        )?;

        println!("LIVE_MOUNT_NAMESPACE_OK pid={pid}");

        let mut descriptors = fs::read_dir(format!("{path}/fd"))?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<Vec<_>>>()?;

        descriptors.sort();

        require(
            descriptors == ["0", "1", "2"].map(std::ffi::OsString::from).to_vec(),
            "Unexpected inherited descriptors",
        )?;

        println!("LIVE_DESCRIPTORS_OK pid={pid}");

        let limits = fs::read_to_string(format!("{path}/limits"))?;

        for (name, expected) in [
            ("Max cpu time", "120"),
            ("Max file size", "12582912"),
            ("Max core file size", "0"),
            ("Max processes", "8"),
            ("Max open files", "32"),
            ("Max address space", "268435456"),
        ] {
            let line = limits
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("Missing limit: {name}"))
                })?;

            let values: Vec<_> = line.split_whitespace().collect();

            require(
                values.first().copied() == Some(expected)
                    && values.get(1).copied() == Some(expected),
                name,
            )?;
        }

        println!("LIVE_RESOURCE_LIMITS_OK pid={pid}");
        println!("LIVE_SANDBOX_INSPECTION_PASS pid={pid}");
        println!("FAIL_CLOSED_INSPECTION_OK pid={pid}");

        Ok(())
    }

    fn supervisor() -> io::Result<()> {
        assert_eq!(unsafe { libc::geteuid() }, 0);
        assert_eq!(unsafe { libc::getegid() }, 0);

        assert_eq!(unsafe { libc::prctl(libc::PR_GET_SECCOMP, 0, 0, 0, 0) }, 0);

        let initial_fds = fd_count()?;
        let layout = retina_layout();

        let mut timings = Vec::new();

        println!(
            "SUPERVISOR_READY pid={} fds={}",
            std::process::id(),
            initial_fds
        );

        for cycle in 0..CYCLES {
            let start = Instant::now();

            let (receiver, sender) = pair()?;

            enable_credentials(receiver.as_fd())?;

            let raw = sender.as_raw_fd();

            let (executable, rejection) = match cycle {
                0 => ("/graphics-defective-seccomp", Some("MISSING_SECCOMP")),
                2 => ("/graphics-defective-descriptor", Some("EXTRA_DESCRIPTOR")),
                4 => ("/graphics-defective-limits", Some("WRONG_LIMITS")),
                _ => ("/graphics-inspected-producer", None),
            };

            let mut command = Command::new(executable);

            command
                .env_clear()
                .stdin(Stdio::piped())
                .stdout(Stdio::inherit())
                .stderr(Stdio::inherit());

            unsafe {
                command.pre_exec(move || {
                    if raw != CHILD_SOCKET && libc::dup2(raw, CHILD_SOCKET) < 0 {
                        return Err(io::Error::last_os_error());
                    }

                    if libc::fcntl(CHILD_SOCKET, libc::F_SETFD, 0) < 0 {
                        return Err(io::Error::last_os_error());
                    }

                    Ok(())
                });
            }

            let mut child = ChildGuard::new(command.spawn()?);

            let child_pid = child.id();

            let expected_peer = PeerIdentity {
                pid: child_pid as libc::pid_t,
                uid: 20001,
                gid: 20001,
            };

            drop(sender);

            let result = (|| -> io::Result<()> {
                assert_ne!(child_pid, std::process::id());

                let inspection = inspect_sandbox(child_pid);

                if let Some(reason) = rejection {
                    let error = match inspection {
                        Ok(()) => {
                            return Err(io::Error::other(format!(
                                "SECURITY_FAILURE: accepted {reason}"
                            )));
                        }
                        Err(error) => error,
                    };

                    let (expected_kind, expected_message) = match reason {
                        "MISSING_SECCOMP" => {
                            (io::ErrorKind::TimedOut, "Sandbox activation timeout")
                        }
                        "EXTRA_DESCRIPTOR" => (
                            io::ErrorKind::PermissionDenied,
                            "Unexpected inherited descriptors",
                        ),
                        "WRONG_LIMITS" => (io::ErrorKind::PermissionDenied, "Max open files"),
                        _ => {
                            return Err(io::Error::other("Unknown diagnostic case"));
                        }
                    };

                    require(
                        error.kind() == expected_kind && error.to_string() == expected_message,
                        &format!("Unexpected rejection for {reason}: {error}"),
                    )?;

                    require(
                        child.try_wait()?.is_none(),
                        "Defective producer exited prematurely",
                    )?;

                    require(
                        child.stdin.is_some(),
                        "Authorization channel already consumed",
                    )?;

                    let mut pending = libc::pollfd {
                        fd: receiver.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };

                    let poll_result = unsafe { libc::poll(&mut pending, 1, 0) };

                    require(poll_result == 0, "Unexpected data before authorization")?;

                    println!("DEFECTIVE_REJECTION_OK case={reason} pid={child_pid}");

                    println!("AUTHORIZATION_WITHHELD pid={child_pid}");

                    return Ok(());
                }

                inspection?;

                {
                    use std::io::Write;

                    let mut authorization = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;

                    authorization.write_all(&[0xA5])?;
                    authorization.flush()?;
                }

                wait_readable(&receiver)?;

                let received =
                    receive_authenticated_surface(receiver.as_fd(), layout, expected_peer);

                let surface = received?;

                println!(
                    "GRAPHICS_AUTHENTICATED_PEER_OK pid={} uid=20001 gid=20001",
                    child_pid
                );

                // Wait for the producer to exit.
                let deadline = Instant::now() + Duration::from_secs(5);

                loop {
                    if let Some(status) = child.try_wait()? {
                        if !status.success() {
                            return Err(io::Error::other("producer failed"));
                        }

                        break;
                    }

                    if Instant::now() >= deadline {
                        return Err(io::ErrorKind::TimedOut.into());
                    }

                    std::thread::sleep(Duration::from_millis(1));
                }

                // The surface must remain valid
                // after the producer has exited.
                let error = receive_authenticated_descriptor(receiver.as_fd(), expected_peer)
                    .expect_err("unexpected additional packet");

                assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);

                surface.verify()?;

                let pixels = surface.read_pixels()?;

                assert_eq!(pixels.len(), 12_582_912);

                for (index, pixel) in pixels.as_chunks::<4>().0.iter().copied().enumerate() {
                    if pixel != pattern(index, cycle) {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                }

                println!(
                    "PROCESS_FRAME_OK cycle={} \
                     producer_pid={} bytes={}",
                    cycle,
                    child_pid,
                    pixels.len()
                );

                Ok(())
            })();

            // ChildGuard performs cleanup on error
            // and during panic unwinding.
            result?;

            child.terminate_and_reap()?;

            drop(child);
            drop(receiver);

            let mut status = 0;

            let result =
                unsafe { libc::waitpid(child_pid as libc::pid_t, &mut status, libc::WNOHANG) };

            require(
                result == -1 && io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD),
                "Child was not reaped",
            )?;

            require(fd_count()? == initial_fds, "Descriptor leak after session")?;

            println!("DEFECTIVE_CLEANUP_OK cycle={cycle} pid={child_pid}");

            if rejection.is_none() {
                println!("DEFECTIVE_RECOVERY_OK cycle={cycle}");
            }

            assert_eq!(fd_count()?, initial_fds, "descriptor leak at cycle {cycle}");

            timings.push(start.elapsed().as_micros());
        }

        timings.sort_unstable();

        println!(
            "PROCESS_TIMING_US p50={} p95={} max={}",
            timings[CYCLES / 2],
            timings[(CYCLES * 95).div_ceil(100) - 1],
            timings[CYCLES - 1],
        );

        println!("DEFECTIVE_SESSIONS_OK total=6");
        println!("DEFECTIVE_REJECTIONS_OK total=3");
        println!("DEFECTIVE_RECOVERIES_OK total=3");
        println!("DEFECTIVE_NO_DESCRIPTOR_LEAKS");
        println!("DEFECTIVE_NO_CHILDREN_LEFT");
        println!("DEFECTIVE_SUPERVISOR_PASS");

        Ok(())
    }

    pub fn run() -> io::Result<()> {
        supervisor()
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    probe::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Linux-only diagnostic");
    std::process::exit(1);
}
