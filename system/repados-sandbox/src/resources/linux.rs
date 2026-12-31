//! Trusted single-owner cgroup v2 hierarchy. No delegation to clients.
use super::{Limits, Slot, counter};
use crate::{ChildGuard, Deadline};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::{
    fd::AsRawFd,
    unix::{fs::MetadataExt, process::CommandExt},
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const ROOT: &str = "/sys/fs/cgroup";

const MAX_READ_BYTES: usize = 65536;

fn read_bounded(mut reader: impl Read) -> io::Result<String> {
    let mut buffer = [0_u8; MAX_READ_BYTES + 1];
    let mut used = 0;

    loop {
        match reader.read(&mut buffer[used..]) {
            Ok(0) => break,
            Ok(count) => {
                used += count;
                if used > MAX_READ_BYTES {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                continue;
            }
            Err(error) => return Err(error),
        }
    }

    let text = std::str::from_utf8(&buffer[..used]).map_err(|_| io::ErrorKind::InvalidData)?;

    Ok(text.to_owned())
}

fn read(path: impl AsRef<Path>) -> io::Result<String> {
    read_bounded(File::open(path)?)
}
fn number(s: &str) -> io::Result<u64> {
    s.trim()
        .parse()
        .map_err(|_| io::ErrorKind::InvalidData.into())
}
fn require(ok: bool, why: &'static str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, why))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Usage {
    pub current: u64,
    pub peak: u64,
    pub anon: u64,
    pub file: u64,
    pub shmem: u64,
    pub kernel: u64,
    pub oom: u64,
    pub kills: u64,
    pub local_kills: u64,
    pub high: u64,
    pub max: u64,
    pub tasks: u64,
    pub pids_denied: u64,
    pub populated: bool,
}

#[derive(Debug)]
#[must_use = "explicitly finish each group and check the result"]
pub struct Group {
    path: PathBuf,
    slot: Slot,
    active: bool,
    started: bool,
    limits: Limits,
}

impl Group {
    pub fn detect() -> io::Result<()> {
        require(
            read("/proc/self/cgroup")?.trim() == "0::/",
            "supervisor must stay in unified root",
        )?;
        let root = Path::new(ROOT);
        let meta = fs::symlink_metadata(root)?;
        require(
            meta.is_dir() && meta.uid() == 0 && meta.mode() & 0o022 == 0,
            "untrusted hierarchy",
        )?;
        let mount = read("/proc/self/mountinfo")?;
        require(
            mount.lines().any(|l| {
                l.split_ascii_whitespace().nth(4) == Some(ROOT) && l.contains(" - cgroup2 ")
            }),
            "cgroup2 mount required",
        )?;
        for file in ["cgroup.controllers", "cgroup.subtree_control"] {
            let text = read(root.join(file))?;
            for name in ["memory", "pids"] {
                if !text.split_ascii_whitespace().any(|v| v == name) {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        format!("{name} unavailable in {file}"),
                    ));
                }
            }
        }
        Ok(())
    }
    pub fn create(slot: Slot, limits: Limits) -> io::Result<Self> {
        Self::detect()?;
        let path = Path::new(ROOT).join(slot.name());
        fs::create_dir(&path)?;
        let mut group = Self {
            path,
            slot,
            active: true,
            started: false,
            limits,
        };
        if let Err(error) = group.configure(limits) {
            group.remove()?;
            return Err(error);
        }
        Ok(group)
    }
    fn configure(&self, limits: Limits) -> io::Result<()> {
        let set = |name: &str, value: String| -> io::Result<()> {
            let p = self.path.join(name);
            File::options()
                .write(true)
                .open(&p)?
                .write_all(value.as_bytes())?;
            require(read(p)?.trim() == value, "limit readback mismatch")
        };
        set("memory.max", limits.max.to_string())?;
        set(
            "memory.high",
            limits
                .high
                .map_or_else(|| "max".to_owned(), |v| v.to_string()),
        )?;
        set("memory.oom.group", "1".into())?;
        set("pids.max", limits.tasks.to_string())?;
        if self.path.join("memory.swap.max").try_exists()? {
            set("memory.swap.max", "0".into())?;
        } else {
            require(
                read("/proc/swaps")?.lines().count() == 1,
                "swap cannot be restricted",
            )?;
        }
        File::options()
            .write(true)
            .open(self.path.join("cgroup.kill"))?;
        let u = self.usage()?;
        require(
            !u.populated && u.tasks == 0 && u.kills == 0,
            "dirty resource group",
        )
    }
    /// Repeat readback at the authorization boundary to detect policy drift.
    pub(crate) fn verify_limits(&self) -> io::Result<()> {
        let limits = self.limits;
        for (file, value) in [
            ("memory.max", limits.max.to_string()),
            (
                "memory.high",
                limits.high.map_or_else(|| "max".into(), |v| v.to_string()),
            ),
            ("memory.oom.group", "1".into()),
            ("pids.max", limits.tasks.to_string()),
        ] {
            require(
                read(self.path.join(file))?.trim() == value,
                "resource policy changed",
            )?;
        }
        let swap = self.path.join("memory.swap.max");
        if swap.try_exists()? {
            require(read(swap)?.trim() == "0", "swap policy changed")
        } else {
            require(
                read("/proc/swaps")?.lines().count() == 1,
                "swap cannot be restricted",
            )
        }
    }

    pub fn usage(&self) -> io::Result<Usage> {
        let get = |key: &str| read(self.path.join(key));
        let stat = get("memory.stat")?;
        let events = get("memory.events")?;
        Ok(Usage {
            current: number(&get("memory.current")?)?,
            peak: number(&get("memory.peak")?)?,
            anon: counter(&stat, "anon")?,
            file: counter(&stat, "file")?,
            shmem: counter(&stat, "shmem")?,
            kernel: counter(&stat, "kernel")?,
            oom: counter(&events, "oom")?,
            kills: counter(&events, "oom_kill")?,
            local_kills: counter(&get("memory.events.local")?, "oom_kill")?,
            high: counter(&events, "high")?,
            max: counter(&events, "max")?,
            tasks: number(&get("pids.current")?)?,
            pids_denied: counter(&get("pids.events")?, "max")?,
            populated: counter(&get("cgroup.events")?, "populated")? != 0,
        })
    }
    /// Takes ownership of a supervisor-built single-use command. Only trusted
    /// bootstrap code may run before the second authorization barrier.
    pub fn spawn(&mut self, mut command: Command) -> io::Result<ChildGuard> {
        require(!self.started, "group already used")?;
        let file = File::options()
            .write(true)
            .open(self.path.join("cgroup.procs"))?;
        self.started = true;
        // SAFETY: File owns the CLOEXEC descriptor through spawn. The hook
        // issues only write(2) with a static byte. A zero migrates the calling
        // child, never a PID supplied by a client. No allocation or locks.
        unsafe {
            command.pre_exec(move || {
                let result = libc::write(file.as_raw_fd(), b"0".as_ptr().cast(), 1);
                if result == 1 {
                    Ok(())
                } else if result < 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Err(io::ErrorKind::WriteZero.into())
                }
            });
        }
        Ok(ChildGuard::new(command.spawn()?))
    }
    pub fn verify(&self, child: &ChildGuard) -> io::Result<()> {
        let pid = child.id();
        require(
            self.started
                && read(format!("/proc/{pid}/cgroup"))?.trim()
                    == format!("0::/{}", self.slot.name()),
            "wrong cgroup",
        )?;
        require(
            read(self.path.join("cgroup.procs"))?.trim() == pid.to_string(),
            "unexpected process membership",
        )
    }
    fn remove(&mut self) -> io::Result<()> {
        fs::remove_dir(&self.path)?;
        self.active = false;
        Ok(())
    }
    /// Signal only this slot. Owners must reap their children before finish.
    pub fn terminate_tree(&self) -> io::Result<()> {
        File::options()
            .write(true)
            .open(self.path.join("cgroup.kill"))?
            .write_all(b"1")
    }
    fn populated(&self) -> io::Result<bool> {
        Ok(counter(&read(self.path.join("cgroup.events"))?, "populated")? != 0)
    }

    fn drain(&mut self, deadline: Deadline) -> io::Result<Usage> {
        let mut signalled = false;
        loop {
            deadline.check()?;
            if self.populated()? {
                if !signalled {
                    self.terminate_tree()?;
                    signalled = true;
                }
            } else if number(&read(self.path.join("pids.current"))?)? == 0 {
                // Capture all counters exactly at the removal boundary. Keep
                // the membership checks in the snapshot to detect a race.
                let usage = self.usage()?;
                if !usage.populated && usage.tasks == 0 {
                    deadline.check()?;
                    self.remove()?;
                    return Ok(usage);
                }
            }
            std::thread::sleep(deadline.remaining()?.min(Duration::from_millis(2)));
        }
    }

    /// Finish without consuming ownership on failure.
    pub fn finish_until(&mut self, deadline: Deadline) -> io::Result<Usage> {
        deadline.check()?;
        self.drain(deadline)
    }

    pub fn finish(mut self) -> io::Result<Usage> {
        self.drain(Deadline::new(Duration::from_secs(2))?)
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        if self.active {
            let result = Deadline::new(Duration::from_secs(2)).and_then(|d| self.drain(d));
            if let Err(e) = result {
                eprintln!("critical: group cleanup {:?}: {e}", self.slot);
            }
        }
    }
}

