use crate::Rect;
use repados_protocol::AppId;
use std::collections::BTreeMap;
use std::io;

pub const MAX_SURFACES: usize = 8;
pub const MAX_DISPLAY_DIMENSION: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SurfaceId(u64);

impl SurfaceId {
    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Home,
    Application(SurfaceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputTarget {
    Home,
    Application(SurfaceId),
    Ignored,
}

#[derive(Debug, Clone)]
pub struct Surface {
    id: SurfaceId,
    owner: AppId,
    bounds: Rect,
}

impl Surface {
    pub fn id(&self) -> SurfaceId {
        self.id
    }

    pub fn owner(&self) -> &AppId {
        &self.owner
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }
}

pub struct Compositor {
    display: Rect,
    surfaces: BTreeMap<SurfaceId, Surface>,
    next_id: u64,
    focus: Focus,
    capture: Option<(SurfaceId, u64)>,
    last_contact: u64,
    pub(crate) focus_epoch: u64,
    damage: Option<Rect>,
}

impl Compositor {
    pub fn new(width: u32, height: u32) -> io::Result<Self> {
        if width > MAX_DISPLAY_DIMENSION || height > MAX_DISPLAY_DIMENSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "display exceeds maximum dimensions",
            ));
        }

        let display = Rect::new(0, 0, width, height).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "invalid display dimensions")
        })?;

        Ok(Self {
            display,
            surfaces: BTreeMap::new(),
            next_id: 1,
            focus: Focus::Home,
            capture: None,
            last_contact: 0,
            focus_epoch: 0,
            damage: Some(display),
        })
    }

    pub fn display(&self) -> Rect {
        self.display
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn surface_count(&self) -> usize {
        self.surfaces.len()
    }

    pub fn surface(&self, id: SurfaceId) -> Option<&Surface> {
        self.surfaces.get(&id)
    }

    pub fn create_surface(&mut self, owner: AppId, bounds: Rect) -> io::Result<SurfaceId> {
        if self.surfaces.len() >= MAX_SURFACES {
            return Err(io::Error::other("surface capacity exceeded"));
        }

        if bounds.intersection(self.display) != Some(bounds) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "surface outside display",
            ));
        }

        if self.surfaces.values().any(|s| s.owner == owner) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "application already owns a surface",
            ));
        }

        let id = SurfaceId(self.next_id);

        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| io::Error::other("surface id exhausted"))?;

        self.surfaces.insert(id, Surface { id, owner, bounds });

        Ok(id)
    }

    pub fn activate(&mut self, id: SurfaceId) -> io::Result<()> {
        if !self.surfaces.contains_key(&id) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "unknown surface"));
        }

        if self.focus != Focus::Application(id) {
            self.focus_epoch = self.focus_epoch.wrapping_add(1);
            self.capture = None;
            self.focus = Focus::Application(id);
            self.damage = Some(self.display);
        }

        Ok(())
    }

    pub fn return_home(&mut self) {
        if self.focus != Focus::Home {
            self.focus_epoch = self.focus_epoch.wrapping_add(1);
            self.capture = None;
            self.focus = Focus::Home;
            self.damage = Some(self.display);
        }
    }

    pub fn destroy_surface(&mut self, id: SurfaceId) -> io::Result<()> {
        self.surfaces
            .remove(&id)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown surface"))?;

        if self.focus == Focus::Application(id) {
            self.return_home();
        }

        Ok(())
    }

    pub fn invalidate(&mut self, rect: Rect) {
        let Some(clipped) = rect.intersection(self.display) else {
            return;
        };

        self.damage = Some(match self.damage {
            Some(previous) => previous.union(clipped),
            None => clipped,
        });
    }

    pub fn invalidate_surface(&mut self, id: SurfaceId, rect: Rect) -> io::Result<()> {
        let surface = self
            .surfaces
            .get(&id)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown surface"))?;

        if self.focus == Focus::Application(id)
            && let Some(clipped) = rect.intersection(surface.bounds)
        {
            self.invalidate(clipped);
        }

        Ok(())
    }

    pub fn take_damage(&mut self) -> Option<Rect> {
        self.damage.take()
    }

    pub fn route_input(&self, x: u32, y: u32) -> InputTarget {
        if !self.display.contains(x, y) {
            return InputTarget::Ignored;
        }

        match self.focus {
            Focus::Home => InputTarget::Home,

            Focus::Application(id) => match self.surfaces.get(&id) {
                Some(surface) if surface.bounds.contains(x, y) => InputTarget::Application(id),
                _ => InputTarget::Ignored,
            },
        }
    }
}

impl Compositor {
    /// Contact tokens increase across focus changes. Lost input cancels the gesture.
    pub fn press(&mut self, token: u64, x: u32, y: u32) -> Option<SurfaceId> {
        if token <= self.last_contact {
            return None;
        }
        self.last_contact = token;
        if self.capture.take().is_some() {
            return None;
        }
        let InputTarget::Application(id) = self.route_input(x, y) else {
            return None;
        };
        self.capture = Some((id, token));
        Some(id)
    }
    pub fn cancel_input(&mut self) {
        self.capture = None
    }
    pub fn release(&mut self, token: u64, x: u32, y: u32) -> Option<(SurfaceId, u32, u32)> {
        let (id, t) = self.capture?;
        if t != token {
            return None;
        }
        self.capture = None;
        if self.route_input(x, y) != InputTarget::Application(id) {
            return None;
        }
        let r = self.surface(id)?.bounds();
        Some((id, x - r.x(), y - r.y()))
    }
}
