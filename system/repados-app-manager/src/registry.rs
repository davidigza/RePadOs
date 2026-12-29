use crate::{Capability, Manifest};
use repados_protocol::{AppId, AppState};
use repados_security::{Capability as SecurityCapability, SecurityPolicy};
use std::collections::BTreeMap;
use std::io;

pub const MAX_APPS: usize = 32;

#[derive(Debug, Clone)]
pub struct RegisteredApp {
    manifest: Manifest,
    state: AppState,
}

impl RegisteredApp {
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn state(&self) -> AppState {
        self.state
    }
}

#[derive(Default)]
pub struct Registry {
    apps: BTreeMap<String, RegisteredApp>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, manifest: Manifest) -> io::Result<()> {
        let id = manifest.id().as_str().to_owned();

        // Central security policy.
        // Manifests request capabilities; they cannot grant them.
        let policy = SecurityPolicy::for_application(&id)?;

        policy.verify_executable_path(manifest.executable())?;

        let requested: Vec<SecurityCapability> = manifest
            .capabilities()
            .iter()
            .map(|capability| match capability {
                Capability::Display => SecurityCapability::Display,
                Capability::Input => SecurityCapability::Input,
                Capability::Telemetry => SecurityCapability::Telemetry,
                Capability::Audio => SecurityCapability::Audio,
                Capability::Network => SecurityCapability::Network,
            })
            .collect();

        policy.authorize(&requested)?;

        if self.apps.contains_key(&id) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "application already registered",
            ));
        }

        if self.apps.len() >= MAX_APPS {
            return Err(io::Error::other("registry capacity exceeded"));
        }

        self.apps.insert(
            id,
            RegisteredApp {
                manifest,
                state: AppState::Registered,
            },
        );

        Ok(())
    }

    pub fn get(&self, id: &AppId) -> Option<&RegisteredApp> {
        self.apps.get(id.as_str())
    }

    pub fn list(&self) -> impl Iterator<Item = &RegisteredApp> {
        self.apps.values()
    }

    pub fn len(&self) -> usize {
        self.apps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }

    pub fn transition(&mut self, id: &AppId, next: AppState) -> io::Result<()> {
        let app = self
            .apps
            .get_mut(id.as_str())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "application not registered"))?;

        if !app.state.can_transition_to(next) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid lifecycle transition",
            ));
        }

        app.state = next;
        Ok(())
    }
}
