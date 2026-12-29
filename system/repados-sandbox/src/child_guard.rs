use std::io;
use std::ops::{Deref, DerefMut};
use std::process::Child;

/// Owns a dedicated child process.
///
/// Terminates and reaps a running child when dropped.
/// Also operates during ordinary Rust panic unwinding.
///
/// This does not guarantee cleanup after SIGKILL,
/// process abort, or supervisor termination.
#[must_use]
pub struct ChildGuard {
    child: Child,
}

impl ChildGuard {
    pub fn new(child: Child) -> Self {
        Self { child }
    }

    /// Terminate and poll for exit using a monotonic deadline.
    /// On timeout, the caller retains ownership of the child.
    pub fn terminate_and_reap_until(&mut self, deadline: crate::Deadline) -> io::Result<()> {
        drop(self.child.stdin.take());

        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return Ok(()),
                Ok(None) => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                    deadline.check()?;
                }
                Err(e) => return Err(e),
            }
        }

        deadline.check()?;

        if let Err(error) = self.child.kill() {
            if let Ok(Some(_)) = self.child.try_wait() {
                return Ok(());
            }
            return Err(error);
        }

        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return Ok(()),
                Ok(None) => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }

            std::thread::sleep(
                deadline
                    .remaining()?
                    .min(std::time::Duration::from_millis(2)),
            );
        }
    }

    pub fn terminate_and_reap(&mut self) -> io::Result<()> {
        // Release the authorization channel first.
        drop(self.child.stdin.take());

        match self.child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }

        if let Err(error) = self.child.kill() {
            // The child may have exited concurrently.
            if let Ok(Some(_)) = self.child.try_wait() {
                return Ok(());
            }

            return Err(error);
        }

        loop {
            match self.child.wait() {
                Ok(_) => return Ok(()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                    continue;
                }
                Err(error) => return Err(error),
            }
        }
    }
}

impl Deref for ChildGuard {
    type Target = Child;

    fn deref(&self) -> &Self::Target {
        &self.child
    }
}

impl DerefMut for ChildGuard {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.child
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        // Never panic from a destructor.
        let _ = self.terminate_and_reap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn sleeping_child() -> Child {
        Command::new("/bin/sleep")
            .arg("30")
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn reaps_running_child() {
        let mut guard = ChildGuard::new(sleeping_child());

        assert!(guard.try_wait().unwrap().is_none());

        guard.terminate_and_reap().unwrap();

        assert!(guard.try_wait().unwrap().is_some());
    }

    #[test]
    fn cleanup_is_idempotent() {
        let mut guard = ChildGuard::new(sleeping_child());

        guard.terminate_and_reap().unwrap();
        guard.terminate_and_reap().unwrap();

        assert!(guard.try_wait().unwrap().is_some());
    }

    #[test]
    fn handles_already_exited_child() {
        let mut guard = ChildGuard::new(sleeping_child());

        guard.kill().unwrap();
        guard.wait().unwrap();

        guard.terminate_and_reap().unwrap();

        assert!(guard.try_wait().unwrap().is_some());
    }

    #[test]
    fn drop_reaps_child() {
        let guard = ChildGuard::new(sleeping_child());

        let pid = guard.id() as libc::pid_t;

        drop(guard);

        let mut status = 0;

        let result = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };

        assert_eq!(result, -1);

        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
    }

    #[test]
    fn panic_unwinding_reaps_child() {
        let guard = ChildGuard::new(sleeping_child());

        let pid = guard.id() as libc::pid_t;

        let result = std::panic::catch_unwind(move || {
            let _guard = guard;

            panic!("intentional diagnostic panic");
        });

        assert!(result.is_err());

        let mut status = 0;

        let result = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };

        assert_eq!(result, -1);

        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );

        println!("PANIC_UNWIND_CHILD_REAPED");
    }
}

#[cfg(test)]
mod bounded_cleanup_tests {
    use super::*;
    use crate::Deadline;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    fn child() -> ChildGuard {
        ChildGuard::new(
            Command::new("/bin/sleep")
                .arg("30")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    }

    #[test]
    fn bounded_cleanup_reaps_child() {
        let mut guard = child();

        guard
            .terminate_and_reap_until(Deadline::new(Duration::from_secs(2)).unwrap())
            .unwrap();

        assert!(guard.try_wait().unwrap().is_some());
    }

    #[test]
    fn bounded_cleanup_is_idempotent() {
        let mut guard = child();

        for _ in 0..2 {
            guard
                .terminate_and_reap_until(Deadline::new(Duration::from_secs(2)).unwrap())
                .unwrap();
        }

        assert!(guard.try_wait().unwrap().is_some());
    }

    #[test]
    fn expired_deadline_retains_child() {
        let mut guard = child();

        let error = guard
            .terminate_and_reap_until(Deadline::new(Duration::ZERO).unwrap())
            .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(guard.try_wait().unwrap().is_none());

        guard
            .terminate_and_reap_until(Deadline::new(Duration::from_secs(2)).unwrap())
            .unwrap();

        assert!(guard.try_wait().unwrap().is_some());
    }
}
