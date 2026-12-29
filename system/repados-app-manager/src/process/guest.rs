//! Registry lifecycle for a single externally supervised diskless guest fixture.
//! No executable or command crosses the manager interface.
use super::{AppId, AppState, ProcessManager};
use crate::Capability;
use std::io;

#[must_use]
pub struct GuestSession<'a, T> {
    manager: &'a mut ProcessManager,
    id: AppId,
    owner: T,
}

impl ProcessManager {
    pub fn begin_display(&mut self, id: &AppId) -> io::Result<GuestSession<'_, ()>> {
        if self.active.is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let app = self.registry.get(id).ok_or(io::ErrorKind::NotFound)?;
        if !app.manifest().capabilities().contains(&Capability::Display) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.registry.transition(id, AppState::Starting)?;
        Ok(GuestSession {
            manager: self,
            id: id.clone(),
            owner: (),
        })
    }
}

impl<'a> GuestSession<'a, ()> {
    pub fn attach<T>(self, spawned: io::Result<T>) -> io::Result<GuestSession<'a, T>> {
        match spawned {
            Ok(owner) => Ok(GuestSession {
                manager: self.manager,
                id: self.id,
                owner,
            }),
            Err(error) => {
                self.manager
                    .registry
                    .transition(&self.id, AppState::Failed)?;
                Err(error)
            }
        }
    }
}

impl<'a, T> GuestSession<'a, T> {
    pub fn owner(&mut self) -> &mut T {
        &mut self.owner
    }

    pub fn authorized(&mut self) -> io::Result<()> {
        self.manager
            .registry
            .transition(&self.id, AppState::Running)
    }

    /// Keep ownership if a full queue refuses the handoff.
    pub fn defer<U>(
        self,
        submit: impl FnOnce(T) -> Result<U, (io::Error, T)>,
    ) -> Result<PendingCleanup<'a, U>, (io::Error, Self)> {
        if self.manager.registry.get(&self.id).unwrap().state() != AppState::Stopping
            && let Err(error) = self
                .manager
                .registry
                .transition(&self.id, AppState::Stopping)
        {
            return Err((error, self));
        }
        match submit(self.owner) {
            Ok(ticket) => Ok(PendingCleanup {
                manager: self.manager,
                id: self.id,
                ticket,
            }),
            Err((error, owner)) => Err((error, Self { owner, ..self })),
        }
    }
}

#[must_use]
pub struct PendingCleanup<'a, T> {
    manager: &'a mut ProcessManager,
    id: AppId,
    ticket: T,
}

impl<T> PendingCleanup<'_, T> {
    /// Pending and failed polls leave the slot in Stopping.
    pub fn poll<U>(
        &mut self,
        success: bool,
        poll: impl FnOnce(&T) -> io::Result<Option<U>>,
    ) -> io::Result<Option<U>> {
        let Some(usage) = poll(&self.ticket)? else {
            return Ok(None);
        };
        let next = if success {
            AppState::Stopped
        } else {
            AppState::Failed
        };
        self.manager.registry.transition(&self.id, next)?;
        Ok(Some(usage))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Manifest, Registry};
    fn setup() -> (ProcessManager, AppId) {
        let manifest = Manifest::parse(include_str!(
            "../../../../apps/manifests/org.repados.system.app"
        ))
        .unwrap();
        let id = manifest.id().clone();
        let mut registry = Registry::new();
        registry.register(manifest).unwrap();
        (ProcessManager::new(registry), id)
    }

    #[test]
    fn retained_owner_and_retry() {
        let (mut manager, id) = setup();
        let mut session = manager.begin_display(&id).unwrap().attach(Ok(42)).unwrap();
        session.authorized().unwrap();
        let (error, mut session) = session
            .defer::<u32>(|owner| Err((io::ErrorKind::WouldBlock.into(), owner)))
            .err()
            .unwrap();
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(*session.owner(), 42);
        let mut cleanup = session.defer(Ok).ok().unwrap();
        assert_eq!(cleanup.poll::<u32>(true, |_| Ok(None)).unwrap(), None);
        assert!(
            cleanup
                .poll::<u32>(true, |_| Err(io::ErrorKind::TimedOut.into()))
                .is_err()
        );
        assert_eq!(
            cleanup.manager.registry.get(&id).unwrap().state(),
            AppState::Stopping
        );
        assert_eq!(cleanup.poll(true, |v| Ok(Some(*v))).unwrap(), Some(42));
        assert_eq!(
            manager.registry.get(&id).unwrap().state(),
            AppState::Stopped
        );
    }

    #[test]
    fn failed_spawn_and_crash_allow_restart() {
        let (mut manager, id) = setup();
        assert!(
            manager
                .begin_display(&id)
                .unwrap()
                .attach::<u32>(Err(io::ErrorKind::NotFound.into()))
                .is_err()
        );
        assert_eq!(manager.registry.get(&id).unwrap().state(), AppState::Failed);
        let session = manager.begin_display(&id).unwrap().attach(Ok(7)).unwrap();
        let mut cleanup = session.defer(Ok).ok().unwrap();
        cleanup.poll(false, |_| Ok(Some(()))).unwrap();
        assert_eq!(manager.registry.get(&id).unwrap().state(), AppState::Failed);
        assert_eq!(
            manager.launch(&id).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
}
