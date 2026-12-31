use crate::{Compositor, Focus, SurfaceId};
use repados_surface::{SurfaceLayout, read_surface};
use std::{fs::File, io};

pub fn load_focused_surface(
    compositor: &Compositor,
    id: SurfaceId,
    file: &File,
) -> io::Result<Vec<u8>> {
    if compositor.focus() != Focus::Application(id) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "surface is not focused",
        ));
    }

    let surface = compositor
        .surface(id)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown surface"))?;

    let bounds = surface.bounds();

    let layout = SurfaceLayout::new(bounds.width(), bounds.height())?;

    read_surface(file, layout)
}

/// One snapshot stream per surface. Damage is in display coordinates.
pub struct Snapshots {
    id: SurfaceId,
    generation: u32,
    epoch: u64,
}
impl Snapshots {
    pub fn new(id: SurfaceId) -> Self {
        Self {
            id,
            generation: 0,
            epoch: 0,
        }
    }
    /// Adopt a complete, display-sized frame without copying its pixels.
    ///
    /// The trusted caller supplies the buffer and an atomic ownership
    /// transfer. Failed validation or transfer must leave the buffer
    /// and compositor state unchanged.
    pub fn adopt_full_frame<B>(
        &mut self,
        c: &mut Compositor,
        generation: u32,
        buffer: &mut B,
        pixels: impl for<'a> FnOnce(&'a B) -> &'a [u8],
        transfer: impl FnOnce(&mut B) -> io::Result<()>,
    ) -> io::Result<()> {
        if c.focus() != Focus::Application(self.id)
            || self.generation.checked_add(1) != Some(generation)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        let bounds = c.surface(self.id).ok_or(io::ErrorKind::NotFound)?.bounds();

        if bounds != c.display() {
            return Err(io::ErrorKind::InvalidInput.into());
        }

        let layout = SurfaceLayout::new(bounds.width(), bounds.height())?;
        repados_surface::validate_pixels(layout, pixels(buffer))?;

        // All fallible compositor validation precedes the transfer.
        transfer(buffer)?;

        c.invalidate(bounds);
        self.generation = generation;
        self.epoch = c.focus_epoch;

        Ok(())
    }

    pub fn commit(
        &mut self,
        c: &mut Compositor,
        generation: u32,
        rgba: &[u8],
        canvas: &mut [u8],
        damage: crate::Rect,
    ) -> io::Result<()> {
        if c.focus() != Focus::Application(self.id)
            || self.generation.checked_add(1) != Some(generation)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let r = c.surface(self.id).ok_or(io::ErrorKind::NotFound)?.bounds();
        let src = SurfaceLayout::new(r.width(), r.height())?;
        repados_surface::validate_pixels(src, rgba)?;
        let stride = c.display().width() as usize * 4;
        if canvas.len() != stride * c.display().height() as usize {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let area = if self.generation == 0 || self.epoch != c.focus_epoch {
            r
        } else {
            damage.intersection(r).ok_or(io::ErrorKind::InvalidInput)?
        };
        for y in area.y()..area.bottom() {
            let from = (y - r.y()) as usize * src.stride() + (area.x() - r.x()) as usize * 4;
            let to = y as usize * stride + area.x() as usize * 4;
            let n = area.width() as usize * 4;
            canvas[to..to + n].copy_from_slice(&rgba[from..from + n]);
        }
        c.invalidate_surface(self.id, area)?;
        self.generation = generation;
        self.epoch = c.focus_epoch;
        Ok(())
    }
}

#[test]
fn atomic_and_focused() {
    use crate::Rect;
    let mut c = Compositor::new(4, 4).unwrap();
    let bounds = Rect::new(1, 1, 2, 2).unwrap();
    let id = c
        .create_surface(
            repados_protocol::AppId::parse("org.repados.system").unwrap(),
            bounds,
        )
        .unwrap();
    let mut s = Snapshots::new(id);
    let mut canvas = [0; 64];
    let src = [255; 16];
    assert!(s.commit(&mut c, 1, &src, &mut canvas, bounds).is_err());
    c.activate(id).unwrap();
    for bad in [&src[..15], &[0; 16][..]] {
        assert!(s.commit(&mut c, 1, bad, &mut canvas, bounds).is_err());
    }
    assert_eq!(canvas, [0; 64]);
    s.commit(&mut c, 1, &src, &mut canvas, bounds).unwrap();
    assert_eq!(&canvas[20..28], &[255; 8]);
    assert_eq!(&canvas[28..36], &[0; 8]);
    c.take_damage();
    assert!(s.commit(&mut c, 1, &src, &mut canvas, bounds).is_err());
    s.commit(&mut c, 2, &src, &mut canvas, Rect::new(2, 2, 2, 2).unwrap())
        .unwrap();
    assert_eq!(c.take_damage(), Rect::new(2, 2, 1, 1));
    assert_eq!(c.press(1, 1, 1), Some(id));
    c.cancel_input();
    assert_eq!(c.release(1, 1, 1), None);
    assert_eq!(c.press(1, 1, 1), None);
    c.press(2, 1, 1);
    c.return_home();
    c.activate(id).unwrap();
    assert_eq!(c.release(2, 1, 1), None);
    c.press(3, 1, 1);
    assert_eq!(c.release(3, 2, 1), Some((id, 1, 0)));
    canvas.fill(0);
    s.commit(&mut c, 3, &src, &mut canvas, Rect::new(1, 1, 1, 1).unwrap())
        .unwrap();
    assert_eq!(&canvas[36..44], &[255; 8]);
    c.destroy_surface(id).unwrap();
    assert!(s.commit(&mut c, 4, &src, &mut canvas, bounds).is_err());
}

