// Diagnostic-only accounting. Never used by production binaries.
#[cfg(target_os = "linux")]
mod allocation_probe {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicU64, Ordering};

    const ORDER: Ordering = Ordering::Relaxed;

    static ALLOCATED: AtomicU64 = AtomicU64::new(0);
    static FREED: AtomicU64 = AtomicU64::new(0);
    static LIVE: AtomicU64 = AtomicU64::new(0);
    static BLOCKS: AtomicU64 = AtomicU64::new(0);
    static PEAK: AtomicU64 = AtomicU64::new(0);
    static ALLOCS: AtomicU64 = AtomicU64::new(0);
    static DEALLOCS: AtomicU64 = AtomicU64::new(0);
    static REALLOCS: AtomicU64 = AtomicU64::new(0);

    struct CountingAllocator;

    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    fn added(size: usize) {
        let n = size as u64;
        ALLOCATED.fetch_add(n, ORDER);
        let live = LIVE.fetch_add(n, ORDER) + n;
        PEAK.fetch_max(live, ORDER);
    }

    fn removed(size: usize) {
        let n = size as u64;
        FREED.fetch_add(n, ORDER);
        LIVE.fetch_sub(n, ORDER);
    }

    // SAFETY: All allocation operations are forwarded to System
    // with the original pointer and layout. Accounting uses
    // atomic counters only, without allocation or logging.
    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc(layout) };
            if !ptr.is_null() {
                added(layout.size());
                BLOCKS.fetch_add(1, ORDER);
                ALLOCS.fetch_add(1, ORDER);
            }
            ptr
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc_zeroed(layout) };
            if !ptr.is_null() {
                added(layout.size());
                BLOCKS.fetch_add(1, ORDER);
                ALLOCS.fetch_add(1, ORDER);
            }
            ptr
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            removed(layout.size());
            BLOCKS.fetch_sub(1, ORDER);
            DEALLOCS.fetch_add(1, ORDER);
            unsafe { System.dealloc(ptr, layout) };
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            let result = unsafe { System.realloc(ptr, layout, new_size) };

            if !result.is_null() {
                removed(layout.size());
                added(new_size);
                REALLOCS.fetch_add(1, ORDER);
            }

            result
        }
    }

    pub fn report(label: &str, operations: usize) {
        let allocated = ALLOCATED.load(ORDER);
        let freed = FREED.load(ORDER);
        let live = LIVE.load(ORDER);
        let blocks = BLOCKS.load(ORDER);
        let peak = PEAK.load(ORDER);
        let allocs = ALLOCS.load(ORDER);
        let deallocs = DEALLOCS.load(ORDER);
        let reallocs = REALLOCS.load(ORDER);

        assert_eq!(allocated.checked_sub(freed), Some(live));
        assert_eq!(allocs.checked_sub(deallocs), Some(blocks));

        println!(
            "ALLOCATOR_SAMPLE mode={label} operations={operations} \
             allocated={allocated} freed={freed} live={live} \
             blocks={blocks} peak={peak} allocs={allocs} \
             deallocs={deallocs} reallocs={reallocs}"
        );
    }
}

#[cfg(target_os = "linux")]
mod probe {
    use repados_app_manager::{Manifest, ProcessManager, Registry};
    use repados_budgeted_surface::{BudgetedSurface, PixelBuffer, SurfacePermit};
    use repados_compositor::{Compositor, Focus, pixels::Snapshots};
    use repados_memory::{MIB, MemoryBudget};
    use repados_surface_linux::retina_layout;
    use repados_surface_linux::{
        PeerIdentity, enable_credentials, receive_authenticated_descriptor,
    };

