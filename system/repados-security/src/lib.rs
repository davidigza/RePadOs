#![forbid(unsafe_code)]

use std::io;

pub const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Display,
    Input,
    Telemetry,
    Audio,
    Network,
    Hardware,
    InternalStorage,
    ChargingWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    uid: u32,
    gid: u32,
}

impl Identity {
    pub fn new(uid: u32, gid: u32) -> io::Result<Self> {
        if !(20000..=29999).contains(&uid) || !(20000..=29999).contains(&gid) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        Ok(Self { uid, gid })
    }

    pub fn uid(self) -> u32 {
        self.uid
    }

    pub fn gid(self) -> u32 {
        self.gid
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimits {
    pub address_space_bytes: u64,
    pub surface_bytes: u64,
    pub open_files: u64,
    pub processes: u64,
    pub cpu_seconds: u64,
    pub core_dump_bytes: u64,
}

impl ResourceLimits {
    pub fn validate(&self) -> io::Result<()> {
        if !(64 * MIB..=512 * MIB).contains(&self.address_space_bytes)
            || !(4..=12 * MIB).contains(&self.surface_bytes)
            || !self.surface_bytes.is_multiple_of(4)
            || self.surface_bytes > self.address_space_bytes
            || !(3..=64).contains(&self.open_files)
            || !(1..=16).contains(&self.processes)
            || !(1..=300).contains(&self.cpu_seconds)
            || self.core_dump_bytes != 0
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }

        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityPolicy {
    app_id: &'static str,
    executable: &'static str,
    identity: Identity,
    limits: ResourceLimits,
}

impl SecurityPolicy {
    pub fn for_application(app_id: &str) -> io::Result<Self> {
        match app_id {
            "org.repados.system" => Ok(Self {
                app_id: "org.repados.system",
                executable: "/usr/bin/repados-system",
                identity: Identity::new(20001, 20001)?,
                limits: ResourceLimits {
                    address_space_bytes: 256 * MIB,
                    surface_bytes: 12 * MIB,
                    open_files: 32,
                    processes: 8,
                    cpu_seconds: 120,
                    core_dump_bytes: 0,
                },
            }),
            #[cfg(feature = "guest-diagnostics")]
            "org.repados.diagnostic-peer" => Ok(Self {
                app_id: "org.repados.diagnostic-peer",
                executable: "/usr/bin/repados-diagnostic-peer",
                identity: Identity::new(20002, 20002)?,
                limits: ResourceLimits {
                    address_space_bytes: 256 * MIB,
                    surface_bytes: 12 * MIB,
                    open_files: 32,
                    processes: 8,
                    cpu_seconds: 120,
                    core_dump_bytes: 0,
                },
            }),
            _ => Err(io::ErrorKind::PermissionDenied.into()),
        }
    }

    pub fn app_id(&self) -> &str {
        self.app_id
    }

    pub fn executable(&self) -> &str {
        self.executable
    }

    pub fn identity(&self) -> Identity {
        self.identity
    }

    pub fn limits(&self) -> ResourceLimits {
        self.limits
    }

    pub fn allows(&self, capability: Capability) -> bool {
        #[cfg(feature = "guest-diagnostics")]
        if self.app_id == "org.repados.diagnostic-peer" {
            return capability == Capability::Display;
        }

        matches!(
            capability,
            Capability::Display | Capability::Input | Capability::Telemetry
        )
    }

    pub fn authorize(&self, requested: &[Capability]) -> io::Result<()> {
        self.limits.validate()?;

        if requested.iter().any(|c| !self.allows(*c)) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        if requested.contains(&Capability::Input) && !requested.contains(&Capability::Display) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        Ok(())
    }

    pub fn verify_executable_path(&self, path: &str) -> io::Result<()> {
        if path != self.executable {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> SecurityPolicy {
        SecurityPolicy::for_application("org.repados.system").unwrap()
    }

    #[test]
    fn known_application() {
        assert_eq!(policy().app_id(), "org.repados.system");
    }

    #[test]
    fn unknown_application_denied() {
        assert!(SecurityPolicy::for_application("org.repados.unknown").is_err());
    }

    #[test]
    fn root_identity_denied() {
        assert!(Identity::new(0, 0).is_err());
        assert!(Identity::new(20001, 0).is_err());
        assert!(Identity::new(0, 20001).is_err());
    }

    #[test]
    fn reserved_identity_required() {
        assert!(Identity::new(501, 20).is_err());
        assert!(Identity::new(30000, 30000).is_err());
    }

    #[test]
    fn system_identity_valid() {
        assert_eq!(policy().identity().uid(), 20001);
        assert_eq!(policy().identity().gid(), 20001);
    }

    #[test]
    fn permitted_capabilities() {
        assert!(
            policy()
                .authorize(&[
                    Capability::Display,
                    Capability::Input,
                    Capability::Telemetry,
                ])
                .is_ok()
        );
    }

    #[test]
    fn dangerous_capabilities_denied() {
        for capability in [
            Capability::Audio,
            Capability::Network,
            Capability::Hardware,
            Capability::InternalStorage,
            Capability::ChargingWrite,
        ] {
            assert!(!policy().allows(capability));
            assert!(policy().authorize(&[capability]).is_err());
        }
    }

    #[test]
    fn input_requires_display() {
        assert!(policy().authorize(&[Capability::Input]).is_err());
    }

    #[test]
    fn default_limits_valid() {
        assert!(policy().limits().validate().is_ok());
    }

    #[test]
    fn excessive_memory_denied() {
        let mut limits = policy().limits();
        limits.address_space_bytes = 1024 * MIB;
        assert!(limits.validate().is_err());
    }

    #[test]
    fn excessive_surface_denied() {
        let mut limits = policy().limits();
        limits.surface_bytes = 13 * MIB;
        assert!(limits.validate().is_err());
    }

    #[test]
    fn excessive_descriptors_denied() {
        let mut limits = policy().limits();
        limits.open_files = 1024;
        assert!(limits.validate().is_err());
    }

    #[test]
    fn excessive_processes_denied() {
        let mut limits = policy().limits();
        limits.processes = 100;
        assert!(limits.validate().is_err());
    }

    #[test]
    fn invalid_cpu_budget_denied() {
        let mut limits = policy().limits();
        limits.cpu_seconds = 0;
        assert!(limits.validate().is_err());
    }

    #[test]
    fn core_dumps_denied() {
        let mut limits = policy().limits();
        limits.core_dump_bytes = MIB;
        assert!(limits.validate().is_err());
    }

    #[test]
    fn executable_path_validation() {
        let p = policy();

        assert!(p.verify_executable_path("/usr/bin/repados-system").is_ok());

        for path in [
            "/bin/sh",
            "/tmp/repados-system",
            "/usr/bin/repados-other",
            "/usr/bin/../bin/repados-system",
        ] {
            assert!(p.verify_executable_path(path).is_err());
        }
    }
}

#[cfg(test)]
mod diagnostic_identity_tests {
    use super::*;

    const PEER: &str = "org.repados.diagnostic-peer";

    #[cfg(not(feature = "guest-diagnostics"))]
    #[test]
    fn diagnostic_identity_denied_by_default() {
        assert_eq!(
            SecurityPolicy::for_application(PEER).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[cfg(feature = "guest-diagnostics")]
    #[test]
    fn diagnostic_identity_is_independent() {
        let system = SecurityPolicy::for_application("org.repados.system").unwrap();
        let peer = SecurityPolicy::for_application(PEER).unwrap();

        assert_eq!(peer.identity().uid(), 20002);
        assert_eq!(peer.identity().gid(), 20002);
        assert_ne!(system.identity(), peer.identity());
        assert_ne!(system.executable(), peer.executable());
        assert!(peer.limits().validate().is_ok());
    }

    #[cfg(feature = "guest-diagnostics")]
    #[test]
    fn diagnostic_identity_is_display_only() {
        let peer = SecurityPolicy::for_application(PEER).unwrap();

        assert!(peer.authorize(&[Capability::Display]).is_ok());

        for capability in [
            Capability::Input,
            Capability::Telemetry,
            Capability::Audio,
            Capability::Network,
            Capability::Hardware,
            Capability::InternalStorage,
            Capability::ChargingWrite,
        ] {
            assert!(peer.authorize(&[capability]).is_err());
            assert!(peer.authorize(&[Capability::Display, capability]).is_err());
        }
    }

    #[cfg(feature = "guest-diagnostics")]
    #[test]
    fn diagnostic_executable_paths_cannot_be_swapped() {
        let system = SecurityPolicy::for_application("org.repados.system").unwrap();
        let peer = SecurityPolicy::for_application(PEER).unwrap();

        assert!(peer.verify_executable_path(peer.executable()).is_ok());
        assert!(peer.verify_executable_path(system.executable()).is_err());
        assert!(system.verify_executable_path(peer.executable()).is_err());
    }

    #[cfg(feature = "guest-diagnostics")]
    #[test]
    fn diagnostic_feature_does_not_authorize_unknown_apps() {
        assert!(SecurityPolicy::for_application("org.repados.unknown").is_err());
    }
}
