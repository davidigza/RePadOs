#[cfg(target_os = "linux")]
mod probe {
    use repados_surface_linux::{SealedSurface, receive_surface, retina_layout, send_descriptor};

    use std::fs;
    use std::io;
    use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CYCLES: usize = 24;
    const CHILD_SOCKET: libc::c_int = 3;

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

    fn pattern(index: usize, cycle: usize) -> [u8; 4] {
        [
            (index % 251) as u8,
            (cycle % 251) as u8,
            ((index / 1536) % 251) as u8,
            255,
        ]
    }

    fn producer(cycle: usize) -> io::Result<()> {
        let socket = unsafe { BorrowedFd::borrow_raw(CHILD_SOCKET) };

        let layout = retina_layout();

        let mut pixels = vec![0; layout.bytes()];

        for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel.copy_from_slice(&pattern(index, cycle));
        }

        let surface = SealedSurface::create(layout, &pixels)?;

        send_descriptor(socket, surface.descriptor())?;

        println!("PRODUCER_OK pid={} cycle={}", std::process::id(), cycle);

        Ok(())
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

    fn supervisor() -> io::Result<()> {
        let initial_fds = fd_count()?;
        let executable = std::env::current_exe()?;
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

            let raw = sender.as_raw_fd();

            let mut command = Command::new(&executable);

            command
                .arg("--producer")
                .arg(cycle.to_string())
                .env_clear()
                .stdin(Stdio::null())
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

            let mut child = command.spawn()?;

            let child_pid = child.id();

            drop(sender);

            let result = (|| -> io::Result<()> {
                assert_ne!(child_pid, std::process::id());

                wait_readable(&receiver)?;

                let surface = receive_surface(receiver.as_fd(), layout)?;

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

            if result.is_err() {
                let _ = child.kill();
                let _ = child.wait();
            }

            result?;

            drop(child);
            drop(receiver);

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

        println!(
            "PROCESS_TRANSFER_OK cycles={} bytes={}",
            CYCLES,
            CYCLES * layout.bytes()
        );

        println!("PROCESS_NO_DESCRIPTOR_LEAKS");
        println!("PROCESS_SURVIVES_PRODUCER_EXIT");
        println!("PROCESS_PROBE_PASS");

        Ok(())
    }

    pub fn run() -> io::Result<()> {
        let args: Vec<_> = std::env::args().skip(1).collect();

        match args.as_slice() {
            [] => supervisor(),

            [mode, cycle] if mode == "--producer" => {
                let cycle = cycle.parse::<usize>().map_err(io::Error::other)?;

                producer(cycle)
            }

            _ => Err(io::ErrorKind::InvalidInput.into()),
        }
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
