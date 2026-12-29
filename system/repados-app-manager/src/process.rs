use crate::Registry;
use repados_protocol::{AppId, AppState};
use std::io;
use std::process::Child;
#[cfg(test)]
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessExit {
    pub app_id: AppId,
    pub code: Option<i32>,
    pub success: bool,
    pub requested_stop: bool,
}

struct ActiveProcess {
    id: AppId,
    child: Child,
    stopping: bool,
}

pub struct ProcessManager {
    registry: Registry,
    active: Option<ActiveProcess>,
}

impl ProcessManager {
    pub fn new(registry: Registry) -> Self {
        Self {
            registry,
            active: None,
        }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    pub fn active_pid(&self) -> Option<u32> {
        self.active.as_ref().map(|p| p.child.id())
    }

    pub fn active_app(&self) -> Option<&AppId> {
        self.active.as_ref().map(|p| &p.id)
    }

    // Private launch primitive.
    // No public arbitrary-command execution interface.
    #[cfg(test)]
    fn launch_command(&mut self, id: &AppId, command: &mut Command) -> io::Result<u32> {
        if self.active.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "another application is active",
            ));
        }

        self.registry.transition(id, AppState::Starting)?;

        command
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                self.registry.transition(id, AppState::Failed)?;
                return Err(error);
            }
        };

        let pid = child.id();

        if let Err(error) = self.registry.transition(id, AppState::Running) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }

        self.active = Some(ActiveProcess {
            id: id.clone(),
            child,
            stopping: false,
        });

        Ok(pid)
    }

    // Production launching remains disabled until
    // executable verification and isolation are implemented.
    pub fn launch(&mut self, id: &AppId) -> io::Result<u32> {
        if self.registry.get(id).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "application not registered",
            ));
        }

        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "production launching is disabled",
        ))
    }

    pub fn poll(&mut self) -> io::Result<Option<ProcessExit>> {
        let Some(active) = self.active.as_mut() else {
            return Ok(None);
        };

        let Some(status) = active.child.try_wait()? else {
            return Ok(None);
        };

        let result = ProcessExit {
            app_id: active.id.clone(),
            code: status.code(),
            success: status.success(),
            requested_stop: active.stopping,
        };

        let next = if result.success || result.requested_stop {
            AppState::Stopped
        } else {
            AppState::Failed
        };

        self.registry.transition(&result.app_id, next)?;
        self.active = None;

        Ok(Some(result))
    }

    pub fn request_stop(&mut self, id: &AppId) -> io::Result<()> {
        let active = self
            .active
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no active application"))?;

        if &active.id != id {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "application is not active",
            ));
        }

        if active.stopping {
            return Ok(());
        }

        active.child.kill()?;

        self.registry.transition(id, AppState::Stopping)?;
        active.stopping = true;

        Ok(())
    }

    pub fn background(&mut self, id: &AppId) -> io::Result<()> {
        if self.active_app() != Some(id) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "application is not active",
            ));
        }

        self.registry.transition(id, AppState::Background)
    }

    pub fn foreground(&mut self, id: &AppId) -> io::Result<()> {
        if self.active_app() != Some(id) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "application is not active",
            ));
        }

        self.registry.transition(id, AppState::Running)
    }
}