    use repados_sandbox::Deadline;
    use repados_sandbox::{
        SandboxPlan,
        diagnostic::{CleanupWorker, ManagedChild},
    };
    use repados_security::Capability;
    use std::fs;
    use std::io;
    use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CYCLES: usize = 14;
    const APP: &str = "org.repados.system";
    const FRAME: u64 = 12 * MIB;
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
        use std::io::Read;
        let path = format!("/proc/{pid}");
        let status_path = format!("{path}/status");
        const MAX_STATUS: usize = 16384;
        let mut status = String::with_capacity(MAX_STATUS + 1);
        let mut delay = Duration::from_millis(1);
        let mut checks = 0u32;
        loop {
            if let Err(error) = deadline.check() {
                println!("INSPECTION_TIMEOUT pid={pid} checks={checks}");
                return Err(error);
            }
            status.clear();
            fs::File::open(&status_path)?
                .take((MAX_STATUS + 1) as u64)
                .read_to_string(&mut status)?;
            require(status.len() <= MAX_STATUS, "oversize process status")?;
            checks += 1;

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

            std::thread::sleep(deadline.remaining()?.min(delay));
            delay = (delay * 2).min(Duration::from_millis(16));
        }
        println!("INSPECTION_READY pid={pid} checks={checks}");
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

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Workload {
        Mixed,
        Healthy,
        Duplicate,
    }

    fn supervisor(workload: Workload) -> io::Result<()> {
        assert_eq!(unsafe { libc::geteuid() }, 0);
        assert_eq!(unsafe { libc::getegid() }, 0);

        assert_eq!(unsafe { libc::prctl(libc::PR_GET_SECCOMP, 0, 0, 0, 0) }, 0);

        let manifest = Manifest::parse(include_str!(
            "../../../apps/manifests/org.repados.system.app"
        ))?;
        let id = manifest.id().clone();
        let plan = SandboxPlan::new(id.as_str(), manifest.executable(), &[Capability::Display])?;
        require(plan.app_id() == APP, "wrong registry entry")?;
        let mut registry = Registry::new();
        registry.register(manifest)?;
        let mut manager = ProcessManager::new(registry);
        require(
            manager
                .launch(&id)
                .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied),
            "production launch gate open",
        )?;
        println!("PRODUCTION_LAUNCH_REMAINS_DISABLED");
        let initial_fds = fd_count()?;
        let layout = retina_layout();
        let budget = MemoryBudget::graphics_default();

        require(
            budget.snapshot()?.used == 0,
            "Initial memory budget is not empty",
        )?;

        println!("BUDGET_INITIAL_EMPTY");

        let mut compositor = Compositor::new(layout.width(), layout.height())?;
        let mut worker = CleanupWorker::new()?;
        let mut timings = Vec::new();

        println!(
            "SUPERVISOR_READY pid={} fds={}",
            std::process::id(),
            initial_fds
        );

