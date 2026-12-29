use crate::SurfacePermit;
use repados_memory::MemoryBudget;
use repados_surface::SurfaceLayout;
use repados_surface_linux::{PeerIdentity, SealedSurface, receive_authenticated_surface};
use std::io;
use std::os::fd::BorrowedFd;

#[must_use]
pub struct BudgetedSurface {
    // Field order ensures the surface is dropped
    // before its accounting reservation.
    surface: SealedSurface,
    permit: SurfacePermit,
}

impl BudgetedSurface {
    pub fn create(
        budget: &MemoryBudget,
        app_id: &str,
        layout: SurfaceLayout,
        pixels: &[u8],
    ) -> io::Result<Self> {
        let permit = SurfacePermit::reserve(budget, app_id, layout)?;

        let surface = SealedSurface::create(layout, pixels)?;

        Ok(Self { surface, permit })
    }

    pub fn receive(
        budget: &MemoryBudget,
        app_id: &str,
        layout: SurfaceLayout,
        socket: BorrowedFd<'_>,
        expected: PeerIdentity,
    ) -> io::Result<Self> {
        let permit = SurfacePermit::reserve(budget, app_id, layout)?;

        Self::receive_with_permit(permit, socket, expected)
    }

    /// Receive an authenticated surface using an existing reservation.
    ///
    /// The permit is consumed exactly once. On reception failure,
    /// its reservation is automatically released.
    pub fn receive_with_permit(
        permit: SurfacePermit,
        socket: BorrowedFd<'_>,
        expected: PeerIdentity,
    ) -> io::Result<Self> {
        let layout = permit.layout();

        let surface = receive_authenticated_surface(socket, layout, expected)?;

        Ok(Self { surface, permit })
    }

    pub fn layout(&self) -> SurfaceLayout {
        self.permit.layout()
    }

    pub fn bytes(&self) -> u64 {
        self.permit.bytes()
    }

    pub fn app_id(&self) -> &str {
        self.permit.app_id()
    }

    pub fn verify(&self) -> io::Result<()> {
        self.surface.verify()
    }

