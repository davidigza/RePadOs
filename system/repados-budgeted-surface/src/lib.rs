#![cfg_attr(not(test), forbid(unsafe_code))]
#![cfg_attr(test, deny(unsafe_code))]
#![deny(unsafe_op_in_unsafe_fn)]

use repados_memory::{MemoryBudget, Reservation};
use repados_surface::SurfaceLayout;
use std::io;

#[derive(Debug)]
#[must_use]
pub struct SurfacePermit {
    layout: SurfaceLayout,
    reservation: Reservation,
}

impl SurfacePermit {
    pub fn reserve(budget: &MemoryBudget, app_id: &str, layout: SurfaceLayout) -> io::Result<Self> {
        let reservation = budget.reserve(app_id, layout.bytes() as u64)?;

        Ok(Self {
            layout,
            reservation,
        })
    }

    pub fn layout(&self) -> SurfaceLayout {
        self.layout
    }

    pub fn bytes(&self) -> u64 {
        self.reservation.bytes()
    }

    pub fn app_id(&self) -> &str {
        self.reservation.app_id()
    }
}

/// An independently allocated canvas or staging buffer. Bytes are freed
/// before their reservation. Borrowers cannot resize or detach the storage.
#[must_use]
pub struct PixelBuffer {
    pixels: Vec<u8>,
    permit: SurfacePermit,
}

impl PixelBuffer {
    pub fn allocate(budget: &MemoryBudget, owner: &str, layout: SurfaceLayout) -> io::Result<Self> {
        let permit = SurfacePermit::reserve(budget, owner, layout)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(layout.bytes())
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        pixels.resize(layout.bytes(), 0);
        Ok(Self { pixels, permit })
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }
    pub fn owner(&self) -> &str {
        self.permit.app_id()
    }

    pub fn layout(&self) -> SurfaceLayout {
        self.permit.layout()
    }

    /// Transfers accounting ownership without copying or resizing pixels.
    ///
    /// Intended for trusted graphics services. The caller must authorize
    /// the destination before invoking this operation.
    /// On a recoverable error, ownership and pixel storage remain intact.
    pub fn transfer_to(&mut self, destination: &str) -> io::Result<()> {
        self.permit.reservation.transfer_to(destination)
    }
}

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
pub use linux::BudgetedSurface;

#[cfg(test)]
mod tests {
    use super::*;
    use repados_memory::MIB;

    const APP: &str = "org.repados.system";

    fn retina() -> SurfaceLayout {
        SurfaceLayout::new(1536, 2048).unwrap()
    }

    #[test]
    fn canvas_and_staging_share_the_global_limit() {
        let budget = MemoryBudget::new(24 * MIB, 24 * MIB).unwrap();
        let staging = PixelBuffer::allocate(&budget, APP, retina()).unwrap();
        let mut canvas =
            PixelBuffer::allocate(&budget, "org.repados.compositor", retina()).unwrap();
        canvas.pixels_mut()[0] = 8;
        assert_eq!(staging.pixels()[0], 0);
        assert!(PixelBuffer::allocate(&budget, APP, retina()).is_err());
        assert_eq!(budget.snapshot().unwrap().used, 24 * MIB);
        drop(staging);
        assert_eq!(budget.snapshot().unwrap().used, 12 * MIB);
        drop(canvas);
        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn permit_matches_layout() {
        let budget = MemoryBudget::graphics_default();

        let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        assert_eq!(permit.bytes(), 12 * MIB);
        assert_eq!(permit.app_id(), APP);
        assert_eq!(permit.layout().bytes(), 12_582_912);
    }

    #[test]
    fn permit_releases_budget() {
        let budget = MemoryBudget::graphics_default();

        let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 12 * MIB);

        drop(permit);

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn two_permits_allowed() {
        let budget = MemoryBudget::graphics_default();

        let _a = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let _b = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, 24 * MIB);
    }

    #[test]
    fn third_permit_denied() {
        let budget = MemoryBudget::graphics_default();

        let _a = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let _b = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

        let before = budget.snapshot().unwrap();

        let error = SurfacePermit::reserve(&budget, APP, retina()).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);

