//! Deferred cleanup for trusted supervised processes.
//! Internal diagnostic infrastructure.

use crate::Deadline;
use crate::resources::Usage;
use crate::supervisor::ManagedChild;

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::thread;
use std::time::Duration;

type Failure = Arc<Mutex<Option<(u64, io::ErrorKind)>>>;

#[must_use]
pub struct CleanupTicket {
    receiver: Receiver<Usage>,
    failure: Failure,
}

impl CleanupTicket {
    /// Last unsuccessful attempt, meaningful while poll reports pending.
    pub fn last_failure(&self) -> Option<(u64, io::ErrorKind)> {
        *self.failure.lock().unwrap()
    }

    pub fn poll(&self) -> io::Result<Option<Usage>> {
        match self.receiver.try_recv() {
            Ok(usage) => Ok(Some(usage)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }
}

struct CleanupJob {
    ready: Instant,
    pid: u32,
    failure: Failure,
    child: ManagedChild,
    completion: SyncSender<Usage>,
}

#[must_use]
pub struct CleanupWorker {
    sender: Mutex<Option<SyncSender<CleanupJob>>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl CleanupWorker {
    pub fn new() -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<CleanupJob>(1);

        let handle = thread::Builder::new()
            .name("repados-cleanup".into())
            .spawn(move || Self::run(receiver))?;
        Ok(Self {
            sender: Mutex::new(Some(sender)),
            handle: Some(handle),
        })
    }

    /// Linearize admission and close. A racing submit either transfers the
    /// entire job before close or returns the original owner.
    pub fn close(&self) {
        self.sender.lock().unwrap().take();
    }

    /// On timeout the caller retains this worker and can retry shutdown.
    /// Pending jobs remain owned and continue retrying even without tickets.
    pub fn shutdown(&mut self, deadline: Deadline) -> io::Result<()> {
        self.close();
        if let Some(handle) = &self.handle {
            while !handle.is_finished() {
                thread::sleep(deadline.remaining()?.min(Duration::from_millis(2)));
            }
            self.handle
                .take()
                .unwrap()
                .join()
                .map_err(|_| io::Error::other("cleanup worker panicked"))?;
        }
        Ok(())
    }

    fn run(receiver: Receiver<CleanupJob>) {
        // At most one active job per exclusive resource slot.
        let mut active = VecDeque::<CleanupJob>::with_capacity(3);
        let mut closed = false;
        loop {
            active.make_contiguous().sort_by_key(|job| job.ready);
            let Some(mut job) = active.pop_front() else {
                if closed {
                    return;
                }
                match receiver.recv() {
                    Ok(next) => active.push_back(next),
                    Err(_) => return,
                }
                continue;
            };
            let delay = job.ready.saturating_duration_since(Instant::now());
            if !delay.is_zero() {
                if !closed && active.len() < 2 {
                    match receiver.recv_timeout(delay) {
                        Ok(next) => active.push_front(next),
                        Err(mpsc::RecvTimeoutError::Disconnected) => closed = true,
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                    }
                } else {
                    thread::sleep(delay);
                }
                active.push_back(job);
                continue;
            }
            match Deadline::new(Duration::from_millis(25)).and_then(|d| job.child.finish_until(d)) {
                Ok(usage) => {
                    let _ = job.completion.send(usage);
                }
                Err(error) => {
                    let attempts = {
                        let mut state = job.failure.lock().unwrap();
                        let count = state.map_or(1, |(n, _)| n.saturating_add(1));
                        *state = Some((count, error.kind()));
                        count
                    };
                    if attempts == 1 || attempts.is_multiple_of(60) {
                        eprintln!(
                            "cleanup quarantined pid={} attempts={attempts}: {error}",
                            job.pid
                        );
                    }
                    job.ready = Instant::now() + Duration::from_millis(100);
                    active.push_back(job);
                }
            }
            if active.len() < 3
                && let Ok(next) = receiver.try_recv()
            {
                active.push_front(next);
            }
        }
    }

    /// On failure the caller retains ownership.
    pub fn submit(&self, child: ManagedChild) -> Result<CleanupTicket, (io::Error, ManagedChild)> {
        // A completed owner cannot make further progress. Partial cleanup
        // still owns its group even when the direct child has been reaped.
        if !child.cleanup_pending() {
            return Err((io::ErrorKind::InvalidInput.into(), child));
        }
        let (completion, receiver) = mpsc::sync_channel(1);

        let failure = Arc::new(Mutex::new(None));
        let job = CleanupJob {
            ready: Instant::now(),
            pid: child.pid().unwrap_or_default(),
            failure: failure.clone(),
            child,
            completion,
        };

        let Ok(sender) = self.sender.try_lock() else {
            return Err((io::ErrorKind::WouldBlock.into(), job.child));
        };
        let Some(sender) = sender.as_ref() else {
            return Err((io::ErrorKind::BrokenPipe.into(), job.child));
        };
        match sender.try_send(job) {
            Ok(()) => Ok(CleanupTicket { receiver, failure }),

            Err(TrySendError::Full(job)) => Err((io::ErrorKind::WouldBlock.into(), job.child)),

            Err(TrySendError::Disconnected(job)) => {
                Err((io::ErrorKind::BrokenPipe.into(), job.child))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{Limits, Slot};
    use std::path::Path;
    use std::process::{Command, Stdio};

    fn spawn(slot: Slot) -> ManagedChild {
        let mut command = Command::new("/bin/sleep");

        command
            .arg("30")
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let child = ManagedChild::spawn_trusted(slot, Limits::graphics(), command).unwrap();

        child.verify_membership().unwrap();
        child
    }

    fn submit(worker: &CleanupWorker, child: ManagedChild) -> CleanupTicket {
        match worker.submit(child) {
            Ok(ticket) => ticket,
            Err((error, _child)) => {
                panic!("cleanup submission failed: {error}")
            }
        }
    }

    fn wait(ticket: &CleanupTicket) -> Usage {
        let deadline = Deadline::new(Duration::from_secs(5)).unwrap();

        loop {
            if let Some(usage) = ticket.poll().unwrap() {
                return usage;
            }

            thread::sleep(deadline.remaining().unwrap().min(Duration::from_millis(2)));
        }
    }

    fn verify_clean(usage: Usage, slot: Slot, pid: u32) {
        assert!(!usage.populated);
        assert_eq!(usage.tasks, 0);
        assert_eq!(usage.oom, 0);
        assert_eq!(usage.kills, 0);

        let path = Path::new("/sys/fs/cgroup").join(slot.name());

        assert!(!path.exists());

        let mut status = 0;
        let result = unsafe { libc::waitpid(pid as libc::pid_t, &mut status, libc::WNOHANG) };

        assert_eq!(result, -1);
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD),
        );
    }

    #[test]
    fn deferred_cleanup_reaps_process() {
        let worker = CleanupWorker::new().unwrap();
        let child = spawn(Slot::Diagnostic);
        let pid = child.pid().unwrap();

        let ticket = submit(&worker, child);
        let usage = wait(&ticket);

        verify_clean(usage, Slot::Diagnostic, pid);

        println!("DEFERRED_CLEANUP_OK");
    }

    #[test]
    fn deferred_cleanup_preserves_healthy_peer() {
        let worker = CleanupWorker::new().unwrap();

        let mut peer = spawn(Slot::Peer);
        let child = spawn(Slot::Diagnostic);
        let pid = child.pid().unwrap();

        let ticket = submit(&worker, child);
        let usage = wait(&ticket);

        verify_clean(usage, Slot::Diagnostic, pid);

        assert!(peer.poll().unwrap().is_none());
        peer.verify_membership().unwrap();
        assert_eq!(peer.usage().unwrap().kills, 0);

        let peer_pid = peer.pid().unwrap();
        let ticket = submit(&worker, peer);
        let usage = wait(&ticket);

        verify_clean(usage, Slot::Peer, peer_pid);

        println!("DEFERRED_HEALTHY_PEER_OK");
    }

    #[test]
    fn deferred_cleanup_survives_ticket_drop() {
        let worker = CleanupWorker::new().unwrap();

        let child = spawn(Slot::Diagnostic);
        let pid = child.pid().unwrap();

        let ticket = submit(&worker, child);
        drop(ticket);

        let path = Path::new("/sys/fs/cgroup").join(Slot::Diagnostic.name());

        let deadline = Deadline::new(Duration::from_secs(5)).unwrap();

        while path.exists() {
            thread::sleep(deadline.remaining().unwrap().min(Duration::from_millis(2)));
        }

        let mut status = 0;
        let result = unsafe { libc::waitpid(pid as libc::pid_t, &mut status, libc::WNOHANG) };

        assert_eq!(result, -1);
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD),
        );

        println!("DEFERRED_TICKET_DROP_OK");
    }

    #[test]
    fn deferred_worker_reuses_clean_slot() {
        let worker = CleanupWorker::new().unwrap();

        for cycle in 0..8 {
            let child = spawn(Slot::Diagnostic);
            let pid = child.pid().unwrap();

            let ticket = submit(&worker, child);
            let usage = wait(&ticket);

            verify_clean(usage, Slot::Diagnostic, pid);

            println!("DEFERRED_REUSE_OK cycle={cycle}");
        }
    }

    #[test]
    fn rejects_completed_owner_without_retrying() {
        let mut worker = CleanupWorker::new().unwrap();
        let mut child = spawn(Slot::Diagnostic);
        let pid = child.pid().unwrap();
        verify_clean(child.finish().unwrap(), Slot::Diagnostic, pid);
        let (error, owner) = worker.submit(child).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(!owner.cleanup_pending());
        worker
            .shutdown(Deadline::new(Duration::from_secs(2)).unwrap())
            .unwrap();
    }

    #[test]
    fn saturation_and_disconnect_return_owner() {
        let (sender, receiver) = mpsc::sync_channel(1);
        let worker = CleanupWorker {
            sender: Mutex::new(Some(sender)),
            handle: None,
        };
        let first = spawn(Slot::Diagnostic);
        let pid = first.pid().unwrap();
        let ticket = submit(&worker, first);
        let peer = spawn(Slot::Peer);
        let peer_pid = peer.pid().unwrap();
        let (error, peer) = worker.submit(peer).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        peer.verify_membership().unwrap();
        assert!(ticket.poll().unwrap().is_none());
        let mut job = receiver.try_recv().unwrap();
        drop(receiver);
        let (error, mut peer) = worker.submit(peer).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(peer.pid().unwrap(), peer_pid);
        peer.verify_membership().unwrap();
        assert_eq!(
            job.child
                .finish_until(Deadline::new(Duration::ZERO).unwrap())
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        job.child.verify_membership().unwrap();
        job.completion.send(job.child.finish().unwrap()).unwrap();
        verify_clean(wait(&ticket), Slot::Diagnostic, pid);
        verify_clean(peer.finish().unwrap(), Slot::Peer, peer_pid);
    }

    #[test]
    fn quarantined_group_retries_without_starving_peer() {
        let fds = || std::fs::read_dir("/proc/self/fd").unwrap().count();
        let mut worker = CleanupWorker::new().unwrap();
        let baseline = fds();
        let mut healthy = spawn(Slot::System);
        let healthy_pid = healthy.pid().unwrap();
        let child = spawn(Slot::Diagnostic);
        let pid = child.pid().unwrap();
        let blocker = Path::new("/sys/fs/cgroup")
            .join(Slot::Diagnostic.name())
            .join("block");
        std::fs::create_dir(&blocker).unwrap();
        let ticket = submit(&worker, child);
        let deadline = Deadline::new(Duration::from_secs(3)).unwrap();
        while ticket.last_failure().is_none_or(|(n, _)| n < 3) {
            assert!(ticket.poll().unwrap().is_none());
            thread::sleep(deadline.remaining().unwrap().min(Duration::from_millis(2)));
        }
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
        assert_eq!(
            crate::resources::Group::create(Slot::Diagnostic, Limits::graphics())
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        let peer = spawn(Slot::Peer);
        let peer_pid = peer.pid().unwrap();
        verify_clean(wait(&submit(&worker, peer)), Slot::Peer, peer_pid);
        assert!(ticket.poll().unwrap().is_none());
        healthy.verify_membership().unwrap();
        assert!(healthy.poll().unwrap().is_none());
        assert_eq!(
            worker
                .shutdown(Deadline::new(Duration::from_millis(5)).unwrap())
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        assert!(blocker.exists());
        std::fs::remove_dir(blocker).unwrap();
        worker
            .shutdown(Deadline::new(Duration::from_secs(3)).unwrap())
            .unwrap();
        verify_clean(wait(&ticket), Slot::Diagnostic, pid);
        verify_clean(healthy.finish().unwrap(), Slot::System, healthy_pid);
        assert_eq!(baseline, fds());
    }

    #[test]
    fn concurrent_close_drains_or_returns_owner() {
        for _ in 0..8 {
            let mut worker = CleanupWorker::new().unwrap();
            let child = spawn(Slot::Diagnostic);
            let pid = child.pid().unwrap();
            let barrier = std::sync::Barrier::new(2);
            let result = thread::scope(|scope| {
                scope.spawn(|| {
                    barrier.wait();
                    worker.close();
                });
                barrier.wait();
                worker.submit(child)
            });
            match result {
                Ok(ticket) => verify_clean(wait(&ticket), Slot::Diagnostic, pid),
                Err((error, mut child)) => {
                    assert!(matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::BrokenPipe
                    ));
                    child.verify_membership().unwrap();
                    verify_clean(child.finish().unwrap(), Slot::Diagnostic, pid);
                }
            }
            worker
                .shutdown(Deadline::new(Duration::from_secs(2)).unwrap())
                .unwrap();
            worker
                .shutdown(Deadline::new(Duration::ZERO).unwrap())
                .unwrap();
        }
    }

    #[test]
    fn shutdown_reaps_adopted_tree_without_ticket() {
        let mut worker = CleanupWorker::new().unwrap();
        let mut healthy = spawn(Slot::Peer);
        let healthy_pid = healthy.pid().unwrap();
        // SAFETY: serialized diskless guest test, restore the previous flag.
        let mut previous: libc::c_int = 0;
        assert_eq!(
            unsafe { libc::prctl(libc::PR_GET_CHILD_SUBREAPER, &mut previous, 0, 0, 0) },
            0
        );
        assert_eq!(
            unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) },
            0
        );
        let mut command = Command::new("/bin/sleep");
        command.arg("--diagnostic-tree");
        let tree = ManagedChild::spawn_tree(Slot::Diagnostic, Limits::graphics(), command).unwrap();
        let parent = tree.pid().unwrap();
        let deadline = Deadline::new(Duration::from_secs(3)).unwrap();
        let path = Path::new("/sys/fs/cgroup").join(Slot::Diagnostic.name());
        let pids = loop {
            let ids = std::fs::read_to_string(path.join("cgroup.procs"))
                .unwrap()
                .split_whitespace()
                .map(|x| x.parse::<u32>().unwrap())
                .collect::<Vec<_>>();
            if ids.len() == 3 {
                break ids;
            }
            thread::sleep(deadline.remaining().unwrap().min(Duration::from_millis(2)));
        };
        assert!(pids.contains(&parent));
        drop(submit(&worker, tree));
        worker.shutdown(deadline).unwrap();
        assert!(!path.exists());
        for pid in pids {
            assert!(!Path::new(&format!("/proc/{pid}")).exists());
        }
        assert_eq!(
            unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, previous, 0, 0, 0) },
            0
        );
        healthy.verify_membership().unwrap();
        verify_clean(healthy.finish().unwrap(), Slot::Peer, healthy_pid);
    }
}