#[cfg(test)]
mod adoption_tests {
    use super::*;
    use crate::Rect;
    use repados_protocol::AppId;

    fn setup(full: bool) -> (Compositor, SurfaceId, Snapshots) {
        let mut c = Compositor::new(4, 4).unwrap();

        let bounds = if full {
            c.display()
        } else {
            Rect::new(1, 1, 2, 2).unwrap()
        };

        let id = c
            .create_surface(AppId::parse("org.repados.system").unwrap(), bounds)
            .unwrap();

        let snapshots = Snapshots::new(id);

        (c, id, snapshots)
    }

    #[test]
    fn adoption_preserves_storage_and_updates_damage() {
        let (mut c, id, mut snapshots) = setup(true);

        c.activate(id).unwrap();
        c.take_damage();

        let mut buffer = vec![255_u8; 64];
        let address = buffer.as_ptr();

        snapshots
            .adopt_full_frame(&mut c, 1, &mut buffer, Vec::as_slice, |_| Ok(()))
            .unwrap();

        assert_eq!(buffer.as_ptr(), address);
        assert_eq!(buffer, vec![255; 64]);
        assert_eq!(c.take_damage(), Some(c.display()));
        assert_eq!(snapshots.generation, 1);
    }

    #[test]
    fn adoption_rejects_unfocused_surface() {
        let (mut c, _, mut snapshots) = setup(true);
        let mut buffer = vec![255_u8; 64];

        c.take_damage();

        assert!(
            snapshots
                .adopt_full_frame(&mut c, 1, &mut buffer, Vec::as_slice, |_| panic!(
                    "unexpected transfer"
                ),)
                .is_err()
        );

        assert_eq!(snapshots.generation, 0);
        assert_eq!(c.take_damage(), None);
    }

    #[test]
    fn adoption_rejects_partial_surface() {
        let (mut c, id, mut snapshots) = setup(false);
        c.activate(id).unwrap();
        c.take_damage();

        let mut buffer = vec![255_u8; 16];

        assert!(
            snapshots
                .adopt_full_frame(&mut c, 1, &mut buffer, Vec::as_slice, |_| panic!(
                    "unexpected transfer"
                ),)
                .is_err()
        );

        assert_eq!(snapshots.generation, 0);
        assert_eq!(c.take_damage(), None);
    }

    #[test]
    fn adoption_rejects_invalid_pixels() {
        let (mut c, id, mut snapshots) = setup(true);
        c.activate(id).unwrap();
        c.take_damage();

        for mut buffer in [vec![0_u8; 64], vec![255_u8; 63]] {
            assert!(
                snapshots
                    .adopt_full_frame(&mut c, 1, &mut buffer, Vec::as_slice, |_| panic!(
                        "unexpected transfer"
                    ),)
                    .is_err()
            );
        }

        assert_eq!(snapshots.generation, 0);
        assert_eq!(c.take_damage(), None);
    }

    #[test]
    fn adoption_failed_transfer_is_recoverable() {
        let (mut c, id, mut snapshots) = setup(true);
        c.activate(id).unwrap();
        c.take_damage();

        let mut buffer = vec![255_u8; 64];
        let address = buffer.as_ptr();

        let error = snapshots
            .adopt_full_frame(&mut c, 1, &mut buffer, Vec::as_slice, |_| {
                Err(io::ErrorKind::OutOfMemory.into())
            })
            .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
        assert_eq!(snapshots.generation, 0);
        assert_eq!(c.take_damage(), None);
        assert_eq!(buffer.as_ptr(), address);

        snapshots
            .adopt_full_frame(&mut c, 1, &mut buffer, Vec::as_slice, |_| Ok(()))
            .unwrap();

        assert_eq!(snapshots.generation, 1);
    }

    #[test]
    fn adoption_rejects_replayed_generation() {
        let (mut c, id, mut snapshots) = setup(true);
        c.activate(id).unwrap();

        let mut buffer = vec![255_u8; 64];

        snapshots
            .adopt_full_frame(&mut c, 1, &mut buffer, Vec::as_slice, |_| Ok(()))
            .unwrap();

        c.take_damage();

        for generation in [0, 1, 3] {
            assert!(
                snapshots
                    .adopt_full_frame(&mut c, generation, &mut buffer, Vec::as_slice, |_| panic!(
                        "unexpected transfer"
                    ),)
                    .is_err()
            );
        }

        assert_eq!(snapshots.generation, 1);
        assert_eq!(c.take_damage(), None);
    }
}
