#![deny(unsafe_op_in_unsafe_fn)]

use repados_security::{Capability, Identity, ResourceLimits, SecurityPolicy};
use std::io;

#[cfg(target_os = "linux")]
mod linux;

#[derive(Debug, Clone)]
pub struct SandboxPlan {
    policy: SecurityPolicy,
    granted: Vec<Capability>,
}

impl SandboxPlan {
    pub fn new(app_id: &str, executable: &str, requested: &[Capability]) -> io::Result<Self> {
        let policy = SecurityPolicy::for_application(app_id)?;

        policy.verify_executable_path(executable)?;
        policy.authorize(requested)?;

        let mut granted = Vec::new();

        for capability in requested {
            if !granted.contains(capability) {
                granted.push(*capability);
            }
        }

        Ok(Self { policy, granted })
    }

    pub fn app_id(&self) -> &str {
        self.policy.app_id()
    }

    pub fn executable(&self) -> &str {
        self.policy.executable()
    }

    pub fn identity(&self) -> Identity {
        self.policy.identity()
    }

    pub fn limits(&self) -> ResourceLimits {
        self.policy.limits()
    }

    pub fn allows(&self, capability: Capability) -> bool {
        self.granted.contains(&capability)
    }

    /// Physical cgroup ceiling, separate from RLIMIT_AS and surface permits.
    pub fn graphics_limits(&self) -> io::Result<resources::Limits> {
        self.limits().validate()?;
        let authorized = match self.app_id() {
            "org.repados.system" => true,
            #[cfg(feature = "guest-diagnostics")]
            "org.repados.diagnostic-peer" => true,
            _ => false,
        };

        if !authorized || !self.allows(Capability::Display) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        resources::Limits::new(64, None, self.limits().processes.min(8) as u32)
    }

    pub fn granted(&self) -> &[Capability] {
        &self.granted
    }
}

pub const fn backend_available() -> bool {
    cfg!(target_os = "linux")
}

/// Applies irreversible identity and resource restrictions.
///
/// # Safety
///
/// Call only inside a dedicated, single-threaded Linux child
/// process. Never call inside the supervisor or launcher.
/// On failure, the child must terminate immediately.
/// This is not a complete application sandbox.
#[cfg(target_os = "linux")]
pub unsafe fn restrict_child(plan: &SandboxPlan) -> io::Result<()> {
    linux::restrict_child(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "org.repados.system";
    const EXE: &str = "/usr/bin/repados-system";

    #[test]
    fn graphics_requires_display() {
        let denied = SandboxPlan::new(ID, EXE, &[]).unwrap();
        assert_eq!(
            denied.graphics_limits().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        let allowed = SandboxPlan::new(ID, EXE, &[Capability::Display]).unwrap();
        assert_eq!(
            allowed.graphics_limits().unwrap(),
            resources::Limits::graphics()
        );
    }

    #[test]
    fn valid_plan() {
        let plan = SandboxPlan::new(
            ID,
            EXE,
            &[
                Capability::Display,
                Capability::Input,
                Capability::Telemetry,
            ],
        )
        .unwrap();

        assert_eq!(plan.app_id(), ID);
        assert_eq!(plan.executable(), EXE);
        assert_eq!(plan.identity().uid(), 20001);
        assert_eq!(plan.identity().gid(), 20001);
        assert_eq!(plan.granted().len(), 3);
    }

    #[test]
    fn unknown_application_denied() {
        assert!(SandboxPlan::new("org.repados.unknown", EXE, &[]).is_err());
    }

    #[test]
    fn wrong_executable_denied() {
        assert!(SandboxPlan::new(ID, "/bin/sh", &[]).is_err());
    }

    #[test]
    fn unrequested_capabilities_denied() {
        let plan = SandboxPlan::new(ID, EXE, &[Capability::Display]).unwrap();

        assert!(plan.allows(Capability::Display));
        assert!(!plan.allows(Capability::Input));
        assert!(!plan.allows(Capability::Telemetry));
    }

    #[test]
    fn dangerous_capabilities_denied() {
        for capability in [
            Capability::Network,
            Capability::Audio,
            Capability::Hardware,
            Capability::InternalStorage,
            Capability::ChargingWrite,
        ] {
            assert!(SandboxPlan::new(ID, EXE, &[capability]).is_err());
        }
    }

    #[test]
    fn input_requires_display() {
        assert!(SandboxPlan::new(ID, EXE, &[Capability::Input]).is_err());
    }

    #[test]
    fn duplicate_grants_normalized() {
        let plan = SandboxPlan::new(ID, EXE, &[Capability::Display, Capability::Display]).unwrap();

        assert_eq!(plan.granted().len(), 1);
    }

    #[test]
    fn empty_grants_are_restricted() {
        let plan = SandboxPlan::new(ID, EXE, &[]).unwrap();

        assert!(plan.granted().is_empty());
        assert!(!plan.allows(Capability::Display));
    }

    #[test]
    fn resource_limits_match_policy() {
        let plan = SandboxPlan::new(ID, EXE, &[]).unwrap();
        let limits = plan.limits();

        assert_eq!(limits.address_space_bytes, 256 * 1024 * 1024);
        assert_eq!(limits.surface_bytes, 12 * 1024 * 1024);
        assert_eq!(limits.open_files, 32);
        assert_eq!(limits.processes, 8);
        assert_eq!(limits.cpu_seconds, 120);
        assert_eq!(limits.core_dump_bytes, 0);
        assert!(limits.validate().is_ok());
    }

    #[test]
    fn backend_matches_platform() {
        assert_eq!(backend_available(), cfg!(target_os = "linux"));
    }
}

#[cfg(target_os = "linux")]
mod isolation;

#[cfg(target_os = "linux")]
pub use isolation::isolate_child;

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
mod seccomp;

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub use seccomp::install_runtime_filter;

/// Enters the experimental System graphics sandbox.
///
/// This terminates the dedicated diagnostic process
/// if any isolation operation fails.
/// Not a production application launcher.
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub fn enter_system_diagnostic() {
    let result = (|| -> std::io::Result<()> {
        let plan = SandboxPlan::new(
            "org.repados.system",
            "/usr/bin/repados-system",
            &[
                Capability::Display,
                Capability::Input,
                Capability::Telemetry,
            ],
        )?;

        unsafe {
            isolate_child(&plan)?;
            install_runtime_filter()?;
        }

        Ok(())
    })();

    if result.is_err() {
        unsafe { libc::_exit(125) }
    }
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub use seccomp::install_graphics_filter;

#[cfg(target_os = "linux")]
mod child_guard;

#[cfg(target_os = "linux")]
pub use child_guard::ChildGuard;

mod deadline;
pub use deadline::Deadline;
pub mod resources;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod supervisor;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod cleanup_worker;

/// Experimental supervision of fixed, trusted RAM guest helpers only.
#[cfg(all(target_os = "linux", feature = "guest-diagnostics"))]
pub mod diagnostic {
    pub use crate::cleanup_worker::{CleanupTicket, CleanupWorker};
    pub use crate::supervisor::ManagedChild;
}