    /// The logical reservation remains live for the complete visit.
    pub fn visit_pixels(
        &self,
        visit: impl FnMut(usize, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.surface.visit_pixels(visit)
    }

    pub fn read_pixels(&self) -> io::Result<Vec<u8>> {
        self.surface.read_pixels()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use repados_memory::MIB;

    const APP: &str = "org.repados.system";

    fn retina() -> SurfaceLayout {
        SurfaceLayout::new(1536, 2048).unwrap()
    }

    fn pixels() -> Vec<u8> {
        vec![255; retina().bytes()]
    }

    #[test]
    fn sealed_surface_holds_reservation() {
        let budget = MemoryBudget::graphics_default();

        let surface = BudgetedSurface::create(&budget, APP, retina(), &pixels()).unwrap();

        surface.verify().unwrap();

        assert_eq!(surface.bytes(), 12 * MIB);

        assert_eq!(budget.snapshot().unwrap().used, 12 * MIB);

        drop(surface);

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn failed_creation_releases_reservation() {
        let budget = MemoryBudget::graphics_default();

        let result = BudgetedSurface::create(&budget, APP, retina(), &[0; 4]);

        assert!(result.is_err());

        let snapshot = budget.snapshot().unwrap();

        assert_eq!(snapshot.used, 0);
        assert_eq!(snapshot.reservations, 0);
        assert_eq!(snapshot.applications, 0);
    }

    #[test]
    fn transparent_pixels_release_reservation() {
        let budget = MemoryBudget::graphics_default();

        let invalid = vec![0; retina().bytes()];

        assert!(BudgetedSurface::create(&budget, APP, retina(), &invalid,).is_err());

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn real_double_buffer() {
        let budget = MemoryBudget::graphics_default();
        let data = pixels();

        let a = BudgetedSurface::create(&budget, APP, retina(), &data).unwrap();

        let b = BudgetedSurface::create(&budget, APP, retina(), &data).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 24 * MIB);

        let third = BudgetedSurface::create(&budget, APP, retina(), &data);

        assert!(matches!(
            third,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::OutOfMemory
        ));

        drop(a);

        assert_eq!(budget.snapshot().unwrap().used, 12 * MIB);

        drop(b);

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn real_global_budget() {
        let budget = MemoryBudget::graphics_default();
        let data = pixels();

        let mut surfaces = Vec::new();

        for i in 0..8 {
            let id = format!("org.repados.app{i}");

            surfaces.push(BudgetedSurface::create(&budget, &id, retina(), &data).unwrap());
        }

        assert_eq!(budget.snapshot().unwrap().used, 96 * MIB);

        let ninth = BudgetedSurface::create(&budget, "org.repados.extra", retina(), &data);

        assert!(matches!(
            ninth,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::OutOfMemory
        ));

        for surface in &surfaces {
            surface.verify().unwrap();
        }

        drop(surfaces);

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn pixel_integrity() {
        let budget = MemoryBudget::graphics_default();

        let mut data = pixels();

        for (index, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel[0] = (index % 251) as u8;
            pixel[1] = ((index / 1536) % 251) as u8;
            pixel[2] = 51;
        }

        let surface = BudgetedSurface::create(&budget, APP, retina(), &data).unwrap();

        let received = surface.read_pixels().unwrap();

        assert_eq!(received, data);

        drop(surface);

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }
}

#[cfg(test)]
#[allow(unsafe_code)]
mod authenticated_tests {
    use super::*;
    use repados_memory::MIB;
    use repados_surface_linux::{enable_credentials, send_descriptor};
    use std::os::fd::{AsFd, FromRawFd, OwnedFd};

    const APP: &str = "org.repados.system";
    const FRAME: u64 = 12 * MIB;

    fn retina() -> SurfaceLayout {
        SurfaceLayout::new(1536, 2048).unwrap()
    }

    fn sockets() -> (OwnedFd, OwnedFd) {
        let mut descriptors = [-1; 2];

        let result = unsafe {
            libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                0,
                descriptors.as_mut_ptr(),
            )
        };

        assert_eq!(result, 0, "{}", io::Error::last_os_error());

        let sender = unsafe { OwnedFd::from_raw_fd(descriptors[0]) };

        let receiver = unsafe { OwnedFd::from_raw_fd(descriptors[1]) };

        enable_credentials(receiver.as_fd()).unwrap();

        (sender, receiver)
    }

    fn identity() -> PeerIdentity {
        PeerIdentity {
            pid: unsafe { libc::getpid() },
            uid: unsafe { libc::getuid() },
            gid: unsafe { libc::getgid() },
        }
    }

    fn pixels() -> Vec<u8> {
        let mut data = vec![255; retina().bytes()];

        for (index, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel[0] = (index % 251) as u8;
            pixel[1] = ((index / 1536) % 251) as u8;
            pixel[2] = 51;
        }

        data
    }

    fn send(sender: &OwnedFd, surface: &SealedSurface) {
        send_descriptor(sender.as_fd(), surface.descriptor()).unwrap();
    }

    fn assert_empty(budget: &MemoryBudget) {
        let snapshot = budget.snapshot().unwrap();

        assert_eq!(snapshot.used, 0);
        assert_eq!(snapshot.reservations, 0);
        assert_eq!(snapshot.applications, 0);
    }

    #[test]
    fn preauthorized_receive_does_not_double_charge() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let before = budget.snapshot().unwrap();

        assert_eq!(before.used, FRAME);
        assert_eq!(before.reservations, 1);

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);
        drop(original);

        let received =
            BudgetedSurface::receive_with_permit(permit, receiver.as_fd(), identity()).unwrap();

        assert_eq!(budget.snapshot().unwrap(), before);
        assert_eq!(received.bytes(), FRAME);
        assert_eq!(received.app_id(), APP);

        received.verify().unwrap();

        drop(received);

        assert_empty(&budget);
    }

    #[test]
    fn preauthorized_receive_at_app_limit() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let first = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let second = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 2 * FRAME);

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);
        drop(original);

        let received =
            BudgetedSurface::receive_with_permit(second, receiver.as_fd(), identity()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 2 * FRAME);
        assert_eq!(budget.snapshot().unwrap().reservations, 2);

        drop(received);

        assert_eq!(budget.snapshot().unwrap().used, FRAME);

        drop(first);

