#[cfg(target_os = "linux")]
mod probe {
    use repados_surface_linux::{
        PeerIdentity, enable_credentials, receive_authenticated_descriptor,
    };
    use repados_surface_linux::{receive_authenticated_surface, retina_layout};

    use repados_sandbox::{ChildGuard, Deadline};
    use std::fs;
    use std::io;
    use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CYCLES: usize = 8;
    const SESSION_BUDGET_MS: u64 = 1000;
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

    fn wait_readable(socket: &OwnedFd, deadline: &Deadline) -> io::Result<()> {
        loop {
            let mut pollfd = libc::pollfd {
                fd: socket.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };

            let timeout = deadline.poll_timeout_ms()?;

            let result = unsafe { libc::poll(&mut pollfd, 1, timeout) };

            if result < 0 {
                let error = io::Error::last_os_error();

                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }

                return Err(error);
            }

            if result == 0 {
                return Err(io::ErrorKind::TimedOut.into());
            }

            deadline.check()?;

            if pollfd.revents & libc::POLLIN == 0 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }

            return Ok(());
        }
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

    fn inspect_sandbox(pid: u32, deadline: &Deadline) -> io::Result<()> {
        let path = format!("/proc/{pid}");

        loop {
            deadline.check()?;
            let status = fs::read_to_string(format!("{path}/status"))?;

            if status_field(&status, "State:")?.starts_with('Z') {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "Producer exited during inspection",
                ));
            }
            deadline.check()?;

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

            deadline.check()?;

            std::thread::sleep(deadline.remaining()?.min(Duration::from_millis(1)));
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

        deadline.check()?;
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

            let deadline = Deadline::from_start(start, Duration::from_millis(SESSION_BUDGET_MS))?;

            println!("SESSION_DEADLINE_CREATED cycle={cycle} budget_ms={SESSION_BUDGET_MS}");

            let (receiver, sender) = pair()?;

            enable_credentials(receiver.as_fd())?;

            let raw = sender.as_raw_fd();

            let (executable, fault) = match cycle {
                0 => ("/graphics-stall-before-sandbox", "BEFORE_SANDBOX"),
                2 => ("/graphics-stall-after-authorization", "AFTER_AUTHORIZATION"),
                4 => ("/graphics-exit-prematurely", "PREMATURE_EXIT"),
                6 => ("/graphics-stall-after-transfer", "AFTER_TRANSFER"),
                _ => ("/graphics-inspected-producer", "NONE"),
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

            let mut stage = "INSPECTION";
            let session_result = (|| -> io::Result<()> {
                assert_ne!(child_pid, std::process::id());

                deadline.check()?;

                inspect_sandbox(child_pid, &deadline)?;

                println!("RECOVERY_INSPECTION_OK cycle={cycle}");

                deadline.check()?;

                {
                    use std::io::Write;

                    let mut authorization = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;

                    deadline.check()?;

                    stage = "AUTHORIZATION";
                    authorization.write_all(&[0xA5])?;
                    authorization.flush()?;

                    deadline.check()?;
                }

                stage = "RECEPTION";
                println!("RECOVERY_AUTHORIZATION_SENT cycle={cycle}");
                wait_readable(&receiver, &deadline)?;

                let received =
                    receive_authenticated_surface(receiver.as_fd(), layout, expected_peer);

                let surface = received?;

                deadline.check()?;

                println!(
                    "GRAPHICS_AUTHENTICATED_PEER_OK pid={} uid=20001 gid=20001",
                    child_pid
                );

                stage = "TERMINATION";
                println!("RECOVERY_SURFACE_PENDING cycle={cycle}");

                // Wait for the producer to exit.

                loop {
                    deadline.check()?;

                    if let Some(status) = child.try_wait()? {
                        if !status.success() {
                            return Err(io::Error::other("producer failed"));
                        }

                        break;
                    }

                    deadline.check()?;

                    std::thread::sleep(deadline.remaining()?.min(Duration::from_millis(1)));
                }

                stage = "VALIDATION";

                // The surface must remain valid
                // after the producer has exited.
                let error = receive_authenticated_descriptor(receiver.as_fd(), expected_peer)
                    .expect_err("unexpected additional packet");

                assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);

                deadline.check()?;

                surface.verify()?;

                let pixels = surface.read_pixels()?;

                deadline.check()?;

                assert_eq!(pixels.len(), 12_582_912);

                for (index, pixel) in pixels.as_chunks::<4>().0.iter().copied().enumerate() {
                    if index % 4096 == 0 {
                        deadline.check()?;
                    }

                    if pixel != pattern(index, cycle) {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                }

                deadline.check()?;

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

            let execution_us = start.elapsed().as_micros();

            let outcome = match fault {
                "NONE" => session_result,
                "PREMATURE_EXIT" => {
                    let status = child.try_wait()?;

                    require(
                        session_result.is_err()
                            && stage == "INSPECTION"
                            && status.and_then(|s| s.code()) == Some(42),
                        "Expected premature exit with code 42",
                    )
                }
                _ => {
                    let expected_stage = match fault {
                        "BEFORE_SANDBOX" => "INSPECTION",
                        "AFTER_AUTHORIZATION" => "RECEPTION",
                        "AFTER_TRANSFER" => "TERMINATION",
                        _ => return Err(io::Error::other("Unknown fault")),
                    };

                    require(
                        session_result
                            .as_ref()
                            .err()
                            .is_some_and(|e| e.kind() == io::ErrorKind::TimedOut)
                            && stage == expected_stage
                            && child.try_wait()?.is_none(),
                        "Unexpected timeout outcome",
                    )
                }
            };

            let cleanup_start = Instant::now();

            let cleanup = child.terminate_and_reap();
            cleanup?;
            drop(child);
            drop(receiver);

            let mut status = 0;

            let wait_result =
                unsafe { libc::waitpid(child_pid as libc::pid_t, &mut status, libc::WNOHANG) };

            require(
                wait_result == -1
                    && io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD),
                "Child was not reaped",
            )?;

            require(fd_count()? == initial_fds, "Descriptor leak after session")?;

            println!(
                "RECOVERY_CLEANUP_OK cycle={cycle} pid={child_pid} cleanup_us={}",
                cleanup_start.elapsed().as_micros()
            );

            outcome?;

            if fault == "NONE" {
                require(
                    execution_us <= u128::from(SESSION_BUDGET_MS) * 1000,
                    "Successful session exceeded budget",
                )?;

                println!("RECOVERY_SUCCESS cycle={cycle}");
            } else {
                println!(
                    "RECOVERY_FAULT_OK cycle={cycle} case={fault} stage={stage} execution_us={execution_us}"
                );
            }

            require(fd_count()? == initial_fds, "Descriptor leak after recovery")?;

            timings.push(start.elapsed().as_micros());
        }

        timings.sort_unstable();

        println!(
            "PROCESS_TIMING_US p50={} p95={} max={}",
            timings[CYCLES / 2],
            timings[(CYCLES * 95).div_ceil(100) - 1],
            timings[CYCLES - 1],
        );

        println!("RECOVERY_SESSIONS_OK total=8");
        println!("RECOVERY_FAULTS_OK total=4");
        println!("RECOVERY_SUCCESSES_OK total=4");
        println!("RECOVERY_NO_DESCRIPTOR_LEAKS");
        println!("RECOVERY_NO_CHILDREN_LEFT");
        println!("RECOVERY_SUPERVISOR_PASS");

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
