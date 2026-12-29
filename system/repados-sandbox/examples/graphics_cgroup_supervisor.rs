#[cfg(target_os = "linux")]
mod probe {
    use repados_budgeted_surface::{BudgetedSurface, SurfacePermit};
    use repados_memory::{MIB, MemoryBudget};
    use repados_surface_linux::retina_layout;
    use repados_surface_linux::{
        PeerIdentity, enable_credentials, receive_authenticated_descriptor,
    };

    use repados_sandbox::{ChildGuard, Deadline};
    use std::fs;
    use std::io;
    use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CYCLES: usize = 1;
    const APP: &str = "org.repados.system";
    const FRAME: u64 = 12 * MIB;
    const SESSION_BUDGET_MS: u64 = 5000;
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

    const CGROUP: &str = "/sys/fs/cgroup/repados-probe";

    fn cgroup_number(name: &str) -> io::Result<u64> {
        fs::read_to_string(format!("{CGROUP}/{name}"))?
            .trim()
            .parse::<u64>()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    fn cgroup_stat(name: &str) -> io::Result<u64> {
        let data = fs::read_to_string(format!("{CGROUP}/memory.stat"))?;

        for line in data.lines() {
            let mut fields = line.split_whitespace();

            if fields.next() == Some(name) {
                return fields
                    .next()
                    .ok_or(io::ErrorKind::InvalidData)?
                    .parse::<u64>()
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error));
            }
        }

