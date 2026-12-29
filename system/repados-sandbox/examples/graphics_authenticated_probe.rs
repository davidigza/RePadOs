#[cfg(target_os = "linux")]
mod probe {
    use repados_surface_linux::{
        PeerIdentity, enable_credentials, receive_authenticated_descriptor,
    };
    use repados_surface_linux::{receive_authenticated_surface, retina_layout};

    use std::fs;
    use std::io;
    use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CYCLES: usize = 24;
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

    fn supervisor() -> io::Result<()> {
        assert_eq!(unsafe { libc::geteuid() }, 0);
        assert_eq!(unsafe { libc::getegid() }, 0);

        assert_eq!(unsafe { libc::prctl(libc::PR_GET_SECCOMP, 0, 0, 0, 0) }, 0);

        let initial_fds = fd_count()?;
        let executable = "/graphics-transfer-probe";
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

            let mut command = Command::new(executable);

            command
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

            let expected_peer = PeerIdentity {
                pid: child_pid as libc::pid_t,
                uid: 20001,
                gid: 20001,
            };

            drop(sender);

            let result = (|| -> io::Result<()> {
                assert_ne!(child_pid, std::process::id());

                wait_readable(&receiver)?;

                let surface =
                    receive_authenticated_surface(receiver.as_fd(), layout, expected_peer)?;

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
        println!("GRAPHICS_SUPERVISOR_IDENTITY_OK");
        println!("GRAPHICS_ISOLATED_TRANSFER_PASS");
        println!("GRAPHICS_AUTHENTICATED_TRANSFER_PASS");
        println!("PROCESS_PROBE_PASS");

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