        // This peer never receives a channel or graphics authorization.
        // Keep it live through the first recovered frame, then deliberately
        // prevent group removal while the next session is processed.
        let mixed = workload == Workload::Mixed;
        let mut stalled = mixed
            .then(|| ManagedChild::spawn_stalled_fixture(&plan))
            .transpose()?;
        let mut successes = 0;
        let blocker = "/sys/fs/cgroup/repados-peer/hold";
        let mut pending = None;
        for cycle in 0..CYCLES {
            let start = Instant::now();

            let deadline = Deadline::from_start(start, Duration::from_millis(SESSION_BUDGET_MS))?;

            println!("SESSION_DEADLINE_CREATED cycle={cycle} budget_ms={SESSION_BUDGET_MS}");

            let (receiver, sender) = pair()?;

            enable_credentials(receiver.as_fd())?;

            let raw = sender.as_raw_fd();

            let scenario = match workload {
                Workload::Mixed => cycle,
                Workload::Healthy => 1,
                Workload::Duplicate => 12,
            };
            let (executable, fault) = match scenario {
                0 => ("/graphics-stall-before-sandbox", "BEFORE_SANDBOX"),
                2 => ("/graphics-stall-after-authorization", "AFTER_AUTHORIZATION"),
                4 => ("/graphics-exit-prematurely", "PREMATURE_EXIT"),
                6 => ("/graphics-stall-after-transfer", "AFTER_TRANSFER"),
                8 => ("/graphics-inspected-producer", "APP_BUDGET_EXHAUSTED"),
                10 => ("/graphics-inspected-producer", "GLOBAL_BUDGET_EXHAUSTED"),
                12 => ("/graphics-inspected-producer", "DUPLICATE_PACKET"),
                _ => ("/graphics-inspected-producer", "NONE"),
            };

            let mut command = Command::new(executable);
            if fault == "DUPLICATE_PACKET" {
                command.arg("--duplicate");
            }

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

            let starting = manager.begin_display(&id)?;
            let mut session =
                starting.attach(ManagedChild::spawn_graphics_fixture(&plan, command))?;

            let child_pid = session.owner().pid()?;

            let expected_peer = PeerIdentity {
                pid: child_pid as libc::pid_t,
                uid: plan.identity().uid(),
                gid: plan.identity().gid(),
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
                session.owner().verify_membership()?;
                println!("RESOURCE_MEMBERSHIP_OK cycle={cycle}");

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

                    let mut authorization = session.owner().take_authorization()?;

                    deadline.check()?;

                    stage = "AUTHORIZATION";
                    authorization.write_all(&[0xA5])?;
                    authorization.flush()?;

                    deadline.check()?;
                }

                session.authorized()?;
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

                    if let Some(status) = session.owner().poll()? {
                        if !status.success() {
                            return Err(io::Error::other("producer failed"));
                        }

                        break;
                    }

                    deadline.check()?;

                    std::thread::sleep(deadline.remaining()?.min(Duration::from_millis(1)));
                }

                stage = "END_OF_STREAM";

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

                stage = "VALIDATION";
                surface.verify()?;

                // Each physical allocation has a distinct permit. The sealed
                // source remains charged while the compositor uses staging.
                let mut staging = PixelBuffer::allocate(&budget, surface.app_id(), layout)?;
                let mut validated = 0;
                surface.visit_pixels(|offset, pixels| {
                    deadline.check()?;
                    require(offset == validated, "non-contiguous surface data")?;
                    for (index, pixel) in pixels.as_chunks::<4>().0.iter().copied().enumerate() {
                        if pixel != pattern(offset / 4 + index, cycle) {
                            return Err(io::ErrorKind::InvalidData.into());
                        }
                    }
                    staging.pixels_mut()[offset..offset + pixels.len()].copy_from_slice(pixels);
                    validated += pixels.len();
                    Ok(())
                })?;
                assert_eq!(validated, 12_582_912);
                deadline.check()?;
                {
                    require(
                        budget.snapshot()?.used == baseline.used + 2 * FRAME,
                        "incorrect compositor budget before adoption",
                    )?;

                    let bounds = compositor.display();
                    let sid = compositor.create_surface(id.clone(), bounds)?;

                    let commit = (|| -> io::Result<()> {
                        compositor.activate(sid)?;

                        let owner = compositor
                            .surface(sid)
                            .ok_or(io::ErrorKind::NotFound)?
                            .owner();

                        require(
                            owner.as_str() == staging.owner()
                                && staging.owner() == surface.app_id(),
                            "surface ownership mismatch",
                        )?;

                        require(
                            staging.layout().bytes() == layout.bytes(),
                            "invalid staging layout",
                        )?;

                        let address = staging.pixels().as_ptr();
                        let before = budget.snapshot()?;

                        compositor.take_damage();

                        Snapshots::new(sid).adopt_full_frame(
                            &mut compositor,
                            1,
                            &mut staging,
                            PixelBuffer::pixels,
                            |buffer| buffer.transfer_to("org.repados.compositor"),
                        )?;

                        require(
                            staging.owner() == "org.repados.compositor",
                            "canvas ownership mismatch",
                        )?;

                        require(
                            staging.pixels().as_ptr() == address,
                            "frame adoption reallocated pixels",
                        )?;

                        let after = budget.snapshot()?;

                        require(
                            after.capacity == before.capacity
                                && after.used == before.used
                                && after.peak == before.peak
                                && after.reservations == before.reservations,
                            "frame adoption changed global accounting",
                        )?;

                        require(
                            before.applications == 1 && after.applications == 2,
                            "unexpected adoption owner count",
                        )?;

                        require(
                            budget.app_snapshot(surface.app_id())?.reservations == 1
                                && budget.app_snapshot("org.repados.compositor")?.reservations == 1,
                            "unexpected adoption reservation count",
                        )?;

                        println!(
                            "ADOPTION_ACCOUNTING_OK cycle={} bytes={} owners_before={} owners_after={}",
                            cycle, after.used, before.applications, after.applications
                        );

                        require(
                            budget.app_snapshot(surface.app_id())?.used == FRAME
                                && budget.app_snapshot("org.repados.compositor")?.used == FRAME,
                            "incorrect ownership accounting",
                        )?;

                        require(
                            compositor.take_damage() == Some(bounds),
                            "offscreen adoption damage mismatch",
                        )?;

                        require(
                            staging
                                .pixels()
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .copied()
                                .enumerate()
                                .all(|(index, pixel)| pixel == pattern(index, cycle)),
                            "adopted frame pixel mismatch",
                        )?;

                        println!(
                            "COMPOSITOR_ADOPTION_OK cycle={} bytes={} copies=1",
                            cycle, FRAME
                        );

                        Ok(())
                    })();
                    compositor.destroy_surface(sid)?;
                    commit?;
                    require(
                        compositor.focus() == Focus::Home && compositor.surface_count() == 0,
                        "stale focus",
                    )?;
                    println!("COMPOSITOR_FRAME_OK cycle={cycle}");
                }
                drop(staging);
                deadline.check()?;