impl Drop for ProcessManager {
    fn drop(&mut self) {
        if let Some(mut active) = self.active.take() {
            let _ = active.child.kill();
            let _ = active.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Manifest;
    use std::thread;
    use std::time::{Duration, Instant};

    const MANIFEST: &str = include_str!("../../../apps/manifests/org.repados.system.app");

    fn manager() -> (ProcessManager, AppId) {
        let mut registry = Registry::new();
        registry
            .register(Manifest::parse(MANIFEST).unwrap())
            .unwrap();

        let id = AppId::parse("org.repados.system").unwrap();

        (ProcessManager::new(registry), id)
    }

    fn wait_exit(manager: &mut ProcessManager) -> ProcessExit {
        let deadline = Instant::now() + Duration::from_secs(5);

        loop {
            if let Some(exit) = manager.poll().unwrap() {
                return exit;
            }

            assert!(Instant::now() < deadline, "process timeout");

            thread::sleep(Duration::from_millis(10));
        }
    }

    fn sleeper() -> Command {
        let mut command = Command::new("/bin/sleep");
        command.arg("30");
        command
    }

    #[test]
    fn production_launch_is_disabled() {
        let (mut manager, id) = manager();

        assert!(manager.launch(&id).is_err());
        assert!(manager.active_pid().is_none());

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Registered
        );
    }

    #[test]
    fn starts_independent_process() {
        let (mut manager, id) = manager();

        let pid = manager.launch_command(&id, &mut sleeper()).unwrap();

        assert!(pid > 0);
        assert_eq!(manager.active_pid(), Some(pid));

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Running
        );
    }

    #[test]
    fn rejects_duplicate_launch() {
        let (mut manager, id) = manager();

        let pid = manager.launch_command(&id, &mut sleeper()).unwrap();

        assert!(manager.launch_command(&id, &mut sleeper()).is_err());

        assert_eq!(manager.active_pid(), Some(pid));
    }

    #[test]
    fn normal_process_exit() {
        let (mut manager, id) = manager();

        manager
            .launch_command(&id, &mut Command::new("/usr/bin/true"))
            .unwrap();

        let result = wait_exit(&mut manager);

        assert!(result.success);
        assert_eq!(result.code, Some(0));
        assert!(manager.active_pid().is_none());

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Stopped
        );
    }

    #[test]
    fn failed_process_exit() {
        let (mut manager, id) = manager();

        manager
            .launch_command(&id, &mut Command::new("/usr/bin/false"))
            .unwrap();

        let result = wait_exit(&mut manager);

        assert!(!result.success);

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Failed
        );
    }

    #[test]
    fn failed_spawn_updates_state() {
        let (mut manager, id) = manager();

        let result = manager.launch_command(&id, &mut Command::new("/nonexistent/repados-test"));

        assert!(result.is_err());
        assert!(manager.active_pid().is_none());

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Failed
        );
    }

    #[test]
    fn stops_running_application() {
        let (mut manager, id) = manager();

        manager.launch_command(&id, &mut sleeper()).unwrap();

        manager.request_stop(&id).unwrap();

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Stopping
        );

        let result = wait_exit(&mut manager);

        assert!(result.requested_stop);
        assert!(manager.active_pid().is_none());

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Stopped
        );
    }

    #[test]
    fn background_foreground_roundtrip() {
        let (mut manager, id) = manager();

        let pid = manager.launch_command(&id, &mut sleeper()).unwrap();

        manager.background(&id).unwrap();

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Background
        );

        manager.foreground(&id).unwrap();

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Running
        );

        assert_eq!(manager.active_pid(), Some(pid));
    }

    #[test]
    fn rejects_unknown_application() {
        let (mut manager, _) = manager();

        let id = AppId::parse("org.repados.unknown").unwrap();

        assert!(manager.launch_command(&id, &mut sleeper()).is_err());

        assert!(manager.active_pid().is_none());
    }

    #[test]
    fn restart_after_stop() {
        let (mut manager, id) = manager();

        manager.launch_command(&id, &mut sleeper()).unwrap();
        manager.request_stop(&id).unwrap();
        wait_exit(&mut manager);

        manager.launch_command(&id, &mut sleeper()).unwrap();

        assert_eq!(
            manager.registry().get(&id).unwrap().state(),
            AppState::Running
        );
    }

    #[test]
    fn rejects_stop_without_active_process() {
        let (mut manager, id) = manager();

        assert!(manager.request_stop(&id).is_err());
    }

    #[test]
    fn idle_poll_returns_none() {
        let (mut manager, _) = manager();

        assert!(manager.poll().unwrap().is_none());
    }
}

#[cfg(feature = "guest-diagnostics")]
pub mod guest;