        assert_eq!(budget.snapshot().unwrap(), before);
    }

    #[test]
    fn global_surface_limit() {
        let budget = MemoryBudget::graphics_default();

        let mut permits = Vec::new();

        for i in 0..8 {
            let id = format!("org.repados.app{i}");

            permits.push(SurfacePermit::reserve(&budget, &id, retina()).unwrap());
        }

        assert_eq!(budget.snapshot().unwrap().used, 96 * MIB);

        assert!(SurfacePermit::reserve(&budget, "org.repados.extra", retina(),).is_err());

        drop(permits);

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn smaller_surface_accounting() {
        let budget = MemoryBudget::graphics_default();

        let layout = SurfaceLayout::new(768, 1024).unwrap();

        let permit = SurfacePermit::reserve(&budget, APP, layout).unwrap();

        assert_eq!(permit.bytes(), 3 * MIB);
    }

    #[test]
    fn permit_error_recovery() {
        let budget = MemoryBudget::graphics_default();

        let result = (|| -> io::Result<()> {
            let _permit = SurfacePermit::reserve(&budget, APP, retina())?;

            Err(io::Error::other("Simulated failure"))
        })();

        assert!(result.is_err());

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn repeated_permit_reuse() {
        let budget = MemoryBudget::graphics_default();

        for _ in 0..1000 {
            let permit = SurfacePermit::reserve(&budget, APP, retina()).unwrap();

            drop(permit);
        }

        let snapshot = budget.snapshot().unwrap();

        assert_eq!(snapshot.used, 0);
        assert_eq!(snapshot.reservations, 0);
        assert_eq!(snapshot.applications, 0);
        assert_eq!(snapshot.peak, 12 * MIB);
    }
}

#[cfg(test)]
mod pixel_transfer_tests {
    use super::*;
    use repados_memory::MIB;

    const APP: &str = "org.repados.system";
    const COMPOSITOR: &str = "org.repados.compositor";
    const FRAME: u64 = 12 * MIB;

    fn retina() -> SurfaceLayout {
        SurfaceLayout::new(1536, 2048).unwrap()
    }

    fn assert_empty(budget: &MemoryBudget) {
        let state = budget.snapshot().unwrap();
        assert_eq!(state.used, 0);
        assert_eq!(state.reservations, 0);
        assert_eq!(state.applications, 0);
    }

    #[test]
    fn pixel_transfer_preserves_storage_and_contents() {
        let budget = MemoryBudget::graphics_default();
        let mut buffer = PixelBuffer::allocate(&budget, APP, retina()).unwrap();

        for (index, byte) in buffer.pixels_mut().iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }

        let address = buffer.pixels().as_ptr();
        let before = budget.snapshot().unwrap();

        buffer.transfer_to(COMPOSITOR).unwrap();

        assert_eq!(buffer.owner(), COMPOSITOR);
        assert_eq!(buffer.pixels().as_ptr(), address);
        assert_eq!(buffer.layout().bytes(), FRAME as usize);
        assert_eq!(buffer.pixels().len(), FRAME as usize);

        assert!(
            buffer
                .pixels()
                .iter()
                .enumerate()
                .all(|(index, byte)| *byte == (index % 251) as u8)
        );

        assert_eq!(budget.snapshot().unwrap(), before);
        assert_eq!(budget.app_snapshot(APP).unwrap().used, 0);
        assert_eq!(budget.app_snapshot(COMPOSITOR).unwrap().used, FRAME);

        drop(buffer);
        assert_empty(&budget);
    }

    #[test]
    fn pixel_transfer_at_global_capacity() {
        let budget = MemoryBudget::new(FRAME, FRAME).unwrap();
        let mut buffer = PixelBuffer::allocate(&budget, APP, retina()).unwrap();

        let before = budget.snapshot().unwrap();

        buffer.transfer_to(COMPOSITOR).unwrap();

        assert_eq!(budget.snapshot().unwrap(), before);
        assert_eq!(buffer.owner(), COMPOSITOR);
        assert_eq!(budget.snapshot().unwrap().peak, FRAME);

        drop(buffer);
        assert_empty(&budget);
    }

    #[test]
    fn pixel_transfer_exhausted_destination_preserves_buffer() {
        let budget = MemoryBudget::graphics_default();

        let first = budget.reserve(COMPOSITOR, FRAME).unwrap();
        let second = budget.reserve(COMPOSITOR, FRAME).unwrap();

        let mut buffer = PixelBuffer::allocate(&budget, APP, retina()).unwrap();

        buffer.pixels_mut().fill(173);

        let address = buffer.pixels().as_ptr();
        let before = budget.snapshot().unwrap();

        let error = buffer.transfer_to(COMPOSITOR).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
        assert_eq!(buffer.owner(), APP);
        assert_eq!(buffer.pixels().as_ptr(), address);
        assert!(buffer.pixels().iter().all(|byte| *byte == 173));
        assert_eq!(budget.snapshot().unwrap(), before);
        assert_eq!(budget.app_snapshot(APP).unwrap().used, FRAME);

        drop(first);

        buffer.transfer_to(COMPOSITOR).unwrap();

        assert_eq!(buffer.owner(), COMPOSITOR);
        assert_eq!(buffer.pixels().as_ptr(), address);

        drop(buffer);
        drop(second);
        assert_empty(&budget);
    }

    #[test]
    fn pixel_transfer_invalid_destination_preserves_buffer() {
        let budget = MemoryBudget::graphics_default();

        let mut buffer = PixelBuffer::allocate(&budget, APP, retina()).unwrap();

        buffer.pixels_mut()[0] = 87;

        let address = buffer.pixels().as_ptr();
        let before = budget.snapshot().unwrap();

        for destination in ["", "../compositor", "INVALID"] {
            let error = buffer.transfer_to(destination).unwrap_err();

            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
            assert_eq!(buffer.owner(), APP);
            assert_eq!(buffer.pixels().as_ptr(), address);
            assert_eq!(buffer.pixels()[0], 87);
            assert_eq!(budget.snapshot().unwrap(), before);
        }

        drop(buffer);
        assert_empty(&budget);
    }

    #[test]
    fn pixel_transfer_same_owner_is_noop() {
        let budget = MemoryBudget::graphics_default();

        let mut buffer = PixelBuffer::allocate(&budget, APP, retina()).unwrap();

        let address = buffer.pixels().as_ptr();
        let before = budget.snapshot().unwrap();

        buffer.transfer_to(APP).unwrap();

        assert_eq!(buffer.owner(), APP);
        assert_eq!(buffer.pixels().as_ptr(), address);
        assert_eq!(budget.snapshot().unwrap(), before);

        drop(buffer);
        assert_empty(&budget);
    }

    #[test]
    fn pixel_transfer_repeated_roundtrip_without_reallocation() {
        let budget = MemoryBudget::graphics_default();

        let mut buffer = PixelBuffer::allocate(&budget, APP, retina()).unwrap();

        buffer.pixels_mut()[0] = 17;
        buffer.pixels_mut()[FRAME as usize - 1] = 219;

        let address = buffer.pixels().as_ptr();
        let before = budget.snapshot().unwrap();

        for _ in 0..1000 {
            buffer.transfer_to(COMPOSITOR).unwrap();

            assert_eq!(buffer.owner(), COMPOSITOR);
            assert_eq!(buffer.pixels().as_ptr(), address);

            buffer.transfer_to(APP).unwrap();

            assert_eq!(buffer.owner(), APP);
            assert_eq!(buffer.pixels().as_ptr(), address);
            assert_eq!(budget.snapshot().unwrap(), before);
        }

        assert_eq!(buffer.pixels()[0], 17);
        assert_eq!(buffer.pixels()[FRAME as usize - 1], 219);

        drop(buffer);
        assert_empty(&budget);
    }
}