                require(
                    budget.snapshot()?.used == baseline.used + FRAME,
                    "Reservation released before frame validation",
                )?;

                println!("BUDGET_FRAME_VALIDATION_OK cycle={cycle}");

                println!(
                    "PROCESS_FRAME_OK cycle={} \
                     producer_pid={} bytes={}",
                    cycle, child_pid, validated
                );

                Ok(())
            })();

            // ChildGuard performs cleanup on error
            // and during panic unwinding.

            let execution_us = start.elapsed().as_micros();

            let succeeded = session_result.is_ok();

            if fault == "NONE"
                && let Err(error) = &session_result
            {
                eprintln!(
                    "UNEXPECTED_HEALTHY_FAILURE cycle={} stage={} kind={:?} error={}",
                    cycle,
                    stage,
                    error.kind(),
                    error
                );
            }

            let outcome = match fault {
                "NONE" => session_result,
                "DUPLICATE_PACKET" => require(
                    stage == "END_OF_STREAM"
                        && session_result
                            .as_ref()
                            .is_err_and(|e| e.kind() == io::ErrorKind::InvalidData),
                    "second packet escaped validation",
                ),

                "APP_BUDGET_EXHAUSTED" | "GLOBAL_BUDGET_EXHAUSTED" => {
                    require(
                        session_result
                            .as_ref()
                            .err()
                            .is_some_and(|error| error.kind() == io::ErrorKind::OutOfMemory)
                            && stage == "RESERVATION"
                            && session.owner().authorization_pending()?
                            && session.owner().poll()?.is_none(),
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
                    let status = session.owner().poll()?;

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
                            && session.owner().poll()?.is_none(),
                        "Unexpected timeout outcome",
                    )
                }
            };

            if mixed && cycle == 1 {
                let mut peer = stalled.take().ok_or(io::ErrorKind::NotFound)?;
                peer.verify_membership()?;
                require(peer.poll()?.is_none(), "stalled peer exited early")?;
                require(outcome.is_ok(), "healthy frame failed")?;
                println!("FRAME_DURING_STALL_OK");
                fs::create_dir(blocker)?;
                pending = Some(worker.submit(peer).map_err(|(error, _)| error)?);
                let d = Deadline::new(Duration::from_secs(2))?;
                while pending.as_ref().unwrap().last_failure().is_none() {
                    std::thread::sleep(d.remaining()?.min(Duration::from_millis(2)));
                }
            }
            if mixed && cycle == 3 {
                let ticket = pending.take().ok_or(io::ErrorKind::NotFound)?;
                require(
                    ticket.poll()?.is_none() && ticket.last_failure().is_some_and(|(n, _)| n >= 2),
                    "quarantine ended prematurely",
                )?;
                require(outcome.is_ok(), "healthy frame failed")?;
                println!("FRAME_DURING_QUARANTINE_OK");
                fs::remove_dir(blocker)?;
                let d = Deadline::new(Duration::from_secs(2))?;
                loop {
                    if let Some(usage) = ticket.poll()? {
                        require(!usage.populated && usage.tasks == 0, "peer still populated")?;
                        break;
                    }
                    std::thread::sleep(d.remaining()?.min(Duration::from_millis(2)));
                }
                println!("QUARANTINE_RECOVERED");
            }
            let cleanup_start = Instant::now();

            drop(receiver);
            let cleanup_deadline = Deadline::new(Duration::from_secs(3))?;
            let mut cleanup = loop {
                match session.defer(|owner| worker.submit(owner)) {
                    Ok(pending) => break pending,
                    Err((error, retained)) if error.kind() == io::ErrorKind::WouldBlock => {
                        session = retained;
                        std::thread::sleep(
                            cleanup_deadline.remaining()?.min(Duration::from_millis(1)),
                        );
                    }
                    Err((error, _retained)) => return Err(error),
                }
            };
            let usage = loop {
                if let Some(usage) = cleanup.poll(succeeded, |ticket| ticket.poll())? {
                    break usage;
                }
                std::thread::sleep(cleanup_deadline.remaining()?.min(Duration::from_millis(1)));
            };
            require(
                !usage.populated && usage.tasks == 0 && usage.oom == 0 && usage.kills == 0,
                "Unexpected final cgroup state",
            )?;
            println!(
                "RESOURCE_GROUP_CLEAN cycle={cycle} peak={} current={} shmem={}",
                usage.peak, usage.current, usage.shmem
            );

            let state = manager
                .registry()
                .get(&id)
                .ok_or(io::ErrorKind::NotFound)?
                .state();
            println!("MANAGED_GRAPHICS_STATE cycle={cycle} state={state:?}");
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

                successes += 1;
                println!("RECOVERY_SUCCESS cycle={cycle}");
            } else {
                println!(
                    "RECOVERY_FAULT_OK cycle={cycle} case={fault} stage={stage} execution_us={execution_us}"
                );
            }

            require(fd_count()? == initial_fds, "Descriptor leak after recovery")?;

            timings.push(start.elapsed().as_micros());
        }

        worker.shutdown(Deadline::new(Duration::from_secs(2))?)?;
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

        println!("RECOVERY_SESSIONS_OK total=14");
        println!("RECOVERY_FAULTS_OK total={}", CYCLES - successes);
        println!("RECOVERY_SUCCESSES_OK total={successes}");
        println!("BUDGET_SUPERVISOR_PASS");
        println!("RECOVERY_NO_DESCRIPTOR_LEAKS");
        println!("RECOVERY_NO_CHILDREN_LEFT");
        println!("RECOVERY_SUPERVISOR_PASS");

        Ok(())
    }

    fn isolation_control(mode: &str) -> io::Result<()> {
        let baseline = fd_count()?;
        let label = match mode {
            "--idle" => "ISOLATION_IDLE",
            "--cgroup" => "ISOLATION_CGROUP",
            "--native" => "ISOLATION_NATIVE",
            "--guard" => "ISOLATION_GUARD",
            "--managed" => "ISOLATION_MANAGED",

            "--worker" => "ISOLATION_WORKER",
            "--process" => "ISOLATION_PROCESS",
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };

        let manifest = Manifest::parse(include_str!(
            "../../../apps/manifests/org.repados.system.app"
        ))?;

        let plan = SandboxPlan::new(
            manifest.id().as_str(),
            manifest.executable(),
            &[Capability::Display],
        )?;

        crate::allocation_probe::report(label, 0);

        for round in 0..8 {
            for _ in 0..CYCLES {
                match mode {
                    "--idle" => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    "--worker" => {
                        let mut worker = CleanupWorker::new()?;
                        worker.shutdown(Deadline::new(Duration::from_secs(2))?)?;
                    }
                    "--cgroup" => {
                        let group = repados_sandbox::resources::Group::create(
                            repados_sandbox::resources::Slot::Diagnostic,
                            repados_sandbox::resources::Limits::graphics(),
                        )?;

                        let usage = group.finish()?;

                        require(
                            !usage.populated
                                && usage.tasks == 0
                                && usage.oom == 0
                                && usage.kills == 0,
                            "empty cgroup cleanup failed",
                        )?;
                    }
                    "--native" | "--guard" => {
                        let child = std::process::Command::new("/bin/sleep")
                            .arg("30")
                            .env_clear()
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()?;

                        let pid = child.id();

                        if mode == "--native" {
                            let mut child = child;
                            child.kill()?;
                            child.wait()?;
                        } else {
                            let mut guard = repados_sandbox::ChildGuard::new(child);

                            guard
                                .terminate_and_reap_until(Deadline::new(Duration::from_secs(2))?)?;
                        }

                        let mut status = 0;
                        let result = unsafe {
                            libc::waitpid(pid as libc::pid_t, &mut status, libc::WNOHANG)
                        };

                        require(
                            result == -1
                                && io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD),
                            "native child not reaped",
                        )?;
                    }
                    "--managed" => {
                        let mut child = ManagedChild::spawn_stalled_fixture(&plan)?;

                        let pid = child.pid()?;
                        child.verify_membership()?;

                        let usage = child.finish_until(Deadline::new(Duration::from_secs(3))?)?;

                        require(
                            !usage.populated
                                && usage.tasks == 0
                                && usage.oom == 0
                                && usage.kills == 0,
                            "direct managed cleanup failed",
                        )?;

                        let mut status = 0;
                        let result = unsafe {
                            libc::waitpid(pid as libc::pid_t, &mut status, libc::WNOHANG)
                        };

                        require(
                            result == -1
                                && io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD),
                            "managed child not reaped",
                        )?;
                    }
                    "--process" => {
                        let mut worker = CleanupWorker::new()?;
                        let child = ManagedChild::spawn_stalled_fixture(&plan)?;
                        let pid = child.pid()?;
                        child.verify_membership()?;

                        let ticket = worker.submit(child).map_err(|(error, _)| error)?;

                        let deadline = Deadline::new(Duration::from_secs(3))?;

                        let usage = loop {
                            if let Some(usage) = ticket.poll()? {
                                break usage;
                            }

                            std::thread::sleep(deadline.remaining()?.min(Duration::from_millis(2)));
                        };

                        require(
                            !usage.populated
                                && usage.tasks == 0
                                && usage.oom == 0
                                && usage.kills == 0,
                            "isolation resource cleanup failed",
                        )?;

                        worker.shutdown(Deadline::new(Duration::from_secs(2))?)?;

                        let mut status = 0;
                        let result = unsafe {
                            libc::waitpid(pid as libc::pid_t, &mut status, libc::WNOHANG)
                        };

                        require(
                            result == -1
                                && io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD),
                            "isolation child not reaped",
                        )?;

                        require(
                            !std::path::Path::new("/sys/fs/cgroup/repados-peer").exists(),
                            "isolation group retained",
                        )?;
                    }
                    _ => unreachable!(),
                }
            }

            for slot in ["repados-system", "repados-peer", "repados-diagnostic"] {
                require(
                    !std::path::Path::new("/sys/fs/cgroup").join(slot).exists(),
                    "isolation group retained",
                )?;
            }

            require(fd_count()? == baseline, "isolation descriptor drift")?;

            crate::allocation_probe::report(label, (round + 1) * CYCLES);

            let status = fs::read_to_string("/proc/self/status")?;
            let maps = fs::read_to_string("/proc/self/maps")?.lines().count();

            let threads = status_field(&status, "Threads:")?;
            require(threads == "1", "isolation thread drift")?;

            println!(
                "{label}_ROUND round={round} operations={} \
                 fds={baseline} threads={threads} maps={maps} \
                 rss={} anon={} data={} size={}",
                (round + 1) * CYCLES,
                status_field(&status, "VmRSS:")?,
                status_field(&status, "RssAnon:")?,
                status_field(&status, "VmData:")?,
                status_field(&status, "VmSize:")?,
            );
        }

        println!("{label}_PASS operations=112");
        Ok(())
    }

    pub fn run() -> io::Result<()> {
        if let Some(mode) = std::env::args().nth(1)
            && matches!(
                mode.as_str(),
                "--idle"
                    | "--worker"
                    | "--process"
                    | "--cgroup"
                    | "--native"
                    | "--guard"
                    | "--managed"
            )
        {
            return isolation_control(&mode);
        }

        let (rounds, workload, label) = match std::env::args().nth(1).as_deref() {
            None => (1, Workload::Mixed, "GRAPHICS"),
            Some("--stress") => (8, Workload::Mixed, "GRAPHICS"),
            Some("--healthy") => (4, Workload::Healthy, "HEALTHY"),
            Some("--duplicate") => (4, Workload::Duplicate, "DUPLICATE"),
            Some("--stress-long") => (72, Workload::Mixed, "GRAPHICS"),
            Some("--healthy-long") => (72, Workload::Healthy, "HEALTHY"),
            Some("--duplicate-long") => (72, Workload::Duplicate, "DUPLICATE"),
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        let baseline = fd_count()?;
        crate::allocation_probe::report(label, 0);

        for round in 0..rounds {
            println!("{label}_ROUND_BEGIN {round}");
            supervisor(workload)?;
            require(fd_count()? == baseline, "descriptor drift between rounds")?;

            crate::allocation_probe::report(label, (round + 1) * CYCLES);
            let status = fs::read_to_string("/proc/self/status")?;
            let maps = fs::read_to_string("/proc/self/maps")?.lines().count();
            let anon = status_field(&status, "RssAnon:")?;
            let file = status_field(&status, "RssFile:")?;
            let data = status_field(&status, "VmData:")?;
            let size = status_field(&status, "VmSize:")?;
            println!(
                "{label}_MEMORY round={round} maps={maps} anon={anon} file={file} data={data} size={size}"
            );
            if let Ok(rollup) = fs::read_to_string("/proc/self/smaps_rollup") {
                println!(
                    "{label}_ROLLUP round={round} rss={} anonymous={} private_dirty={}",
                    status_field(&rollup, "Rss:")?,
                    status_field(&rollup, "Anonymous:")?,
                    status_field(&rollup, "Private_Dirty:")?
                );
            }
            let rss = status_field(&status, "VmRSS:")?;
            let threads = status_field(&status, "Threads:")?;
            require(threads == "1", "cleanup thread survived shutdown")?;
            println!("{label}_ROUND_END {round} fds={baseline} threads={threads} rss={rss}");
        }
        Ok(())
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