        assert_empty(&budget);
    }

    #[test]
    fn preauthorized_wrong_peer_releases_permit() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);
        drop(original);

        let mut expected = identity();
        expected.pid += 1;

        let result = BudgetedSurface::receive_with_permit(permit, receiver.as_fd(), expected);

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind() == io::ErrorKind::PermissionDenied
        ));

        assert_empty(&budget);
    }

    #[test]
    fn preauthorized_empty_socket_releases_permit() {
        let budget = MemoryBudget::graphics_default();
        let (_sender, receiver) = sockets();

        let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let result = BudgetedSurface::receive_with_permit(permit, receiver.as_fd(), identity());

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind() == io::ErrorKind::WouldBlock
        ));

        assert_empty(&budget);
    }

    #[test]
    fn preauthorized_disconnect_releases_permit() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        drop(sender);

        let result = BudgetedSurface::receive_with_permit(permit, receiver.as_fd(), identity());

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind() == io::ErrorKind::UnexpectedEof
        ));

        assert_empty(&budget);
    }

    #[test]
    fn preauthorized_receive_at_global_limit() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let mut permits = Vec::new();

        for i in 0..7 {
            let id = format!("org.repados.app{i}");

            permits.push(SurfacePermit::reserve(&budget, &id, retina()).unwrap());
        }

        let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 8 * FRAME);

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);
        drop(original);

        let received =
            BudgetedSurface::receive_with_permit(permit, receiver.as_fd(), identity()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 8 * FRAME);
        assert_eq!(budget.snapshot().unwrap().reservations, 8);

        drop(received);

        assert_eq!(budget.snapshot().unwrap().used, 7 * FRAME);

        drop(permits);

        assert_empty(&budget);
    }

    #[test]
    fn preauthorization_cancelled_before_receive() {
        let budget = MemoryBudget::graphics_default();

        let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, FRAME);

        drop(permit);

        assert_empty(&budget);
    }

    #[test]
    fn authenticated_receive_holds_budget() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let data = pixels();

        let original = SealedSurface::create(retina(), &data).unwrap();

        send(&sender, &original);

        drop(original);

        let received =
            BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), identity()).unwrap();

        assert_eq!(received.bytes(), FRAME);
        assert_eq!(received.app_id(), APP);

        received.verify().unwrap();

        assert_eq!(budget.snapshot().unwrap().used, FRAME);

        assert_eq!(received.read_pixels().unwrap(), data);

        drop(received);

        assert_empty(&budget);
    }

    #[test]
    fn wrong_pid_releases_budget() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);

        let mut expected = identity();
        expected.pid += 1;

        let result = BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), expected);

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::PermissionDenied
        ));

        assert_empty(&budget);
    }

    #[test]
    fn wrong_uid_releases_budget() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);

        let mut expected = identity();
        expected.uid = expected.uid.wrapping_add(1);

        let result = BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), expected);

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::PermissionDenied
        ));

        assert_empty(&budget);
    }

    #[test]
    fn wrong_gid_releases_budget() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);

        let mut expected = identity();
        expected.gid = expected.gid.wrapping_add(1);

        let result = BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), expected);

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::PermissionDenied
        ));

        assert_empty(&budget);
    }

    #[test]
    fn empty_socket_releases_budget() {
        let budget = MemoryBudget::graphics_default();
        let (_sender, receiver) = sockets();

        let result = BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), identity());

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::WouldBlock
        ));

        assert_empty(&budget);
    }

    #[test]
    fn disconnected_socket_releases_budget() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        drop(sender);

        let result = BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), identity());

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::UnexpectedEof
        ));

        assert_empty(&budget);
    }

    #[test]
    fn exhausted_app_budget_preserves_packet() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let first = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let second = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);

        let before = budget.snapshot().unwrap();

        let result = BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), identity());

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::OutOfMemory
        ));

        assert_eq!(budget.snapshot().unwrap(), before);

        drop(first);

        let received =
            BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), identity()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 24 * MIB);

        received.verify().unwrap();

        drop(received);
        drop(second);

        assert_empty(&budget);
    }

    #[test]
    fn exhausted_global_budget_preserves_packet() {
        let budget = MemoryBudget::graphics_default();
        let (sender, receiver) = sockets();

        let mut permits = Vec::new();

        for i in 0..8 {
            let id = format!("org.repados.app{i}");

            permits.push(SurfacePermit::reserve(&budget, &id, retina()).unwrap());
        }

        let original = SealedSurface::create(retina(), &pixels()).unwrap();

        send(&sender, &original);

        let before = budget.snapshot().unwrap();

        let result = BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), identity());

        assert!(matches!(
            result,
            Err(ref error)
                if error.kind()
                    == io::ErrorKind::OutOfMemory
        ));

        assert_eq!(budget.snapshot().unwrap(), before);

        drop(permits.pop().unwrap());

        let received =
            BudgetedSurface::receive(&budget, APP, retina(), receiver.as_fd(), identity()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 96 * MIB);

        received.verify().unwrap();

        drop(received);
        drop(permits);

        assert_empty(&budget);
    }
}
