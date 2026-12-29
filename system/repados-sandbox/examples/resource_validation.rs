//! Diskless guest diagnostics only. No user-supplied paths or PIDs.
#[cfg(target_os = "linux")]
mod guest {
    use repados_sandbox::{
        ChildGuard, Deadline,
        resources::{Group, Limits, MIB, Slot},
    };
    use std::{
        fs,
        io::{self, Read, Write},
        os::unix::process::ExitStatusExt,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    fn worker(mode: &str) -> io::Result<()> {
        let own = fs::read_to_string("/proc/self/cgroup")?;
        let slot = if mode == "healthy" {
            Slot::Peer
        } else {
            Slot::Diagnostic
        };
        assert_eq!(own.trim(), format!("0::/{}", slot.name()));
        println!("FIRST_USER_CODE pid={} {}", std::process::id(), own.trim());
        let mut token = [0];
        io::stdin().read_exact(&mut token)?;
        assert_eq!(token, [1]);
        if mode == "tree" {
            // The parent must not race the subreaper by waiting for a killed
            // descendant while cgroup.kill is still signalling the group.
            let _descendant = ChildGuard::new(Command::new("/bin/sleep").spawn()?);
            loop {
                std::thread::park();
            }
        }
        let healthy = mode == "healthy";
        let size = if healthy { 16 } else { 96 };
        let mut buf = Vec::with_capacity(size * 1024 * 1024);
        for mb in 1..=size {
            buf.resize(mb * 1024 * 1024, 0x5au8);
            std::hint::black_box(&buf);
            if mb % 8 == 0 || mb > 48 {
                println!("TOUCHED pid={} MiB={mb}", std::process::id());
            }
        }
        assert!(healthy, "allocation escaped hard limit");
        io::stdin().read_exact(&mut token)?;
        assert_eq!(token, [2]);
        assert!(buf.chunks(4096).all(|p| p[0] == 0x5a));
        println!("HEALTHY_MEMORY_VERIFIED pid={}", std::process::id());
        Ok(())
    }

    fn launch(group: &mut Group, mode: &str) -> io::Result<ChildGuard> {
        let mut cmd = Command::new("/resource-validation");
        cmd.env_clear().arg(mode).stdin(Stdio::piped());
        let mut child = group.spawn(cmd)?;
        group.verify(&child)?;
        child.stdin.as_mut().unwrap().write_all(&[1])?;
        Ok(child)
    }
    fn pause(d: Deadline) -> io::Result<()> {
        std::thread::sleep(d.remaining()?.min(Duration::from_millis(5)));
        Ok(())
    }
    fn pressure(
        grouped: bool,
        high: Option<u64>,
        good: &Group,
        live: &ChildGuard,
    ) -> io::Result<()> {
        let mut group = Group::create(Slot::Diagnostic, Limits::new(64, high, 1)?)?;
        // Controlled comparison only in a fresh diagnostic group with pids.max=1.
        // No other application can enter this slot.
        if !grouped {
            let path = "/sys/fs/cgroup/repados-diagnostic/memory.oom.group";
            fs::OpenOptions::new()
                .write(true)
                .open(path)?
                .write_all(b"0")?;
            assert_eq!(fs::read_to_string(path)?.trim(), "0");
        }
        let mut bad = launch(&mut group, "pressure")?;
        let start = Instant::now();
        let limit = Deadline::new(Duration::from_secs(if high.is_some() { 3 } else { 8 }))?;
        let mut next = Duration::ZERO;
        let mut timed_out = false;
        let status = loop {
            if let Some(exit) = bad.try_wait()? {
                break exit;
            }
            if start.elapsed() >= next {
                let stat = fs::read_to_string(format!("/proc/{}/status", bad.id()))?;
                let state = stat
                    .lines()
                    .find(|l| l.starts_with("State:"))
                    .unwrap_or("unknown");
                println!(
                    "PRESSURE pid={} high={high:?} ms={} {state} {:?}",
                    bad.id(),
                    start.elapsed().as_millis(),
                    group.usage()?
                );
                next += Duration::from_millis(500);
            }
            if pause(limit).is_err() {
                assert!(high.is_some(), "hard limit timed out");
                timed_out = true;
                bad.terminate_and_reap()?;
                break bad.wait()?;
            }
        };
        let usage = group.finish()?;
        println!(
            "PRESSURE_EXIT pid={} grouped={grouped} high={high:?} ms={} timeout={timed_out} signal={:?} {usage:?}",
            bad.id(),
            start.elapsed().as_millis(),
            status.signal()
        );
        assert_eq!(status.signal(), Some(libc::SIGKILL));
        if high.is_some() {
            assert!(usage.high > 0);
        }
        if !timed_out {
            assert!(usage.oom >= 1 && usage.max > 0 && usage.kills >= 1 && usage.local_kills >= 1);
            assert!(usage.peak <= 64 * MIB && usage.peak >= 60 * MIB);
        } else {
            assert_eq!(usage.kills, 0);
        }
        good.verify(live)?;
        assert_eq!(good.usage()?.kills, 0);
        Ok(())
    }
    pub fn run() -> io::Result<()> {
        if std::process::id() == 1
            || std::env::current_exe()?.as_path() != std::path::Path::new("/resource-validation")
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if let Some(mode) = std::env::args().nth(1) {
            if mode == "unsupported" {
                assert_eq!(
                    Group::detect().unwrap_err().kind(),
                    io::ErrorKind::Unsupported
                );
                println!("UNSUPPORTED_CONTROLLERS_REJECTED");
                return Ok(());
            }
            return worker(&mode);
        }
        Group::detect()?;
        let mut failed = Group::create(Slot::Diagnostic, Limits::graphics())?;
        assert_eq!(
            Group::create(Slot::Diagnostic, Limits::graphics())
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(failed.spawn(Command::new("/missing")).is_err());
        assert!(!failed.finish()?.populated);
        println!("PARTIAL_SPAWN_CLEANUP_OK");
        let mut good = Group::create(Slot::Peer, Limits::graphics())?;
        let mut live = launch(&mut good, "healthy")?;
        let d = Deadline::new(Duration::from_secs(3))?;
        while good.usage()?.anon < 16 * MIB {
            pause(d)?
        }
        for (grouped, high) in [(true, None), (false, None), (true, Some(48)), (true, None)] {
            pressure(grouped, high, &good, &live)?;
        }
        live.stdin.take().unwrap().write_all(&[2])?;
        let d = Deadline::new(Duration::from_secs(3))?;
        while live.try_wait()?.is_none() {
            pause(d)?
        }
        assert!(live.wait()?.success());
        assert_eq!(good.finish()?.kills, 0);
        // SAFETY: this dedicated, single-threaded diagnostic owns this tree.
        assert_eq!(
            unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) },
            0
        );
        let mut tree = Group::create(Slot::Diagnostic, Limits::new(64, None, 2)?)?;
        let mut parent = launch(&mut tree, "tree")?;
        let d = Deadline::new(Duration::from_secs(3))?;
        // A task charge can precede publication and exec of the descendant.
        // Confirm both membership and completed exec before signalling.
        let descendant = loop {
            let members = fs::read_to_string("/sys/fs/cgroup/repados-diagnostic/cgroup.procs")?;
            if tree.usage()?.tasks == 2
                && let Some(pid) = members
                    .lines()
                    .filter_map(|line| line.parse::<i32>().ok())
                    .find(|&pid| pid > 1 && pid as u32 != parent.id())
                && fs::read_link(format!("/proc/{pid}/exe"))
                    .is_ok_and(|exe| exe == std::path::Path::new("/bin/sleep"))
            {
                break pid;
            }
            pause(d)?;
        };
        println!("TREE_READY parent={} descendant={descendant}", parent.id());
        tree.terminate_tree()?;
        println!("TREE_SIGNALLED {:?}", tree.usage()?);
        while parent.try_wait()?.is_none() {
            pause(d)?;
        }
        assert_eq!(parent.wait()?.signal(), Some(libc::SIGKILL));
        let mut status = 0;
        let pid = loop {
            // SAFETY: target only the confirmed descendant, with valid status storage.
            let pid = unsafe { libc::waitpid(descendant, &mut status, libc::WNOHANG) };
            if pid == descendant {
                break pid;
            }
            if pid < 0 {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
            pause(d)?;
        };
        println!("TREE_WAIT pid={pid} status={status}");
        assert!(pid > 0 && libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGKILL);
        assert_eq!(tree.finish()?.tasks, 0);
        println!("TREE_REAPED parent={} descendant={pid}", parent.id());
        Ok(())
    }
}
#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    guest::run()
}
#[cfg(not(target_os = "linux"))]
fn main() {}
