//! Joint ownership of a supervised child and its resource group.
//!
//! Internal diagnostic infrastructure.
//! This is not a production application launcher.

use crate::ChildGuard;
use crate::resources::{Group, Limits, Slot, Usage};
use std::io;
use std::process::{Command, ExitStatus};

#[must_use]
pub struct ManagedChild {
    tree: Option<libc::pid_t>,
    child: Option<ChildGuard>,
    group: Option<Group>,
}

#[allow(dead_code)]
impl ManagedChild {
    /// Independent fixed peer used to exercise graphics under cleanup pressure.
    pub fn spawn_stalled_fixture(plan: &crate::SandboxPlan) -> io::Result<Self> {
        let mut command = Command::new("/graphics-stall-before-sandbox");
        command.env_clear().stdin(std::process::Stdio::null());
        Self::spawn_trusted(Slot::Peer, plan.graphics_limits()?, command)
    }

    /// Diskless guest fixtures only. The plan selects policy for the trusted
    /// bootstrap. It does not authenticate executable contents.
    pub fn spawn_graphics_fixture(plan: &crate::SandboxPlan, command: Command) -> io::Result<Self> {
        if !matches!(
            command.get_program().to_str(),
            Some(
                "/graphics-inspected-producer"
                    | "/graphics-stall-before-sandbox"
                    | "/graphics-stall-after-authorization"
                    | "/graphics-exit-prematurely"
                    | "/graphics-stall-after-transfer"
            )
        ) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Self::spawn_trusted(Slot::System, plan.graphics_limits()?, command)
    }

    pub fn authorization_pending(&self) -> io::Result<bool> {
        Ok(self.child()?.stdin.is_some())
    }

    pub fn take_authorization(&mut self) -> io::Result<std::process::ChildStdin> {
        self.verify_membership()?;
        self.child
            .as_mut()
            .and_then(|c| c.stdin.take())
            .ok_or(io::ErrorKind::BrokenPipe.into())
    }

    /// Only supervisor-built trusted bootstrap commands are accepted.
    pub(crate) fn spawn_trusted(slot: Slot, limits: Limits, command: Command) -> io::Result<Self> {
        let group = Group::create(slot, limits)?;

        let mut managed = Self {
            tree: None,
            child: None,
            group: Some(group),
        };

        let child = managed
            .group
            .as_mut()
            .ok_or(io::ErrorKind::NotFound)?
            .spawn(command)?;

        managed.child = Some(child);

        Ok(managed)
    }