#[cfg(test)]
mod bounded_read_tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn bounded_read_empty() {
        assert_eq!(read_bounded(Cursor::new(b"")).unwrap(), "");
    }

    #[test]
    fn bounded_read_valid_text() {
        assert_eq!(read_bounded(Cursor::new(b"oom 0\n")).unwrap(), "oom 0\n");
    }

    #[test]
    fn bounded_read_exact_limit() {
        let data = vec![b'a'; MAX_READ_BYTES];
        assert_eq!(
            read_bounded(Cursor::new(data)).unwrap().len(),
            MAX_READ_BYTES
        );
    }

    #[test]
    fn bounded_read_rejects_oversize() {
        let data = vec![b'a'; MAX_READ_BYTES + 1];
        assert_eq!(
            read_bounded(Cursor::new(data)).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn bounded_read_rejects_invalid_utf8() {
        assert_eq!(
            read_bounded(Cursor::new([0xff_u8])).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn bounded_read_propagates_io_failure() {
        struct Broken;

        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::PermissionDenied.into())
            }
        }

        assert_eq!(
            read_bounded(Broken).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn bounded_read_retries_interruption() {
        struct Interrupted(bool);

        impl Read for Interrupted {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                if !self.0 {
                    self.0 = true;
                    return Err(io::ErrorKind::Interrupted.into());
                }

                if self.0 && !buffer.is_empty() {
                    return Ok(0);
                }

                Ok(0)
            }
        }

        assert_eq!(read_bounded(Interrupted(false)).unwrap(), "");
    }
}
