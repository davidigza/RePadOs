use repados_surface::{SurfaceLayout, validate_pixels};

use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd};

const MFD_NOEXEC_SEAL: libc::c_uint = 0x0008;
const F_SEAL_EXEC: libc::c_int = 0x0020;

const REQUIRED_SEALS: libc::c_int =
    libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL | F_SEAL_EXEC;

pub struct SealedSurface {
    file: File,
    layout: SurfaceLayout,
}

impl SealedSurface {
    pub fn from_descriptor(
        layout: SurfaceLayout,
        descriptor: std::os::fd::OwnedFd,
    ) -> io::Result<Self> {
        let surface = Self {
            file: File::from(descriptor),
            layout,
        };

        surface.visit_pixels(|_, _| Ok(()))?;

        Ok(surface)
    }

    /// Visit whole RGBA pixels in byte-offset order. Each slice is borrowed
    /// only for this call. A rejected chunk stops all further reads.
    pub fn visit_pixels(
        &self,
        mut visit: impl FnMut(usize, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        use std::os::unix::fs::FileExt;
        self.verify()?;
        let mut scratch = [0u8; repados_surface::MAX_DIMENSION as usize * 4];
        for offset in (0..self.layout.bytes()).step_by(scratch.len()) {
            let size = scratch.len().min(self.layout.bytes() - offset);
            let pixels = &mut scratch[..size];
            self.file.read_exact_at(pixels, offset as u64)?;
            validate_pixels(SurfaceLayout::new((size / 4) as u32, 1)?, pixels)?;
            visit(offset, pixels)?;
        }
        Ok(())
    }

    pub fn read_pixels(&self) -> io::Result<Vec<u8>> {
        use std::os::unix::fs::FileExt;

        self.verify()?;

        let mut pixels = vec![0; self.layout.bytes()];

        self.file.read_exact_at(&mut pixels, 0)?;

        Ok(pixels)
    }

    pub fn create(layout: SurfaceLayout, pixels: &[u8]) -> io::Result<Self> {
        validate_pixels(layout, pixels)?;

        let fd = unsafe {
            libc::memfd_create(
                c"repados-surface".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING | MFD_NOEXEC_SEAL,
            )
        };

        if fd < 0 {
            return Err(io::Error::last_os_error());
        }

        // Ownership is transferred immediately to File.
        let mut file = unsafe { File::from_raw_fd(fd) };

        file.set_len(layout.bytes() as u64)?;
        file.write_all(pixels)?;

        let result = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, REQUIRED_SEALS) };

        if result < 0 {
            return Err(io::Error::last_os_error());
        }

        let surface = Self { file, layout };

        surface.verify()?;

        Ok(surface)
    }

    pub fn layout(&self) -> SurfaceLayout {
        self.layout
    }

    pub fn descriptor(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }

    pub fn verify(&self) -> io::Result<()> {
        let seals = unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_GET_SEALS) };

        if seals < 0 {
            return Err(io::Error::last_os_error());
        }

        if seals & REQUIRED_SEALS != REQUIRED_SEALS {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        let metadata = self.file.metadata()?;

        if !metadata.is_file() || metadata.len() != self.layout.bytes() as u64 {
            return Err(io::ErrorKind::InvalidData.into());
        }

        use std::os::unix::fs::MetadataExt;

        if metadata.mode() & 0o111 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        let flags = unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_GETFD) };

        if flags < 0 {
            return Err(io::Error::last_os_error());
        }

        if flags & libc::FD_CLOEXEC == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::FileExt;

    #[test]
    fn creates_sealed_surface() {
        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[10, 20, 30, 255]).unwrap();

        surface.verify().unwrap();

        let mut pixels = [0; 4];

        surface.file.read_exact_at(&mut pixels, 0).unwrap();

        assert_eq!(pixels, [10, 20, 30, 255]);
    }

    #[test]
    fn rejects_wrong_size() {
        let layout = SurfaceLayout::new(1, 1).unwrap();

        assert!(SealedSurface::create(layout, &[1, 2, 3]).is_err());
    }

    #[test]
    fn rejects_transparent_pixels() {
        let layout = SurfaceLayout::new(1, 1).unwrap();

        assert!(SealedSurface::create(layout, &[1, 2, 3, 0]).is_err());
    }

    #[test]
    fn denies_mutation() {
        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[1, 2, 3, 255]).unwrap();

        let error = surface.file.write_at(&[9], 0).unwrap_err();

        assert_eq!(error.raw_os_error(), Some(libc::EPERM));
    }

    #[test]
    fn denies_resize() {
        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[1, 2, 3, 255]).unwrap();

        for size in [0, 8] {
            let error = surface.file.set_len(size).unwrap_err();

            assert_eq!(error.raw_os_error(), Some(libc::EPERM));
        }
    }

    #[test]
    fn surface_has_exec_seal() {
        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[1, 2, 3, 255]).unwrap();

        let seals = unsafe { libc::fcntl(surface.file.as_raw_fd(), libc::F_GET_SEALS) };

        assert!(seals >= 0);
        assert_ne!(seals & F_SEAL_EXEC, 0);
    }

    #[test]
    fn surface_has_no_execute_permissions() {
        use std::os::unix::fs::MetadataExt;

        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[1, 2, 3, 255]).unwrap();

        let metadata = surface.file.metadata().unwrap();

        assert_eq!(metadata.mode() & 0o111, 0);
    }

    #[test]
    fn cannot_add_execute_permissions() {
        let layout = SurfaceLayout::new(1, 1).unwrap();

        let surface = SealedSurface::create(layout, &[1, 2, 3, 255]).unwrap();

        let result = unsafe { libc::fchmod(surface.file.as_raw_fd(), 0o700) };

        assert_eq!(result, -1);

        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM),);
    }

    #[test]
    fn streamed_pixels_cover_tail_and_propagate_cancellation() {
        let layout = SurfaceLayout::new(1367, 3).unwrap();
        let mut pixels = vec![255; layout.bytes()];
        pixels[16384] = 17;
        let surface = SealedSurface::create(layout, &pixels).unwrap();
        let mut sizes = Vec::new();
        surface
            .visit_pixels(|offset, chunk| {
                assert_eq!(chunk, &pixels[offset..offset + chunk.len()]);
                sizes.push(chunk.len());
                Ok(())
            })
            .unwrap();
        assert_eq!(sizes, [16384, 20]);
        let error = surface
            .visit_pixels(|offset, _| {
                assert_eq!(offset, 0);
                Err(io::ErrorKind::TimedOut.into())
            })
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn retina_surface() {
        let layout = crate::retina_layout();
        let pixels = vec![255; layout.bytes()];

        let surface = SealedSurface::create(layout, &pixels).unwrap();

        surface.verify().unwrap();

        assert_eq!(surface.layout().bytes(), 12_582_912);
    }
}