    /// Only for a trusted helper that keeps its private process group.
    /// The embedding supervisor must remain a subreaper for its lifetime.
    pub(crate) fn spawn_tree(slot: Slot, limits: Limits, mut command: Command) -> io::Result<Self> {
        use std::os::unix::process::CommandExt;
        let mut enabled: libc::c_int = 0;
        // SAFETY: the kernel writes one int to a live local.
        if unsafe { libc::prctl(libc::PR_GET_CHILD_SUBREAPER, &mut enabled, 0, 0, 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if enabled != 1 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        command.process_group(0);
        let mut owner = Self::spawn_trusted(slot, limits, command)?;
        owner.tree = Some(owner.pid()? as libc::pid_t);
        Ok(owner)
    }

    fn reap_tree(&mut self, deadline: crate::Deadline) -> io::Result<()> {
        while let Some(group) = self.tree {
            deadline.check()?;
            // SAFETY: only adopted children of the private group are eligible.
            let result = unsafe { libc::waitpid(-group, std::ptr::null_mut(), libc::WNOHANG) };
            if result == 0 {
                std::thread::sleep(
                    deadline
                        .remaining()?
                        .min(std::time::Duration::from_millis(2)),
                );
            } else if result < 0 {
                let error = io::Error::last_os_error();
                match error.raw_os_error() {
                    Some(libc::ECHILD) => self.tree = None,
                    Some(libc::EINTR) => continue,
                    _ => return Err(error),
                }
            }
        }
        Ok(())
    }

    pub(crate) fn cleanup_pending(&self) -> bool {
        self.group.is_some()
    }

    pub fn pid(&self) -> io::Result<u32> {
        Ok(self.child()?.id())
    }

    fn child(&self) -> io::Result<&ChildGuard> {
        self.child.as_ref().ok_or(io::ErrorKind::NotFound.into())
    }

    pub fn verify_membership(&self) -> io::Result<()> {
        let group = self.group.as_ref().ok_or(io::ErrorKind::NotFound)?;
        group.verify_limits()?;
        group.verify(self.child()?)
    }

    pub(crate) fn usage(&self) -> io::Result<Usage> {
        self.group.as_ref().ok_or(io::ErrorKind::NotFound)?.usage()
    }

    pub fn poll(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child
            .as_mut()
            .ok_or(io::ErrorKind::NotFound)?
            .try_wait()
    }

    pub fn finish_until(&mut self, deadline: crate::Deadline) -> io::Result<Usage> {
        deadline.check()?;

        if let Some(group) = self.group.as_ref() {
            group.terminate_tree()?;
        }

        if let Some(child) = self.child.as_mut() {
            child.terminate_and_reap_until(deadline)?;
        }

        // The direct child has been reaped.
        drop(self.child.take());
        self.reap_tree(deadline)?;

        let usage = self
            .group
            .as_mut()
            .ok_or(io::ErrorKind::NotFound)?
            .finish_until(deadline)?;

        drop(self.group.take());

        Ok(usage)
    }

    pub fn finish(&mut self) -> io::Result<Usage> {
        self.finish_until(crate::Deadline::new(std::time::Duration::from_secs(2))?)
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        if self.child.is_none() && self.group.is_none() {
            return;
        }
        if let Err(error) = self.finish() {
            eprintln!("critical: managed child cleanup: {error}");
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod managed_lifecycle_tests {
    use super::*;
    use crate::Deadline;
    use std::path::Path;
    use std::process::Stdio;
    use std::time::Duration;

    const GROUP: &str = "/sys/fs/cgroup/repados-diagnostic";

    fn deadline() -> Deadline {
        Deadline::new(Duration::from_secs(2)).unwrap()
    }

    fn spawn() -> ManagedChild {
        let mut command = Command::new("/bin/sleep");

        command
            .arg("30")
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let managed =
            ManagedChild::spawn_trusted(Slot::Diagnostic, Limits::graphics(), command).unwrap();

        managed.verify_membership().unwrap();
        managed
    }

    fn verify_clean(usage: Usage, pid: u32) {
        assert!(!usage.populated);
        assert_eq!(usage.tasks, 0);
        assert_eq!(usage.oom, 0);
        assert_eq!(usage.kills, 0);
        assert!(!Path::new(GROUP).exists());

        let mut status = 0;
        let result = unsafe { libc::waitpid(pid as libc::pid_t, &mut status, libc::WNOHANG) };

        assert_eq!(result, -1);
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD),
        );
    }

    #[test]
    fn changed_limits_reject_authorization() {
        let mut managed = spawn();
        let pid = managed.pid().unwrap();
        std::fs::write(Path::new(GROUP).join("pids.max"), "7").unwrap();
        assert_eq!(
            managed.verify_membership().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        verify_clean(managed.finish().unwrap(), pid);
    }

    #[test]
    fn managed_expired_deadline_retains_ownership() {
        let mut managed = spawn();
        let pid = managed.pid().unwrap();

        let error = managed
            .finish_until(Deadline::new(Duration::ZERO).unwrap())
            .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(managed.pid().unwrap(), pid);
        assert!(managed.poll().unwrap().is_none());

        managed.verify_membership().unwrap();

        let usage = managed.finish_until(deadline()).unwrap();
        verify_clean(usage, pid);

        println!("MANAGED_TIMEOUT_RECOVERY_OK");
    }

    #[test]
    fn managed_slot_exclusive_until_cleanup() {
        let mut managed = spawn();
        let pid = managed.pid().unwrap();

        let error = managed
            .finish_until(Deadline::new(Duration::ZERO).unwrap())
            .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::TimedOut);

        assert_eq!(
            Group::create(Slot::Diagnostic, Limits::graphics(),)
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists,
        );

        let usage = managed.finish_until(deadline()).unwrap();
        verify_clean(usage, pid);

        let mut replacement = spawn();
        let replacement_pid = replacement.pid().unwrap();

        let usage = replacement.finish_until(deadline()).unwrap();
        verify_clean(usage, replacement_pid);

        println!("MANAGED_SLOT_REUSE_OK");
    }

    #[test]
    fn managed_explicit_cleanup() {
        let mut managed = spawn();
        let pid = managed.pid().unwrap();

        assert!(managed.usage().unwrap().populated);

        let usage = managed.finish_until(deadline()).unwrap();
        verify_clean(usage, pid);

        assert!(managed.child.is_none());
        assert!(managed.group.is_none());

        println!("MANAGED_EXPLICIT_CLEANUP_OK");
    }

    #[test]
    fn managed_failed_spawn_releases_slot() {
        let result = ManagedChild::spawn_trusted(
            Slot::Diagnostic,
            Limits::graphics(),
            Command::new("/repados-nonexistent-diagnostic"),
        );

        assert!(result.is_err());
        assert!(!Path::new(GROUP).exists());

        let mut managed = spawn();
        let pid = managed.pid().unwrap();

        let usage = managed.finish_until(deadline()).unwrap();
        verify_clean(usage, pid);

        println!("MANAGED_FAILED_SPAWN_RECOVERY_OK");
    }
}