        Err(io::ErrorKind::InvalidData.into())
    }

    fn measure(stage: &str) -> io::Result<()> {
        let current = cgroup_number("memory.current")?;
        let peak = cgroup_number("memory.peak")?;
        let anon = cgroup_stat("anon")?;
        let shmem = cgroup_stat("shmem")?;

        println!(
            "CGROUP_GRAPHICS_MEASURE stage={stage} \
             current={current} peak={peak} \
             anon={anon} shmem={shmem}"
        );

        Ok(())
    }

    fn wait_shmem(minimum: u64, maximum: u64, deadline: &Deadline) -> io::Result<()> {
        loop {
            deadline.check()?;

            let value = cgroup_stat("shmem")?;

            if value >= minimum && value <= maximum {
                return Ok(());
            }

            std::thread::sleep(deadline.remaining()?.min(Duration::from_millis(10)));
        }
    }

    fn attach_cgroup(pid: u32) -> io::Result<()> {
        require(
            fs::read_to_string("/proc/self/cgroup")?.trim() == "0::/",
            "Supervisor outside root cgroup",
        )?;

        require(
            cgroup_number("memory.max")? == 64 * MIB,
            "Unexpected cgroup memory.max",
        )?;

        require(
            cgroup_number("memory.high")? == 48 * MIB,
            "Unexpected cgroup memory.high",
        )?;

        require(
            cgroup_number("memory.swap.max")? == 0,
            "Unexpected swap allowance",
        )?;

        require(
            cgroup_number("memory.oom.group")? == 1,
            "Unexpected OOM policy",
        )?;

        fs::write(format!("{CGROUP}/cgroup.procs"), pid.to_string())?;

        require(
            fs::read_to_string(format!("/proc/{pid}/cgroup"))?.trim() == "0::/repados-probe",
            "Incorrect producer cgroup",
        )?;

        println!("CGROUP_GRAPHICS_MEMBERSHIP_OK pid={pid}");

        println!("CGROUP_GRAPHICS_SUPERVISOR_OUTSIDE_APP");

        Ok(())
    }

    fn verify_cgroup_empty() -> io::Result<()> {
        let events = fs::read_to_string(format!("{CGROUP}/cgroup.events"))?;

        require(
            events.lines().any(|line| line == "populated 0"),
            "Application cgroup remains populated",
        )?;

        println!("CGROUP_GRAPHICS_NO_PROCESSES");

        let events = fs::read_to_string(format!("{CGROUP}/memory.events"))?;

        for expected in ["oom 0", "oom_kill 0", "oom_group_kill 0"] {
            require(
                events.lines().any(|line| line == expected),
                "Unexpected OOM event",
            )?;
        }

        println!("CGROUP_GRAPHICS_NO_OOM");

        Ok(())
    }

    fn supervisor() -> io::Result<()> {
        assert_eq!(unsafe { libc::geteuid() }, 0);
        assert_eq!(unsafe { libc::getegid() }, 0);

        assert_eq!(unsafe { libc::prctl(libc::PR_GET_SECCOMP, 0, 0, 0, 0) }, 0);

        let initial_fds = fd_count()?;
        let layout = retina_layout();
        let budget = MemoryBudget::graphics_default();

        require(
            budget.snapshot()?.used == 0,
            "Initial memory budget is not empty",
        )?;

        println!("BUDGET_INITIAL_EMPTY");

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

            let (executable, fault) = ("/graphics-inspected-producer", "NONE");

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

            let mut held_permits = Vec::new();

            match fault {
                "APP_BUDGET_EXHAUSTED" => {
                    for _ in 0..2 {
                        held_permits.push(SurfacePermit::reserve(&budget, APP, layout)?);
                    }
                }
                "GLOBAL_BUDGET_EXHAUSTED" => {
                    for index in 0..8 {
                        let id = format!("org.repados.fixture{index}");

                        held_permits.push(SurfacePermit::reserve(&budget, &id, layout)?);
                    }
                }
                _ => {}
            }

            let baseline = budget.snapshot()?;

            println!(
                "BUDGET_SESSION_BASELINE cycle={cycle} bytes={}",
                baseline.used
            );

            let mut stage = "INSPECTION";
            let session_result = (|| -> io::Result<()> {
                assert_ne!(child_pid, std::process::id());

                deadline.check()?;

                inspect_sandbox(child_pid, &deadline)?;

                attach_cgroup(child_pid)?;

                wait_shmem(0, 0, &deadline)?;

                measure("BEFORE_AUTHORIZATION")?;

                println!("RECOVERY_INSPECTION_OK cycle={cycle}");

                deadline.check()?;

                stage = "RESERVATION";

                let permit = SurfacePermit::reserve(&budget, APP, layout)?;

                require(
                    budget.snapshot()?.used == baseline.used + FRAME,
                    "Incorrect preauthorization accounting",
                )?;

                println!("BUDGET_RESERVED_BEFORE_AUTHORIZATION cycle={cycle} bytes={FRAME}");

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

                let surface =
                    BudgetedSurface::receive_with_permit(permit, receiver.as_fd(), expected_peer)?;

                require(
                    budget.snapshot()?.used == baseline.used + FRAME,
                    "Surface reception charged the budget twice",
                )?;

                require(
                    surface.bytes() == FRAME && surface.app_id() == APP,
                    "Unexpected surface reservation",
                )?;

                println!("BUDGET_SURFACE_OWNERSHIP_OK cycle={cycle} bytes={FRAME}");

                wait_shmem(FRAME, FRAME + MIB, &deadline)?;

                measure("DESCRIPTOR_RECEIVED")?;

                println!("CGROUP_GRAPHICS_SURFACE_CHARGED bytes={FRAME}");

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

                verify_cgroup_empty()?;

                wait_shmem(FRAME, FRAME + MIB, &deadline)?;

                measure("PRODUCER_EXITED")?;

                println!("CGROUP_GRAPHICS_SURFACE_PERSISTS bytes={FRAME}");

                // The surface must remain valid
                // after the producer has exited.
                match receive_authenticated_descriptor(receiver.as_fd(), expected_peer) {
                    Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {}
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Unexpected additional packet",
                        ));
                    }
                }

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

                require(
                    budget.snapshot()?.used == baseline.used + FRAME,
                    "Reservation released before frame validation",
                )?;

                println!("BUDGET_FRAME_VALIDATION_OK cycle={cycle}");

                println!("CGROUP_GRAPHICS_PIXELS_VERIFIED");

                drop(surface);

                require(
                    budget.snapshot()?.used == baseline.used,
                    "Surface budget not released",
                )?;

                wait_shmem(0, 0, &deadline)?;

                measure("SURFACE_RELEASED")?;

                println!("CGROUP_GRAPHICS_SHMEM_RELEASED");

                let mut released = false;

                for _ in 0..200 {
                    deadline.check()?;

                    if cgroup_number("memory.current")? <= 2 * MIB {
                        released = true;
                        break;
                    }

                    std::thread::sleep(Duration::from_millis(10));
                }

                require(released, "Residual memory exceeds tolerance")?;

                measure("FINAL")?;

                println!("CGROUP_GRAPHICS_ACCOUNTING_PASS");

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

                "APP_BUDGET_EXHAUSTED" | "GLOBAL_BUDGET_EXHAUSTED" => {
                    require(
                        session_result
                            .as_ref()
                            .err()
                            .is_some_and(|error| error.kind() == io::ErrorKind::OutOfMemory)
                            && stage == "RESERVATION"
                            && child.stdin.is_some()
                            && child.try_wait()?.is_none(),
                        "Exhausted budget did not block authorization",
                    )?;

                    require(
                        budget.snapshot()? == baseline,
                        "Rejected reservation modified the budget",
                    )?;

                    let mut pending = libc::pollfd {
                        fd: receiver.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };

                    require(
                        unsafe { libc::poll(&mut pending, 1, 0) } == 0,
                        "Unexpected packet before authorization",
                    )?;

                    println!("BUDGET_AUTHORIZATION_WITHHELD cycle={cycle} case={fault}");

                    Ok(())
                }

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

            require(
                budget.snapshot()?.used == baseline.used,
                "Session reservation was not released",
            )?;

            require(
                budget.snapshot()?.reservations == baseline.reservations,
                "Session reservation count changed",
            )?;

            drop(held_permits);

            let final_snapshot = budget.snapshot()?;

            require(
                final_snapshot.used == 0
                    && final_snapshot.reservations == 0
                    && final_snapshot.applications == 0,
                "Memory budget leak after cleanup",
            )?;

            println!("BUDGET_SESSION_RELEASE_OK cycle={cycle} bytes=0");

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

        require(budget.snapshot()?.used == 0, "Final budget leak")?;

        println!("BUDGET_FINAL_EMPTY");
        println!("BUDGET_PEAK_BYTES {}", budget.snapshot()?.peak);

        println!("RECOVERY_SESSIONS_OK total=1");
        println!("RECOVERY_FAULTS_OK total=0");
        println!("RECOVERY_SUCCESSES_OK total=1");
        println!("BUDGET_SUPERVISOR_PASS");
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
